# Anyaman redesign and usability pass — Design

- Date: 2026-12-24
- Status: Built on the branch; the look awaits the maintainer's review.
- Scope: how the public site and the admin look, and what two testers stumbled over. The API contract, the URLs and the domain rules stay as they are.
- Replaces the look in `2026-12-24-visual-redesign-design.md` (sections 4.1 to 4.3, 4.7, 5.1 and the menu of 5.2). Its audit and its structure stay.
- Amends in `2026-11-24-pranata-r1-cms-design.md`: D-20, D-38, D-58.

## 1. Intent

The maintainer asked for a new look for both halves of the product, with Inter as the shared typeface, free headings on the public site, baliprov.go.id as a starting point, and an accordion menu in the admin. The site was then to be used by "an ordinary resident" and "an ordinary admin" in a browser, on an empty database and without the demo seed, and what they found hard was to be fixed.

## 2. Approaches

1. **Follow baliprov.go.id closely**: a darkened photo with centred search, then carousels of cards. Familiar, but the photo loses its light, carousels hide content, and any site could look like that.
2. **Refine the plaque**: least work. Rejected: stone, brass and a Roman serif read as a monument, not as an office people walk into.
3. **Anyaman** (chosen): plaited strips, which every region of Indonesia knows, made from the village's own colour. From baliprov.go.id it keeps the large photo, the search in the first screen and the box that hangs over its lower edge.

## 3. Public site

- **Colour.** The village's colour is the only hue but one. `--deep`, the tints and the borders are mixed from it. Turmeric (`--accent-deep`, `#ffc845`) is the one accent, on the deep ground only.
- **Type.** Inter for text, amounts included. Besley, a slab like the letters on a village's signboards, for headings only.
- **The weave.** Two SVG masks, one per direction of the strips (`--weave-a`, `--weave-b` in `theme.css`), coloured by the element that wears them. It appears where the photo meets the colour on the home page, behind each page's title, and in place of a missing picture. Nowhere else.
- **The board.** Under the photo: whether the office is open now and until when, how to reach it, and the Announcement in effect. The visitor's browser works the status out, since the HTML is cached (D-12). National holidays with a fixed date count as closed; the others are left out in words.
- **Motion.** One moment: the strips are drawn through when the home page loads. `prefers-reduced-motion` turns it off.

## 4. Admin

- Inter, soft corners, 36 px controls (44 px on touch), and the village's colour, set on the document so dialogs have it too.
- The menu is an accordion with one group open at a time; the open screen's group unfolds by itself. Minimised, it is a rail of groups that open beside it.
- "Beranda situs" is now "Halaman depan" and "Hero beranda" is "Foto pembuka": three items used to be called something with "beranda".

## 5. What the testers found

The admin tester filled a village through the forms alone and listed 47 problems; the resident listed 21. The ones that lost or falsified data came first:

| Finding | Now |
|---|---|
| A figure typed into a budget field was joined to its 0: ten times too much | The 0 leaves the field on focus |
| A form saved while its photo was on its way was stored without it | The save buttons wait and say so |
| Leaving a form lost what was typed, without a word | Every form without a local draft asks first (`useUnsavedGuard`); a click beside a dialog no longer closes it |
| One tap removed a photo from a published album | It asks first |
| "Pilih di peta" closed the dialog with the map out of sight | The map scrolls into view and says what to do |
| Adding an official took three dialogs and a list with one position | One form, with the usual positions and a new person in place |
| "bidan" and "ambulans" found nothing | Search also answers with contacts and officials |
| "Buka" on 1 January | Fixed national holidays are known |
| Amounts cut off at the largest text | They go under their name |

The rest are changes of wording, order, size and place, each at the screen it concerns.

## 6. Left for later

- A User cannot change their own password; only an Administrator's Access Link does.
- The Head's Welcome asks for a portrait even when the Official has one: the API does not send it.
- Holidays that move each year, and days the office closes by itself, need a setting.
- The budget and its realisation are two tables; one with three columns would compare better.
- A Quick Link to a page that does not exist is accepted.
- The map opens on the whole country until the office is marked, though the Village Code says where it is.

## 7. Checks

The gates of the earlier redesign stay. New tests cover the accordion, the rail, the board, the guard, the figure typed over a 0, the ready colours, the office's status, contacts in the search, and the order of events in the admin.
