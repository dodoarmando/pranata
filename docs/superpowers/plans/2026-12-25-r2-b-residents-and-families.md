# R2-B Residents and Families Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Staff fill Pranata with every Resident and Family of the Village, from Prodeskel's file and by typing, have each RT checked on paper, and find and print people, while numbers stay masked and every look at them leaves a trace.

**Architecture:** A new module `population` in the API owns two tables, `families` and `residents`. A Family with its members is read and written as one thing, so there is one write path, one stale-write token and one form; the import fills the same type from a spreadsheet. One extractor stands before every population endpoint and answers for the switch, the sign-in and the demo/real mix-up. A new module `print` renders PDFs with an embedded Typst in parts of at most 250 rows and joins them, because one large table needs more memory than D-87 allows. In the admin app the menu group "Kependudukan" gets Data awal, Penduduk and Keluarga.

**Tech Stack:** Rust (axum, SQLx, PostgreSQL 19 with pg_trgm), typst, typst-layout and typst-pdf 0.15.1, lopdf 0.48.0, calamine 0.41.0, pdf-extract 0.12.1 (dev), TypeScript (Bun, TanStack Router and Query, Base UI), Playwright.

**Spec:** `docs/superpowers/specs/2026-12-25-pranata-r2-population-design.md`, decisions D-61 to D-63, D-65 to D-77, D-79, D-84 to D-88, D-90 and D-94. Also read `CONTEXT.md` (section Population), `docs/adr/0011-encrypted-home-unlocked-by-hand.md` and the plan of R2-A.

## Global Constraints

- The constraints of earlier plans still hold: UI copy in Indonesian, everything else in English; the terms of `CONTEXT.md`; atomic Conventional Commits with `git commit -s`; scopes `api`, `web`, `infra`, `ci`, `tools`, `adr`, `spec`, `plan`, `release`; clippy pedantic; `unsafe_code = "forbid"`; SQLx macros with committed `.sqlx/`; no raw form controls outside `components/ui`; CI steps are exactly `just <recipe>`; `just gen` after every change of the contract, committed with it.
- **No real resident, ever.** Every name in a test, fixture, seed or document is invented, and every NIK and family card number starts with `99`, which no province has. A real export is never asked for, opened or committed, and no figure of a real village is written down.
- Migrations only expand (D-50). Release 0.10.0 must keep running on this schema (`just compat`).
- With `PRANATA_RESIDENT_DATA=off`, the default, an Installation behaves as before: no menu group, no shorter sign-in, 403 `resident_data_disabled` from every population endpoint.
- Every population endpoint lies under `/api/admin/population/`, takes the extractor `Population` (Task 2) and answers with `Cache-Control: no-store`.
- No name, NIK or family card number in an address, a document title, a log line, an audit summary or a file name. Searches are `POST` with a body. Audit summaries read "Created family", never whose.
- Everything that writes population data calls `state::begin_write` first in its transaction, and locks families before residents.
- The cloud container has PostgreSQL and Rust but no Podman: `just e2e`, `just perf`, `just compat`, `just seed-check` and the infra tests are proven in the CI of the pull request, which the maintainer opens or approves.

## Review Focus

1. **A save on a bad line.** The connection drops after the server saved, and the User presses "Simpan" again. There is still one Family. Task 5.
2. **The same file taken over twice, or after some Families were typed by hand.** Nobody appears twice, also where the file's numbers were unusable. Task 8.
3. **Names with signs that mean something to a layout,** such as `Nur'aini #2`, `*Siti*` or `$x$`. The print shows them as they are. Task 1.
4. **Impossible and ambiguous dates:** 31-02-1980, 29-02-1981, and a NIK of someone over 100 whose two-digit year reads as this century. The first two are refused; the third is a suggestion the User can overwrite. Tasks 4 and 7.
5. **A Village without RWs, whose file has RW numbers anyway.** The Hamlet's name and the RT lead to the place. Task 8.

---

## File structure

```
apps/api/
  assets/fonts/                       Liberation Sans and Serif, with SOURCE.md (Task 1)
  data/occupations.csv                (Task 4)
  migrations/0035_resident_data.sql   state, Permissions (Task 2)
  migrations/0036_audit_residents.sql (Task 3)
  migrations/0037_families.sql        families, residents (Task 5)
  migrations/0038_rt_checks.sql       (Task 6)
  src/print/{mod,world,join}.rs       queue, Typst, joining parts (Task 1)
  src/print/layouts/*.typ             page frame and one file per print (Tasks 1, 6, 11)
  src/population/
    mod.rs          shared types: Place, FamilyRef
    access.rs       the extractor Population (Task 2)
    state.rs        mode and lock of the database (Task 2)
    lists.rs        the family card's lists (Task 4)
    numbers.rs      parse, mask, read a NIK (Task 4)
    families.rs     read, save, delete, transfer, reveal, lookup (Task 5)
    progress.rs     per RT, the tick (Task 6)
    search.rs       people and Families (Task 10)
    prints.rs       gathers each print and records it (Tasks 6, 11)
    history.rs      what was done with one Resident's data (Task 11)
    import/{mod,sheet,words,judge,take,prodeskel}.rs   (Task 8)
    import/{opensid,siak}.rs                           (Task 12)
  src/http/population/{mod,families,residents,import}.rs
  tests/population*.rs, tests/population_harness/mod.rs, tests/golden/
apps/web/src/
  admin/population/                   screens and the family form
  admin-routes/admin/kependudukan/    routes
  lib/{nik,typed-date}.ts
load/residents.{sql,ts,sh}            6,000 synthetic Residents (Task 13)
tools/import-fixtures/build.py        writes the synthetic spreadsheets (Tasks 8, 12)
docs/adr/0012-typst-in-parts.md       (Task 1)
```

## Deferred items of R2-A

| Item in PR 154 | Here |
|---|---|
| The dashboard has no test of its own for a hidden value | Task 3 |
| `grant_unknown` in the tests hands out `resident.write`, which is known from now on | Task 2 changes it to `letter.write` |
| After a rollback, the admin shows actions on newer Roles that then answer 403 | Stays deferred: the API refuses correctly |
| The command line of `tools/trace`, and every item about the encrypted home and the machine test | Stay deferred: no task here touches them |

---

### Task 1: PDFs, measured before anything is laid out

**Decisions:** D-85, D-86, D-87

Measured on 2026-12-25 while this plan was written, on one CPU with a table of 16 columns like B.1, untagged PDFs and fixed column widths:

| Rows | Rendered | Time | Memory added |
|---|---|---|---|
| 2,000 | at once, widths `auto` | 1.2 s | 400 MB |
| 2,000 | at once, widths fixed | 1.3 s | 325 MB |
| 2,000 | in parts of 250 | 1.0 s | 55 MB |
| 6,000 | in parts of 250 | 3.0 s | 56 MB |

At once, 6,000 rows took 1.25 GB, enough to bring a 2 GB server down. So every print is rendered in parts and joined. Memory a large print took is not handed back to the system, which is one more reason to keep the peak low.

**Files:**
- Create: `apps/api/src/print/mod.rs`, `world.rs`, `join.rs`, `layouts/page.typ`, `layouts/sample.typ`, `apps/api/assets/fonts/`, `apps/api/examples/print_measure.rs`, `docs/adr/0012-typst-in-parts.md`
- Modify: `apps/api/Cargo.toml`, `Cargo.toml` (dev profile), `apps/api/src/lib.rs` and `main.rs` (`AppState.printer`), `apps/api/tests/common/mod.rs`, the spec (D-87, section 8)
- Test: `apps/api/tests/print.rs`

**Interfaces:**
- Produces:

```rust
pub const PART_ROWS: usize = 250;
/// Which file under `layouts/` draws the print. Tasks 6 and 11 add theirs.
pub enum Layout { Sample }
#[derive(Default, Deserialize, ToSchema)] #[serde(rename_all = "snake_case")]
pub enum Paper { #[default] F4, A4 }
pub struct Print {
    pub layout: Layout,
    pub paper: Paper,
    /// Title, Village, district, regency, print date: the same on every page.
    pub head: PrintHead,
    /// The data of each part, at most PART_ROWS table rows in one.
    pub parts: Vec<serde_json::Value>,
}
pub struct PrintHead { pub title: String, pub subtitle: Option<String>, pub village: String, pub district: String, pub regency: String, pub printed_on: Date, pub demo: bool }
#[derive(Clone)] pub struct Printer { /* one permit */ }
impl Printer {
    pub fn new() -> anyhow::Result<Self>;
    /// Waits for its turn at most 60 s, then 503 `print_busy`.
    pub async fn render(&self, print: Print) -> Result<Bytes, ApiError>;
}
pub async fn head(db: &PgPool, title: String, subtitle: Option<String>, demo: bool, today: Date) -> anyhow::Result<PrintHead>;
/// http helper: application/pdf, no-store, inline, the given file name.
pub fn pdf_response(pdf: Bytes, file_name: &str) -> Response;
```

- Produces, in `tests/common`: `pdf_text(&[u8]) -> Vec<String>` (one entry per page) and `assert_golden(name: &str, pdf: &[u8])`, which compares page count and text with `tests/golden/<name>.txt` and rewrites the file when `UPDATE_GOLDEN=1`.

- [ ] **Step 1: Write the failing tests** in `tests/print.rs`. `sample(n)` builds a `Print` of `n` numbered rows whose second column is a name.

```rust
#[tokio::test]
async fn a_long_print_is_one_document_with_its_pages_counted() {
    let pdf = Printer::new().unwrap().render(sample(600)).await.unwrap();
    let pages = pdf_text(&pdf);
    let total = pages.len();
    assert!(total > 3);
    for (index, page) in pages.iter().enumerate() {
        assert!(page.contains(&format!("Halaman {} dari {total}", index + 1)), "{page}");
        assert!(page.contains("Dicetak 25-11-2026"), "{page}");
    }
    let all = pages.join("\n");
    for row in 1..=600 {
        assert!(all.contains(&format!("WARGA {row} ")), "row {row} is missing");
    }
}

#[tokio::test]
async fn a_name_is_printed_as_it_is() {
    for name in ["Nur'aini #2", "*Siti* _Aminah_", "$x$ <label> @ref", r#"\ #panic("x")"#] {
        let pdf = Printer::new().unwrap().render(sample_named(name)).await.unwrap();
        assert!(pdf_text(&pdf).join("").contains(name), "{name}");
    }
}

#[tokio::test]
async fn paper_is_f4_unless_a4_is_asked_for() {
    assert_eq!(first_page_mm(Paper::default()).await, (330, 215));
    assert_eq!(first_page_mm(Paper::A4).await, (297, 210));
}
```

  And a unit test in `print/mod.rs`: while a stand-in job holds the permit and its caller is dropped, a second `render` still waits; with `tokio::time::pause`, it answers `print_busy` after 60 s.
- [ ] **Step 2: Run** `cargo test --test print` → FAIL, the module does not exist.
- [ ] **Step 3: Add the crates** with exact features: `typst`, `typst-layout`, `typst-pdf` 0.15.1, `comemo` 0.5.1, `lopdf` 0.48.0 without default features; `pdf-extract` 0.12.1 as a dev-dependency. Add the `typst*`, `comemo` and `krilla` packages to the `opt-level = 3` list of the dev profile, or the golden tests take minutes. Every crate offers a licence that `deny.toml` already allows; run `just deny`.
- [ ] **Step 4: Add the fonts:** Regular and Bold of Liberation Sans and Liberation Serif, from the Debian package `fonts-liberation` (in the cloud container: `/usr/share/fonts/truetype/liberation`), the OFL text, and `SOURCE.md` with version and SHA-256 of each file. `include_bytes!` puts them in the binary.
- [ ] **Step 5: Implement `world.rs`,** our own `typst::World` instead of `typst-as-lib`: it is about 40 lines and knows only `/main.typ` (the layout), `/page.typ`, `/head.json` and `/part.json`. Any other file answers `FileError::AccessDenied`, no package is resolved and `today` is `None`. User text reaches a layout through the JSON files only, so it is never read as markup.
- [ ] **Step 6: Implement `render`:** compile every part once to count its pages, then again with `first_page` and `total_pages` in the head, export each with `PdfOptions { tagged: false, .. }`, drop the document and call `comemo::evict(0)` after each part, and join the PDFs in `join.rs` with lopdf (renumber the objects, one page tree, copy inherited `Resources` and `MediaBox` onto each page). It runs in `spawn_blocking`; the permit moves into the closure, so a client that goes away does not let a second print start beside the first. `page.typ` draws the head once on the first page, repeats table headers, writes "Dicetak dd-mm-yyyy" and "Halaman x dari y" in the footer and, when `demo`, "DATA CONTOH" in the header.
- [ ] **Step 7: Run** `cargo test --test print --lib` → PASS.
- [ ] **Step 8: Measure again in the finished engine.** `examples/print_measure.rs <rows>` prints seconds and the difference between `VmHWM` and the `VmRSS` before. Run `taskset -c 0 cargo run --release --example print_measure 2000` and `6000`. Pass: 2,000 rows in at most 20 s and 300 MB. If it does not pass, lower `PART_ROWS` before going on.
- [ ] **Step 9: Write ADR 0012** (Typst embedded; rendered in parts; own `World`; considered: at once, a child process per print, printing from the browser), with the measured table. In the spec, D-87 says that every print is rendered in parts of at most 250 rows and joined; section 8 loses `typst-as-lib` and gains `lopdf` 0.48.0 and `pdf-extract`.
- [ ] **Step 10: Commit** `feat(api): render prints with Typst in parts`, `docs(adr): record how prints are rendered`.

### Task 2: The switch, three Permissions and a shorter sign-in

**Decisions:** D-65, D-67, D-70, D-71

**Files:**
- Create: `apps/api/migrations/0035_resident_data.sql`, `apps/api/src/population/{mod,access,state}.rs`, `apps/api/src/http/population/mod.rs`, `apps/api/tests/population_harness/mod.rs`
- Modify: `apps/api/src/config.rs`, `access/mod.rs`, `access/grants.rs`, `access/roles.rs`, `auth/session.rs`, `http/session_cookie.rs`, `infra/dev/env.sh` (`demo`), `apps/api/tests/common/mod.rs` (`grant_unknown` → `letter.write`; `Config.resident_data` is `Off` in tests), `apps/web/src/lib/permissions.ts`, `apps/web/src/admin-routes/admin/sistem/peran.tsx`, `apps/web/e2e/admin-menu.spec.ts` (`ALL_PERMISSIONS`)
- Test: `apps/api/tests/population_access.rs`, `tests/auth.rs`, `tests/roles.rs`, `apps/web/src/lib/permissions.test.ts`

**Interfaces:**
- Consumes: `PRANATA_RESIDENT_DATA` as R2-A writes it to `api.env`.
- Produces:

```rust
// config.rs: unset or empty is Off; anything else but the three is a ConfigError.
pub enum ResidentData { Off, Demo, Real }          // Config.resident_data
// access/mod.rs: ResidentRead "resident.read", ResidentSensitive "resident.sensitive",
// ResidentWrite "resident.write", after BudgetManage in Permission::ALL.
impl Permission { pub const fn implied(self) -> &'static [Self]; pub const fn is_population(self) -> bool; }
// population/access.rs
pub enum Mode { Demo, Real }
pub struct Population { pub session: AuthSession, pub mode: Mode }   // FromRequestParts
impl Population { pub fn require(&self, permission: Permission) -> Result<(), ApiError>; pub fn user(&self) -> &CurrentUser; }
// population/state.rs
pub struct PopulationStatus { pub mode: Mode, pub locked: bool }
pub async fn begin_write(conn: &mut PgConnection, mode: Mode) -> Result<(), ApiError>;
```

- Produces: `SessionInfo.resident_data: "off" | "demo" | "real"`; `GET /admin/population/status` (`resident.read`) → `PopulationStatus`.
- The extractor answers in this order: 401 `unauthenticated`, 403 `resident_data_disabled`, 403 `resident_data_mode_mismatch`.

```sql
-- What this database holds and whether its Baseline is locked. The row appears
-- with the first write; R2-C adds the columns of the Baseline itself.
CREATE TABLE population_state (
    id smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    mode text NOT NULL CHECK (mode IN ('demo', 'real')),
    locked_at timestamptz
);
ALTER TABLE role_permissions DROP CONSTRAINT role_permissions_permission_check;
ALTER TABLE role_permissions ADD CONSTRAINT role_permissions_permission_check CHECK (permission IN (
    'village.manage', 'content.write', 'content.publish', 'budget.manage', 'audit.read',
    'user.manage', 'role.manage', 'resident.read', 'resident.sensitive', 'resident.write'));
```

- [ ] **Step 1: Write the harness** `tests/population_harness/mod.rs`, which every later task uses: `Harness::new(pool)` (mode Demo, fixed clock, Village 14.05.03.2002 with RWs, Hamlet Mawar with RW 1 and its RTs 1 to 3, Hamlet Melati with RW 2 and its RT 1), `Harness::with_mode(pool, ResidentData)`, `session(permissions) -> Session`, `get/post/put/delete(path, &session, body) -> Reply`, `rt(rw, rt) -> Uuid`, `lock_baseline()` (sets `locked_at` by SQL).
- [ ] **Step 2: Write the failing tests:**

```rust
#[sqlx::test]
async fn the_switch_answers_for_every_population_endpoint(pool: PgPool) {
    let h = Harness::with_mode(pool, ResidentData::Off).await;
    let admin = h.admin().await;
    for (method, path) in population_operations() {
        let reply = h.send(method.clone(), &path, &admin).await;
        assert_problem(&reply, StatusCode::FORBIDDEN, "resident_data_disabled");
    }
}

#[sqlx::test]
async fn demo_and_real_never_mix(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    begin_write(&mut *pool.acquire().await.unwrap(), Mode::Demo).await.unwrap();
    let real = Harness::with_mode(pool, ResidentData::Real).await;
    let reply = real.get("/api/admin/population/status", &real.admin().await).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "resident_data_mode_mismatch");
}
```

  `population_operations()` reads the OpenAPI document and returns every method and path under `/api/admin/population/`, with the nil UUID for `{id}`, so an endpoint added later is covered without editing the test. The same list drives a second test: for each operation, a table `REQUIRED: &[(&str, Permission)]` (operation id → Permission) must have an entry, and a User with every Permission except that one and those that imply it gets 403 `permission_denied`.

  In `tests/roles.rs`: a Role created with `["resident.write"]` answers and stores all three; a User manager who holds only `resident.read` cannot grant `resident.sensitive`. In `tests/auth.rs`, with mode Demo: a "remember me" session of a User with `resident.read` works at 11:59 h and answers 401 at 12:00 h although it was used every hour, counted from sign-in; the same with mode Off still works after 12 h; so does a User without a population Permission.
- [ ] **Step 3: Run** `cargo test --test population_access --test roles --test auth` → FAIL.
- [ ] **Step 4: Implement.** `Grants::from_row` and `RoleRequest::validate` both close a set under `implied`. In `session::find`, for a Role with a population Permission while the switch is not Off, the session ends at `created_at + SHORT_LIFETIME` and is never renewed. A mode mismatch is refused both ways: a backup of a real village restored on a `demo` server is the likelier accident. `serve` logs an error at start when the modes differ. `begin_write` inserts the row if it is absent, then reads it `FOR SHARE`: 403 `resident_data_mode_mismatch`, 409 `population_locked`.
- [ ] **Step 5: The Roles screen.** Labels: "Melihat data penduduk", "Melihat NIK dan nomor KK", "Mengelola data penduduk", in a group "Kependudukan" between "Situs web" and "Sistem". Ticking one ticks and disables those it includes. The group is not rendered while `session.resident_data` is `off`. Test the closing function `withImplied(permissions)` in `permissions.test.ts`.
- [ ] **Step 6: Run** `just check-api` and `just check-web` → PASS.
- [ ] **Step 7: Commit** `feat(api): switch population data on per Installation`, `feat(api): add three Permissions for population data`, `feat(api): end a session with population data after 12 hours`, `feat(web): offer the population Permissions in a Role`.

### Task 3: People in the Audit Log

**Decisions:** D-69, D-88, D-94

**Files:**
- Create: `apps/api/migrations/0036_audit_residents.sql`
- Modify: `apps/api/src/audit.rs` and every `NewAuditEntry` literal, `http/audit.rs`, `dashboard.rs`, `ids.rs` (`ResidentId`, `FamilyId`), `apps/web/src/lib/audit-labels.ts`
- Test: `apps/api/tests/audit_log.rs`, `tests/dashboard.rs`, `apps/web/src/lib/audit-labels.test.ts`

**Interfaces:**
- Produces:

```rust
pub struct FieldChange { pub field: String, pub before: Value, pub after: Value, pub sensitive: bool }
impl FieldChange {
    pub fn plain(field: &str, before: Value, after: Value) -> Self;
    pub fn personal(field: &str, before: Value, after: Value) -> Self;   // sensitive
    pub fn number(field: &str) -> Self;                                  // sensitive, stored without either value
}
pub struct NewAuditEntry<'a> { /* as before */ pub residents: &'a [ResidentId] }
pub struct AuditReader { pub sees_residents: bool }     // from CurrentUser: resident.read
pub async fn list(db: &PgPool, filter: &AuditFilter, offset: UtcOffset, reader: AuditReader) -> Result<Vec<AuditRow>>;
```

- Produces: `AuditAction::{Reveal, Print, Import}` ("Melihat nomor", "Mencetak", "Mengimpor") and the object types `resident` ("Penduduk"), `family` ("Keluarga"), `rt_check` ("Pemeriksaan RT"), `resident_import` ("Impor penduduk"), `population_print` ("Cetakan kependudukan").

```sql
-- The Residents an entry concerns, so that one person's history can be found
-- (D-69, D-94). The default lets release N-1 insert.
ALTER TABLE audit_entries ADD COLUMN resident_ids uuid[] NOT NULL DEFAULT '{}';
CREATE INDEX audit_entries_residents_idx ON audit_entries USING gin (resident_ids);
```

- [ ] **Step 1: Write the failing tests:** an entry with `personal("name", "Sutrisno", "Sutrisna")` and `number("nik")` is read by a User with `audit.read` alone and by one with `resident.read` too, through the list, the CSV and the dashboard's `recent_changes`:

```rust
let hidden = json!({"field": "name", "before": null, "after": null, "hidden": true});
let shown = json!({"field": "name", "before": "Sutrisno", "after": "Sutrisna", "hidden": false});
let number = json!({"field": "nik", "before": null, "after": null, "hidden": true}); // for both readers
```

  and the stored form of `number("nik")` is exactly `{"field": "nik", "sensitive": true}`.
- [ ] **Step 2: Run** `cargo test --test audit_log --test dashboard` → FAIL.
- [ ] **Step 3: Implement.** `StoredChange.before` and `after` become `Option<Value>` read with `writes::present`, which tells an absent key from a `null`. A value is hidden when the change is sensitive and either the reader lacks `resident.read` or neither value was stored. `sensitive` is written only when true, so every other entry keeps its stored form.
- [ ] **Step 4: Run** `just check-api` and `just check-web` → PASS (`audit-labels.test.ts` fails until every new action and object type has its label).
- [ ] **Step 5: Commit** `feat(api): record whose data an Audit Entry concerns`, `feat(web): label population entries in the Audit Log`.

### Task 4: The family card's lists, and what a NIK says

**Decisions:** D-63, D-68, D-72, D-74

**Files:**
- Create: `apps/api/data/occupations.csv`, `apps/api/src/population/lists.rs`, `numbers.rs`, `apps/web/src/lib/nik.ts`, `typed-date.ts`
- Modify: `apps/api/data/SOURCE.md`, `apps/api/src/http/population/mod.rs`
- Test: unit tests in both Rust files, `apps/web/src/lib/nik.test.ts`, `typed-date.test.ts`

**Interfaces:**
- Produces, in `lists.rs`, enums stored and sent in snake case, each with `ALL`, `as_str`, `label` (the family card's words) and `number` (Dukcapil's):

| Enum | Values in Dukcapil's order |
|---|---|
| `Sex` | `male` Laki-laki, `female` Perempuan |
| `Relationship` | `head` Kepala Keluarga, `husband` Suami, `wife` Istri, `child` Anak, `child_in_law` Menantu, `grandchild` Cucu, `parent` Orang Tua, `parent_in_law` Mertua, `relative` Famili Lain, `helper` Pembantu, `other` Lainnya |
| `MaritalStatus` | `single` Belum Kawin, `married` Kawin, `divorced` Cerai Hidup, `widowed` Cerai Mati, then `ended` Janda/Duda, without a number (D-74) |
| `Religion` | `islam` Islam, `protestant` Kristen, `catholic` Katolik, `hindu` Hindu, `buddhist` Buddha, `confucian` Khonghucu, `belief` Kepercayaan terhadap Tuhan YME |
| `Education` | `none` Tidak/Belum Sekolah, `primary_unfinished` Belum Tamat SD/Sederajat, `primary` Tamat SD/Sederajat, `junior` SLTP/Sederajat, `senior` SLTA/Sederajat, `diploma_2` Diploma I/II, `diploma_3` Akademi/Diploma III/Sarjana Muda, `bachelor` Diploma IV/Strata I, `master` Strata II, `doctor` Strata III |
| `Citizenship` | `wni` WNI, `wna` WNA |
| `Reads` | `l` Latin, `d` Daerah, `a` Arab, `al` Arab dan Latin, `ad` Arab dan Daerah, `ald` Arab, Latin, dan Daerah (B.1, column 10) |

- Produces: `Occupation(i16)`, 1 to 99, checked against `occupations.csv` (`code,label`); `GET /admin/population/lists` (`resident.read`) → every list as `{ value, label }[]`. The web keeps no labels of its own, so screen and print say the same.
- Produces, in `numbers.rs`:

```rust
/// 16 ASCII digits, a NIK or a family card number. Debug prints it masked.
pub struct Number16(String);
impl Number16 { pub fn parse(text: &str) -> Option<Self>; pub fn as_str(&self) -> &str; pub fn masked(&self) -> String; }
pub struct NikFacts { pub birth_date: Date, pub sex: Sex }
pub fn read_nik(nik: &Number16, today: Date) -> Option<NikFacts>;
/// Compares day, month, the year's last two digits and the sex.
pub fn mismatch(nik: &Number16, birth_date: Option<Date>, sex: Sex) -> Mismatch;   // { birth_date: bool, sex: bool }
```

- [ ] **Step 1: Write the failing tests** (Rust; `nik.test.ts` repeats the first six lines for `readNik`):

| NIK | Expected on 2026-11-25 |
|---|---|
| `9999991203800001` | 1980-03-12, male |
| `9999995507830002` | 1983-07-15, female (day 55 − 40) |
| `9999992511260001` | 2026-11-25, male: today is still this century |
| `9999992611260001` | 1926-11-26, male: tomorrow is not |
| `9999993102800001` | nothing: 31 February |
| `9999990013800001` | nothing: day 0, month 13 |
| `999999120380001`, `99999912038000011`, `99999912O3800001` | not a `Number16` |

  `masked()` of the first is `999999••••••••••`; `format!("{:?}")` holds no more than that. `mismatch` with a birth date of 1880-03-12 is `false`: a NIK cannot tell the century. `occupations.csv` has 99 entries, among them 1 Belum/Tidak Bekerja, 2 Mengurus Rumah Tangga, 3 Pelajar/Mahasiswa, 9 Petani/Pekebun, 88 Wiraswasta, 99 Lainnya.
- [ ] **Step 2: Write the failing tests of `typed-date.ts`:** `parseTypedDate(text): string | null` gives `1980-03-12` for `12031980`, `12-03-1980`, `12/3/1980` and `12.03.1980`, and `null` for `31-02-1980`, `29-02-1981`, `12-03-80` and `1203198`; `formatTypedDate("1980-03-12")` is `12-03-1980`.
- [ ] **Step 3: Run** `cargo test --lib population` and `bun run --filter @pranata/web test` → FAIL. **Implement.** Take the occupations with their numbers from Dukcapil's form F-1.01 (Permendagri 109/2019; copy at <https://disdukcapil.bandarlampungkota.go.id/uploads/media/52eb5db89d9fd4eeae8de9c835e2b286.pdf>, page 2, number 31), compare every line with the PDF by eye, and record source, date and SHA-256 in `SOURCE.md`. Education keeps the ten lines printed on the family card, where that form merges two of them.
- [ ] **Step 4: Run** both again → PASS.
- [ ] **Step 5: Commit** `feat(api): ship the family card's lists`, `feat(web): read a NIK and a typed date`.

### Task 5: Families and Residents

**Decisions:** D-63, D-68, D-69, D-70, D-71, D-72, D-73, D-76

**Files:**
- Create: `apps/api/migrations/0037_families.sql`, `apps/api/src/population/families.rs`, `apps/api/src/http/population/families.rs`, `residents.rs`
- Modify: `apps/api/src/village/region.rs` (deactivate, delete)
- Test: `apps/api/tests/population_families.rs`, `tests/region.rs`, `tests/logging.rs`

**Interfaces:**
- Consumes: `Population`, `begin_write`, `FieldChange`, the lists and `Number16`.
- Produces the tables:

```sql
CREATE TABLE families (
    id uuid PRIMARY KEY,                       -- chosen by the client, see below
    card_number text CONSTRAINT families_card_number_key UNIQUE CHECK (card_number ~ '^[0-9]{16}$'),
    rt_id uuid NOT NULL REFERENCES region_units (id),
    address text CHECK (char_length(address) BETWEEN 1 AND 200),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp()   -- moves with every change of a member too
);
CREATE INDEX families_rt_idx ON families (rt_id);
CREATE TABLE residents (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    family_id uuid NOT NULL REFERENCES families (id),
    position smallint NOT NULL,                -- the order on the family card
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'died', 'left')),
    nik text CONSTRAINT residents_nik_key UNIQUE CHECK (nik ~ '^[0-9]{16}$'),
    nik_mismatch boolean NOT NULL DEFAULT false,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    sex text NOT NULL, relationship text NOT NULL,
    birth_date date, birth_place text, citizenship text, religion text, education text,
    occupation smallint, marital_status text, reads text,
    father_name text, mother_name text, notes text,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX residents_family_idx ON residents (family_id);
CREATE UNIQUE INDEX residents_one_head_idx ON residents (family_id)
    WHERE relationship = 'head' AND state = 'active';
CREATE INDEX residents_name_trgm ON residents USING gin (pranata_unaccent(lower(name)) gin_trgm_ops);
```

  No check constraint repeats the lists: a later release may add a value, and this one must still run on it.
- Produces the types and endpoints:

```rust
pub struct FamilyInput {
    /// The client makes it up once per form, so that a repeated save makes one
    /// Family: the same id with the same content answers with what is there,
    /// with other content 409 `stale_write`.
    pub id: FamilyId,
    #[serde(with = "time::serde::rfc3339::option")] pub updated_at: Option<OffsetDateTime>,
    pub rt_id: RegionUnitId, pub card_number: Option<String>, pub address: Option<String>,
    pub members: Vec<MemberInput>,             // 1 to 40, in the order of the card
}
pub struct MemberInput { pub id: Option<ResidentId>, /* name, sex and relationship required; the rest of D-63 optional */ }
pub struct FamilyDetail { pub id, pub updated_at, pub place: Place, pub address, pub card_number_masked: Option<String>, pub members: Vec<MemberDetail> }
pub struct MemberDetail { pub id, pub nik_masked: Option<String>, pub nik_mismatch: bool, pub state, /* the fields of MemberInput but nik */ }
pub struct Place { pub rt_id: Uuid, pub rt: i16, pub rw: Option<i16>, pub hamlet_id: Uuid, pub hamlet: String }
pub struct FamilyRef { pub id: FamilyId, pub head_name: Option<String>, pub place: Place }
```

| Operation | Method and path under `/admin/population` | Permission |
|---|---|---|
| `createFamily` | `POST /families` | write |
| `getFamily` | `GET /families/{id}`, masked | read |
| `revealFamily` | `POST /families/{id}/reveal` → `FamilyInput`, full numbers; Audit Entry `reveal` | sensitive |
| `updateFamily` | `PUT /families/{id}`; a member left out is deleted | write |
| `deleteFamily` | `DELETE /families/{id}`, with its members | write |
| `getResident` | `GET /residents/{id}` → `{ resident: MemberDetail, family: FamilyDetail }` | read |
| `revealResident` | `POST /residents/{id}/reveal` → `{ nik, card_number }`; Audit Entry | sensitive |
| `transferResident` | `POST /residents/{id}/transfer` `{ family_id, relationship, updated_at }` | write |
| `lookupResidents` | `POST /residents/lookup` `{ card_number?, nik?, name?, birth_date?, except_family? }` → `{ matches: [{ kind: "card_number" \| "nik" \| "name_and_birth_date", family: FamilyRef }] }` | write |

- [ ] **Step 1: Write the failing tests.** `family(h)` returns the JSON of the spec's example: card number `9999990101200001`, Jl. Melati 7, RW 1 RT 3, with Sutrisno (`9999991203800001`, male, 1980-03-12, head) and Wagiyem (`9999995507830002`, female, 1983-07-15, wife), and `child(name)` a third member without a NIK.

| Test | Asserts |
|---|---|
| `a_family_is_saved_with_only_what_must_be_known` | RT, and one head with name and sex → 201; every other field `null` in `getFamily` |
| `the_fields_are_pinned` | the keys of `FamilyInput` and `MemberInput` in the OpenAPI document equal the lists of D-63, no more and no fewer |
| `a_repeated_save_makes_one_family` | the same `POST` twice → 201, then 200 with the same body; `families` holds one row, the Audit Log one entry; the same id with another name → 409 `stale_write` and nothing changes |
| `numbers_are_unique_over_everyone` | second Family with the same card number → 422 `card_number`/`card_number_taken`; with a NIK of the first → `members.0.nik`/`nik_taken`, also when its owner's state is `died` |
| `a_family_has_one_head` | none → 422 `members`/`head_missing`; two → `head_twice`; swapping head and wife in one `PUT` → 200 |
| `each_wrong_field_is_named` | `members.1.nik`/`nik_format` (15 digits), `nik_twice`, `nik_is_card_number`, `card_number_format`, `members.0.name`/`required`, `members.0.birth_date`/`birth_date_future`, `rt_id`/`rt_unknown`, `rt_inactive`, `members.0.occupation`/`invalid` |
| `a_nik_that_differs_is_saved_and_marked` | sex female with a male NIK → 201 and `nik_mismatch: true` |
| `an_older_copy_is_refused` | `PUT` with an old `updated_at` → 409 `stale_write` |
| `a_member_moves_to_another_family` | transfer → gone from one, last in the other, both tokens move; of a head while others stay → 409 `head_must_stay`; of the only member → the emptied Family is deleted |
| `a_locked_baseline_refuses_every_change` | after `lock_baseline()`, each write operation → 409 `population_locked`; reads still answer |
| `the_audit_log_names_nobody` | create, correct a name, change a NIK, reveal, delete: no summary, object id or plain change holds a name or number; every entry has the right `resident_ids`; changing Wagiyem alone writes an entry with only her id |
| `two_people_type_the_same_card_at_once` | two concurrent creates with different ids and one card number → one 201, one 422 `card_number_taken`; `capture_logs()` holds neither number nor name |

  In `tests/region.rs`: deactivating an RT with a Family → 409 `region_unit_has_families`; deleting it → 409 `region_unit_in_use`.
- [ ] **Step 2: Write the exposure test** in `tests/population_access.rs`: with the example Family stored, call every operation of `population_operations()` with a body that finds it, as an Administrator. Responses that contain `9999991203800001` or `9999990101200001` come only from the operations in `SHOWS_NUMBERS = ["revealFamily", "revealResident"]`; an operation without a request in the test's table fails it. Later tasks add their lines.
- [ ] **Step 3: Run** `cargo test --test population_families --test population_access --test region` → FAIL.
- [ ] **Step 4: Implement.** Text is trimmed, an empty one is `null`, lengths: `birth_place`, `father_name` and `mother_name` 100, `notes` 500. Order inside a save: `begin_write`; the RT `FOR SHARE` (which holds off its deactivation); the Family `FOR UPDATE`; checks against other rows; deleted members; demoted heads before the new one, because the index on the head is checked row by row; then `updated_at`. A unique violation that slips past the checks is mapped by constraint name to the same field error. A Family's save writes one entry per changed Resident and one for the Family when its own fields changed, so that nobody's history shows another member. Changes of people use `personal`, numbers use `number`.
- [ ] **Step 5: Run** the three tests again, then `just check-api` → PASS.
- [ ] **Step 6: Commit** `feat(api): keep Families and their Residents`, `feat(api): protect an RT that Families live in`.

### Task 6: Progress per RT and the Check List

**Decisions:** D-61, D-62, D-68, D-76, D-77, D-84, D-85, D-86, D-88

**Files:**
- Create: `apps/api/migrations/0038_rt_checks.sql`, `apps/api/src/population/progress.rs`, `prints.rs`, `apps/api/src/print/layouts/check-list.typ`, `apps/api/tests/golden/check-list.txt`
- Modify: `apps/api/src/population/families.rs` (touch the RT), `print/mod.rs` (`Layout::CheckList`), `dashboard.rs`
- Test: `apps/api/tests/population_progress.rs`, `tests/population_prints.rs`, `tests/dashboard.rs`

**Interfaces:**
- Produces:

```sql
CREATE TABLE rt_checks (
    rt_id uuid PRIMARY KEY REFERENCES region_units (id) ON DELETE CASCADE,
    checked_at timestamptz NOT NULL,
    checked_by uuid NOT NULL REFERENCES users (id),
    changed_at timestamptz          -- the last change of its Families after the tick
);
```

```rust
pub struct RtProgress { pub place: Place, pub families: i64, pub residents: i64, pub missing: Missing, pub checked_at: Option<OffsetDateTime>, pub changed_since_check: bool }
/// How many lack it. The first two block the lock (D-78).
pub struct Missing { pub birth_date: i64, pub citizenship: i64, pub nik: i64, pub card_number: i64, pub marital_status: i64 }
pub struct Progress { pub rts: Vec<RtProgress>, pub families: i64, pub residents: i64 }   // every active RT, by Hamlet, RW, RT
pub async fn touch_rt(conn: &mut PgConnection, rts: &[Uuid]) -> anyhow::Result<()>;
pub async fn record_print(conn: &mut PgConnection, user: UserId, print: PrintRecord<'_>) -> anyhow::Result<()>;
pub struct PrintRecord<'a> { pub kind: &'static str, pub filter: Vec<FieldChange>, pub full_numbers: bool, pub residents: &'a [ResidentId] }
```

- `FamilyRow { id, head_name, place: Place, address, card_number_masked, members: i64, changed_since_check: bool }`, which Task 10 uses too.
- Operations: `getPopulationProgress` `GET /progress` (read); `listRtFamilies` `GET /rts/{id}/families` → `FamilyRow[]` (read); `setRtCheck` `PUT /rts/{id}/check` `{ checked: bool }` (write); `printCheckList` `POST /rts/{id}/check-list` `{ paper }` (read) → PDF `daftar-periksa-rw-001-rt-003.pdf`.
- `Dashboard.population: Option<Progress>`, for `resident.write`, while the switch is on and nothing is locked.

- [ ] **Step 1: Write the failing tests:**

| Test | Asserts |
|---|---|
| `progress_counts_what_is_missing` | the example Family plus a head with only name and sex: RT 3 has 2 Families, 3 Residents, missing birth date 1, citizenship 1, NIK 1, card number 1; RTs 1 and 2 have 0 and are listed |
| `a_change_after_the_tick_shows` | tick → `checked_at` set, `changed_since_check` false; edit, delete, transfer out and add each set it to true; ticking again clears it; an RT without Families → 409 `rt_without_families` |
| `the_check_list_holds_no_number` | golden `check-list` for the example Family and one more; the text matches no `\d{6}`; it has name, L/P, birth date, relationship, "Perbaikan" and 12 empty lines under "Belum tercatat" |
| `a_print_is_recorded` | one entry `print` on `population_print`, `object_id` `check_list`, with both Families' Residents, `full_numbers` false |
| `the_dashboard_shows_progress` | present with `resident.write`; `null` with `resident.read` alone, with the switch off, and after `lock_baseline()` |

- [ ] **Step 2: Run** the three test files → FAIL. **Implement.** The Check List is F4 portrait, one block per Family (head's name, address, members), Families by address and then head's name; a block never breaks over two pages unless it is longer than one. It ends with a line for the RT head's name, signature and date. `record_print` runs after the PDF is ready and before it is sent.
- [ ] **Step 3: Run** `just check-api` → PASS; look at the PDF once (`pdftoppm -r 60 -png`), since a golden test sees no overlap.
- [ ] **Step 4: Commit** `feat(api): show how far each RT is`, `feat(api): print an RT's Check List`.

### Task 7: Data awal and the family screen

**Decisions:** D-61, D-65, D-70, D-72, D-76, D-77, D-84

**Files:**
- Create: `apps/web/src/admin/population/{screen,family-form,member-grid,family-draft,place-picker,print-dialog,progress-table,use-lookup}.tsx` (`.ts` where there is no JSX), `apps/web/src/admin-routes/admin/kependudukan/data-awal/index.tsx`, `data-awal/rt/$rtId/index.tsx`, `data-awal/rt/$rtId/baru.tsx`, `keluarga/$id/ubah.tsx`, `apps/web/e2e/population.spec.ts`
- Modify: `apps/web/src/admin/nav.ts`, `sidebar.tsx`, `dashboard.tsx`, `apps/web/src/lib/errors.ts`, `infra/dev/stack.sh`, `apps/web/playwright.config.ts` (`population` joins `ADMIN_SPECS`), `apps/web/e2e/helpers/arrange.ts`, `justfile` (`seed-check`)
- Test: `apps/web/src/admin/nav.test.ts`, `apps/web/src/admin/population/family-draft.test.ts`, the e2e spec

**Interfaces:**
- Produces: `visibleNav(permissions, residentData, groups = NAV)`; a `NavGroup` may carry `residents: true` and is then dropped while the switch is `off`. Items now: "Data awal" (`resident.read`), "Penduduk" and "Keluarga" (Task 10). The rest stays planned.
- Produces: `PopulationScreen({ title, permission, actions, children })`: `RequirePermission`, `AdminPage`, and the badge "Data contoh" in `demo`. Every population screen uses it.
- Produces: `FamilyForm({ rt, initial, familyId, onSaved })`. `initial` is a `FormDraft`, whose fields are the strings of the form and may all be empty; `emptyDraft(rtId)`, `draftFromInput(FamilyInput)` and `inputFromDraft(draft): { input, errors }` convert. Task 9 fills one from an import.
- Produces: `forgetPopulation()`, called on signing out and when `/masuk` opens: it removes every population query from the cache and runs the clean-ups that `import-store.ts` (Task 9) and `search-store.ts` (Task 10) register, so that the next User of the same browser tab finds nothing.
- Produces: `PrintButton({ label, print })`, where `print: (paper) => Promise<Blob>`: a dialog with the paper, then a link "Buka PDF" to the blob in a new tab. A link, because a browser blocks a window opened after a wait. The blob's address is revoked when the dialog closes.
- `stack.sh` passes `PRANATA_RESIDENT_DATA`: `demo` for the main pod, `off` for `--no-init`; an environment variable of that name wins, and `seed-check` sets `demo`.

- [ ] **Step 1: Write the failing unit tests:** the group is absent with `off` and present with `demo`; `inputFromDraft` drops nothing the User typed, names each unreadable date (`members.1.birth_date`), and gives the same `id` on every call for one form; `fillFromNik(row)` fills an empty birth date and sex, and leaves a typed 1926 alone where the NIK reads as 2026.
- [ ] **Step 2: Write the failing e2e tests:**

```ts
test("types a Family of four with the keyboard, one key between two fields", async ({ page }) => {
	await page.goto(`/admin/kependudukan/data-awal/rt/${rt.id}/baru`);
	await expect(page.getByLabel("Nomor KK")).toBeFocused();
	const type = async (text: string) => {
		if (text) await page.keyboard.type(text);
		await page.keyboard.press("Tab");
	};
	for (const field of ["9999990101200001", "Jl. Melati 7", "4"]) await type(field);
	for (const row of CARD.first) for (const field of row) await type(field);
	for (const row of CARD.second) for (const field of row) await type(field);
	await expect(page.getByRole("button", { name: "Simpan, lanjut KK berikutnya" })).toBeFocused();
	await page.keyboard.press("Enter");
	await expect(page.getByText("1 KK terisi")).toBeVisible();
	await expect(page.getByLabel("Nomor KK")).toBeFocused();
	await expect(page.getByLabel("Nomor KK")).toHaveValue("");
	expect(await page.evaluate(() => ({ ...localStorage, ...sessionStorage }))).not.toContainResidentData();
});
```

  `CARD` holds what the fingers type: in `first`, a field that the NIK already filled is `""`; a list is chosen by its first letters (`"peta"` for Petani/Pekebun). `toContainResidentData` looks for any name or number of `CARD`. Further tests: a NIK of a saved Family shows "Sudah tercatat di keluarga Sutrisno, RT 003 RW 001"; the same name and birth date elsewhere warns and still saves; leaving a half-typed form asks first; a save while offline (`context.setOffline(true)`) keeps every field and works once online, making one Family; a save whose answer is lost (`page.route` lets it reach the API and aborts the reply), followed by a corrected name and a second save, ends as one Family with the corrected name; the document title holds no name; on the `--no-init` pod (`setup.spec.ts`) the menu has no "Kependudukan" and the Role screen no such group. Both new screens pass axe, and none scrolls sideways at 390 px.
- [ ] **Step 3: Build the form in the shape of the paper.** First a line with "Nomor KK", "Alamat (jalan atau rumah)" and "Jumlah anggota", which sets the number of rows. Then two grids like the card's two tables, so that Tab runs along the row being read: *Nama, NIK, L/P, Tempat lahir, Tanggal lahir, Agama, Pendidikan, Pekerjaan*, and below, with the name as the row's head, *Status perkawinan, Hubungan, Kewarganegaraan, Ayah, Ibu*. A closed section "Dapat membaca dan keterangan" follows the save button, since neither is on the card. In a new Family the first row's Hubungan is Kepala Keluarga and every Kewarganegaraan is WNI.
- [ ] **Step 4: Behaviour.** Leaving the NIK field fills an empty birth date and sex; when they differ from what is typed the row says "Tidak cocok dengan NIK" and nothing is blocked. Lists take typed letters while closed; if Base UI's `Select` does not, add `components/ui/native-select.tsx`. The lookup runs when the card number, a NIK, or a name with a birth date is complete. Every input has `autoComplete="off"`, or the browser keeps names and numbers for its suggestions. `useUnsavedGuard` guards the form, `useStaleWrite` every save: a new Family that turns out to be saved already goes on as an edit of it. Opening the edit calls `revealFamily`.
- [ ] **Step 5: Data awal.** A table per Hamlet: RT, KK, Jiwa, Belum lengkap, Diperiksa. Without an RT in the tree it leads to Wilayah instead: "Isi RW dan RT di menu Wilayah dulu". An RT's page lists its Families with "Tambah keluarga", "Cetak daftar periksa" and the tick "Sudah diperiksa ketua RT", and marks each Family changed since the tick. The dashboard shows a card "Data awal penduduk" with the RTs that are not ticked.
- [ ] **Step 6: Run** `just check-web`, then the e2e in CI → PASS.
- [ ] **Step 7: Commit** `feat(web): show how far each RT's data is`, `feat(web): type a Family from its family card`, `test(web): type a Family with the keyboard alone`.

### Task 8: Taking over Prodeskel's file

**Decisions:** D-63, D-68, D-69, D-72, D-74, D-79

**Files:**
- Create: `apps/api/src/population/import/{mod,sheet,words,judge,take,prodeskel}.rs`, `apps/api/src/http/population/import.rs`, `tools/import-fixtures/build.py`, `apps/api/tests/fixtures/import/prodeskel.xls`, `prodeskel-numbers.xls`
- Modify: `apps/api/Cargo.toml` (`calamine` 0.41.0, `strsim`)
- Test: `apps/api/tests/population_import.rs`, unit tests in `words.rs`

**Interfaces:**
- Produces two operations with `resident.write`, both `multipart/form-data` with `file` (at most 10 MB) and `choices` (JSON): `checkImport` `POST /import/check`, which writes nothing, and `takeImport` `POST /import`. Both answer:

```rust
pub struct ImportReport {
    pub layout: ImportLayout,                  // prodeskel | open_sid | siak
    pub people: u32, pub families: u32,
    pub ready: u32,                            // would be taken over; after takeImport, were
    pub already_recorded: u32,
    pub words: Vec<UnknownWord>,
    pub notes: Vec<ImportLine>,                // taken over, with something left empty or worth a look
    pub refused: Vec<RefusedFamily>,
}
/// A word nobody matched yet, once, however many rows have it.
pub struct UnknownWord { pub list: WordList, pub text: String, pub people: u32, pub suggested: Option<String> }
pub struct Choice { pub list: WordList, pub text: String, pub value: String }
pub enum WordList { Hamlet, Relationship, Religion, Education, Occupation, MaritalStatus, Citizenship }
pub struct ImportLine { pub row: u32, pub name: Option<String>, pub code: ImportCode }
pub struct RefusedFamily { pub row: u32, pub head_name: Option<String>, pub place: String, pub problems: Vec<ImportLine>, pub draft: FamilyDraft }
/// FamilyInput with every field optional and dates as the file has them.
pub struct FamilyDraft { /* … */ }
```

- Produces, for Task 12: `trait SheetLayout { fn recognises(titles: &[String], sheet: &str) -> bool; fn people(sheet: &Sheet) -> Result<Vec<RawPerson>, FileProblem>; }`. `RawPerson` holds the row's number, its place, texts and numbers as found; `judge` and `take` never know the layout.
- 422 on `file`: `file_unreadable`, `layout_unknown`, `columns_missing`, `number_stored_as_number`, `too_many_rows` (over 30,000). 413 `file_too_large`.

- [ ] **Step 1: Write `build.py`,** which needs `xlwt==1.3.0` and writes both fixtures in the format of the spec's Appendix B: BIFF, sheet `Worksheet`, `_` before both numbers, dates as `dd/mm/yyyy` text, RW and RT as numbers, all 21 columns, `Usia` wrong on purpose, `GDarah` and `Etnis / Suku` filled. Each case is a Family of its own:

| | RW/RT, Dusun | What is wrong | Expected |
|---|---|---|---|
| A | 1/3 `MAWAR` | nothing: Sutrisno, Wagiyem, two children (*Anak Kandung*, *Anak Tiri*) | ready |
| B | 1/3 `Dsn. Mawar` | one NIK of 12 digits, one of 18 | ready; `nik_digits` twice, both empty |
| C, D | 1/1 `mawar` | the same NIK in both | both ready; `nik_twice` in each, both empty |
| E | 1/1 | the wife's NIK is the card number | ready; `nik_is_card_number` |
| F | 1/2 | card number of 15 digits | ready; `card_number_digits`; still one Family of three |
| G | 1/2 | no *Kepala Keluarga* | refused `head_missing`; the draft holds its two people |
| H | 1/2 | two heads under one card number | refused `head_twice` |
| I | 1/9 | no such RT | refused `rt_unknown` |
| J | 2/1 `MELATI` | birth date one day off, another's sex wrong | ready; `nik_birth_date`, `nik_sex`; the file's values and the NIKs are kept, `nik_mismatch` true |
| K | 2/1 | birth dates `31/02/1980` and one after today | ready; `birth_date_unreadable`, `birth_date_future`; both empty |
| L | 1/1 `Melati` | the Hamlet's name does not fit the RW | ready at RW 1 RT 1; `hamlet_differs` |
| M | 2/1 | *Janda/Duda*, `Sedang SLTP/sederajat`, occupation `Pawang Hujan` | ready; `ended`, `primary`, occupation empty; the word is listed with 1 person |
| N | 2/1 | relationship `Sepupu Jauh` | refused `relationship_unknown`; ready once a choice says `relative` |
| O | 1/1 and 1/2 | one card number at two RTs | refused `two_places` |

  `prodeskel-numbers.xls` is A with the NIK column as numbers.
- [ ] **Step 2: Write the failing tests:** the whole table, for `checkImport` and `takeImport`; `checkImport` leaves every table empty; `takeImport` writes one Audit Entry `import` with the ids of everyone it created, and its log holds no name; the second file → 422 `number_stored_as_number`; a file taken over twice → `ready: 0`, `already_recorded: 10`, no new row; A typed by hand first, then the file → A counts as already recorded; a NIK of A typed into another Family first → A refused `nik_recorded`; in a Village without RWs, A lands at Hamlet Mawar RT 3 and `Dsn. Mawar` too; after `lock_baseline()` both → 409 `population_locked`; a text file named `.xls` → `file_unreadable`; an error in the middle of the take-over leaves nothing behind.
- [ ] **Step 3: Write the failing unit tests of `words.rs`.** `normalise` keeps only letters and digits in lower case. Known words, beyond every label of Task 4:

| List | Words |
|---|---|
| Relationship | *anak kandung, anak tiri, anak angkat* → `child`; *ayah, ibu, orang tua* → `parent`; *famili lain, saudara, kakak, adik, keponakan, paman, tante, sepupu, kakek, nenek* → `relative` |
| Marital status | *janda/duda, janda, duda* → `ended` |
| Citizenship | *warga negara indonesia* → `wni`; *warga negara asing* → `wna` |
| Religion | *katholik* → `catholic`; *budha* → `buddhist`; *konghucu, konghuchu, kong hu cu* → `confucian`; *kepercayaan kepada tuhan yme* → `belief` |
| Education | *Tamat* X → X; *Sedang* X and *Tidak tamat* X → the level finished before X: SD → `primary_unfinished`, SLTP → `primary`, SLTA → `junior`, D-1 to D-4 and S-1 → `senior`, S-2 → `bachelor`, S-3 → `master`. *Tidak pernah sekolah, belum sekolah, belum masuk TK/kelompok bermain, sedang TK/kelompok bermain* → `none` |
| Occupation | *petani* 9; *buruh tani* 20; *pegawai negeri sipil* 5; *tni* 6; *polri* 7; *pelajar* 3; *ibu rumah tangga* 2; *belum bekerja, tidak bekerja* 1; *karyawan perusahaan swasta* 15; *pensiunan, purnawirawan* 4; *guru swasta* 65; *bidan swasta* 73; *perawat swasta* 74 |

  Only the words in the spec's Appendix B were seen in a file; the others are what Prodeskel is expected to hold. A wrong expectation shows up as an unknown word, never as wrong data. Hamlets are compared without the Village's own term, *dusun*, *dsn* or *dn* in front; a name within two edits of exactly one Hamlet is `suggested`, not taken.
- [ ] **Step 4: Run** `cargo test --test population_import` → FAIL. **Implement.**
  - `sheet.rs` reads the bytes with `calamine::open_workbook_auto_from_rs`; columns are found by title, in any order. Any `Int` or `Float` cell under NIK or Kode Keluarga refuses the file.
  - Rows belong together by `Kode Keluarga` as written; without one, by neighbouring rows with the same `Nama Kepala Keluarga`, RW and RT.
  - Place: with RWs, RW and RT; without, Hamlet and RT.
  - Already recorded: its card number is; or all its usable NIKs are, in one Family; or it has no usable number at all and the RT already has a head with the same name and birth date.
  - `take.rs` runs in one transaction: `begin_write`, `LOCK TABLE families, residents IN SHARE ROW EXCLUSIVE MODE`, judge again, insert with `unnest`, `touch_rt`, one Audit Entry. It never trusts what the check said.
  - Neither endpoint logs a cell or keeps the file.
- [ ] **Step 5: Run** the tests again, add both operations to the tables of `population_access.rs` (their answer to a file may repeat the numbers of that file, and nothing from the database), then `just check-api` → PASS.
- [ ] **Step 6: Commit** `feat(api): check a Prodeskel file before it is taken over`, `feat(api): take Families over from a file`.

### Task 9: The import screen

**Decisions:** D-68, D-70, D-76, D-79

**Files:**
- Create: `apps/web/src/admin/population/{import-screen,import-words,import-report}.tsx`, `apps/web/src/admin/population/import-store.ts`, `apps/web/src/admin-routes/admin/kependudukan/data-awal/impor.tsx`, `apps/web/src/lib/import-labels.ts`
- Modify: `data-awal/index.tsx` ("Impor dari berkas"), `data-awal/rt/$rtId/baru.tsx`
- Test: `apps/web/src/lib/import-labels.test.ts`, `apps/web/e2e/population-import.spec.ts`

**Interfaces:**
- Consumes: `checkImport`, `takeImport`, `FamilyForm`, `FormDraft`, `forgetPopulation`.
- Produces: `draftFromImport(draft: FamilyDraft): FormDraft` in `family-draft.ts`; a date the API could not read stays as the file has it, for the User to correct.
- Produces: `import-store.ts`, a module variable with the chosen `File`, the choices and the last report, so that they survive going to a refused Family and back, and a reload forgets them. Nothing goes to the browser's storage.

- [ ] **Step 1: Write the failing tests.** Every `ImportCode` in the contract has a sentence in `import-labels.ts` (compare with the generated enum). e2e with `prodeskel.xls`: choose the file → "Siap diambil" 10, "Perlu diketik" 5, with the reason of each; choose *Famili Lain* for `Sepupu Jauh` → 11 and 4; "Ambil" asks once and then shows what was taken over; "Ketik" on case G opens the family form with two people filled in, naming a head and saving takes it off the list; the same file again → nothing is ready. Both passes hold with axe, and the browser's storage is empty.
- [ ] **Step 2: Build three steps on one screen.** *Pilih berkas* names the three sources and how to download Prodeskel's, and says "Jangan buka lalu simpan ulang di Excel: digit terakhir NIK bisa hilang". *Cocokkan* shows each unknown word with the number of people and a list, the suggestion chosen beforehand, and checks again with "Periksa lagi". *Hasil* shows the counts, the notes grouped by reason, and the refused Families with "Ketik". For `rt_unknown` it groups them by place and links to Wilayah.
- [ ] **Step 3: Run** `just check-web` and the e2e in CI → PASS.
- [ ] **Step 4: Commit** `feat(web): fill the village from a file`.

### Task 10: Finding people and Families

**Decisions:** D-61, D-68, D-70, D-73, D-75

**Files:**
- Create: `apps/api/src/population/search.rs`, `apps/web/src/admin/population/{filters,people-list,family-list,resident-page,family-page,transfer-dialog,reveal}.tsx`, `apps/web/src/admin/population/search-store.ts`, routes `kependudukan/penduduk/index.tsx`, `penduduk/$id.tsx`, `keluarga/index.tsx`, `keluarga/$id/index.tsx`
- Modify: `apps/api/src/http/population/{families,residents}.rs`, `apps/web/src/admin/nav.ts`
- Test: `apps/api/tests/population_search.rs`, `apps/web/e2e/population.spec.ts`

**Interfaces:**
- Produces: `searchResidents` `POST /residents/search` and `searchFamilies` `POST /families/search`, both `resident.read`:

```rust
#[derive(Default)] #[serde(default, deny_unknown_fields)]
pub struct ResidentFilter {
    pub text: Option<String>, pub hamlet_id: Option<Uuid>, pub rw_id: Option<Uuid>, pub rt_id: Option<Uuid>,
    pub sex: Option<Sex>, pub age_from: Option<i16>, pub age_to: Option<i16>, pub religion: Option<Religion>,
    pub education: Option<Education>, pub occupation: Option<i16>, pub marital_status: Option<MaritalStatus>,
    pub citizenship: Option<Citizenship>, pub relationship: Option<Relationship>,
    pub state: Option<ResidentState>,          // absent: active
    pub nik: Option<NikState>,                 // missing | mismatch
}
pub struct ResidentPage { pub total: i64, pub residents: Vec<ResidentRow> }     // 50 a page, `page` from 1 beside the filter
pub struct ResidentRow { pub id, pub name, pub sex, pub birth_date, pub age, pub relationship, pub nik_masked, pub nik_mismatch, pub state, pub family: FamilyRef }
pub async fn matching(conn: &mut PgConnection, filter: &ResidentFilter, today: Date) -> anyhow::Result<Vec<ResidentId>>;   // Task 11 prints it
```

  `searchFamilies` answers `{ total, families: FamilyRow[] }`. Its filter: `text` (head's or a member's name, or a card number), the three places, `card_number_missing`, `changed_since_check`.

- [ ] **Step 1: Write the failing tests:** "sutrsno" and "SUTRISNO" find Sutrisno; the full NIK finds its owner and the full card number the whole Family; 15 digits, or the first 6, find nobody; a text of `%` or `_` is a letter, not a pattern; each filter alone, and three together; age is counted on the Village's today, so someone born 2008-11-26 is 17 on 2026-11-25 and 18 a day later; `nik: mismatch` finds the person of Task 5; the reply is masked. With 6,000 Residents inserted by SQL, the plan of a name search uses `residents_name_trgm` (`EXPLAIN`); time is measured in Task 13.
- [ ] **Step 2: Run** `cargo test --test population_search` → FAIL. **Implement** with `word_similarity` on `pranata_unaccent(lower(name))`, best match first, then name. A text of 16 digits is compared with both numbers and never with names.
- [ ] **Step 3: Build the screens** with `DataTable`, which a phone shows as a list. "Penduduk": the search box, filters behind "Saring", the total. A person's page: their fields, the Family, "Tampilkan nomor", "Pindahkan ke keluarga lain" (`transferResident`), "Ubah" (the Family's form). "Keluarga": the same shape; a Family's page starts every change and holds "Hapus keluarga" with a confirmation. After the lock (`status.locked`) no change is offered. Search text and filters live in `search-store.ts`, a module variable, so that going back keeps them and an address or the browser's storage never sees them. Without `resident.sensitive`, "Tampilkan nomor" is not offered.
- [ ] **Step 4: e2e:** find by part of a name, open, reveal, go back to the same results; the address holds no typed text; every item of the menu opens and passes axe (`admin-menu.spec.ts` covers it).
- [ ] **Step 5: Run** `just check-api` and `just check-web` → PASS.
- [ ] **Step 6: Commit** `feat(api): find people and Families`, `feat(web): add Penduduk and Keluarga`.

### Task 11: Lists from a filter, and one person's own data

**Decisions:** D-62, D-68, D-70, D-85, D-86, D-88, D-94

**Files:**
- Create: `apps/api/src/population/history.rs`, `apps/api/src/print/layouts/resident-list.typ`, `resident-record.typ`, `apps/api/tests/golden/resident-list.txt`, `resident-list-numbers.txt`, `resident-record.txt`
- Modify: `apps/api/src/population/prints.rs`, `http/population/residents.rs`, `apps/web/src/admin/population/{people-list,resident-page}.tsx`
- Test: `apps/api/tests/population_prints.rs`

**Interfaces:**
- Consumes: `matching`, `Print`, `record_print`, `PrintButton`.
- Produces: `printResidents` `POST /residents/print` `{ filter, title, with_numbers, paper }`: `resident.read`, and with numbers also `resident.sensitive` and Sudo Mode → `daftar-penduduk.pdf`. `printResidentRecord` `POST /residents/{id}/print` `{ paper }`: `resident.sensitive` and Sudo Mode → `data-warga.pdf`.
- Produces: `history::of(db, ResidentId) -> Vec<HistoryLine>`, `HistoryLine { at, what: String, role: Option<String> }`, from `audit_entries` where `resident_ids` holds the person, oldest first. R2-C adds events and moves.

- [ ] **Step 1: Write the failing tests:**

| Test | Asserts |
|---|---|
| `a_filtered_list_prints_with_its_title` | golden `resident-list`: title "Balita Dusun Mawar", columns No, Nama, L/P, Tanggal lahir, Umur, Hubungan, Alamat, RT/RW, Dusun; the filter in words under the title; no 16 digits |
| `a_list_with_numbers_needs_more` | without `resident.sensitive` → 403 `permission_denied`; with it, outside Sudo Mode → 403 `sudo_required`; inside → golden with NIK and card number |
| `the_print_records_its_filter_and_people` | `object_id` `resident_list`; the filter's fields, a search text only as "used"; `full_numbers`; exactly the ids on paper |
| `one_person_gets_their_own_data` | golden `resident-record`: every field of D-63 with full numbers, address and relationship, and no name of another member except in the father's and mother's fields |
| `three_users_all_appear` | a change, a reveal and a print by three Users with three Roles: three lines with date, time and Role, no User's name |
| `an_empty_result_is_not_printed` | 422 `filter`/`nobody_matches` |

- [ ] **Step 2: Run** `cargo test --test population_prints` → FAIL. **Implement.** A title is 1 to 80 characters, "Daftar Penduduk" when empty, and is not recorded, since it may name someone. History words: *Dicatat, Diimpor dari berkas, Diubah: <field names>, Nomor ditampilkan, Dicetak: <print>*. The person's print is itself recorded, after it is made, so it does not list itself.
- [ ] **Step 3: Web:** "Cetak daftar" on Penduduk with the title, the paper and "Sertakan NIK dan nomor KK" (only with the Permission, through `useSudo`); "Cetak data dan riwayat" on a person's page, with one sentence: "Untuk warga yang meminta datanya sendiri. Periksa dulu identitas peminta."
- [ ] **Step 4: Add** `printResidents` with numbers and `printResidentRecord` to `SHOWS_NUMBERS`, read from the PDF's text. Run `just check-api` and `just check-web` → PASS. Look at each PDF once.
- [ ] **Step 5: Commit** `feat(api): print a list of Residents`, `feat(api): print what a Resident may ask for`, `feat(web): print from Penduduk`.

### Task 12: OpenSID's and SIAK's files

**Decisions:** D-74, D-79

The first village does not need this task. It is last among the features, so it can move to its own release without touching the others.

**Files:**
- Create: `apps/api/src/population/import/opensid.rs`, `siak.rs`, `apps/api/tests/fixtures/import/opensid.xlsx`, `siak.xls`
- Modify: `tools/import-fixtures/build.py` (`openpyxl==3.1.5`), `import/sheet.rs`
- Test: `apps/api/tests/population_import.rs`

**Interfaces:**
- Consumes: `SheetLayout` of Task 8. Produces: two more implementations, chosen by their titles.

- [ ] **Step 1: Write the failing tests** from the spec's Appendix B:

| File | Case | Expected |
|---|---|---|
| OpenSID | keys in another order; coded columns once as a number, once as a label | the same two Families; father's and mother's names are kept |
| OpenSID | a row whose `status_dasar` is 2 or `MATI` | skipped, note `not_living_here` |
| OpenSID | `###` in column B | nothing below it is read |
| OpenSID | `nik` stored as a number | 422 `number_stored_as_number` |
| SIAK | RW and RT without leading zeros, no Hamlet | placed by RW; everyone `wni`, one note `citizenship_assumed` for the file |
| SIAK, Village without RWs | no choice for the Hamlet | every Family refused `hamlet_needed`, one `UnknownWord` in list `Hamlet` with the empty text; with that choice they are ready |
| SIAK | titles of the columns about officers | their values are in no reply |

- [ ] **Step 2: Run** `cargo test --test population_import` → FAIL. **Implement.** OpenSID's numbers are Dukcapil's, so `number()` of Task 4 reads them; its own extra codes: citizenship 3 (*dua kewarganegaraan*) is an unknown word. Titles are read without regard to capitals.
- [ ] **Step 3: Run** the tests again → PASS.
- [ ] **Step 4: Commit** `feat(api): read OpenSID's and SIAK's files`.

### Task 13: Demo residents, rollback and the small server

**Decisions:** D-65, D-71, D-75, D-87, D-90

**Files:**
- Create: `apps/web/seed/residents.ts`, `load/residents.sql`, `load/residents.ts`, `load/residents.sh`
- Modify: `apps/web/seed/demo/run.ts`, `apps/web/seed/demo/content.ts`, `apps/web/e2e/seed/run.ts`, `site-seed.ts`, `apps/web/e2e/demo-seed.spec.ts`, `compat.spec.ts`, `justfile` (`perf`)
- Test: `apps/web/seed/residents.test.ts`, the e2e specs above

**Interfaces:**
- Produces: `demoFamilies(rts: string[], count: number): FamilyInput[]`, the same for the same input: invented names from two short lists, numbers that start with `99`, NIKs that fit birth date and sex, ages from 0 to 90, and on purpose a few without a NIK, without a card number and with a NIK that does not fit.

- [ ] **Step 1: Write the failing tests:** every number of 200 generated Families is unique, starts with `99` and passes `readNik`; each has one head. `demo-seed.spec.ts`: Data awal shows 60 Families, one RT is ticked, "Data contoh" is on the screen. `compat.spec.ts`: a User whose Role holds `resident.write`, created by the e2e seed, signs in to the previous release, and `/api/auth/me` answers 200.
- [ ] **Step 2: Implement the seeds** through the API. The demo seed reads `SessionInfo.resident_data` after signing in and before it writes: `real` → exit 1, "the demo seed never writes invented residents into a real village"; `off` → the website only, and it says so. The e2e seed adds one RW with two RTs under Cempaka and six Families; the public specs read their Region figures from `SEED`, so change them there.
- [ ] **Step 3: Measure the small server.** `load/residents.sql` inserts 1,500 Families with 6,000 Residents, 2,000 of them in one Hamlet, with numbers that start with `9998`, which no seed uses. `load/residents.sh`, run by `just perf` after Lighthouse, loads it into the pod (2 CPUs, 2 GiB) and runs `residents.ts`, which signs in and sends 50 searches each by part of a name, with a typo, by full NIK and with three filters, then prints the list of that Hamlet and of the whole Village. It reads `VmRSS` of the API before and `VmHWM` after from `/proc/<pid>/status` (`podman inspect` gives the pid). It fails when p95 of the searches is 300 ms or more, a print takes more than 20 s, or the prints add more than 300 MB.
- [ ] **Step 4: Run** in CI: `just e2e`, `just seed-check`, `just compat`, `just perf` → PASS, and paste the three measured values into the pull request.
- [ ] **Step 5: Commit** `feat(web): seed invented residents`, `test(web): keep a Role with population Permissions working after a rollback`, `ci: measure search and prints with 6,000 residents`.

### Task 14: The guide and the exit

**Decisions:** D-65, D-66, D-70, D-79

**Files:**
- Modify: `infra/README.md`, `README.md`, `docs/release.md`, `infra/inventory.example.yml`, `infra/test/vm.sh`

- [ ] **Step 1: The machine test** (`encrypted`, which already runs with `demo`): `GET /api/admin/population/status` without a sign-in answers 401 and not 403 `resident_data_disabled`, which proves that the switch reaches the API; on `plain`, a signed-in Administrator gets `resident_data_disabled`.
- [ ] **Step 2: `infra/README.md`:** remove every sentence that says this release stores no residents yet. "Before the first real resident" gains: a village that is on `demo` starts over on an empty Installation, because the two never mix; who gets which of the three Permissions; that a User with one of them signs in again every 12 hours. New section "Fill the village from Prodeskel": download the XLS of family members, do not open and save it in Excel, import it, delete it from the computer afterwards, then print a Check List per RT. "Troubleshooting" gets `resident_data_mode_mismatch`.
- [ ] **Step 3: `README.md`:** the local walkthrough gets the menu "Kependudukan", with `demo` from `infra/dev/env.sh` and the synthetic file of Task 8.
- [ ] **Step 4: Add "R2-B checklist" to `docs/release.md`:** the items of the R2-A checklist are done; staging runs with `demo` and was filled once by the import of `prodeskel.xls` and once by typing five Families, and the minutes per Family are written down; `just deploy staging` and `just rollback staging` work, and a User with `resident.write` can sign in after the rollback; one RT's Check List was printed on F4 paper and is readable; the guide's list "Before the first real resident" is complete for the first village before its `real` switch is turned on; the maintainer imports the real file there, and only there.
- [ ] **Step 5: Run** `just check-trace`, `just check-village-data`, `just check-infra` → PASS.
- [ ] **Step 6: Commit** `docs(infra): explain how a village's residents get in`, `docs(release): add the R2-B checklist`.

---

## Calls made in this plan

The spec leaves these open. Correct them before execution if they are wrong.

- **A wrong number from a file is left empty, not repaired,** and the Family is still taken over. A missing NIK never blocks (D-78), can be searched for, and is counted per RT.
- **A Family the file gets wrong opens in the family screen with what the file holds,** so that a missing head costs one choice and not a whole family card.
- **"Janda/Duda" is kept as a value of its own** until staff know which of the two it is. Guessing would put a wrong status in a letter; dropping it would lose what B.1 needs.
- **All three layouts are in this plan,** as D-79 says, but Prodeskel comes first and the other two stand alone in Task 12.
- **`demo` and `real` refuse each other both ways.** The spec asks for one direction only. The other keeps a real village's backup off a demo server that may be abroad.
- **The 12-hour sign-in holds only where the switch is on,** because the Administrator has every Permission and would otherwise lose "Ingat saya" on every website-only Installation.
- **The client chooses a new Family's id.** It makes a repeated save harmless, which matters where the line drops.
- **"Pindahkan ke keluarga lain" before the lock** is a plain correction without a date. R2-C adds the dated split and join.
- **The Role in a person's history is the one the User holds today.** The Audit Log does not store the Role of that day.
- **WNI and Kepala Keluarga are filled in beforehand** in a new Family, since they are right almost every time.
- **No page "Cetak buku dan daftar" yet.** Until the books of R2-C exist, each print starts where its data is.
