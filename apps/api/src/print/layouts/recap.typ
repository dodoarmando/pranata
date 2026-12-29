// The Monthly Recap, B.3 (D-86). Its 33 columns fit on F4 at this size only.
#import "/page.typ": book, frame

#show: frame.with(landscape: true)
#set text(size: 5.5pt)

#let part = json("/part.json")
#let last = part.columns.len() - 1

#book(
  part,
  inset: (x: 1.5pt, y: 3pt),
  free: (1, last),
  aligned: x => if x in (1, last) { left } else { center },
)
