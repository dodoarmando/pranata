# R2-C Events and Books Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Status:** approved by the maintainer on 2026-12-27, with the default answer to each of the "Questions for the maintainer" at the end.

**Goal:** Staff lock the checked data as the Baseline, record births, deaths, arrivals, departures and moves on their dates, and print a Monthly Recap that always adds up, is signed from a stored PDF, and never changes once it is Sent.

**Architecture:** One table of dated changes (`population_changes`) holds Population Events, Internal Moves, splits and joins with what they changed, so that each can be voided. The recap is a pure function without a database: it replays the changes over the people of the last stored month, and it is the only place that knows the rules of D-81. Closing a month stores its figures, its people and its PDFs; the next month starts from those people. The prints of R2-B's engine gain the four books, and the admin gets Peristiwa, Rekap bulanan, Penduduk sementara and Cetak buku dan daftar.

**Tech Stack:** Rust (axum, SQLx, PostgreSQL 19), Typst as in R2-B, proptest 1.12.0 (new, dev only), TypeScript (Bun, TanStack Router and Query, Base UI), Playwright.

**Spec:** `docs/superpowers/specs/2026-12-25-pranata-r2-population-design.md`, decisions D-61, D-62, D-68 to D-73, D-78, D-80 to D-84, D-86 to D-92 and D-94, and Appendix A. Also read `CONTEXT.md` (section Population), ADR 0012, the R2-B plan and "Carry-over to R2-C" in `docs/superpowers/plans/2026-11-24-r0-walking-skeleton.md`.

## Global Constraints

- The constraints of the R2-B plan still hold: UI copy in Indonesian and everything else in English; the terms of `CONTEXT.md`; atomic Conventional Commits with `git commit -s`; clippy pedantic; `unsafe_code = "forbid"`; SQLx macros with committed `.sqlx/`; no raw form controls outside `components/ui`; `just gen` with every change of the contract; `Cache-Control: no-store` on every population endpoint; no name or number in an address, a title, a log line, an audit summary or a file name; nothing about a resident in the browser's storage.
- **No real resident, ever.** Names are invented, every NIK and family card number starts with `99`, and no figure of a real village is written down. Blood type and ethnicity are not stored (D-63).
- Migrations only expand (D-50). Release 0.11.0 must keep running on this schema: no new value in `residents.state`, no new word in a list of the family card (D-74), no column that 0.11.0's inserts would have to fill.
- "Today" is the Village's date from `state.clock`, never the database's.
- Lock order in every transaction: `population_state`, RTs, Families by id, numbers, Residents by id. After the lock every counted write holds the `population_state` row `FOR UPDATE`, so counted writes, closing and the undo of the lock run one at a time.
- Every new population operation is entered in the tables `REQUIRED` and `SHOWS_NUMBERS` and in `request()` of `tests/population_access.rs`. Undoing the lock, locking and Sent need `resident.write` and Sudo Mode; every other write needs `resident.write`; reading needs `resident.read`; B.1 and B.4 need `resident.sensitive` and Sudo Mode.
- New e2e specs reuse a stored session: the suite already uses 19 of the 20 sign-ins that the limit allows in one burst.
- The cloud container has PostgreSQL and Rust but no Podman: `just e2e`, `just perf`, `just compat`, `just seed-check` and the infra tests are proven in the CI of the pull request.

## Review Focus

1. **A save on a bad line.** The answer to "Simpan" for a birth or an arrival is lost and the User presses it again. There is one child, and one person in the recap. Task 3.
2. **A death told weeks late,** after its month was Sent and after the Family moved to another Hamlet in between. It counts in the first open month, in the Hamlet where the Family is counted then, with the real date in the notes. Task 2.
3. **Two people at once:** one closes the month while another records a death in it. The death is either in the stored month or in the next one, never lost and never in both. Task 7.
4. **The last member of a Family dies or leaves, and one of them comes back** with the same family card number. The old Family is used again; nobody is refused over a number that is already taken by themselves. Task 3.
5. **The turn of the year and the end of a short month:** December closes into January, and an event on 28 February or at 00:30 Village time falls in the right month. Tasks 2 and 7.

---

## How changes are stored and counted

This settles what section 9 of the spec leaves to the builder. A throwaway model of these rules was run while this plan was written: 3,000 random sequences of 60 steps each (births, deaths, returns, moves, splits, joins, corrections, voids, closings, reopenings, sendings, late dates), checked after every step. Every row balanced, every month opened where the last one closed, and the newest closing equalled the people who were there. Task 2 writes the real one test-first and does not copy it.

1. **Each change is one row** with its date, its place in a running order `seq`, and what each person and Family was before and after.
2. **The book** is the list of people of the last stored month: Resident, Family, Hamlet, sex, citizenship. The Baseline is stored as the month before the first recap month.
3. **First open month (FO)** is the month after the last stored one. A change counts in the later of the month of its date and FO. When a month is closed, the changes it counted are stamped with it (`counted_in`).
4. **Within a month changes are replayed by `seq`,** whatever their dates.
5. **A person's Hamlet is that of their Family at that point of the replay.** So a birth that is typed late and dated before the Family's move still adds up.
6. **A void of a change that no stored month counted** makes it invisible. **A void of a counted one** is the opposite movement in FO, with a `seq` and a stamp of its own.
7. **A correction of sex or citizenship** is a movement only for someone whose value in the book differs from the value now. It counts in the later of FO and the month in which it was made, after that month's other changes, if the person is still there. Everyone who enters in an open month enters with today's values.
8. **Families** are counted as Families with someone in them. Members are people minus Families.
9. **Reopening** deletes the month's stored rows and clears its stamps. Nothing else remembers that it was closed.

## The columns, compared with the annex

While this plan was written, Appendix A of the spec was compared with a copy of the annex, a Word file on the website of another village (<https://srimulyo.bantulkab.go.id/assets/files/dokumen/Permen%20No.47%20TH%202016_Lampiran.doc>). The number, order and meaning of the columns of B.1 to B.4 agree. The official scan on peraturan.go.id could not be reached, so the release checklist (Task 15) still compares with that one. What the copy adds:

- **Groups above the headings.** B.1: *Tempat & tanggal lahir* over 5 and 6. B.2: the same over 3 and 4, *Penambahan* over 7 and 8, *Pengurangan* over 9 to 12. B.3: *Jumlah penduduk awal bulan* over 3 to 9, *Tambahan bulan ini* over 10 to 17, *Pengurangan bulan ini* over 18 to 25, *Jml penduduk akhir bulan* over 26 to 32. B.4: *Jenis kelamin* over 3 and 4, *Kewarganegaraan* over 8 and 9.
- **A slip in B.3:** the heading of column 32 says "(31+32)". The books print "(30+31)", which is what the instructions of the annex say.
- **B.2** is numbered in the order of the changes. **B.4** prints "-" for someone without an occupation; column 8 holds WNI for an Indonesian, column 9 the country of origin of a foreigner.
- **Every signature block** has the place and date above "Sekretaris Desa".

## File structure

```
apps/api/
  migrations/0040_baseline.sql            lock columns, stored months, delete guards, audit Role (Task 1)
  migrations/0041_population_changes.sql  (Task 3)
  migrations/0042_recap_prints.sql        (Task 7)
  migrations/0043_temporary_stays.sql     (Task 9)
  src/population/
    baseline.rs        what blocks the lock, the lock, its undo (Task 1)
    recap/mod.rs       types and the pure function (Task 2)
    recap/notes.rs     the notes column in words (Task 2)
    recap/facts.rs     reads what the pure function needs (Task 3)
    changes/mod.rs     types, listing, the shared write (Task 3)
    changes/{birth,death,arrival,departure}.rs   (Task 3)
    changes/{moves,regroup}.rs                   (Task 4)
    changes/void.rs                              (Task 5)
    months.rs          view, close, reopen, send (Tasks 6, 7)
    figures.rs         public figures (Task 1)
    books/{mod,columns,signers}.rs               (Tasks 6, 8, 9)
    stays.rs           (Task 9)
  src/print/layouts/{recap,mutations,register,stays}.typ
  src/http/population/{baseline,changes,months,books,stays}.rs
  tests/population_{baseline,events,moves,voids,months,recap_random,books,stays}.rs
apps/web/src/
  admin/population/{lock-panel,event-*,move-dialog,regroup-form,void-dialog,months-*,stay-*,books-page}.tsx
  admin-routes/admin/kependudukan/{peristiwa,rekap,sementara,cetak}/
```

## Carry-over and open minors

| Item | Here |
|---|---|
| Lock with insert-or-update on `population_state` | Task 1. Checked in the code: `begin_write` creates the row with the first write, so a bare `UPDATE` before it changes nothing |
| `transferResident` does not check the RT of the joined Family | Task 1 adds the check there; Tasks 3 to 5 use it wherever someone enters or returns. Checked in the code: `transfer` never calls `check_rt` for the joined Family |
| A word added to a card list reads as unknown in 0.11.0 | No word is added; a test pins the lists (Task 1) |
| Dated splits and joins replace "Pindahkan ke keluarga lain" | Tasks 4 and 12 |
| An RT that any Family ever used is never deleted after the lock | Tasks 1 and 4 |
| The Role in a history is today's Role | Task 1 stores the Role with each Audit Entry from now on; older entries still show today's Role |
| Typst's warnings are dropped in release builds | Task 6 logs their number, never their text |
| "Simpan perubahan saya" replaces a person another User added | Gone after the lock, when saving can no longer add or remove anyone (Task 4). Before the lock it stays as it is |
| Two dates or phone numbers count as 16 digits | Stays deferred: it refuses too much, never too little |
| A lost answer of a take-over; an empty sheet before a filled one | Stay deferred: import ends with the lock and no task here touches it |
| The cookie of a sign-in from before the switch | Stays deferred: the server ends that Session after 12 hours anyway |
| An audit change of a number has no mark of its own | Stays deferred: readable and tested today |
| From the review of PR 156: the import report does not name the place of a head who is already recorded; the message for a number in a print title speaks of a column | Stay deferred: wording only |

---

### Task 1: Locking the Baseline

**Decisions:** D-71, D-72, D-78, D-89, D-92, D-94

**Files:**
- Create: `apps/api/migrations/0040_baseline.sql`, `src/population/baseline.rs`, `src/population/figures.rs`, `src/http/population/baseline.rs`
- Modify: `src/population/state.rs`, `families/save.rs`, `families/check.rs`, `history.rs`, `src/village/region.rs`, `src/audit.rs`, `src/http/auth.rs`, `tests/population_harness/mod.rs`, `tests/population_access.rs`
- Test: `tests/population_baseline.rs`, `tests/region.rs`, `tests/audit.rs`

**Interfaces:**
- Produces, in the migration:
  - `population_state` + `first_month date` (first of a month), `locked_by uuid`, `first_change_at timestamptz`.
  - `recap_months (month date PRIMARY KEY, state text CHECK (state IN ('baseline','closed','sent')), recap jsonb, figures jsonb, stored_at, stored_by, sent_on date, sent_note text, sent_at, sent_by)`.
  - `recap_people (month REFERENCES recap_months, resident_id, family_id, hamlet_id, sex, citizenship, PRIMARY KEY (month, resident_id))`.
  - `audit_entries.actor_role text NULL`.
  - Triggers: while `locked_at` is set, `DELETE` on `families` and `residents` fails; `UPDATE` and `DELETE` of a `sent` month and of its people always fail; those of the `baseline` month fail while `locked_at` is set. `TRUNCATE` is revoked on all of them.
- Produces:

```rust
// state.rs. `begin_write` stays for what only happens before the lock.
/// Counted changes, closing, sending, the undo: the row FOR UPDATE. 409 `population_not_locked`.
pub async fn begin_locked(conn: &mut PgConnection, mode: Mode) -> Result<LockedState, ApiError>;
/// Corrections and Temporary Stays, before and after the lock.
pub async fn begin_any(conn: &mut PgConnection, mode: Mode) -> Result<Option<LockedState>, ApiError>;
pub struct LockedState { pub first_month: Date, pub first_change_at: Option<OffsetDateTime> }
/// Sets `first_change_at` once. Called by every dated change and by a corrected sex or citizenship.
pub async fn mark_changed(conn: &mut PgConnection, now: OffsetDateTime) -> Result<(), ApiError>;

// baseline.rs
pub struct LockCheck {
    pub blocking: Vec<LockProblem>, pub warnings: Vec<LockProblem>,
    pub people: i64, pub families: i64, pub first_months: [Date; 2],
}
pub struct LockProblem { pub kind: LockProblemKind, pub place: Place, pub family: Option<FamilyRef>, pub count: i64 }
pub enum LockProblemKind { NobodyRecorded, RtNotChecked, NoHead, BirthDateMissing, CitizenshipMissing, ChangedSinceCheck, NikMissing }
pub struct LockInput { pub first_month: Date }
pub async fn check(db: &PgPool, today: Date) -> Result<LockCheck, ApiError>;
pub async fn lock(db: &PgPool, actor: UserId, mode: Mode, input: LockInput, now: OffsetDateTime, today: Date) -> Result<(), ApiError>;
pub async fn undo(db: &PgPool, actor: UserId, mode: Mode, now: OffsetDateTime) -> Result<(), ApiError>;

// population/mod.rs: one person as a stored month counts them (recap_people).
pub struct Counted { pub family: FamilyId, pub hamlet: Uuid, pub sex: Sex, pub citizenship: Citizenship }

// figures.rs: raw counts; R2-D folds and shows them.
pub struct Figures { pub as_of: Date, pub people: i64, pub families: i64, pub male: i64, pub female: i64,
    pub hamlets: Vec<HamletFigure>, pub ages: [i64; 5], pub education: BTreeMap<String, i64>, pub occupation: BTreeMap<String, i64> }
pub async fn figures(conn: &mut PgConnection, people: &BTreeMap<ResidentId, Counted>, as_of: Date) -> anyhow::Result<Figures>;
```

- Operations: `getLockCheck` (GET `/baseline/check`), `lockBaseline` (POST `/baseline`), `undoLock` (POST `/baseline/undo`). `PopulationStatus` gains `first_month` and `can_undo`; `SessionInfo` gains `population_locked: bool`.

- [ ] **Step 1: Write the failing tests** in `tests/population_baseline.rs`:

| Test | Asserts |
|---|---|
| `the_lock_waits_for_what_is_missing` | one case per blocking kind (unticked RT with a Family, no head by SQL, no birth date, no citizenship, nobody recorded): 409 `baseline_not_ready`, and `getLockCheck` names the place and the Family |
| `a_missing_nik_or_a_change_after_the_tick_only_warns` | both are in `warnings`; the lock answers 204 |
| `the_first_month_is_this_one_or_the_next` | last month and the month after next: 422 `first_month_invalid`; in December the next one is January of the next year |
| `locking_needs_sudo` | 403 of `require_sudo` after 11 minutes; the same for the undo |
| `the_baseline_is_what_was_there` | `recap_people` holds each active Resident once with Hamlet, sex, citizenship; the stored figures count the same people |
| `locking_waits_for_a_running_write`, also on a database without the row | a write in progress is part of the Baseline |
| `the_undo_leaves_nothing` | no stored month; the Family can be edited and deleted; locking again works |
| `the_undo_ends_with_the_first_change` | after `mark_changed`: 409 `baseline_in_use`; `can_undo` is false |
| `nothing_is_deleted_after_the_lock` | as `pranata_app`, `DELETE` on `families`, `residents`, `recap_months`, `recap_people` fails; so does `UPDATE` of the stored Baseline |
| `the_card_lists_did_not_change` | the codes of every list equal a list written in the test |

  In `tests/population_families.rs`: a transfer into a Family whose RT was made inactive by SQL answers 422 `rt_inactive`. In `tests/audit.rs`: an entry keeps the Role's name after the User gets another Role, and the history of D-94 shows the old one.
- [ ] **Step 2: Run** `cargo test --test population_baseline` → FAIL, the operations do not exist.
- [ ] **Step 3: Write the migration and implement.** `lock` does `INSERT … ON CONFLICT (id) DO UPDATE SET id = population_state.id RETURNING …`, which waits for running writes, runs `check` again inside the transaction and only then writes. `undo` clears the lock columns first, so that the triggers allow the Baseline's rows to go. `region::delete` answers `region_unit_in_use` for an RT that any Family is at; Task 4 adds the ones they left. `audit::record` reads the Role's name itself, so no caller changes.
- [ ] **Step 4: Make the access tests fit a locked database:** `full_numbers_come_only_from_a_reveal` clears the lock by SQL before it deletes its fixtures, and `request()` locks the Baseline first for operations that need it.
- [ ] **Step 5: Run** `cargo test --test population_baseline --test population_access --test population_families --test region --test audit` → PASS; `just gen`.
- [ ] **Step 6: Commit** `feat(api): lock the initial data as the Baseline`, `feat(api): keep the Role of the User in the Audit Log`.

### Task 2: The recap as a pure function

**Decisions:** D-81, D-91

**Files:**
- Create: `src/population/recap/mod.rs`, `src/population/recap/notes.rs`, `src/population/recap/random.rs` (test only)
- Modify: `apps/api/Cargo.toml` (`proptest = "1.12.0"`, dev; check version and licence again when adding, then `just deny`)

**Interfaces:**
- Consumes: `Counted` of Task 1.
- Produces:

```rust
/// The first day of a month. The only type for a month in this module.
pub struct Month(Date);
impl Month { pub fn of(date: Date) -> Self; pub fn next(self) -> Self; pub fn last_day(self) -> Date; }
pub enum ChangeKind { Birth, Death, Arrival, Departure, Move, Regroup }
pub struct Change {
    pub id: ChangeId, pub seq: i64, pub kind: ChangeKind, pub happened_on: Date, pub record_correction: bool,
    /// Family before and after; `None` is not in the Village.
    pub people: Vec<(ResidentId, Option<FamilyId>, Option<FamilyId>)>,
    /// Hamlet before and after, of a Family that changed its RT.
    pub families: Vec<(FamilyId, Uuid, Uuid)>,
    pub counted_in: Option<Month>,
    pub void: Option<Void>,
}
pub struct Void { pub seq: i64, pub counted_in: Option<Month> }
pub struct Person { pub sex: Sex, pub citizenship: Citizenship, pub corrected_on: Option<Date> }
pub struct Facts {
    pub first_open: Month, pub book: BTreeMap<ResidentId, Counted>, pub changes: Vec<Change>,
    pub people: HashMap<ResidentId, Person>, pub family_hamlets: HashMap<FamilyId, Uuid>,
}
#[derive(Serialize, Deserialize, ToSchema)] pub struct Four { pub wna_l: i64, pub wna_p: i64, pub wni_l: i64, pub wni_p: i64 }
pub struct Balance { pub people: Four, pub families: i64 }
pub struct Row { pub opening: Balance, pub born: Four, pub arrived: Four, pub died: Four, pub left: Four, pub closing: Balance, pub notes: Vec<Note> }
pub struct MonthRecap { pub month: Month, pub rows: BTreeMap<Uuid, Row>, pub changes: Vec<(ChangeId, bool)>, pub people: BTreeMap<ResidentId, Counted> }
/// Every month from the first open one to `until`, or to the last one with a change if that is later.
pub fn recap(facts: &Facts, until: Month) -> Result<Vec<MonthRecap>, Inconsistent>;
```

`changes` in `MonthRecap` lists what the month counted, `true` for a void; closing stamps exactly those.

- [ ] **Step 1: Write the failing examples** as unit tests, one per row of D-81's table and these:

| Test | Expected in the recap |
|---|---|
| `a_corrected_newborn_is_one_girl` | born 5th as a boy, corrected 7th, same open month: `born.wni_p` 1, nothing else |
| `a_voided_open_event_leaves_no_trace` | no movement and no note |
| `a_counted_death_that_is_voided` | *datang* in FO, note names the void |
| `a_late_death_after_a_move` | death dated in a Sent month, Family moved from Mawar to Melati in FO before it was typed: *pindah* Mawar, *datang* and *meninggal* Melati |
| `a_late_birth_before_a_move_in_the_same_month` | birth dated the 3rd, Family moved Mawar to Melati on the 10th, birth typed after the move: *lahir* in Melati. Typed before the move: *lahir* in Mawar, and the child is one of those who move |
| `a_move_inside_one_hamlet_shows_nothing` | all movements 0, no note |
| `a_corrected_citizenship_of_a_counted_person` | *pindah* WNA, *datang* WNI, in the month of the correction |
| `corrected_and_then_left_in_one_month` | leaves under the book's value; one movement |
| `families_come_and_go` | a split adds a Family, the death of a single person ends one; `families` in opening and closing only |
| `december_opens_january` | the year turns; 28 and 29 February fall in February |

- [ ] **Step 2: Write the property test** in `random.rs`: a small world of 3 Hamlets, 6 RTs and up to 12 people, `prop_oneof!` over every step of D-91 with dates up to 70 days back, 1,000 cases of 60 steps. After each step: every row has opening + born + arrived = died + left + closing per column and no figure is negative; each month opens with the closing before it; the last closing equals the world's active people by Hamlet, sex and citizenship, and its Families; months already stored are byte-equal to before; closing changes no later month; close then reopen gives the same recap as before the close. The world applies its steps itself and never calls `recap`.
- [ ] **Step 3: Run** `cargo test --lib recap` → FAIL. **Implement** by the nine rules above. `Inconsistent` (a person not where a change expects them) is an error and never a guess.
- [ ] **Step 4: Implement the notes.** They count and never name: "1 kematian tanggal 14-03-2027 baru dicatat", "3 orang pindah dari Dusun Mawar", "Pembetulan jenis kelamin 1 orang", "Pembatalan 1 kelahiran tanggal 02-03-2027", "1 orang koreksi pencatatan". The same kind and date are added together. One test per text.
- [ ] **Step 5: Run** `cargo test --lib recap` → PASS; break rule 5 and rule 6 by hand once each and see the property test fail.
- [ ] **Step 6: Commit** `feat(api): compute the Monthly Recap from dated changes`.

### Task 3: Births, deaths, arrivals and departures

**Decisions:** D-68, D-69, D-72, D-80, D-92

**Files:**
- Create: `migrations/0041_population_changes.sql`, `src/population/changes/{mod,birth,death,arrival,departure}.rs`, `src/population/recap/facts.rs`, `src/http/population/changes.rs`
- Modify: `src/ids.rs` (`ChangeId`), `families/check.rs`, `families/store.rs`, `families/lookup.rs`
- Test: `tests/population_events.rs`

**Interfaces:**
- Consumes: `begin_locked`, `mark_changed`, `check_rt`, `check_numbers`, `save_member`.
- Produces, in the migration (no `DELETE` for `pranata_app`):
  - `population_changes (id uuid PRIMARY KEY, seq bigint UNIQUE, kind, happened_on, place, record_correction, digest bytea, recorded_at, recorded_by, counted_in date, voided_at, voided_by, void_reason, void_seq bigint, void_counted_in date)`; `seq` and `void_seq` come from one sequence.
  - `population_change_residents (change_id, resident_id, family_before, family_after, state_before, state_after, relationship_before, relationship_after, position_before)`.
  - `population_change_families (change_id, family_id, rt_before, rt_after, created boolean)`.
  - `residents` + `entry_voided boolean NOT NULL DEFAULT false`, `sex_corrected_on date`, `citizenship_corrected_on date`.
- Produces:

```rust
pub struct ChangeHeader { pub id: ChangeId, pub happened_on: Date, pub record_correction: bool }
/// Who heads a Family whose head goes while others stay, and what the others are to them.
pub struct NewHead { pub family: FamilyId, pub updated_at: OffsetDateTime, pub head: ResidentId, pub relationships: Vec<(ResidentId, Relationship)> }
pub struct BirthInput { pub header: ChangeHeader, pub family: FamilyId, pub updated_at: OffsetDateTime, pub child: MemberInput }
pub struct DeathInput { pub header: ChangeHeader, pub resident: ResidentId, pub updated_at: OffsetDateTime, pub place: Option<String>, pub new_head: Option<NewHead> }
pub enum ArrivalFamily { New(FamilyInput), Join { family: FamilyId, updated_at: OffsetDateTime, members: Vec<MemberInput> } }
pub struct ArrivalInput { pub header: ChangeHeader, pub from: Option<String>, pub family: ArrivalFamily, pub returning: Vec<ResidentId> }
pub struct DepartureInput { pub header: ChangeHeader, pub to: Option<String>, pub family: FamilyId, pub updated_at: OffsetDateTime, pub residents: Vec<ResidentId>, pub new_head: Option<NewHead> }
/// Each: 201 with the change; the same id and content again: 200 with the same change.
pub async fn record_birth(db: &PgPool, actor: UserId, mode: Mode, input: BirthInput, clock: Now) -> Result<Recorded, ApiError>;  // and _death, _arrival, _departure
pub async fn facts(conn: &mut PgConnection) -> anyhow::Result<Facts>;
```

- Operations: `recordBirth`, `recordDeath`, `recordArrival`, `recordDeparture` (POST), `listChanges` (POST `/changes/search`: kind, month, a Resident or a Family, page), `getChange`.
- Rules that hold for every event, with their codes: date in the future 422 `event_date_future`; date before the newest unvoided change of that person's place in the Village 422 `event_date_too_early`, naming that change's date; date before the Family came into being 422 the same; a stale `updated_at` 409 `stale_write`; the same id with other content 409 `stale_write`; the head goes, others stay and no new head is given 422 `new_head_needed`; the RT where someone enters is inactive 422 `rt_inactive`.

- [ ] **Step 1: Write the failing tests:**

| Test | Asserts |
|---|---|
| `a_birth_adds_one_child` | the child is active in the Family with birth date = event date; without a name it is stored as "Belum bernama" and can be named later; sex and citizenship are required |
| `a_repeated_save_is_one_event` | the same request twice, and twice at once: one change, one person, for all four kinds |
| `a_death_asks_for_a_head` | `new_head_needed`; with it, exactly one head; the last member's death needs none |
| `a_departure_of_some_and_of_all` | who stays keeps a head; an emptied Family stays in the database and is in no list of active Families |
| `an_arrival_joins_or_founds_a_family` | with a new Family, and into an existing one |
| `someone_who_left_comes_back` | their NIK in an arrival without `returning`: 409 `nik_left` with who it is; with it, the same Resident id is active again with the new data |
| `an_emptied_family_is_used_again` | its card number in an arrival takes that Family, with the RT of the arrival and `created` false |
| `the_dead_do_not_arrive` | 409 `nik_of_dead` with the change to void |
| `dates_have_an_order` | one case per date rule, with 23:30 and 00:30 Village time around the end of a month |
| `nothing_happens_before_the_lock` | 409 `population_not_locked` |
| `an_rt_that_is_inactive_takes_nobody_in` | birth and arrival |
| `the_first_event_ends_the_undo` | `can_undo` is false |
| `an_event_leaves_a_trace_without_a_name` | the summary reads "Recorded a death", the entry carries the Resident ids |
| `the_recap_agrees_with_the_people` | after each case `recap(facts)` closes with the active Residents |

- [ ] **Step 2: Run** `cargo test --test population_events` → FAIL. **Implement.** One function in `changes/mod.rs` does what every kind shares: begin, compare the digest, check dates, write the three tables, update the people, `touch` the Families, `mark_changed`, audit. `lookup` tells `left` and `died` apart so that the form can ask before saving.
- [ ] **Step 3: Run** the tests, then `cargo test --test population_access` → PASS; `just gen`.
- [ ] **Step 4: Commit** `feat(api): record births, deaths, arrivals and departures`.

### Task 4: Moves, splits, joins and corrections

**Decisions:** D-72, D-73, D-81

**Files:**
- Create: `src/population/changes/{moves,regroup}.rs`
- Modify: `families/save.rs`, `src/village/region.rs`, `http/population/changes.rs`
- Test: `tests/population_moves.rs`, `tests/population_families.rs`, `tests/region.rs`

**Interfaces:**
- Produces:

```rust
pub struct MoveInput { pub header: ChangeHeader, pub families: Vec<(FamilyId, OffsetDateTime)>, pub rt_id: RegionUnitId, pub address: Option<String> }
pub enum RegroupTarget { New { id: FamilyId, card_number: Option<String>, rt_id: RegionUnitId, address: Option<String> }, Existing { family: FamilyId, updated_at: OffsetDateTime } }
pub struct Mover { pub resident: ResidentId, pub relationship: Relationship }
pub struct RegroupInput { pub header: ChangeHeader, pub target: RegroupTarget, pub movers: Vec<Mover>, pub sources: Vec<(FamilyId, OffsetDateTime)>, pub new_heads: Vec<NewHead> }
```

- Operations: `moveFamilies`, `regroupFamilies`. At most 100 Families in one move, one change row for all of them; `address` is only taken with one Family.
- `updateFamily` after the lock is a correction: the members must be the ones that are there (409 `members_fixed`), `rt_id` must not change (409 `use_a_move`), birth date and citizenship cannot be emptied (422), and the birth date of someone whose Birth is recorded and not voided is not changed (409 `birth_date_of_event`). A changed sex or citizenship sets its `_corrected_on` to today and calls `mark_changed`. `createFamily`, `deleteFamily`, `transferResident`, the import and the tick keep answering 409 `population_locked`.

- [ ] **Step 1: Write the failing tests:** many Families move at once and one is stale: nothing moved, 409 names it; a move to the RT they are at 422 `same_rt`; a move to an inactive RT; a move dated before the Family's last move; two people from two Families marry into a new one; a split whose head goes; a join that would give two heads 422; a whole Family joining another leaves an empty one; a repeated save is one change; every refusal of `updateFamily` above; a new head without anyone leaving goes through `updateFamily`; a sex corrected twice back to the first value shows nothing in the recap. In `tests/region.rs`: an RT that a Family moved away from after the lock answers `region_unit_in_use`, and can be deactivated.
- [ ] **Step 2: Run** `cargo test --test population_moves --test population_families --test region` → FAIL. **Implement**, then run again → PASS; `just gen`.
- [ ] **Step 3: Commit** `feat(api): move, split and join Families on a date`, `feat(api): correct a Family after the lock`.

### Task 5: Voiding

**Decisions:** D-73, D-80, D-81, D-92

**Files:**
- Create: `src/population/changes/void.rs`
- Modify: `families/{mod,store,lookup}.rs`, `search.rs`, `search_residents.sql`, `progress.rs`
- Test: `tests/population_voids.rs`

**Interfaces:**
- Produces: `VoidInput { reason: String /* 1 to 500, passes free_text */, relationships: Vec<(ResidentId, Relationship)> }`, operation `voidChange` (POST `/changes/{id}/void`).
- Refusals: 409 `already_voided`; 409 `newer_change` with the change that has to go first (a later one of any of its Residents, a later move of a Family it moved, or any later one of a Family it created); 409 `relationships_needed` with the people to ask about, when the head who returns finds another head; 422 `rt_inactive` when someone returns to an RT that is inactive.

- [ ] **Step 1: Write the failing tests:** each of the six kinds is voided and everybody is as before, relationship and order included; each refusal; the newest first across two kinds; a head's death voided after someone else became head, with the answer given; two Users void the same change at once: one 409; `pranata_app` cannot delete a change. For the voided Birth and the voided first Arrival: the person is `left` with `entry_voided`, their NIK is empty and free for the right person, the card number of a Family that came with them is free too, and they appear in no search, list, lookup, count or book; `getResident` answers 404. A void of a return makes the person `left` again and keeps the NIK.
- [ ] **Step 2: Run** `cargo test --test population_voids` → FAIL. **Implement**, then → PASS; `just gen`. A cleared number is told in the Audit Log as changed, without its value (D-69).
- [ ] **Step 3: Commit** `feat(api): void a change with a reason`.

### Task 6: The open month, B.2 and B.3

**Decisions:** D-62, D-81, D-82, D-85, D-86, D-88

**Files:**
- Create: `src/population/months.rs`, `src/population/books/{mod,columns,signers}.rs`, `src/print/layouts/{recap,mutations}.typ`, `src/http/population/{months,books}.rs`, `tests/golden/{recap,mutations}.txt`
- Modify: `src/print/mod.rs`, `src/print/layouts/page.typ`, `CONTEXT.md` (Mutation Register)
- Test: `tests/population_books.rs`, `tests/population_months.rs`

**Interfaces:**
- Produces:

```rust
pub enum MonthState { Open, Closed, Sent }
pub struct MonthLine { pub month: Date, pub state: MonthState, pub ended: bool, pub closing: Balance, pub sent_on: Option<Date>, pub can: Vec<MonthAction> }
pub struct MonthDetail { pub line: MonthLine, pub rows: Vec<HamletRow>, pub total: Row, pub difference: Option<i64> }
pub struct Column { pub number: u8, pub heading: &'static str, pub group: &'static [&'static str], pub width_mm: f32 }
pub static B1: [Column; 16]; pub static B2: [Column; 13]; pub static B3: [Column; 33]; pub static B4: [Column; 15];
pub struct SignerChoice { pub tenure: TenureId, pub name: String, pub title: String, pub kind: TenureKind }
pub struct Signers { pub village_head: Option<SignerChoice>, pub secretary: Option<SignerChoice>, pub others: Vec<SignerChoice> }
pub struct SignedPaper { pub paper: Paper, pub village_head: Option<TenureId>, pub secretary: Option<TenureId> }
```

- `PrintHead` gains `draft: bool`; `page.typ` writes "KONSEP" across every page and in its header.
- Operations: `listMonths`, `getMonth`, `getSigners`, `printRecap`, `printMutations` (POST `/months/{month}/recap|mutations/print`, `resident.read`: neither holds a full number).

- [ ] **Step 1: Write the failing tests:** golden texts of both books from one small village with every kind of change; the row of column numbers is on every page; "KONSEP" on every page of an open month; the total row equals the sum of the rows; the B.2 rows of a month add up to *lahir*, *datang*, *meninggal* and *pindah* of B.3, less what the notes name as moves and corrections; a counted event that is voided stands in B.2 as an opposite line with "Pembatalan" and the original date in the notes; births have "Lahir" in column 7; a Pj. village head prints as "Pj. Kepala Desa"; no Tenure gives an empty line to sign on; another Official can be chosen, one whose Tenure ended 422 `signer_inactive`; each print writes an Audit Entry with its Residents. `getMonth` with a person moved behind the recap's back by SQL shows `difference` and writes one error line to the log without a name.
- [ ] **Step 2: Run** → FAIL. **Implement.** The secretary has no kind of its own among the Positions, so the default is the active Tenure whose Position name begins with "Sekretaris". 33 columns on landscape F4 need a 5.5 pt text; the page test checks that no cell overflows. The printer logs the number of Typst's warnings in release builds too. `CONTEXT.md`: the Mutation Register also lists the void of an event that an earlier month counted.
- [ ] **Step 3: Compare the golden texts of B.2 and B.3 with "The columns, compared with the annex"** before they are committed: headings, groups and column numbers.
- [ ] **Step 4: Run** `cargo test --test population_books --test population_months --test print` → PASS; `just gen`.
- [ ] **Step 5: Commit** `feat(api): print the Monthly Recap and the Mutation Register`.

### Task 7: Closing, reopening and sending

**Decisions:** D-81, D-82, D-88, D-89, D-91, D-92

**Files:**
- Create: `migrations/0042_recap_prints.sql`, `tests/population_recap_random.rs`
- Modify: `src/population/months.rs`, `src/http/population/months.rs`
- Test: `tests/population_months.rs`

**Interfaces:**
- Consumes: `recap`, `facts`, `figures`, both prints of Task 6.
- Produces: `recap_prints (month REFERENCES recap_months, kind CHECK (kind IN ('recap','mutations')), pdf bytea, resident_ids uuid[], PRIMARY KEY (month, kind))`, guarded like the month it belongs to. The PDFs lie in the database, so that a backup holds the month whole. Operations `closeMonth` (takes `SignedPaper`), `reopenMonth`, `sendMonth { sent_on: Date, note: Option<String> }`.
- Refusals: 409 `month_not_ended`; 409 `earlier_month_not_sent`; 409 `recap_does_not_add_up`; 409 `month_not_closed`; 409 `month_sent`; `sent_on` in the future or before the month's end 422 `sent_date_invalid`; 409 `month_changed`.

- [ ] **Step 1: Write the failing tests:**

| Test | Asserts |
|---|---|
| `two_months_in_a_row` | fixed clock: lock, events, close and send December, events (one dated in December), close and send January; January opens with December's closing, the late one is in January with its date in the notes. This is the "done when" of R2-C |
| `a_month_closes_in_order` | each refusal; at 23:30 on the last day it is not over, at 00:30 it is |
| `reopening_leaves_no_trace` | recap, people, figures, PDFs and stamps are gone; `getMonth` equals the answer from before |
| `a_stored_print_stays` | the PDF of a closed month is byte-equal after the Village's name, a signer and a Resident's name changed; it says no "KONSEP"; each print is audited with the stored Residents |
| `sent_is_final` | reopen refused; as `pranata_app`, `UPDATE` and `DELETE` of its rows fail |
| `a_death_while_the_month_is_closed` | run both at once twenty times: the death is counted in exactly one month |
| `figures_match_the_closing` | people and Families equal the total row; a death on the 2nd typed before the 1st month is closed is still counted as there; age is taken on the last day |
| `closing_needs_a_balance` | the difference of Task 6 blocks it |

- [ ] **Step 2: Write the random test through the API** in `population_recap_random.rs`: proptest, 24 cases of 25 steps over every operation of Tasks 3 to 7 with the fixed clock. A refusal is a valid answer and must change nothing. After each step the checks of Task 2, with the active Residents counted by SQL.
- [ ] **Step 3: Run** both → FAIL. **Implement.** Rendering takes seconds and must not hold the lock: compute the month and render both PDFs, then `begin_locked`, compute again, compare with what was rendered (`month_changed` when it differs), store and stamp. Figures describe the people of the month's closing column, not those of today.
- [ ] **Step 4: Run** `cargo test --test population_months --test population_recap_random` → PASS; the random test stays under 60 s in CI; `just gen`.
- [ ] **Step 5: Commit** `feat(api): close, reopen and send a month`, `test(api): play random months through the API`.

### Task 8: The Resident Register, B.1

**Decisions:** D-62, D-68, D-86, D-87, D-88

**Files:**
- Create: `src/print/layouts/register.typ`, `tests/golden/register.txt`
- Modify: `src/population/books/mod.rs`, `src/http/population/books.rs`
- Test: `tests/population_books.rs`

**Interfaces:**
- Produces: `RegisterInput { scope: RegisterScope /* Village, Hamlet(id), Rt(id) */, family_per_page: bool, paper: SignedPaper }`, operation `printResidentRegister` (`resident.sensitive`, Sudo Mode).

- [ ] **Step 1: Write the failing tests:** golden text of the 16 columns, with one test per code of columns 4, 10 and 13 (K, BK, JD, DD; L, D, A, AL, AD, ALD; KK, Ist, AK, AA, Pemb; others in words); Janda/Duda prints as JD or DD by sex; Families follow each other by RT, the head first; `family_per_page` gives one page per Family and the numbers go on; the scope of an RT holds nobody else; a Family without a card number and a person without a NIK print an empty cell; those who died, left or were voided are missing; 403 without `resident.sensitive` or without Sudo Mode; the Audit Entry says that it held full numbers.
- [ ] **Step 2: Run** → FAIL. **Implement** in parts of `PART_ROWS`, a Family never split between parts unless it is larger than one.
- [ ] **Step 3: Compare with the columns above** as in Task 6, then **run** → PASS; `just gen`.
- [ ] **Step 4: Commit** `feat(api): print the Resident Register`.

### Task 9: Temporary Stays and B.4

**Decisions:** D-62, D-68, D-83, D-86, D-88, D-92

**Files:**
- Create: `migrations/0043_temporary_stays.sql`, `src/population/stays.rs`, `src/http/population/stays.rs`, `src/print/layouts/stays.typ`, `tests/golden/stays.txt`
- Test: `tests/population_stays.rs`

**Interfaces:**
- Produces: `temporary_stays` with a field per column of B.4 (name, sex, identity number, birth place, birth date or age, occupation, nationality, country of origin, from, purpose, host's name and address, arrived on, left on, notes) and `voided_at/by`, `void_reason`; no `DELETE` for `pranata_app`. Operations `createStay`, `updateStay`, `listStays`, `getStay`, `revealStay`, `endStay { left_on }`, `voidStay { reason }`, `printStayRegister { year, paper }` (`resident.sensitive`, Sudo Mode).

- [ ] **Step 1: Write the failing tests:** a repeated save is one stay; the identity number may be a passport, is masked to its first six characters everywhere but in the reveal and the print, and is found in no audit value; exactly one of birth date and age; departure before arrival 422, arrival in the future 422; a voided stay is in no register and cannot be changed; the register of a year lists the stays that **arrived** in it, by arrival; a host need not be a Resident; stays can be recorded before and after the lock; the recap, the counts of Data awal and the figures are the same before and after a stay; golden text of the 15 columns.
- [ ] **Step 2: Run** `cargo test --test population_stays` → FAIL. **Implement**; compare with the columns above as in Task 6; run again with `--test population_access` → PASS; `just gen`.
- [ ] **Step 3: Commit** `feat(api): record Temporary Stays and print their register`.

### Task 10: One person's history, and what waits

**Decisions:** D-84, D-94

**Files:**
- Modify: `src/population/{history,prints}.rs`, `src/print/layouts/resident_record.typ`, `src/dashboard.rs`, `tests/golden/resident_record.txt`
- Test: `tests/population_prints.rs`, `tests/dashboard.rs`

**Interfaces:**
- Produces: `ResidentDetail` and the print of D-94 gain `events: Vec<PersonEvent { kind, happened_on, place, voided: bool }>`; the dashboard gains `population_waiting: Option<Waiting { months: Vec<Date>, without_nik: i64, without_card_number: i64 }>`.

- [ ] **Step 1: Write the failing tests:** the print shows birth, moves, splits and a voided event marked "dibatalkan", in order of date, without the reason, any other member's name or a User's name; the history has a line in words for each new audit summary, and a test walks all summaries of this plan so that none reads "Tindakan lain atas data". The dashboard shows a month that is over and not Sent, closed or not, oldest first; nobody without `resident.write` gets the section; before the lock it is the progress of R2-B.
- [ ] **Step 2: Run** → FAIL. **Implement**, then → PASS; `just gen`.
- [ ] **Step 3: Commit** `feat(api): show events in a Resident's history`, `feat(api): tell the dashboard which months wait`.

### Task 11: Screens for the lock

**Decisions:** D-61, D-78, D-84

**Files:**
- Create: `admin/population/lock-panel.tsx`, `lock-dialog.tsx`, `books-page.tsx`, `admin-routes/admin/kependudukan/cetak/index.tsx`
- Modify: `admin/nav.ts`, the top bar, dashboard and Family page where they link to `data-awal`, `lib/errors.ts`, `lib/audit-labels.ts`
- Test: `admin/nav.test.ts`, `e2e/population-locked.spec.ts`, `playwright.config.ts`

**Interfaces:**
- Consumes: Task 1's operations, `SessionInfo.population_locked`.
- Produces: a Playwright project `population-locked`, which runs after `admin`, reuses its stored session, ticks the seed's RTs and locks. Everything after the lock is tested there; the seed itself stays unlocked, because the specs of R2-B type and delete Families.

- [ ] **Step 1: Write the failing tests:** `visibleNav` before the lock has Data awal and neither Peristiwa nor Rekap bulanan, after it the reverse; Penduduk sementara and Cetak buku dan daftar are always there. e2e: "Kunci data awal" lists what is missing with links to the RT and the Family; the dialog asks for the first month, says in words that the data can no longer be deleted, and asks for the password when Sudo Mode is over; after it the menu has changed without a reload; "Batalkan penguncian" stands on Rekap bulanan until the first event.
- [ ] **Step 2: Implement.** `/kependudukan/data-awal` after the lock leads to Rekap bulanan. Cetak buku dan daftar gathers B.1, B.2, B.3, B.4, the Check List and the lists of Penduduk, and shows each only to those who may print it.
- [ ] **Step 3: Run** `just check-web` → PASS; e2e in CI.
- [ ] **Step 4: Commit** `feat(web): lock the initial data`.

### Task 12: Screens for events, moves and voids

**Decisions:** D-70, D-73, D-80

**Files:**
- Create: `admin/population/{event-list,birth-form,death-form,arrival-form,departure-form,move-dialog,regroup-form,new-head-fields,void-dialog}.tsx`, `event-draft.ts`, routes under `kependudukan/peristiwa/`
- Modify: `family-page.tsx`, `resident-page.tsx`, `family-form.tsx`, `transfer-dialog.tsx` (only before the lock), `lib/errors.ts`
- Test: `event-draft.test.ts`, `e2e/population-locked.spec.ts`

- [ ] **Step 1: Write the failing tests.** Unit: `new_head` is asked for exactly when the head goes and others stay; the id of a draft stays the same over a failed save and changes after a saved one. e2e: a birth from the Family's page with the parents' names filled in from the head and the wife and still editable; a death of the head that asks for the new one; an arrival of someone who left, which shows who was found and asks "Orang yang sama?"; a departure of two of three; three Families moved at once from the list; a marriage of two people from two Families; a void that is refused and links to the newer change; the browser's storage is empty afterwards; leaving a half-filled form asks first; axe finds nothing on each new screen.
- [ ] **Step 2: Implement** with the patterns of R2-B's family form (`use-family-save`, `use-lookup`, the unsaved guard). The date starts empty, not on today, because most events are typed later. A date in a month that is closed or Sent shows, before saving, in which month it will count. After the lock the family form has no "Tambah anggota" and no "Hapus", and points to the events instead.
- [ ] **Step 3: Run** `just check-web` → PASS; e2e in CI.
- [ ] **Step 4: Commit** `feat(web): record population events`, `feat(web): move, split and join Families`, `feat(web): void a change`.

### Task 13: Screens for months and Temporary Stays

**Decisions:** D-61, D-62, D-82, D-83, D-84

**Files:**
- Create: `admin/population/{months-list,month-page,recap-table,close-dialog,send-dialog,signer-fields,stay-list,stay-form}.tsx`, routes under `kependudukan/{rekap,sementara}/`
- Modify: `print-dialog.tsx` (signers, paper), the dashboard
- Test: `recap-table.test.tsx`, `e2e/population-locked.spec.ts`

- [ ] **Step 1: Write the failing tests:** the recap table shows opening, the four movements, closing and notes per Hamlet and scrolls inside its frame on a phone; a difference shows an alert that says what to do; an open month offers a print marked KONSEP, and says from which day it can be closed; a stay is recorded, ended, voided and revealed; the print dialog fills in both signers. Closing and sending cannot run in e2e, because a month has to end first: component tests with fixed answers cover the dialogs, and Task 7 covers the rest.
- [ ] **Step 2: Implement,** then run `just check-web` → PASS; e2e in CI; the smoke test of `admin-menu.spec.ts` opens every item of Kependudukan.
- [ ] **Step 3: Commit** `feat(web): show, close and send a month`, `feat(web): record Temporary Stays`.

### Task 14: Demo village, rollback and the small server

**Decisions:** D-71, D-87, D-90, D-91

**Files:**
- Modify: `apps/web/seed/{residents,demo/run,demo/content}.ts`, `e2e/{demo-seed,compat}.spec.ts`, `load/residents.{sh,ts}`, `justfile` (`compat`), the spec (D-90)
- Test: the specs above, `seed/residents.test.ts`

- [ ] **Step 1: Write the failing tests.** `demo-seed.spec.ts`: the data is locked with this month as the first; Peristiwa has each of the four events, a move, a split, a join and a void; two Temporary Stays; the open month shows no difference. `compat.spec.ts`, on 0.11.0 with a locked Baseline and one event: Penduduk and Keluarga open, a save answers `population_locked`, no page fails.
- [ ] **Step 2: Implement.** The demo seed gives every Resident a birth date and citizenship, ticks all RTs and locks; its events are dated between the first of this month and today, so it also works on the first. The spec's D-90 says that the e2e seed stays unlocked and a later Playwright project locks it. `just compat` locks between the seed and the swap. This needs 0.11.0 to be the previous release.
- [ ] **Step 3: Measure:** `load/residents.ts` ticks, locks, records 200 events, then times `getMonth` and prints B.1 of the Hamlet of 2,000. It fails when the recap takes more than 2 s, the print more than 20 s, or the prints add more than 300 MB.
- [ ] **Step 4: Run** in CI `just e2e`, `just seed-check`, `just compat`, `just perf` → PASS, and paste the measured values into the pull request.
- [ ] **Step 5: Commit** `feat(web): seed a locked demo village`, `test(web): keep 0.11.0 running on a locked Baseline`, `ci: measure the recap and the Resident Register`.

### Task 15: The guide and the exit

**Decisions:** D-66, D-78, D-82, D-94

**Files:**
- Modify: `infra/README.md`, `README.md`, `docs/release.md`, `CONTEXT.md`, the spec, `docs/superpowers/plans/2026-11-24-r0-walking-skeleton.md`

- [ ] **Step 1: `infra/README.md`:** "Lock the initial data" (what to check, which first month to choose, back up right before, the undo and when it ends); "Every month" (record, close, print, sign, reopen if something is wrong, send, mark as Sent); what to do when the screen shows a difference; a restored backup from before a month was Sent has to be brought up to the paper that was signed.
- [ ] **Step 2: "R2-C checklist" in `docs/release.md`:** R2-B's items are done; staging went through lock, every event, void and an open month's prints; one month was closed, reopened, closed and Sent on staging once a month had ended there; each book was printed on F4, is readable and was held beside the official scan of the annex; deploy and rollback work with a locked Baseline; the first village locks only after its RTs are checked on paper, and a backup was restored before.
- [ ] **Step 3: Roadmap:** a "Carry-over to R2-D" with what this plan and its reviews leave (the stored figures are raw counts and must be folded by D-89).
- [ ] **Step 4: Run** `just check-trace`, `just check-village-data` → PASS. **Commit** `docs(infra): explain the lock and the monthly recap`, `docs(release): add the R2-C checklist`.

---

## Calls made in this plan

The spec leaves these open. Correct them before execution if they are wrong.

- **One table for all dated changes,** and a recap that replays it from the last stored month, instead of a ledger of movements. A ledger would have to be rewritten with every void in an open month.
- **Any dated change ends the undo of the lock,** also a move inside one Hamlet, which D-81 does not count. Undoing would leave that change without a Baseline to belong to.
- **Stored PDFs lie in the database,** not among the media files, so that a month and its prints are backed up and restored together.
- **A person whose Birth or first Arrival is voided** stays in the database as `left` with a mark of its own, is shown nowhere, and gives their NIK back. A new state would stop release 0.11.0.
- **Only one month is closed at a time,** because the next can close only once this one is Sent.
- **Someone's own void reason is not in the print of D-94;** it may speak about others.
- **The secretary's name** is found by the Position's name, because Positions have no kind for it. The User can pick someone else.
- **Temporary Stays can be recorded before the lock,** since they count nowhere.

## Questions for the maintainer

Each has a default that the plan follows. An answer that differs changes the named task before it starts.

1. **When does a corrected sex or citizenship count?** D-73 says on the day it is made; D-81 says in the first open month. They differ when an older month is still open. Default: the day it is made (Tasks 2 and 4).
2. **Does the Mutation Register list the void of an event that a Sent month counted?** `CONTEXT.md` says it holds only events that are not voided, but then B.2 and B.3 disagree in that month. Default: yes, as an opposite line with a note (Task 6).
3. **Does a Family changed after its RT was ticked stop the lock?** The spec only names RTs that are not ticked. Default: it warns and does not stop (Task 1).
4. **Which stays are in the yearly B.4?** Default: those that arrived in that year, also when they left in the next (Task 9).
5. **How is a newborn without a name stored?** Default: "Belum bernama" until the name is corrected (Task 3).
6. **Release 0.11.0 first.** The rollback test of Task 14 needs R2-B to be released, so release pull request 158 should be merged before that task. Default: building starts before it, and Task 14 waits.
7. **The annex.** The columns agree with a copy of the annex, but the official scan could not be opened from the cloud. Default: building goes on with the copy, and the maintainer holds the printed pages beside the official scan in the release checklist (Task 15).
