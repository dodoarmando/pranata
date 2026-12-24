# Visual redesign: public site and admin — Design

- Date: 2026-12-24
- Status: Accepted on 2026-12-24 as a base, not as the final look: the maintainer plans another design pass. Release 0.8.0 is the last with the previous look.
- Its look (colour, type, plaque, Lyra, the admin menu) is replaced by `2026-12-24-anyaman-redesign-design.md`; its audit and structure stay.
- Scope: how the public site and the admin look and how people move through them. No domain rule changes.
- Amends in `2026-11-24-pranata-r1-cms-design.md`: D-09, D-20, D-38.

## 1. Intent

The maintainer asked for an audit of the public pages and the admin, on phones and on desktops, and for two directions:

- the public site should feel exclusive and elegant;
- the admin should follow shadcn's **Lyra** style, with a desktop sidebar that shrinks to icons and an icon per menu item that fits the item.

Both should follow good practice: easy to navigate, direct, nothing in the way.

## 2. Audit

Every public page and admin screen was opened with the demo seed at 1440×900 and 390×844, and the menus were tried by hand and by script. "Fixed by" points at section 4 or 5.

### Public site

| # | Finding | Fixed by |
|---|---|---|
| P1 | On a phone the floating accessibility tab covers controls: the search button on the home page, and the fire brigade's number on the contact page. | 4.4 |
| P2 | The phone menu shows 3 of its 17 links. Every page inside a group takes one more tap, and there is no way to see what the site holds. | 4.4 |
| P3 | Pages of one menu group do not link to each other. Going from Berita to Pengumuman means opening the menu again. | 4.4 |
| P4 | On a phone, filters wrap over up to five rows, so the list of documents starts below 600 px. | 4.5 |
| P5 | Every block is the same bordered card, so nothing stands out, and a post without a photo is an empty box. | 4.3 |
| P6 | Grids leave empty columns whenever there are fewer items than columns (two albums in four columns). | 4.3 |
| P7 | Article text is not aligned with its title. | 4.5 |
| P8 | The hero darkens the village's photo so that text can sit on it. | 4.3 |
| P9 | `--primary` mixed with 65 % black is nearly black for a dark village colour, so bands and the footer lose the village's colour. | 4.1 |
| P10 | The WhatsApp number from Pengaturan desa is shown nowhere on the site. | 4.5 |
| P11 | On the contact page the email address breaks in the middle of a word. | 4.5 |
| P12 | Visitors download the admin's styles: the public stylesheet and the admin's are the same 21 KB (gzip). | 4.6 |
| P13 | The browser tab has no icon, and every first visit asks for a `/favicon.ico` that is not there. | 4.4 |

### Admin

| # | Finding | Fixed by |
|---|---|---|
| A1 | Minimising the sidebar hides it altogether. | 5.2 |
| A2 | All items of a group share one icon (seven identical buildings, twelve identical globes). | 5.2 |
| A3 | The minimised state is written to a cookie but never read, so a reload opens the sidebar again. | 5.2 |
| A4 | On a phone the menu stays open over the page after an item is chosen. | 5.2 |
| A5 | On a phone, tables cut off the status and the row menu. A list of posts does not say which ones are drafts. | 5.4 |
| A6 | Perangkat desa scrolls sideways on a phone. | 5.4 |
| A7 | The title appears twice (top bar and page), and nothing says which group a screen is in or how to go back from an editor. | 5.3 |
| A8 | Screens use three widths and centre them, so the title jumps from one menu item to the next. | 5.3 |
| A9 | Simpan is at the top on some forms and at the end of a long page on others. | 5.3 |
| A10 | Only two screens link to the public site. | 5.3 |
| A11 | No skip link: a keyboard user tabs through the whole menu on every screen. | 5.3 |
| A12 | "Terbit", the normal state, is the loudest badge; "Diajukan", which waits for someone, is the quietest. Tabs come in a different order from list to list. | 5.4 |
| A13 | The audit log mixes English into the Indonesian interface ("Created quick link Kontak"). | 5.4 |

## 3. Approaches

1. **Restyle through tokens only.** Small, but findings P1 to P7 and A1 to A11 are about structure, so most of them would stay.
2. **A new visual language on the existing routes, data and API.** Chosen: every finding can be fixed, and the API contract, the URLs and the domain rules stay as they are, so dropping the branch loses nothing else.
3. **A new front end.** Rejected: it would throw away tested behaviour (cache, budgets, accessibility) for no gain a visitor sees.

## 4. Public site

The subject is a village government, so the look borrows from what villages already treat as official: the *prasasti*, the engraved plaque on a public building, and the *kop surat*, the letterhead whose double rule every Indonesian recognises. One bold element carries the page, the plaque on the home page. Everything around it stays quiet.

### 4.1 Colour

The village's own colour is the only hue. Everything else is derived from it or neutral.

| Token | Value | Use |
|---|---|---|
| `--primary` | the village's colour (4.5:1 on white, enforced by the API) | links, actions, the letterhead rule |
| `--stone` | `--primary` mixed half and half with `#14110f` | plaque, budget band, footer, headings |
| paper | `#ffffff` | background |
| `--marble` | `#f4f4f2` | page heads and alternate sections |
| `--brass` | `#a67c37` | ornament on light, never text |
| `--brass-bright` | `#e3c58c` | the plaque's frame and lettering, on stone only |

### 4.2 Type

- **Marcellus** for headings: its letterforms come from Roman inscriptions, so it reads as engraved. It has one weight, and its zeros are as wide as an O, so it never sets amounts.
- **Plus Jakarta Sans** for everything else, amounts included (tabular figures): drawn by an Indonesian foundry for Jakarta's city government.

Both are bundled (D-20).

### 4.3 Home page

The order of sections (D-58) is unchanged.

- **Plaque.** The photo runs edge to edge without a dark overlay. The plaque overlaps its lower edge and holds the heading, the lead, the search and the Quick Links. Beside it, on the first screen: the Announcement in effect, the office hours and the ways to reach the office.
- **Two kinds of section.** Lists (events, welcome, documents, contacts, partners) put their heading in a left column and rows on the right. Pictures (news, gallery, region) put the heading above. Rows are divided by lines, not boxed.
- **Grids fill their width** whatever the number of items.
- **Region.** The map names each neighbour on the side where it lies, as on a printed map.
- **Budget.** The one dark band in the middle of the page. Totals carry a double rule, as in a ledger.
- **Quick access** has a sixth entry, Kontak, so the grid has no odd tile and emergency numbers are one tap away.

### 4.4 Finding your way

- The phone menu opens with every group unfolded, two links to a row.
- Each page in a menu group shows its siblings as tabs under the title. This replaces the side box on Profil and Pages.
- Accessibility settings open from the header beside search, not from a tab that floats over the page (D-09).
- "Semua berita" and its like are plain links, without arrows.
- The browser tab carries the village's logo, so the site is easy to find among other tabs.

### 4.5 Inner pages

- One head for all: breadcrumb, title, lead, tabs, on marble.
- On a phone each filter is one row that scrolls sideways.
- Article text shares its title's left edge; sharing and other posts sit beside it on a desktop.
- The footer and the contact page show the WhatsApp number.

### 4.6 Weight

The public site and the admin get their own stylesheets, each generated only from its own source files. D-08's budgets stay as they are.

### 4.7 Motion

One moment: the plaque's frame opens from its centre when the home page loads. Everything else moves only in answer to the visitor. `prefers-reduced-motion` turns both off.

## 5. Admin

### 5.1 Lyra

- Components follow shadcn's published `base-lyra` style: square corners, thin rings, JetBrains Mono. The neutral palette stays.
- Differences from upstream, each for a reason: text is 13 px instead of 12 px and field borders are darker (3:1), because staff of all ages use it all day; hover darkens instead of fading, which keeps contrast; fields are 16 px on phones, so iOS does not zoom.
- Sign-in, the Access Link page and the Setup Wizard belong to the admin app and use the same look.

### 5.2 Sidebar

- Minimised, it is a rail of icons. Each icon has a tooltip with its name, and lines separate the groups. The state is remembered on the device. Ctrl/Cmd+B and the edge of the sidebar toggle it too.
- Every item has an icon of its own.
- On a phone it is a sheet that closes when an item is chosen.

### 5.3 Frame

- Top bar: menu button, breadcrumb, and "Lihat situs", which opens the public page the current screen feeds.
- One page heading, one content width, one left edge.
- Simpan sits in a bar at the bottom of the window on every form.
- A skip link comes first.

### 5.4 Screens

- On a phone, tables become lists: title, then status and details, with the row menu always in reach.
- Lists share one tab order (Semua, Draf, Diajukan, Terbit). Badges: Diajukan stands out, Terbit is quiet.
- The dashboard starts with what waits for the User and with shortcuts for writing something new.
- The audit log shows Indonesian text for every entry.

## 6. Checks

The existing gates stay: Biome, types, unit tests, end-to-end tests with axe, JavaScript budgets, Lighthouse. Tests that name something the redesign moves on purpose (a side box, a floating tab, an arrow, the level of a heading) change with it. New behaviour gets its own test: the icon rail, its memory, the closing sheet, unfolded groups, tabs, and that nothing covers a control on a phone. Every page and screen must also load without an error in the browser's console.
