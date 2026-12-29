// The frame every print shares: the paper, the header and footer of each page
// and the head of the document; and what the books share, their headings and the
// signatures. What a User typed reaches a layout only as strings out of the JSON
// files, so it is never read as markup.
#let head = json("/head.json")

#let frame(landscape: false, body) = {
  let short = head.short_mm * 1mm
  let long = head.long_mm * 1mm
  let marks = ()
  if head.draft { marks.push("KONSEP") }
  if head.demo { marks.push("DATA CONTOH") }
  set page(
    width: if landscape { long } else { short },
    height: if landscape { short } else { long },
    margin: (x: 10mm, top: 12mm, bottom: 14mm),
    header: align(right, strong(marks.join(", "))),
    // Light enough to read what is printed over it.
    background: if head.draft {
      rotate(-30deg, text(size: 130pt, fill: luma(225), strong[KONSEP]))
    },
    // A part is its own Typst document, so its pages are numbered from where
    // the part before it ended.
    footer: context {
      let number = counter(page).get().first() + head.first_page - 1
      [Dicetak #head.printed_on #h(1fr) Halaman #number dari #head.total_pages]
    },
  )
  set text(font: "Liberation Sans", size: 7pt, lang: "id")
  if head.first_part {
    align(center, {
      block(below: 4pt, text(size: 11pt, strong(head.title)))
      if head.subtitle != none { block(below: 4pt, head.subtitle) }
      block(below: 8pt)[Desa #head.village, Kecamatan #head.district, #head.regency]
    })
  }
  body
}

// The headings of a book, which repeat on every page: each group once over the
// columns that share it, each heading down to the numbers of the form.
#let headings(columns) = {
  let depth = calc.max(..columns.map(column => column.group.len()))
  let cells = ()
  for (x, column) in columns.enumerate() {
    for y in range(column.group.len()) {
      let shared(other) = other.group.slice(0, calc.min(y + 1, other.group.len())) == column.group.slice(0, y + 1)
      if x > 0 and shared(columns.at(x - 1)) { continue }
      let after = columns.slice(x).position(other => not shared(other))
      let colspan = if after == none { columns.len() - x } else { after }
      cells.push(table.cell(x: x, y: y, colspan: colspan, strong(column.group.at(y))))
    }
    let y = column.group.len()
    cells.push(table.cell(x: x, y: y, rowspan: depth + 1 - y, strong(column.heading)))
    cells.push(table.cell(x: x, y: depth + 1, str(column.number)))
  }
  table.header(..cells)
}

// Who signs a book: the village head on the left, the secretary on the right.
#let signatures(signed) = {
  let signature(above, who) = {
    [#above \ #who.title]
    v(16mm)
    if who.name == none {
      line(length: 60mm, stroke: 0.4pt)
    } else {
      underline(evade: false, offset: 2pt, strong(who.name))
    }
  }
  set text(size: 9pt)
  block(inset: (top: 10pt), grid(
    columns: (1fr, 1fr),
    align: center,
    signature([Mengetahui,], signed.village_head),
    signature(signed.place_and_date, signed.secretary),
  ))
}

// A word that a User typed can be wider than its column. It is then broken
// where the cell ends, with at least three signs on each side. A hyphen shows the
// break, but not in a word with a digit: it would read as a part of a phone or
// passport number.
#let broken(word) = {
  let signs = word.clusters()
  let joint = if word.contains(regex("[0-9]")) { "\u{200b}" } else { "\u{ad}" }
  (signs.slice(0, 3).join(), ..signs.slice(3, -3), signs.slice(-3).join()).join(joint)
}

// A text with every word broken that is wider than `width`.
// Measuring takes time, so only a word with so many letters that it could be
// too wide is measured. No letter is wider than 7.2 pt at the size of a book.
#let fitted(width, value) = {
  let words = value.split(" ")
  let may(word) = word.clusters().len() >= 6 and word.clusters().len() * 7.2pt > width
  if not words.any(may) { return value }
  context words
    .map(word => if may(word) and measure(word).width > width { broken(word) } else { word })
    .join(" ")
}

// The table of a book, on landscape paper. `aligned` says how a column's cells
// stand, by its place.
// One without a row says "Nihil", so that it does not look unfinished.
// The signatures are its last row, so that a page which has only them still has
// the headings.
// `longest` is how much text a cell can hold before its row may go on to the
// next page. A book with narrow columns needs less. `free` are the places of the
// columns whose words are broken when they are too long.
#let book(part, inset: 3pt, aligned: _ => left, longest: 2000, free: ()) = {
  let depth = calc.max(..part.columns.map(column => column.group.len())) + 2
  let widths = part.columns.map(column => column.width_mm)
  let page-width = (head.long_mm - 20) * 1mm
  let side = if type(inset) == dictionary { inset.x } else { inset }
  // A word may reach up to 1 pt into the edge of its cell, and stays 1 pt away
  // from the rule.
  let over = calc.min(1pt, side - 1pt)
  let room(x) = widths.at(x) / widths.sum() * page-width - 2 * side + over
  let shown(x, text) = if x in free { fitted(room(x), text) } else { text }
  // A row stays on one page, unless its notes could fill one: what does not fit
  // would be cut off.
  let cells(row) = {
    let long = row.any(text => text.len() > longest)
    row.enumerate().map(((x, text)) => table.cell(breakable: long, shown(x, text)))
  }
  table(
    columns: part.columns.map(column => column.width_mm * 1fr),
    stroke: 0.4pt,
    inset: inset,
    align: (x, y) => if y < depth { center + horizon } else { aligned(x) + top },
    headings(part.columns),
    ..if part.rows.len() > 0 {
      part.rows.map(cells).flatten()
    } else {
      (table.cell(colspan: part.columns.len(), align: center)[Nihil],)
    },
    ..if part.total != none { part.total.map(strong) },
    ..if part.signed != none {
      (table.cell(colspan: part.columns.len(), breakable: false, stroke: none, signatures(part.signed)),)
    },
  )
}
