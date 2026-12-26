// The Residents that a filter finds (D-62), one row each, with their numbers
// only when they were asked for.
#import "/page.typ": frame

#show: frame.with(landscape: true)
#set text(size: 8pt)

#let part = json("/part.json")
// Shares, never `auto`, which costs more memory. A number must not wrap.
#let columns = (9fr, 52fr, 8fr, 19fr, 11fr, 24fr, 40fr, 14fr, 26fr)
#if part.headings.len() > columns.len() { columns += (29fr, 29fr) }

// A person's row stays on one page.
#set table.cell(breakable: false)

#table(
  columns: columns,
  stroke: 0.4pt,
  inset: (x: 3pt, y: 4pt),
  table.header(..part.headings.map(strong)),
  ..part.rows.flatten(),
)
