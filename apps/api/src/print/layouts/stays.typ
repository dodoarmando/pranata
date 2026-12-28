// The Temporary Stay Register, B.4 (D-86): a row for each stay of the year.
#import "/page.typ": book, frame

#show: frame.with(landscape: true)

#let part = json("/part.json")

#book(
  part,
  inset: 2pt,
  // Notes can be 500 characters in a narrow column, taller than a page.
  longest: 200,
  free: (1, 4, 5, 6, 8, 9, 10, 11, 14),
  aligned: x => if x in (0, 2, 3, 7) { center } else { left },
)
