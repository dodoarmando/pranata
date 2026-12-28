//! Whether everything on a page has room: a layout fixes its columns, so what a
//! cell holds can be wider than the cell.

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
                    if let Geometry::Line(to) = shape.geometry
                        && to.x.approx_eq(Abs::zero())
                    {
                        self.rules.push((at, to.y));
                    }
                }
                _ => {}
            }
        }
    }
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
