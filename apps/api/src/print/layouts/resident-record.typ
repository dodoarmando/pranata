// One Resident's data and what was done with it (D-94), for the Resident who
// asks.
#import "/page.typ": frame

#show: frame
#set text(size: 9pt)

#let part = json("/part.json")

#set table.cell(breakable: false)

#if part.person != none {
  table(
    columns: (1fr, 2.6fr),
    stroke: 0.4pt,
    inset: (x: 4pt, y: 4pt),
    ..part.person.map(((label, value)) => (strong(label), value)).flatten(),
  )
  block(above: 14pt, below: 6pt, text(size: 10pt, strong[Peristiwa dan perpindahan]))
  if part.events.len() > 0 {
    table(
      columns: (30fr, 40fr, 64fr),
      stroke: 0.4pt,
      inset: (x: 4pt, y: 4pt),
      table.header(strong[Tanggal], strong[Peristiwa], strong[Tempat]),
      ..part.events.flatten(),
    )
  } else {
    block[Belum ada peristiwa atau perpindahan yang dicatat.]
  }
  block(above: 14pt, below: 6pt, text(size: 10pt, strong[Riwayat penggunaan data]))
}

#if part.history.len() > 0 {
  table(
    columns: (30fr, 68fr, 36fr),
    stroke: 0.4pt,
    inset: (x: 4pt, y: 4pt),
    table.header(
      strong[Waktu (#part.zone)],
      strong[Yang dilakukan],
      strong[Peran petugas],
    ),
    ..part.history.flatten(),
  )
} else if part.person != none [Belum ada catatan.]
