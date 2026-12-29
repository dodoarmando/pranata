// The Mutation Register, B.2 (D-86): a row for everyone who came or went.
#import "/page.typ": book, frame

#show: frame.with(landscape: true)

#let part = json("/part.json")

#book(
  part,
  // A name can be 100 characters and a place 200, in columns of 28 mm and more.
  longest: 200,
  free: (1, 2, 6, 8, 10, 12),
  aligned: x => if x in (0, 4, 5) { center } else { left },
)
