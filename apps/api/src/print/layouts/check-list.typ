// The Check List of one RT (D-77): a block per Family, room to write on, and
// empty lines for people who are missing. It holds no number.
#import "/page.typ": frame

#show: frame
#set text(size: 9pt)

#let part = json("/part.json")
// Shares, never `auto`, which costs more memory; the last one is for the pen.
#let columns = (7fr, 46fr, 8fr, 19fr, 30fr, 80fr)

// Whoever writes on a row needs all of it on one page.
#set table.cell(breakable: false)

// A block stays on one page, unless it is longer than a page.
#let whole(content) = layout(size => {
  let height = measure(block(width: size.width, content)).height
  block(width: 100%, breakable: height > size.height, above: 9pt, content)
})

// The title repeats with the column names where a long block goes on.
#let rows(title, headings, ..cells) = table(
  columns: columns,
  stroke: 0.4pt,
  inset: (x: 3pt, y: 7pt),
  table.header(
    table.cell(colspan: columns.len(), strong(title)),
    ..headings.map(strong),
  ),
  ..cells,
)

#let headings = ("No", "Nama", "L/P", "Tanggal lahir", "Hubungan", "Perbaikan")

#let family(data) = whole(rows(
  {
    if data.head == none [Kepala keluarga: (belum dicatat)] else [Kepala keluarga: #data.head]
    if data.address != none [ \ Alamat: #data.address]
  },
  headings,
  ..data.members.enumerate().map(((index, member)) => (
    str(index + 1),
    member.name,
    member.sex,
    member.birth_date,
    member.relationship,
    [],
  )).flatten(),
))

#let missing(data) = whole({
  rows(
    [Belum tercatat],
    ("No", "Nama", "L/P", "Tanggal lahir", "Hubungan", "Kepala keluarganya"),
    ..range(data.lines).map(index => (str(index + 1), [], [], [], [], [])).flatten(),
  )
  v(14pt)
  grid(
    columns: (1fr, 1fr, 1fr),
    row-gutter: 40pt,
    [Nama Ketua RT:], [Tanda tangan:], [Tanggal:],
    line(length: 80%, stroke: 0.4pt), line(length: 80%, stroke: 0.4pt), line(length: 80%, stroke: 0.4pt),
  )
})

#for data in part.blocks {
  if data.kind == "family" { family(data) } else { missing(data) }
}
