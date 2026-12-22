//! Image pipeline (D-16, ADR 0006): sniff, bound, decode, orient, strip and
//! derive WebP variants. Pure CPU work on byte slices; callers run it on a
//! blocking thread.
//!
//! No metadata survives: the stored original and every variant are encoded
//! from decoded pixels, so EXIF (including GPS) and ICC profiles are dropped.
//! A colour-managed image (Display P3, Adobe RGB) is converted to sRGB first,
//! so dropping its profile does not change how it looks.

use std::io::Cursor;

use fast_image_resize::{
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image as FirImage,
};
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder,
    metadata::Orientation,
};

use moxcms::{
    ColorProfile, DataColorSpace, Layout, ToneCurveEvaluator, ToneReprCurve, TransformOptions,
};

use crate::ApiError;

/// Public variant widths, never exceeded by upscaling.
pub const WIDTHS: [u32; 4] = [480, 960, 1600, 2560];

/// Largest accepted image, in pixels (width times height).
pub const MAX_PIXELS: u64 = 50_000_000;

/// Quality of the public lossy WebP variants.
pub const WEBP_QUALITY: f32 = 78.0;

/// Quality of the metadata-free re-encoded original (JPEG and WebP).
const ORIGINAL_QUALITY: u8 = 90;

/// Second line of defence behind the header check: decoders may allocate at
/// most this much, and no side may exceed [`MAX_SIDE`].
const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;
const MAX_SIDE: u32 = 50_000;

/// A file type recognised from its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
    Pdf,
}

impl Format {
    /// Recognise a file by its magic bytes; the name and declared type of an
    /// upload are never trusted.
    #[must_use]
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(Self::Webp)
        } else if bytes.starts_with(b"%PDF-") {
            Some(Self::Pdf)
        } else {
            None
        }
    }

    #[must_use]
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Pdf => "application/pdf",
        }
    }

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Pdf => "pdf",
        }
    }

    #[must_use]
    pub const fn is_image(self) -> bool {
        !matches!(self, Self::Pdf)
    }

    /// The format for a stored MIME type.
    #[must_use]
    pub fn from_mime(mime: &str) -> Option<Self> {
        [Self::Jpeg, Self::Png, Self::Webp, Self::Pdf]
            .into_iter()
            .find(|format| format.mime() == mime)
    }

    fn image_format(self) -> Option<ImageFormat> {
        match self {
            Self::Jpeg => Some(ImageFormat::Jpeg),
            Self::Png => Some(ImageFormat::Png),
            Self::Webp => Some(ImageFormat::WebP),
            Self::Pdf => None,
        }
    }
}

/// What the header of an accepted image says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inspected {
    pub format: Format,
    /// Width and height as stored in the file, before any orientation.
    pub width: u32,
    pub height: u32,
}

/// Steps 1 and 2: sniff the type and read the dimensions from the header
/// without decoding any pixels.
///
/// # Errors
/// 415 `unsupported_media_type` for anything but JPEG, PNG or WebP; 422
/// `image_unreadable` when the header cannot be read; 422 `image_too_large`
/// above [`MAX_PIXELS`].
pub fn inspect(bytes: &[u8]) -> Result<Inspected, ApiError> {
    let format = Format::sniff(bytes)
        .filter(|format| format.is_image())
        .ok_or(ApiError::Unsupported("unsupported_media_type"))?;
    let image_format = format
        .image_format()
        .ok_or(ApiError::Unsupported("unsupported_media_type"))?;
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), image_format)
        .into_dimensions()
        .map_err(|_| ApiError::Unprocessable("image_unreadable"))?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(ApiError::Unprocessable("image_too_large"));
    }
    Ok(Inspected {
        format,
        width,
        height,
    })
}

/// One public WebP rendition.
#[derive(Debug)]
pub struct Variant {
    pub width: u32,
    pub height: u32,
    pub webp: Vec<u8>,
}

/// The result of processing an upload.
#[derive(Debug)]
pub struct Processed {
    /// The original re-encoded without metadata, in its own format.
    pub original: Vec<u8>,
    pub format: Format,
    /// Dimensions after the EXIF orientation is applied.
    pub width: u32,
    pub height: u32,
    pub variants: Vec<Variant>,
}

/// The variant widths for an image `width` pixels wide: every standard width
/// that does not exceed it, plus its own width when that is below the largest
/// standard one, so the biggest public image is as sharp as the source allows.
#[must_use]
pub fn variant_widths(width: u32) -> Vec<u32> {
    let mut widths: Vec<u32> = WIDTHS.into_iter().filter(|w| *w <= width).collect();
    if width < WIDTHS[WIDTHS.len() - 1] && !widths.contains(&width) {
        widths.push(width);
    }
    widths
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    ApiError::Internal(anyhow::anyhow!("{error}"))
}

/// Run the whole pipeline on an uploaded image.
///
/// # Errors
/// The errors of [`inspect`]; 422 `image_undecodable` when the pixel data is
/// broken; an internal error when encoding fails.
pub fn process_image(original: &[u8]) -> Result<Processed, ApiError> {
    let inspected = inspect(original)?;
    let image_format = inspected
        .format
        .image_format()
        .ok_or(ApiError::Unsupported("unsupported_media_type"))?;

    // Decoders fill in missing JPEG data silently; a photo cut off by a dropped
    // connection must fail instead of becoming a half-grey image.
    if inspected.format == Format::Jpeg && !jpeg_is_complete(original) {
        tracing::warn!("rejecting a JPEG without an end-of-image marker (truncated upload)");
        return Err(ApiError::Unprocessable("image_truncated"));
    }

    // Step 3: decode with limits, then apply the EXIF orientation.
    let mut reader = ImageReader::with_format(Cursor::new(original), image_format)
        .into_decoder()
        .map_err(|_| ApiError::Unprocessable("image_undecodable"))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader
        .set_limits(limits)
        .map_err(|_| ApiError::Unprocessable("image_too_large"))?;
    let orientation = reader.orientation().unwrap_or(Orientation::NoTransforms);
    let icc = reader.icc_profile().ok().flatten();
    let mut decoded = DynamicImage::from_decoder(reader)
        .map_err(|_| ApiError::Unprocessable("image_undecodable"))?;
    if let Some(icc) = icc {
        decoded = convert_to_srgb(decoded, &icc)?;
    }
    decoded.apply_orientation(orientation);
    let (width, height) = (decoded.width(), decoded.height());
    let alpha = decoded.color().has_alpha();

    // Step 4: re-encode the original from pixels, which drops all metadata.
    let stored = encode_original(&decoded, inspected.format, alpha)?;

    // Step 5: resize each width from the same source buffer and encode WebP.
    let (source, pixel_type) = if alpha {
        (decoded.into_rgba8().into_raw(), PixelType::U8x4)
    } else {
        (decoded.into_rgb8().into_raw(), PixelType::U8x3)
    };
    let source = FirImage::from_vec_u8(width, height, source, pixel_type).map_err(internal)?;
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    let mut resizer = Resizer::new();
    let mut variants = Vec::new();
    for target in variant_widths(width) {
        let target_height = scaled_height(width, height, target);
        let pixels = if target == width {
            source.buffer().to_vec()
        } else {
            let mut scaled = FirImage::new(target, target_height, pixel_type);
            resizer
                .resize(&source, &mut scaled, &options)
                .map_err(internal)?;
            scaled.into_vec()
        };
        variants.push(Variant {
            width: target,
            height: target_height,
            webp: encode_webp(&pixels, target, target_height, alpha, WEBP_QUALITY)?,
        });
    }

    Ok(Processed {
        original: stored,
        format: inspected.format,
        width,
        height,
        variants,
    })
}

/// How far each colorant of a profile may be from sRGB's and still count as
/// sRGB (the XYZ values of two sRGB profiles from different vendors differ in
/// the third decimal).
const SRGB_COLORANT_TOLERANCE: f64 = 0.005;

/// How far each tone curve of a profile may be from sRGB's, in linear light
/// (0 to 1), and still count as sRGB. sRGB's curve stored as parameters or as a
/// large table is within 0.0001 of the formula; gamma 2.2, the closest other
/// curve in common use, is up to 0.009 away.
const SRGB_CURVE_TOLERANCE: f32 = 0.002;

/// The curves are compared at this many equal steps from 0 to 1.
const SRGB_CURVE_STEPS: u8 = 16;

/// Convert `image` from the colour space of `icc` to sRGB. A profile that
/// cannot be parsed or used (logged at `warn`), one that is not an RGB profile,
/// and one that already is sRGB leave the pixels as they are.
///
/// # Errors
/// An internal error when the conversion itself fails.
fn convert_to_srgb(image: DynamicImage, icc: &[u8]) -> Result<DynamicImage, ApiError> {
    let source = match ColorProfile::new_from_slice(icc) {
        Ok(profile) => profile,
        Err(error) => {
            tracing::warn!(error = %error, "unreadable ICC profile, treating the image as sRGB");
            return Ok(image);
        }
    };
    let srgb = ColorProfile::new_srgb();
    if source.color_space != DataColorSpace::Rgb || is_srgb(&source, &srgb) {
        return Ok(image);
    }
    let alpha = image.color().has_alpha();
    let layout = if alpha { Layout::Rgba } else { Layout::Rgb };
    let transform =
        match source.create_transform_8bit(layout, &srgb, layout, TransformOptions::default()) {
            Ok(transform) => transform,
            Err(error) => {
                tracing::warn!(error = %error, "unusable ICC profile, treating the image as sRGB");
                return Ok(image);
            }
        };
    let (width, height) = (image.width(), image.height());
    let convert = |source: Vec<u8>| -> Result<Vec<u8>, ApiError> {
        let mut out = vec![0_u8; source.len()];
        transform.transform(&source, &mut out).map_err(internal)?;
        Ok(out)
    };
    let converted = if alpha {
        let pixels = convert(image.into_rgba8().into_raw())?;
        image::RgbaImage::from_raw(width, height, pixels).map(DynamicImage::ImageRgba8)
    } else {
        let pixels = convert(image.into_rgb8().into_raw())?;
        image::RgbImage::from_raw(width, height, pixels).map(DynamicImage::ImageRgb8)
    };
    converted.ok_or_else(|| internal("converted pixels do not fit the image"))
}

/// Whether the colorants and the tone curves of `profile` are both sRGB's. A
/// profile that lacks a curve is not, so it goes through a transform.
fn is_srgb(profile: &ColorProfile, srgb: &ColorProfile) -> bool {
    let close = |a: moxcms::Xyzd, b: moxcms::Xyzd| {
        (a.x - b.x).abs() < SRGB_COLORANT_TOLERANCE
            && (a.y - b.y).abs() < SRGB_COLORANT_TOLERANCE
            && (a.z - b.z).abs() < SRGB_COLORANT_TOLERANCE
    };
    let same_curve = |a: Option<&ToneReprCurve>, b: Option<&ToneReprCurve>| {
        let (Some(a), Some(b)) = (linearizer(profile, a), linearizer(srgb, b)) else {
            return false;
        };
        (0..=SRGB_CURVE_STEPS).all(|step| {
            let x = f32::from(step) / f32::from(SRGB_CURVE_STEPS);
            (a.evaluate_value(x) - b.evaluate_value(x)).abs() < SRGB_CURVE_TOLERANCE
        })
    };
    close(profile.red_colorant, srgb.red_colorant)
        && close(profile.green_colorant, srgb.green_colorant)
        && close(profile.blue_colorant, srgb.blue_colorant)
        && same_curve(profile.red_trc.as_ref(), srgb.red_trc.as_ref())
        && same_curve(profile.green_trc.as_ref(), srgb.green_trc.as_ref())
        && same_curve(profile.blue_trc.as_ref(), srgb.blue_trc.as_ref())
}

/// The curve a transform applies to a channel of `profile`: the transfer
/// function of its `cicp` tag when that names one, else `trc`.
fn linearizer(
    profile: &ColorProfile,
    trc: Option<&ToneReprCurve>,
) -> Option<Box<dyn ToneCurveEvaluator + Send + Sync>> {
    profile
        .cicp
        .as_ref()
        .and_then(|cicp| {
            ToneReprCurve::make_cicp_linear_evaluator(cicp.transfer_characteristics).ok()
        })
        .or_else(|| trc?.make_linear_evaluator().ok())
}

/// Whether a JPEG stream reaches its end-of-image marker. It walks the marker
/// segments, so an `FF D9` inside an embedded thumbnail does not count, and
/// data after the marker (motion photo videos, padding) is fine.
fn jpeg_is_complete(bytes: &[u8]) -> bool {
    let mut at = 2; // after the start-of-image marker
    while at + 1 < bytes.len() {
        if bytes[at] != 0xFF {
            return false;
        }
        let marker = bytes[at + 1];
        match marker {
            0xFF => at += 1,               // fill byte
            0xD9 => return true,           // end of image
            0x01 | 0xD0..=0xD8 => at += 2, // markers without a length
            _ => {
                let Some(length) = bytes.get(at + 2..at + 4) else {
                    return false;
                };
                at += 2 + usize::from(u16::from_be_bytes([length[0], length[1]]));
                if marker == 0xDA {
                    // Entropy-coded data: skip it up to the next real marker
                    // (`FF 00` is a stuffed byte, `FF D0..D7` a restart).
                    while at + 1 < bytes.len()
                        && !(bytes[at] == 0xFF
                            && bytes[at + 1] != 0x00
                            && !(0xD0..=0xD7).contains(&bytes[at + 1]))
                    {
                        at += 1;
                    }
                }
            }
        }
    }
    false
}

fn scaled_height(width: u32, height: u32, target: u32) -> u32 {
    let scaled = (u64::from(height) * u64::from(target) + u64::from(width) / 2) / u64::from(width);
    u32::try_from(scaled).unwrap_or(u32::MAX).max(1)
}

fn encode_original(image: &DynamicImage, format: Format, alpha: bool) -> Result<Vec<u8>, ApiError> {
    let mut out = Vec::new();
    match format {
        Format::Jpeg => JpegEncoder::new_with_quality(&mut out, ORIGINAL_QUALITY)
            .encode_image(&image.to_rgb8())
            .map_err(internal)?,
        Format::Png => image
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .map_err(internal)?,
        Format::Webp => {
            let (w, h) = (image.width(), image.height());
            out = if alpha {
                encode_webp(
                    image.to_rgba8().as_raw(),
                    w,
                    h,
                    true,
                    f32::from(ORIGINAL_QUALITY),
                )?
            } else {
                encode_webp(
                    image.to_rgb8().as_raw(),
                    w,
                    h,
                    false,
                    f32::from(ORIGINAL_QUALITY),
                )?
            };
        }
        Format::Pdf => return Err(ApiError::Unsupported("unsupported_media_type")),
    }
    Ok(out)
}

fn encode_webp(
    pixels: &[u8],
    width: u32,
    height: u32,
    alpha: bool,
    quality: f32,
) -> Result<Vec<u8>, ApiError> {
    let encoder = if alpha {
        webp::Encoder::from_rgba(pixels, width, height)
    } else {
        webp::Encoder::from_rgb(pixels, width, height)
    };
    let memory = encoder
        .encode_simple(false, quality)
        .map_err(|error| internal(format!("webp encoding failed: {error:?}")))?;
    Ok(memory.to_vec())
}

#[cfg(test)]
mod tests {
    use moxcms::{TransferCharacteristics, curve_from_gamma};

    use super::*;

    #[test]
    fn widths_never_exceed_the_source_and_end_at_its_own_width() {
        assert_eq!(variant_widths(300), [300]);
        assert_eq!(variant_widths(480), [480]);
        assert_eq!(variant_widths(1000), [480, 960, 1000]);
        assert_eq!(variant_widths(1600), [480, 960, 1600]);
        assert_eq!(variant_widths(2000), [480, 960, 1600, 2000]);
        assert_eq!(variant_widths(2560), [480, 960, 1600, 2560]);
        assert_eq!(variant_widths(6000), [480, 960, 1600, 2560]);
    }

    #[test]
    fn sniffing_uses_magic_bytes_only() {
        assert_eq!(Format::sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Format::Jpeg));
        assert_eq!(Format::sniff(b"\x89PNG\r\n\x1a\nrest"), Some(Format::Png));
        assert_eq!(Format::sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(Format::Webp));
        assert_eq!(Format::sniff(b"%PDF-1.7"), Some(Format::Pdf));
        assert_eq!(Format::sniff(b"\0\0\0\x18ftypheic"), None);
        assert_eq!(Format::sniff(b"GIF89a"), None);
        assert_eq!(Format::sniff(b""), None);
    }

    #[test]
    fn jpeg_completeness_follows_the_marker_structure() {
        // SOI, APP0 (length 4), SOS (length 3), entropy data with a stuffed
        // byte and a restart marker, EOI.
        let whole = [
            0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xDA, 0, 3, 0, 0xAA, 0xFF, 0x00, 0xBB, 0xFF,
            0xD0, 0xCC, 0xFF, 0xD9,
        ];
        assert!(jpeg_is_complete(&whole));
        let mut padded = whole.to_vec();
        padded.extend([0, 0, 0, b'f', b't', b'y', b'p']);
        assert!(jpeg_is_complete(&padded));
        assert!(!jpeg_is_complete(&whole[..whole.len() - 2]));
        assert!(!jpeg_is_complete(&whole[..12]));
        assert!(!jpeg_is_complete(&[0xFF, 0xD8]));
    }

    #[test]
    fn an_unreadable_profile_is_treated_as_srgb() {
        let image =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(2, 2, image::Rgb([9, 8, 7])));
        let out = convert_to_srgb(image.clone(), b"definitely not an ICC profile").unwrap();
        assert_eq!(out, image);
    }

    #[test]
    fn an_srgb_profile_leaves_the_pixels_alone() {
        let profile = ColorProfile::new_srgb().encode().unwrap();
        let image =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(2, 2, image::Rgb([9, 8, 7])));
        assert_eq!(convert_to_srgb(image.clone(), &profile).unwrap(), image);
    }

    /// sRGB's profile with `curve` as all three tone curves. Without the
    /// `cicp` tag, which would override them.
    fn srgb_primaries_with(curve: &ToneReprCurve) -> ColorProfile {
        let mut profile = ColorProfile::new_srgb();
        profile.cicp = None;
        profile.red_trc = Some(curve.clone());
        profile.green_trc = Some(curve.clone());
        profile.blue_trc = Some(curve.clone());
        profile
    }

    /// Every grey level, so that a conversion cannot go unnoticed.
    fn grey_ramp() -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(256, 1, |x, _| {
            image::Rgb([u8::try_from(x).unwrap(); 3])
        }))
    }

    /// Many vendors store sRGB's curve as a 1024-entry table, not as the
    /// parametric curve.
    #[test]
    fn an_srgb_curve_stored_as_a_table_leaves_the_pixels_alone() {
        let table = (0..1024_u16)
            .map(|i| {
                let x = f64::from(i) / 1023.0;
                let linear = if x <= 0.040_45 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                };
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let entry = (linear * 65535.0).round() as u16;
                entry
            })
            .collect();
        let profile = srgb_primaries_with(&ToneReprCurve::Lut(table))
            .encode()
            .unwrap();
        // The pixels alone cannot tell: converting this profile to sRGB
        // gives the same 8-bit values back.
        let parsed = ColorProfile::new_from_slice(&profile).unwrap();
        assert!(is_srgb(&parsed, &ColorProfile::new_srgb()));
        let image = grey_ramp();
        assert_eq!(convert_to_srgb(image.clone(), &profile).unwrap(), image);
    }

    /// Gamma 2.2 is the common curve closest to sRGB's.
    #[test]
    fn a_gamma_22_curve_is_converted() {
        let profile = srgb_primaries_with(&curve_from_gamma(2.2))
            .encode()
            .unwrap();
        let image = grey_ramp();
        assert_ne!(convert_to_srgb(image.clone(), &profile).unwrap(), image);
    }

    #[test]
    fn a_cicp_transfer_overrides_the_srgb_curves() {
        let mut profile = ColorProfile::new_srgb();
        if let Some(cicp) = &mut profile.cicp {
            cicp.transfer_characteristics = TransferCharacteristics::Linear;
        }
        let profile = profile.encode().unwrap();
        let image = grey_ramp();
        assert_ne!(convert_to_srgb(image.clone(), &profile).unwrap(), image);
    }

    #[test]
    fn heights_keep_the_aspect_ratio_and_never_reach_zero() {
        assert_eq!(scaled_height(1000, 600, 480), 288);
        assert_eq!(scaled_height(5000, 1, 480), 1);
    }
}
