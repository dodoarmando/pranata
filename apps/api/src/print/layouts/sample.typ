// A table shaped like book B.1, the widest print, to prove and measure the
// engine. The widths are shares, never `auto`, which costs more memory.
#import "/page.typ": frame

#show: frame.with(landscape: true)

#let part = json("/part.json")
#let headings = (
  "No", "Nama lengkap", "L/P", "Status", "Tempat lahir", "Tanggal lahir",
  "Agama", "Pendidikan", "Pekerjaan", "Baca", "WN", "Alamat", "Kedudukan",
  "NIK", "Nomor KK", "Ket.",
)

#table(
  columns: (8fr, 42fr, 8fr, 10fr, 24fr, 18fr, 14fr, 22fr, 28fr, 10fr, 14fr, 34fr, 18fr, 28fr, 28fr, 16fr),
  stroke: 0.4pt,
  inset: 2pt,
  table.header(..headings.map(strong)),
  ..part.rows.flatten(),
)
