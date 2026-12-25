# Prints rendered by the API with Typst, in parts

The API renders every print itself with Typst, compiled into the binary together with the layouts and the Liberation fonts (D-85). Data reaches a layout as two JSON files, so a name is never read as markup. A print is laid out in parts of at most 250 table rows, each part a Typst document of its own, and the parts are joined with lopdf. Each part is laid out twice, first to count its pages, then with "Halaman x dari y" on them. PDFs are untagged, columns have fixed widths, one print runs at a time, and Typst's cache is emptied after every part (D-87).

The host of Typst is our own `World`: the layout, the page frame, the two JSON files and the fonts. Every other file is denied, no package is resolved and there is no clock.

Measured on 2026-12-25 on one CPU, with a table of 16 columns like book B.1. While planning, with one pass and no joining:

| Rows | Rendered | Time | Memory added |
|---|---|---|---|
| 2,000 | at once, widths `auto` | 1.2 s | 400 MB |
| 2,000 | at once, widths fixed | 1.3 s | 325 MB |
| 2,000 | in parts of 250 | 1.0 s | 55 MB |
| 6,000 | in parts of 250 | 3.0 s | 56 MB |

At once, 6,000 rows took 1.25 GB, enough to bring a 2 GB server down. In the finished engine, counting pass and joining included (`apps/api/examples/print_measure.rs`):

| Rows | Time | Memory added |
|---|---|---|
| 2,000 | 2.5 to 3.2 s | 54 MB |
| 6,000 | 9.8 to 9.9 s | 57 MB |

The build machine's cores are not the server's, so the times are a guide; D-87 allows 20 s for 2,000 rows.

## Considered Options

- **One document at once**: the simplest, but its memory grows with the rows, and memory a large print took is not handed back to the system.
- **A child process per print**: memory goes back when it exits, but the API then needs a second mode of its own, a protocol for the data and someone to watch the process, and the peak stays as high.
- **Printing from the browser**: no engine in the API, but page breaks, fonts and page numbers then differ from one computer to the next, and R3's letters need an engine anyway.
- **`typst-as-lib` as the host**: it saves little, since the `World` is short, and ours allows nothing that it does not name.

## Consequences

Every part starts on a new page, so a page before a part's end is not filled up. Each part carries its own subset of the fonts, which makes the file a little larger. The binary and the build grow by Typst. `cargo deny` needs two exceptions for what Typst pulls in; `deny.toml` says why.
