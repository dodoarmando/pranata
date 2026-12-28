//! What the text of a print does not tell: whether everything on a page has
//! room, since a layout fixes its columns and what a cell holds can be wider than
//! the cell; and which lines are drawn.

use typst::{
    layout::{Abs, Frame, FrameItem, Point},
    visualize::Geometry,
};

use super::{Print, Shelf, compile, head_data};

/// The white edges of `page.typ`: left and right, and below.
const EDGE_MM: f64 = 10.0;
const FOOT_MM: f64 = 14.0;
/// Text closer to a rule than this seems to touch it.
const NEAR_PT: f64 = 1.0;

/// A run of text by its left end, and a rule by its upper end.
#[derive(Default)]
struct Page {
    texts: Vec<(Point, Abs, String)>,
    rules: Vec<(Point, Abs)>,
    /// The lengths of the lines that lie flat.
    flat: Vec<Abs>,
}

impl Page {
    fn read(&mut self, frame: &Frame, origin: Point) {
        for (at, item) in frame.items() {
            let at = origin + *at;
            match item {
                // What is turned is the mark of a draft, which lies behind.
                FrameItem::Group(group) if group.transform.is_only_translate() => {
                    let moved = Point::new(group.transform.tx, group.transform.ty);
                    self.read(&group.frame, at + moved);
                }
                FrameItem::Text(text) => {
                    self.texts.push((at, text.width(), text.text.to_string()));
                }
                FrameItem::Shape(shape, _) => {
                    if let Geometry::Line(to) = shape.geometry {
                        if to.x.approx_eq(Abs::zero()) {
                            self.rules.push((at, to.y));
                        } else {
                            self.flat.push(to.x);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// The word that a [`text_of_length`] ends with, short enough for the narrowest
/// column of text. Whoever finds it in the print knows that nothing is cut off.
pub(crate) const END: &str = "Tamat";

/// `words` over and over, `length` characters that end in [`END`].
pub(crate) fn text_of_length(words: &str, length: usize) -> String {
    let body = length - END.len() - 1;
    let text: String = words.chars().cycle().take(body).collect();
    format!("{text} {END}")
}

/// Every text of `print` that a rule cuts or touches or that leaves the page, and every
/// row that runs into the footer.
pub(crate) fn overflowing(print: &Print) -> Vec<String> {
    let shelf = Shelf::new().unwrap();
    let mut found = Vec::new();
    let mut rules = 0;
    for (index, part) in print.parts.iter().enumerate() {
        let head = head_data(print, index, 1, 1);
        let document = compile(&shelf, print.layout, &head, part).unwrap();
        for (number, page) in document.pages().iter().enumerate() {
            let frame = &page.frame;
            let mut page = Page::default();
            page.read(frame, Point::zero());
            rules += page.rules.len();
            let foot = frame.height() - Abs::mm(FOOT_MM);
            for (rule, length) in &page.rules {
                if rule.y + *length > foot + Abs::pt(1.0) {
                    found.push(format!("a rule past the foot of page {}", number + 1));
                }
            }
            let edge = Abs::mm(EDGE_MM);
            let near = Abs::pt(NEAR_PT);
            for (at, width, text) in page.texts {
                let (left, right) = (at.x, at.x + width);
                let cut = page.rules.iter().any(|(rule, length)| {
                    left - near < rule.x
                        && rule.x < right + near
                        && rule.y < at.y
                        && at.y < rule.y + *length
                });
                let off = left < edge - near || right > frame.width() - edge + near;
                if cut || off {
                    found.push(text);
                }
            }
        }
    }
    assert!(rules > 0, "the print has no table");
    found
}

/// How many flat lines of `print` are `length_mm` long. The text of a print does
/// not tell of them.
pub(crate) fn lines_of(print: &Print, length_mm: f64) -> usize {
    let shelf = Shelf::new().unwrap();
    let mut lines = 0;
    for (index, part) in print.parts.iter().enumerate() {
        let head = head_data(print, index, 1, 1);
        let document = compile(&shelf, print.layout, &head, part).unwrap();
        for page in document.pages() {
            let mut read = Page::default();
            read.read(&page.frame, Point::zero());
            let long = |line: &&Abs| line.approx_eq(Abs::mm(length_mm));
            lines += read.flat.iter().filter(long).count();
        }
    }
    lines
}

/// How many runs of text of `print` are exactly `wanted`: what wraps is two.
pub(crate) fn runs(print: &Print, wanted: &str) -> usize {
    let shelf = Shelf::new().unwrap();
    let mut runs = 0;
    for (index, part) in print.parts.iter().enumerate() {
        let head = head_data(print, index, 1, 1);
        let document = compile(&shelf, print.layout, &head, part).unwrap();
        for page in document.pages() {
            let mut read = Page::default();
            read.read(&page.frame, Point::zero());
            runs += read
                .texts
                .iter()
                .filter(|(.., text)| text == wanted)
                .count();
        }
    }
    runs
}
