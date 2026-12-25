// The frame every print shares: the paper, the header and footer of each page
// and the head of the document. What a User typed reaches a layout only as
// strings out of the JSON files, so it is never read as markup.
#let head = json("/head.json")

#let frame(landscape: false, body) = {
  let short = head.short_mm * 1mm
  let long = head.long_mm * 1mm
  set page(
    width: if landscape { long } else { short },
    height: if landscape { short } else { long },
    margin: (x: 10mm, top: 12mm, bottom: 14mm),
    header: if head.demo { align(right, strong[DATA CONTOH]) },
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
