// The Resident Register, B.1 (D-86): one Family after the other, each table of
// the part on a page of its own.
#import "/page.typ": book, frame

#show: frame.with(landscape: true)

#let part = json("/part.json")

// A word that a User typed can be wider than its column. It is then broken
// where the cell ends, with a hyphen. Only the columns of free text are looked
// at, and only words long enough to matter, since measuring takes time.
#let fitted(x, value) = {
  let words = value.split(" ")
  if x not in (1, 4, 11, 15) or words.all(word => word.clusters().len() <= 5) { return value }
  layout(size => words
    .map(word => if measure(word).width <= size.width { word } else { word.clusters().join("\u{ad}") })
    .join(" "))
}

#for (index, rows) in part.tables.enumerate() {
  if index > 0 { pagebreak() }
  let signed = if index + 1 == part.tables.len() { part.signed }
  book(
    (columns: part.columns, rows: rows, total: none, signed: signed),
    inset: 2pt,
    // A note can be 500 characters in a column of 17 mm, taller than a page.
    longest: 200,
    shown: fitted,
    aligned: x => if x in (0, 2, 3, 9, 10, 12) { center } else { left },
  )
}
