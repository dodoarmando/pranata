// The Mutation Register, B.2 (D-86): a row for everyone who came or went.
#import "/page.typ": book, frame

#show: frame.with(landscape: true)

#let part = json("/part.json")

#book(part, aligned: x => if x in (0, 4, 5) { center } else { left })
