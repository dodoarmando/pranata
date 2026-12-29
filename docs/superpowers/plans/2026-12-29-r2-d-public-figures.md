# R2-D Public Figures Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Status:** approved by the maintainer on 2026-12-29, with the default answer to each of the "Questions for the maintainer" at the end.

**Goal:** The public site shows how many people and Families the Village has, from the lock or the last Sent month, and a resident is not easily recognised in the figures.

**Architecture:** R2-C already stores raw counts with the Baseline and with every closed month (`recap_months.figures`). This plan adds one pure function that turns those counts into what may be shown, one public endpoint that answers it, and the purge of the public cache where the figures change. The web gets the page `/penduduk`, its menu entry and a home page section. No migration is needed.

**Tech Stack:** Rust (axum, SQLx, utoipa), TypeScript (TanStack Start, Bun), Playwright, k6. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-25-pranata-r2-population-design.md`, decisions D-61, D-65, D-89 and D-90; D-04, D-07, D-08, D-12 and D-58 of `2026-11-24-pranata-r1-cms-design.md`. Also read `CONTEXT.md` (section Population) and "Carry-over to R2-D" in `docs/superpowers/plans/2026-11-24-r0-walking-skeleton.md`.

## Global Constraints

- The constraints of the R2-C plan still hold: UI copy in simple Indonesian and everything else in English; the terms of `CONTEXT.md`; atomic Conventional Commits with `git commit -s`; clippy pedantic; SQLx macros with committed `.sqlx/`; `just gen` with every change of the contract.
- **No real resident and no figure of a real village,** in code, tests, commits or the pull request.
- **Raw counts never leave the API.** What is folded or hidden is decided there, and the answer holds no id and no hidden value.
- Exact copy: "kurang dari 5" for a figure from 1 to 4, "Lainnya" for the folded group, "Data contoh" while the switch is `demo`.
- Not published: religion, marital status, citizenship, RW and RT, and any figure that crosses two properties.
- Age bands: 0–4, 5–14, 15–24, 25–59, 60 and over.
- Budgets: entry chunk at most 120 KB gzip, first load of a public route at most 135 KB gzip. On 2026-12-29 the entry chunk is 115.2 KB, so there is room for one more route and not for a chart library.
- Release 0.12.0 must keep running on this database: nothing new is stored.
- The pull request stays under 100 commits without merge commits, because `main` only takes rebase merges.
- The cloud container has no Podman: `just e2e`, `load`, `perf`, `compat` and `seed-check` are proven in the CI of the pull request.

## Review Focus

1. **A reader who subtracts.** The total is public, so a single figure shown as "kurang dari 5" can be computed from the others. Every hidden figure must stay open to 1, 2, 3 and 4. Task 1.
2. **January is Sent and February is closed but not Sent.** The site shows January, also after February is reopened. Task 2.
3. **The occupation that is itself called "Lainnya" (number 99).** The page has one line "Lainnya", not two. Task 1.
4. **The lock is undone while a visitor has the page open or comes from a search engine.** The next request answers 404, and the menu entry, the section and the sitemap address are gone at once, not after the cache's five minutes. Tasks 2, 3 and 5.
5. **The switch is off, or the database holds the other kind of data.** The site looks as it did before R2 and answers no figure, though they are stored. Tasks 2 and 3.

---

## What may be shown

D-89 says that a figure from 1 to 4 reads "kurang dari 5". That alone does not hide it. With 200 people, of whom 197 are listed under three Hamlets and the fourth reads "kurang dari 5", the fourth has 3. The same holds for the sexes, the age bands and the Families per Hamlet, because each of these adds up to a total that is shown. Rules for such a group:

1. No figure from 1 to 4: everything is shown as it is. This is the ordinary case of a village.
2. The total itself is from 1 to 4: every figure that is not 0 reads "kurang dari 5".
3. Otherwise each figure from 1 to 4 reads "kurang dari 5", and the smallest of the others reads "5 atau lebih". Further ones follow, from small to large, until the hidden figures together are at least 4 for each small one plus 5 for each other one. Then any small one can still be 1, 2, 3 or 4.
4. When rule 3 runs out of figures, every figure of the group that is not 0 reads "tidak ditampilkan".

A 0 is shown as 0. Hamlets where nobody lives are not listed.

A throwaway model of these rules was run while this plan was written: all 41,366 groups of one to four figures from 0 to 13. For a reader who knows the total and the meaning of the words, no small figure could be narrowed down. Someone who also knows that the *smallest* other figure is hidden can still narrow one down in rare ties; this plan accepts that.

**Education and occupation** do not have to add up to the total, since some people have none recorded. They follow D-89's folding: values under 5 go into "Lainnya", then the next smallest while "Lainnya" is from 1 to 4. "Lainnya" starts with occupation 99 and with any stored word that this release does not know. If all of them together stay under 5, the only line is "Lainnya: kurang dari 5".

## File structure

```
apps/api/src/
  population/figures.rs             Figures can be read back (Task 1)
  population/published.rs           what may be shown, and which month (Tasks 1, 2)
  population/{baseline,months}.rs   queue the purge (Task 2)
  http/figures.rs                   the public endpoint (Task 2)
  http/population/{baseline,months}.rs   purge before answering (Task 2)
apps/api/tests/population_published.rs   (Task 2)
apps/web/src/
  routes/_site/penduduk.tsx         the page (Task 3)
  components/site/figures.tsx       figures, bars, the notes (Task 3)
  components/site/home/population.tsx    the section (Task 4)
  lib/site/figures.ts               a figure in words, bar widths (Task 3)
apps/web/e2e/helpers/public-page.ts      the checks every public page passes (Task 5)
apps/web/e2e/public-population.spec.ts   (Task 5)
```

## Carry-over and open minors

| Item | Here |
|---|---|
| Fold on the server; the lock at once, a month once Sent | Tasks 1 and 2 |
| Nothing purges the public cache | Task 2: the lock, its undo, and Sent. Closing and reopening change nothing public |
| Parts can add up to less than the total | Task 3 says so on the page. Checked: after the lock everyone has a birth date and a Hamlet, so this concerns education and occupation only |
| The undo removes the figures | Tasks 2, 3 and 5 |
| A new word of a card list, a new kind of change | None is added |
| A corrected sex or citizenship lost with an older backup | Stays as the guide describes it |
| The "Open minors" of "Carry-over to R2-D" | Stay deferred: none touches the figures. Task 6 moves those that are still open to a list for R3 |

---

### Task 1: What may be shown

**Decisions:** D-89

**Files:**
- Create: `apps/api/src/population/published.rs`
- Modify: `apps/api/src/population/figures.rs` (`Deserialize` for `Figures` and `HamletFigure`; `as_of` with `super::day`), `src/population/mod.rs`
- Test: unit tests in both files

**Interfaces:**
- Consumes: `Figures`, `HamletFigure`, `lists::{Education, Occupation}`.
- Produces:

```rust
/// One figure as a visitor may see it.
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShownCount { Exact { count: i64 }, UnderFive, FiveOrMore, Withheld }
pub struct PublicHamletFigure { pub name: String, pub people: ShownCount, pub families: ShownCount }
pub struct PublicGroup { pub label: String, pub people: ShownCount }
pub struct PublicPopulation {
    pub as_of: Date,
    /// The people are invented (D-65).
    pub demo: bool,
    pub people: ShownCount, pub families: ShownCount, pub male: ShownCount, pub female: ShownCount,
    pub hamlets: Vec<PublicHamletFigure>,
    /// The five bands, the youngest first.
    pub ages: Vec<ShownCount>,
    /// Dukcapil's order, "Lainnya" last.
    pub education: Vec<PublicGroup>,
    /// The largest first, then by number; "Lainnya" last.
    pub occupation: Vec<PublicGroup>,
}
/// Rules 1 to 4, for figures that add up to a total that is shown.
fn hide(counts: &[i64]) -> Vec<ShownCount>;
/// `(label, count)` in the order to show, and what "Lainnya" starts with.
fn fold(groups: Vec<(String, i64)>, other: i64) -> Vec<PublicGroup>;
pub fn publish(figures: Figures, demo: bool) -> PublicPopulation;
```

`hide` is called once each for the sexes, the ages, the people per Hamlet and the Families per Hamlet. A total is `UnderFive` from 1 to 4 and `Exact` otherwise.

- [ ] **Step 1: Write the failing tests:**

| Test | Asserts |
|---|---|
| `ordinary_figures_are_shown_as_they_are` | `hide(&[120, 0, 80])` is three times `Exact` |
| `a_small_figure_takes_another_with_it` | `[3, 40, 90]` gives `UnderFive, FiveOrMore, Exact 90`; `[1, 5, 60]` gives `UnderFive, FiveOrMore, FiveOrMore`, since 1 and 5 alone would be 6 |
| `a_group_that_cannot_hide_shows_nothing` | `[3, 4]`, `[3, 5]` and `[4, 4, 4]` are all `Withheld`; `[3, 0, 5]` keeps `Exact 0` in the middle |
| `a_total_under_five_hides_all` | `[1, 0, 2]` gives `UnderFive, Exact 0, UnderFive` |
| `no_small_figure_can_be_computed` | for every group of 1 to 4 figures from 0 to 13 with a total of 5 or more: solve for the hidden ones from the total and the words; each `UnderFive` can be 1, 2, 3 and 4, and each `FiveOrMore` and `Withheld` has more than one solution |
| `small_groups_fold_into_other` | `fold` of 30, 7, 3 with 0 gives 30 and "Lainnya" 10; of 30, 4, 2 gives 30 and "Lainnya" 6; of 30, 20 gives no "Lainnya" |
| `the_occupation_called_other_is_that_line` | occupations 9: 50, 99: 12, 5: 2 give "Petani/Pekebun" 50 and one "Lainnya" 14; 9: 50, 88: 6, 99: 3 give 50 and "Lainnya" 9 |
| `a_group_all_small_is_one_line` | education with 2 and 1 gives only "Lainnya", `UnderFive` |
| `an_unknown_word_is_other` | education `{"primary": 20, "academy": 6}` gives 20 and "Lainnya" 6 |
| `what_0_12_0_stored_can_be_read` | a JSON literal in the form that 0.12.0 writes becomes `Figures`; an unknown extra field does not fail |
| `the_answer_holds_no_id_and_no_hidden_value` | the JSON of `publish` has no Hamlet id, and an `under_five` has no `count` |

- [ ] **Step 2: Run** `cargo test -p pranata --lib population::published` → FAIL. **Implement**, then run again → PASS. Break rule 3 once by hiding only the small ones and see `no_small_figure_can_be_computed` fail.
- [ ] **Step 3: Commit** `feat(api): fold the public figures so that nobody can be picked out`.

### Task 2: The endpoint and the purge

**Decisions:** D-12, D-61, D-65, D-89

**Files:**
- Create: `apps/api/src/http/figures.rs`, `apps/api/tests/population_published.rs`
- Modify: `src/population/{published,baseline,months}.rs`, `src/http/{mod,population/baseline,population/months}.rs`, `openapi.json`, both generated clients, `.sqlx/`

**Interfaces:**
- Consumes: `publish` of Task 1; `Showing::of`, `writes::{ensure_village, enqueue_purge}`, `http::purge::purge_now`.
- Produces:

```rust
// published.rs: the newest month that is `baseline` or `sent`. None before the lock.
pub async fn latest(db: &PgPool) -> anyhow::Result<Option<Figures>>;
// They return the purge job, queued in the same transaction.
pub async fn lock(/* as before */) -> Result<i64, ApiError>;    // baseline.rs
pub async fn undo(/* as before */) -> Result<i64, ApiError>;    // baseline.rs
pub async fn send(/* as before */) -> Result<i64, ApiError>;    // months.rs
```

- Operation: `getPublicPopulation`, GET `/api/public/population`, tag `public`, without a sign-in. 200 `PublicPopulation`; 404 `village_not_initialized` first, then 404 `population_not_published` when the switch is off, the database holds the other kind of data, or nothing is locked. It has its own router, outside `/admin/population`.

- [ ] **Step 1: Write the failing tests** in `tests/population_published.rs`, with the harness and its fixed clock:

| Test | Asserts |
|---|---|
| `nothing_before_the_lock` | 404 `population_not_published`; without a Village 404 `village_not_initialized` |
| `the_lock_shows_its_figures_at_once` | 200 without a session; `as_of` is the day of the lock, `demo` is true, `people` counts the invented village |
| `the_undo_takes_them_away` | 404 again |
| `a_closed_month_waits_until_it_is_sent` | after closing January the answer is byte-equal to the Baseline's; after sending, `as_of` is 31 January |
| `the_last_sent_month_stays_while_the_next_is_closed` | January Sent, February closed and then reopened: January each time |
| `daily_edits_do_not_show` | a birth and a corrected occupation after the lock change nothing |
| `the_switch_and_the_kind_of_data_hide_them` | the same database under `off` and under `real`: 404 |
| `what_changes_the_public_figures_purges` | the lock, the undo and Sent each queue one `purge_public_cache` job; closing, reopening and a birth queue none; a refused lock queues none |

- [ ] **Step 2: Run** `cargo test --test population_published` → FAIL. **Implement.** The handlers call `purge_now` after the commit and before they answer, as `delete_indeks_desa_edition` does.
- [ ] **Step 3: Run** `cargo test --test population_published --test population_baseline --test population_months --test population_access` → PASS; `just gen`; `cargo sqlx prepare --workspace -- --all-targets`.
- [ ] **Step 4: Commit** `feat(api): publish the figures of the last Sent month`.

### Task 3: The page and its places in the site

**Decisions:** D-04, D-08, D-61, D-89

**Files:**
- Create: `apps/web/src/routes/_site/penduduk.tsx`, `src/components/site/figures.tsx`, `src/lib/site/figures.ts`, `src/lib/site/figures.test.ts`
- Modify: `src/routes/_site/route.tsx`, `src/lib/site/menu.ts`, `src/components/site/sibling-tabs.tsx`, `src/routes/sitemap[.]xml.ts`, `src/styles/site/pages.css`, `src/admin/population/{lock-dialog,send-dialog,undo-lock}.tsx`
- Test: `src/lib/site/menu.test.ts`, `src/server/feeds.test.ts`, `src/admin/population/month-dialogs.test.tsx`

**Interfaces:**
- Consumes: `getPublicPopulation`, `PublicPopulation`, `ShownCount` of `@/api/public`.
- Produces:

```ts
// lib/site/figures.ts
export function shownCount(count: ShownCount): string; // "1.234", "kurang dari 5", "5 atau lebih", "tidak ditampilkan"
export function barWidths(counts: ShownCount[]): (number | null)[]; // percent of the largest exact one; null: no bar
export const AGE_BANDS = ["0–4 tahun", "5–14 tahun", "15–24 tahun", "25–59 tahun", "60 tahun ke atas"];
// lib/site/menu.ts
export function buildMenu(pages: PublicPageLink[], hasFigures: boolean): MenuEntry[];
// components/site/figures.tsx
export function FigureTotals(props: { figures: PublicPopulation }): ReactNode; // the four totals, a <dl>
export function FigureBars(props: { rows: { label: string; people: ShownCount }[] }): ReactNode;
```

- The layout's loader asks `optional(getPublicPopulation())` beside the Village and the Pages and keeps only `hasFigures: boolean`, so no figure is repeated in every page's HTML. `SiblingTabs` reads the same boolean.

- [ ] **Step 1: Write the failing tests.**
  - `figures.test.ts`: the four texts, with the thousands separator; the widths of 50, `under_five`, 100 are 50, `null`, 100; without any exact figure or with only zeros, no width is `NaN`.
  - `menu.test.ts`: with `false` the menu is as today and names no population; with `true`, Data Desa has `{ label: "Data Penduduk", hint: "Jumlah warga dan keluarga", to: "/penduduk" }` after "Indeks Desa" and before the Pages.
  - `feeds.test.ts`: `/penduduk` is in the sitemap when the endpoint answers 200 and not when it answers 404; a 500 fails the sitemap instead of leaving it out.
  - `month-dialogs.test.tsx`: the dialog of Sent says "Angka penduduk bulan ini lalu tampil di situs desa."
- [ ] **Step 2: Run** `just test-web` → FAIL. **Implement the page.** Title "Data Penduduk", breadcrumb Beranda, Data Desa, and the tabs of the group. Its lead is "Jumlah warga dan keluarga di desa, tanpa nama atau data pribadi." The parts, in this order:

| Heading | Shows |
|---|---|
| Jumlah penduduk | Note "Keadaan 31 Januari 2027", with " · Data contoh" while `demo`. Penduduk, Keluarga, Laki-laki, Perempuan |
| Menurut dusun (the Village's own word, `settings.hamlet_term`) | A table: name, Penduduk, Keluarga |
| Menurut umur | Bars of the five bands |
| Menurut pendidikan; Menurut pekerjaan | Bars; each part is left out when it has no line. Note: "Jumlahnya bisa lebih kecil dari jumlah penduduk, karena pendidikan (pekerjaan) sebagian warga belum tercatat." |
| Cara membaca angka | "Angka diperbarui setelah laporan bulanan dikirim ke kecamatan. Angka 1 sampai 4 ditulis “kurang dari 5”, dan angka lain dapat ikut disamarkan, supaya warga tidak mudah dikenali. “Tidak ditampilkan” berarti jumlah dalam rincian itu terlalu sedikit untuk disamarkan dengan cara lain, dan kelompok pendidikan atau pekerjaan yang kecil digabung ke “Lainnya”." |

  The number is always text; the bar is `aria-hidden`, drawn with CSS as in `home/apbdes.tsx`. A 404 of the endpoint becomes `notFound()`, with `NotFound` as `notFoundComponent` and the loader, page and 404 in one chunk, as in `berita/$slug.tsx`. Any other error is thrown, so that the cache serves its older copy.
- [ ] **Step 3: Say it in the admin.** The lock dialog's list of effects gains "Jumlah penduduk langsung tampil di situs desa, tanpa nama.", the undo's dialog "Angka penduduk hilang dari situs desa.", and the dialog of Sent the sentence of Step 1. Staff should not find out from the site.
- [ ] **Step 4: Run** `just check-web` and `bun run --filter @pranata/web size` → PASS.
- [ ] **Step 5: Commit** `feat(web): show the population figures on the public site`, `feat(web): say in the dialogs when figures become public`.

### Task 4: The home page section

**Decisions:** D-58, D-61, D-89

**Files:**
- Create: `apps/web/src/components/site/home/population.tsx`
- Modify: `src/routes/_site/index.tsx`, `src/styles/site/home.css`, the comment of `e2e/public-home.spec.ts` "no population section"
- Test: `src/components/site/home/population.test.tsx`

**Interfaces:**
- Consumes: `FigureTotals`, `FigureBars`, `AGE_BANDS` of Task 3.
- Produces: `Population({ figures }: { figures: PublicPopulation | null })`.

- [ ] **Step 1: Write the failing test:** `null` renders nothing; otherwise a section "Data penduduk" with the date, "Data contoh" when `demo`, the four totals, the five age bands and the link "Data penduduk lengkap" to `/penduduk`.
- [ ] **Step 2: Implement.** It stands between `Region` and `Welcome`. The home loader asks for the figures with `optional`, as for every section. Hamlets, education and occupation stay on the page: together they can be over thirty lines.
- [ ] **Step 3: Run** `just check-web` → PASS. The e2e seed is not locked while the public specs run, so `public-home.spec.ts` still finds no section; only its comment changes, from "until R2" to "before the lock (D-89)".
- [ ] **Step 4: Commit** `feat(web): add the population section to the home page`.

### Task 5: Whole-site checks, demo village and load

**Decisions:** D-07, D-08, D-12, D-89, D-90

**Files:**
- Create: `apps/web/e2e/helpers/public-page.ts`, `e2e/public-population.spec.ts`
- Modify: `e2e/public-smoke.spec.ts`, `e2e/population-locked.spec.ts`, `e2e/demo-seed.spec.ts`, `playwright.config.ts`, `load/public.js`, `justfile` (`load`)

**Interfaces:**
- Produces: `publicPageChecks(route: PublicRoute): void`, the four tests that `public-smoke.spec.ts` holds today (axe and no sideways scrolling, without JavaScript, script budget, no third party), moved without a change.

- [ ] **Step 1: Write the failing specs.**
  - `population-locked.spec.ts`, after "the lock and its undo are held": open `/` and `/penduduk` before the lock (no section, 404), after it (both show it, the menu entry too, and the first request already does), and after the undo (gone again, the sitemap too). This proves the purge against the real cache.
  - `public-population.spec.ts`: `publicPageChecks({ path: "/penduduk", heading: "Data Penduduk", text: "Cara membaca angka" })`; the same checks for `/`, now with its section and with any `h1`, because the admin specs have changed the hero by then; every figure of the page is one of the four texts of Task 3; the HTML holds no `resident`, no `family` id and no `count` beside `under_five`.
  - It joins the project `population-books`, which runs last on a locked village. `playwright.config.ts` names it there **and** in `testIgnore` of `chromium`; R2-C forgot the second once.
  - `demo-seed.spec.ts`: "Data penduduk" follows "Wilayah desa" in `SECTION_HEADINGS`; the section says "Data contoh"; `/penduduk` lists the four Hamlets, and their people add up to the total.
- [ ] **Step 2: Load.** `load/public.js` gains `["population", 4, () => "/penduduk"]`, and home goes from 30 to 26 percent. `just load` runs `load/lock.sh` after `load/seed.sh`, because the page does not exist before the lock.
- [ ] **Step 3: Run** what the container can (the stack without Podman that R2-C used: projects `setup`, `population-locked`, `population-books`), then in CI `e2e`, `seed-check`, `load`, `perf` and `compat` → PASS. Copy p95 of the page `population` and the script size of `/penduduk` into the pull request.
- [ ] **Step 4: Commit** `test(web): check the population page like every public page`, `ci: visit the population page in the load test`.

### Task 6: The guide, the spec and the end of R2

**Decisions:** D-04, D-61, D-65, D-89

**Files:**
- Modify: `infra/README.md`, `README.md`, `docs/release.md`, `CONTEXT.md`, both specs, `docs/superpowers/plans/2026-11-24-r0-walking-skeleton.md`

- [ ] **Step 1: `infra/README.md`:**
  - "Lock the initial data": the figures become public with the lock, so compare them before it; the undo takes them away.
  - "Every month": Sent also changes the public site.
  - "Switching residents off again": the public page and section go too, at the latest after five minutes, which is how long a cached page lives.
  - Updating: a village that locked under 0.12.0 shows its figures as soon as this release is deployed, and a rollback to 0.12.0 hides them.
- [ ] **Step 2: The specs.** D-89 gains the rules of "What may be shown", what the home page leaves to `/penduduk`, and that occupation 99 is the line "Lainnya". D-04 says that R2-D brought the figures. D-58 lists the section after Region. `CONTEXT.md` gains **Public Figures**: the counts of the Baseline or of the last Sent month as the public site shows them. _Avoid_: Statistics, demographics.
- [ ] **Step 3: "R2-D checklist" in `docs/release.md`:** CI is green with the two numbers of Task 5; then staging, which was left until all of R2 was built: rebuild it encrypted (R2-A checklist), deploy this release, and go through the lists of R2-B, R2-C and this one in that order. For R2-D on staging: the figures appear with the lock, vanish with the undo, change with Sent and not with closing, and `pranata_resident_data: off` hides them. Last, R2's end as section 7 of the spec has it, on the first village.
- [ ] **Step 4: Roadmap:** "Carry-over to R3" with the open minors of this plan's table and what the reviews add.
- [ ] **Step 5: Run** `just check-trace`, `just check-trace-strict r2`, `just check-village-data` → PASS. **Commit** `docs(infra): explain the public figures`, `docs(spec): settle how small figures are hidden`, `docs(release): add the R2-D checklist`.

---

## Calls made in this plan

The spec leaves these open. Correct them before execution if they are wrong.

- **The layout asks for the figures on every page that is rendered,** to know whether the menu has the entry. The answer is one small row, and the cache takes most visits. A field in the Village's own answer would tie website settings to the population module.
- **The labels of education and occupation come from the API,** as in the admin, so that the site and the books use the same words. The age bands are written in the web.
- **`/penduduk` is not in the Lighthouse run,** which D-08 limits to home, news detail and album. The script budget, axe and the load test cover it.
- **"Data contoh" is shown on the public site too.** Staging is reachable by anyone, and invented figures should not pass for real ones.
- **No history.** The site shows one date. Earlier months stay in the admin and in the books.

## Questions for the maintainer

Each has a default that the plan follows. An answer that differs changes the named task before it starts.

1. **May a second figure be hidden so that a small one cannot be computed?** D-89 as written only hides the small one, which anyone can then subtract from the total. Default: yes, by the rules of "What may be shown" (Task 1). In a village whose Hamlets and age bands all have five or more, nothing changes.
2. **What does the home page show?** Default: the four totals and the age bands, with a link to the page that has everything (Task 4).
3. **May the figures appear right after the lock, without another step?** D-89 says so. Default: yes, and the lock dialog now says it before the User presses the button (Task 3).
