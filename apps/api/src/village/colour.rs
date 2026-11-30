//! Contrast of a Village colour with the white text that sits on it (D-09).

/// Whether `value` is `#` followed by six lower-case hexadecimal digits.
#[must_use]
pub fn is_hex(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Linear light of an sRGB channel in 0..=255.
fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.039_28 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The WCAG 2.2 contrast ratio between `#ffffff` and `hex` (`#rrggbb`).
///
/// A value that is not `#rrggbb` counts as white, ratio 1.0.
#[must_use]
pub fn contrast_with_white(hex: &str) -> f64 {
    let channel = |at: usize| {
        hex.get(at..at + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .unwrap_or(255)
    };
    let luminance =
        0.2126 * linear(channel(1)) + 0.7152 * linear(channel(3)) + 0.0722 * linear(channel(5));
    1.05 / (luminance + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_product_colour_reads_with_white_text() {
        assert!(contrast_with_white("#006d4b") >= 4.5);
    }

    #[test]
    fn yellow_is_too_light_for_white_text() {
        assert!(contrast_with_white("#ffd500") < 4.5);
    }

    #[test]
    fn black_is_the_maximum_contrast() {
        assert!((contrast_with_white("#000000") - 21.0).abs() < 0.01);
    }

    #[test]
    fn white_has_no_contrast_with_itself() {
        assert!((contrast_with_white("#ffffff") - 1.0).abs() < 0.001);
    }

    #[test]
    fn hex_must_be_six_lower_case_digits() {
        assert!(is_hex("#0a5c36"));
        assert!(!is_hex("#06d"));
        assert!(!is_hex("#0A5C36"));
        assert!(!is_hex("0a5c36f"));
        assert!(!is_hex("#0a5c3é"));
    }
}
