# Pranata R2 (Population) — Design

- Date: 2026-12-25
- Status: Approved on 2026-12-25. Amended the same day in plan R2-B, once Prodeskel's export had been looked at: import moves forward (sections 1, 2, 4.4 and 5, D-74, D-75, D-79, sections 7, 8, 10 and 11, Appendix B). Amended on 2026-12-29 at the end of plan R2-C, where building it settled what was open or decided otherwise (sections 5 and 9, D-73, D-78, D-80 to D-82, D-86, D-88, D-90, D-92, D-94, Appendix A). Amended on 2026-12-29 in plan R2-D, which settled how small figures are hidden (D-89) and what the public figures answer while the switch is `off` (D-65).
- Scope: R2: residents and families, population events, the monthly recap, printed books and lists, public figures, and what protects all of it. Letters (R3) come after and read from these records.
- Inputs: section 7 of `2026-11-24-pranata-r1-cms-design.md`, ADR 0005, the archived attempt (`pranata-archive`: `CONTEXT.md`, ADRs 0003 and 0004, `docs/research/`), and the brainstorming conversation of 2026-12-25.
- Amends in `2026-11-24-pranata-r1-cms-design.md`: D-04, D-21, D-30, D-33, D-35, D-53, D-56, D-58 and the R2 row of section 7. Each is edited there by the PR that makes the change. Every other R1 decision (UI components, audit, tests, CI, budgets) applies to R2 as it stands.
- Companion document: `CONTEXT.md`, whose section "Population" defines the terms used here.

## 1. Intent

Village staff write each resident down once. The monthly report, the registers and every list are then printed from that record, and service letters (R3) will read from it.

The first village, Sidomukti, keeps its population data in Prodeskel, the ministry's web application, and nowhere else. Prodeskel lets staff download it as a spreadsheet with one row per person (section 10). So the first job of R2 is to take that file over, say plainly what in it cannot be right, and make the rest bearable to type: the Families the file gets wrong, those it does not have, and the fields it lacks, copied from family cards (*kartu keluarga*, KK) by office staff.

R2 has worked when staff finish that first entry, record a birth, death, arrival or departure as it reaches them, and send the monthly recap without counting anything by hand.

## 2. Goals, non-goals, anti-goals

### Goals

1. Office staff fill in the whole village, from a file where there is one and family by family where there is not, have each RT checked on paper, and lock the result as the Baseline.
2. After that, the Monthly Recap of any month (Permendagri 47/2016, book B.3) comes from dated events, always balances, matches the paper that was signed, and never changes once it is Sent.
3. Books B.1, B.2 and B.4, a check list per RT and filtered resident lists print from the same records.
4. The public site shows true population figures in which a resident is not easily recognised (D-89 lists the accepted limits).
5. Resident data is encrypted at rest, stays in Indonesia, is shown in full only to those who need it, and leaves a trace when it is. A resident who asks gets their own data with that trace.
6. An Installation that only wants the website keeps running as today, without encryption and without the population menu.

### Non-goals

- Letters (R3), online requests and complaints (R4).
- Book B.5 (ID-card and family-card book). It asks for fields no other print or letter needs.
- Downloading residents as a spreadsheet.
- Sending data to Prodeskel, SIAK or Dukcapil, or reading family cards from a photo.
- Accounts for RT heads or residents.
- The Retention Schedule and Destruction, which move to R3 (D-92).
- A second sign-in factor that is enforced. Passkeys stay available and recommended.

### Anti-goals (failure even if everything "works")

- Staff keep a second list in Excel because Pranata is slower to type in.
- A reprint that shows another number than the report that was sent.
- Resident data on an unencrypted server, or in a log, a browser's storage or a public file.
- A population menu that grows until nobody can find anything.

## 3. Constraints

- **Law.** From the archive's research notes of 2026-11-18 and 2026-11-19, which read the official texts unless marked:
  - Permendagri 47/2016 art. 6: a village keeps books B.1 to B.5, and the village head reports the recap to the regent through the district head at the end of every month.
  - Permenkominfo 20/2016 art. 15(2): stored personal data must be encrypted. Permenkomdigi 5/2025 art. 90 says the same of restricted data.
  - PP 71/2019 art. 20(2): a village government's system and data are managed, processed and stored in Indonesia.
  - UU 27/2022: children's data is specific personal data; processing must be recorded; a resident may ask for their data and its processing history and gets it within 3×24 hours.
  - Population records are permanent archives in the one regency schedule that was read. Other regencies may differ.
  - Unverified: PP 33/2026, reported to be in force from 16 January 2027. Its text was not found.
- **Users and devices.** Staff type on office PCs. Looking someone up also works on a phone (D-06).
- **Power and signal.** The village loses power and has slow internet at times. Unsaved typing is never more than one Family.
- **Hosting.** The R1 server (2 GB RAM, 1–2 vCPU, D-01) must be enough.
- **Rollback.** Release N-1 must keep running on release N's database (D-50).

## 4. Approaches considered

### 4.1 Protecting resident data at rest

ADR 0005 made this a blocking decision for R2.

| | A. Encrypted volume, passphrase typed after a reboot | B. Encrypted volume, unlocked by a key server | C. Only NIK and family card numbers encrypted in the database |
|---|---|---|---|
| For | Everything is encrypted; no extra server; the install guide already has the operator reboot by hand about once a month | Everything is encrypted; the site comes back by itself | No step at reboot |
| Against | After an unplanned reboot the site is down until someone types the passphrase | A second server that must always run (the archive used Clevis and Tang) | Names, birth dates and addresses stay readable, so the duty to encrypt is not met; no search on part of a number |

**Chosen: A** (maintainer's choice). B can be added later on the same volume without encrypting again.

### 4.2 Where the recap's numbers come from

- **Dated events and frozen months** (chosen; the archive's ADR 0003). An open month is computed from what was recorded. Once it is closed it is stored and never computed again.
- **Recount from the resident list whenever asked.** Simplest, but correcting one person changes months that were already reported.
- **Type the monthly totals.** Rejected: D-04 allows no manually typed population numbers.

### 4.3 How prints are made

- **PDF rendered by the API with Typst** (chosen). The same on every computer, stored with a Sent month, and the engine R3's letters need anyway.
- **Print the page from the browser.** Nothing to add, but margins and page breaks differ per computer, and the recap has 33 columns.
- **Fill in spreadsheet templates.** Familiar, but it puts resident data in loose files on office PCs.

### 4.4 How the first data gets in

- **The file the village already has, then a family screen** (chosen; amended 2026-12-25). Prodeskel's export fills most of the village at once (D-79). Its data is old and partly wrong, so every RT is still checked on paper, and the family screen, typed from family cards, is needed for the Families the file cannot give and afterwards for every new one.
- **A spreadsheet per RT, filled in by hand and imported.** More hands, but it spreads family card data over private phones and computers, and Excel rounds the last digit of a 16-digit number.
- **Wait for a list from the regency's civil registry.** Outside the village's control. If it comes, D-79 reads it.

## 5. How it works

```
a file ───────► import ──┐
                         ├─► check list per RT ─► lock = Baseline
family cards ─► family ──┘      (on paper)               │
                screen                                   │
                                                         ▼
births, deaths, arrivals, departures, moves ─► Monthly Recap ─► Closed ─► Sent
                                                (open)          (signed)  (final)
                                                    │                       │
                                                    ▼                       ▼
                                          books and lists (PDF)      public figures
```

The admin menu "Kependudukan":

| Item | What it is for |
|---|---|
| Data awal | Progress per RT, import, typing, the check list, the lock. Gone once the data is locked |
| Penduduk | Find people; one person's page with their history, and the print for someone who asks for their own data |
| Keluarga | Find Families; one Family's page, where changes start |
| Peristiwa | Record and look back at births, deaths, arrivals and departures |
| Penduduk sementara | Temporary Stays |
| Rekap bulanan | One line per month: open, closed for signing, or Sent |
| Cetak buku dan daftar | B.1 to B.4 and lists |

The family screen while typing a village in:

```
Data awal > Dusun Mawar > RW 001 > RT 003       41 KK terisi

Nomor KK [9999990101200001]   Alamat [Jl. Melati 7       ]

No  NIK               Nama       L/P  Lahir       Hubungan
1   9999991203800001  Sutrisno   L    12-03-1980  Kepala
2   9999995507830002  Wagiyem    P    15-07-1983  Istri
3   [              ]  [        ]  └─ filled in from the NIK

[ Simpan, lanjut KK berikutnya ]
```

## 6. Decisions

IDs continue from R1. As in R1, "Check" says how each is verified.

### 6.1 Scope

**D-61 What R2 adds.** The admin group "Kependudukan" (section 5), the public page `/penduduk` ("Data Penduduk", in the menu group Data Desa) and a section on the home page. Screens that only make sense after the lock (Peristiwa, Rekap bulanan) appear with it. *Check:* plan coverage; the e2e smoke test opens every new menu item and the public page.

**D-62 What is printed.** Seven kinds of print, all PDF:
- the Monthly Recap (B.3) of one month;
- the Resident Register (B.1) of a Hamlet, an RT or the Village, as it stands on the day of printing;
- the Mutation Register (B.2) of one month;
- the Temporary Stay Register (B.4) of one year;
- the Check List of one RT (D-77);
- a resident list from any filter of D-75, with a title the User can change (for example children under five in one Hamlet);
- one Resident's data and history, for a resident who asks (D-94).

*Check:* one golden test per kind (D-85).

**D-63 Only fields that a book or a letter needs.**

| Resident | Needed by | Must be known |
|---|---|---|
| Name, sex, relationship to the head | all books | to save |
| Birth date, citizenship (WNI or WNA) | B.1, B.3 | to lock |
| NIK, birth place, religion, education, occupation, marital status | B.1, letters | no |
| Scripts the person can read | B.1 only; not on the family card | no |
| Father's and mother's name | letters in R3; on the family card, so typed once now | no |
| Notes | B.1 | no |

| Family | Needed by | Must be known |
|---|---|---|
| RT | B.3 | to save |
| Family card number, street or house | B.1, letters | no |

Not collected: blood type, disability, health, phone number, insurance, income, e-KTP details. *Check:* a test pins the fields of the Resident and Family schemas; review.

### 6.2 Protecting resident data

**D-64 Encrypted volume, unlocked by hand.**
- The home of the `pranata` user, which holds the database, media, secrets, images and backup dumps, is a LUKS2 volume: on a second disk when the inventory names one, otherwise in a file on the VPS's disk (amended 2026-12-25 in plan R2-A, ADR 0011: the role does not look for a second disk by itself). The inventory asks for it with `pranata_encrypted_home`; D-65 requires it, and an Installation that only wants the website may leave it out.
- After a boot, SSH answers and nothing of Pranata runs. `just unlock <host>` sends the passphrase from the operator's vault over SSH, mounts the volume and waits until the site is healthy. The passphrase is never stored on the VPS. The guide also explains unlocking with nothing but an SSH session, for when the operator is away from their computer.
- No unencrypted swap is in use.
- The role never mounts the volume over a home that already holds data. An Installation from before R2 becomes encrypted through a backup, a rebuild and a restore, which the guide already describes.

*Check:* infra test: provision, reboot, site down and SSH up, unlock, site back with its data; an ADR that supersedes ADR 0005.

**D-65 A switch that only a protected server can turn on.** The inventory gets `pranata_resident_data`:

| Value | Meaning | Provisioning stops unless |
|---|---|---|
| `off` (default) | Website only. Every population endpoint answers 403 `resident_data_disabled`, except the public figures, which answer 404 `population_not_published` (D-89; amended 2026-12-29 in plan R2-D); the menu group, the public page and the home page section do not exist | — |
| `demo` | Staging and demos, with invented residents only. The population screens are labelled "Data contoh" | the home is on the encrypted volume and swap is as D-64 asks |
| `real` | A village's own residents | the same, and the inventory declares that the VPS and the backup bucket are in Indonesia |

The role hands the value to the API as `PRANATA_RESIDENT_DATA`. A database that held residents under `demo` is refused under `real`, so the two never mix. *Check:* infra test of each refusal; API tests; e2e on an Installation with `off`.

**D-66 In Indonesia, with a checklist.** For an Installation with real residents, the install guide requires what it now only prefers: the VPS, the backup bucket and any scratch server that receives a restore are in Indonesia. It also gains a list to complete before the first real resident is typed: location, encryption, the passphrase kept in two places, a restore rehearsed, and who in the village answers for personal data. *Check:* D-65; guide review.

**D-67 Three new Permissions.** Each includes the ones above it.

| Permission | Allows | Label |
|---|---|---|
| `resident.read` | See people, Families, events and recaps with numbers masked; print what holds no NIK or family card number | Melihat data penduduk |
| `resident.sensitive` | Also see full numbers and print what holds them | Melihat NIK dan nomor KK |
| `resident.write` | Also change everything: entry, events, moves, the lock, closing and sending a month | Mengelola data penduduk |

`village.manage` gives none of them. *Check:* a test per endpoint and Permission.

**D-68 Full numbers only on request, and logged.** Lists, pages and search results show the first six digits of a NIK or family card number, which name a region, and hide the rest. The last four are hidden too: with the birth date and the region they would give the whole NIK away. "Tampilkan" on a person or Family reveals the numbers and writes an Audit Entry; so does opening a form that holds them, and so does a search that finds someone by their full number for a User without `resident.sensitive`, since the six digits, the birth date and the sex leave few numbers to try (amended 2026-12-26). *Check:* a test that calls every population endpoint and finds the fixture's full number only in a reveal and in the prints of D-88.

**D-69 Personal data in the Audit Log.** The Audit Log can never be cleaned, so it holds as little as possible.
- A summary names the kind of record, never the person. An entry that concerns people carries their Resident IDs, also when it is about a Family or a print, so that D-94 can find it.
- A changed NIK or family card number is recorded as changed, without either value.
- Other changed fields of a person keep their before and after, marked as sensitive. The Audit Log screen, its export and the dashboard show those values only to Users with `resident.read`, and to nobody where the population endpoints refuse everyone: while the switch is `off`, or the database holds the other kind of data (D-65; amended 2026-12-26).

*Check:* tests of an entry, the list and the export for both kinds of reader.

**D-70 Nowhere else.**
- No name, NIK or family card number in an address: resident searches travel in the request body.
- None in a log. Database errors are logged without their detail line, in the API and in PostgreSQL, because a duplicate key error quotes the value.
- No draft in the browser's storage. A resident form asks before it is left, as other forms do.
- A PDF with residents is sent with `Cache-Control: no-store` and never lies under the public media path.
- A User with any population Permission is signed out 12 hours after signing in; "Ingat saya" does not apply to them.

*Check:* a test saves a duplicate NIK and finds it in no log; e2e finds the browser's storage empty after a Family was typed; header test; session test.

**D-71 Readers first.** A release must be able to read what the next one writes (D-50). Today one unknown Permission name in the database fails every request of every User with that Role, so a rollback after R2-B would lock staff out. Therefore:
- R2-A, before any population table exists, ignores Permission names it does not know, and masks sensitive values in the Audit Log.
- R2-B refuses changes once a Baseline is locked, although only R2-C can lock one.

*Check:* API tests with an unknown name and with a locked Baseline; CI job `compat`.

### 6.3 Residents and Families

**D-72 One person, one Family, one RT.**
- Every active Resident belongs to exactly one Family. A Family is at one RT, and while it has active members exactly one of them is its head.
- A NIK is 16 digits or not known yet, and unique over everyone ever recorded, including those who died or left. The same holds for family card numbers.
- A NIK contains the birth date and the sex (for women the day is 40 higher). The form fills both in; when they differ from what is typed it warns and does not block, because some NIKs were issued with mistakes.
- Before the lock, people and Families can be corrected and deleted freely. After it they are never deleted (D-92).
- An RT where active Families live can be neither deactivated nor deleted (adds to D-21). Before the lock nothing else keeps it, because a Family that is deleted or corrected to another RT leaves no trace there. After the lock an RT that any Family ever used is never deleted; R2-C adds that with the lock (amended 2026-12-26).

*Check:* a test per rule; database constraints for unique numbers and the single head.

**D-73 Changes that are not events.** They start from the Family's page:
- **Correct** a field.
- **Move inside the Village** (Internal Move): one Family or many at once to another RT, on a date, because they moved or because the region tree changed.
- **Split or join:** members of one or more Families form a new one (a marriage, a new family card) or join an existing one, each with their new relationship.
- **Choose a head:** whenever the head dies, leaves or joins another Family and others stay, the same form asks who the head is now.

None of them changes how many people the Village has; D-81 says how they show in the recap. Moves, splits and joins carry a date and are voided with a reason like events, the newest first, and D-80's rules on dates and voids hold for them too (amended 2026-12-29). A correction counts on the day it is made; when that day's month is closed or Sent, D-81 says where. *Check:* tests per change and of the voids.

**D-74 The family card's own lists.** Religion, education, occupation, marital status and relationship are chosen from the lists on the family card (Dukcapil's), shipped with Pranata and not editable. They are stored as codes and printed in words, or in a book's own codes where the form has them (Appendix A). One value is Pranata's own, because Prodeskel does not tell the two apart: *Janda/Duda*, a marriage that ended by divorce or by death. Only an import sets it. It prints as JD or DD in B.1 and counts as incomplete until staff choose *Cerai Hidup* or *Cerai Mati*. *Check:* test of the mapping; a source note like `apps/api/data/SOURCE.md`.

**D-75 Finding people.** One search box takes part of a name, with small typos, or a full 16-digit NIK or family card number. A number matches only when complete, so a masked one cannot be guessed digit by digit. Filters: Hamlet, RW, RT, sex, age range, religion, education, occupation, marital status, citizenship, relationship, state (active, died, left), and NIK missing or not matching the birth date or sex. With 6,000 Residents, p95 is under 300 ms on the R1 server size. *Check:* integration tests; a timed test with 6,000 synthetic Residents.

### 6.4 Initial data

**D-76 Typing a village in.**
- Staff pick an RT and type one Family per screen, in the order of the family card. "Simpan, lanjut KK berikutnya" keeps the RT. While the region tree has no RT, the screen leads to Wilayah instead.
- The keyboard is enough: one key moves to the next field, and lists are chosen by typing.
- A Family can be saved with only what D-63 marks "to save". What is missing is counted per RT.
- Several Users can type at the same time.
- A NIK that is already used names the Family that has it. The same name with the same birth date elsewhere gives a warning.

*Check:* an e2e test types a Family of four with the keyboard alone, one key between two fields.

**D-77 Checked on paper, per RT.** The Check List prints an RT's Families with each member's name, sex, birth date and relationship, room for corrections, and empty lines for people who are missing. It holds no NIK or family card number, because it leaves the office. The RT head marks it by hand; staff correct the data and tick the RT as checked. A Family changed after the tick is shown at its RT. RT heads get no account. *Check:* golden test that finds no number; test of the tick.

**D-78 The lock.**
- Locking makes the data the Baseline: people per Hamlet by citizenship and sex, and Families per Hamlet. It is the opening balance of the first Monthly Recap; the User chooses this month or the next as that first month.
- It is refused, with a list of what to fix, while an RT with Families is not ticked, an active Family has no head, or someone's birth date or citizenship is missing. A missing NIK does not block.
- It needs Sudo Mode.
- It can be undone, with Sudo Mode, until the first change after it. That is any event, Internal Move, split or join, also one inside a single Hamlet that no column of the recap shows, and any corrected sex or citizenship. From then on never: voiding that change does not bring the undo back. A month that was closed without any change bars it until that month is reopened. Other corrections and Temporary Stays do not end it, and the undo keeps the ticks of the RTs (amended 2026-12-29).
- A person without a NIK, and an RT that changed since it was ticked, are shown as warnings (amended 2026-12-29).

*Check:* a test per refusal, and of the undo.

**D-79 Import before the lock.** Spreadsheet files fill Data awal: Prodeskel's list of family members, OpenSID's resident sheet, and the list the regency's civil registry exports from SIAK (Appendix B). Amended on 2026-12-25: Prodeskel's export turned out to be usable, so import moves from R2-D to R2-B and Prodeskel comes first. Amended on 2026-12-26: the table below says when a Family counts as recorded, and what happens to people who stand in the file twice. Amended on 2026-12-26: a number that starts with 0 is not one, and rows without a family card number are only joined where the file names their head; a file without Hamlets is asked for one per RW, and a second sheet with people refuses the file.

- A file is checked first, which writes nothing, and answers with a line per problem. Families without a problem that stops them are then taken over in one step; the others are listed for typing, and open in the family screen filled with what the file holds.
- The file is read and discarded, at the check and again at the take-over, in a process of its own with limits on memory and time, because a small file can ask for more memory than the server has. Checking the same file later is safe: Families that are already recorded are recognised and left alone.
- Imported Families still go through D-77. After the lock there is no import.

What a problem does:

| In the file | What happens |
|---|---|
| A NIK or family card number stored as a number | The whole file is refused with the reason: Excel keeps 15 digits, so the last one is already lost. A row without a person's name, such as a line of totals, may hold numbers |
| Family without a head, or with two; one family card number at two RTs; an RT that Wilayah does not have; a person without a name, sex or relationship; a NIK that is already recorded in another Family | The Family is not taken over and is listed for typing |
| A Family that is already recorded, typed or taken over earlier: its card number is; or all its usable NIKs are in one Family that has the same head and no other card number; or it has no usable number, and its RT has a head with the same name and birth date (when nobody knows the birth date, every member's name has to agree) | It is counted and left alone |
| A head with the name of one recorded in the same RT, while the birth dates are the same or one of them is not known, and one of the two has no NIK; or, for a Family without any usable number, such a namesake in any RT, since a move or a Hamlet chosen otherwise would have it recorded twice | The Family is not taken over and is listed for typing: a person decides whether it is the same |
| One person at two places in the file: the same NIK with the same name, such as a married child still on the parents' card; or two Families whose heads have the same RT, name and birth date and no differing NIKs | None of these Families is taken over; all are listed for typing with what the file holds |
| Someone else with the name and birth date of another person, in this Family or another, recorded or in the file, while one of the two has no NIK | The Family is taken over and the person is pointed out, as the family screen does (D-76) |
| Rows of one Family with the same name, birth date and relationship, and no differing NIKs | They are one person, taken over once and reported |
| A NIK that does not have 16 digits, stands in the file under different names, or equals a family card number; a family card number that does not have 16 digits | The Family is taken over and that number stays empty, because "not known yet" is allowed and a wrong number is not. Where two people have one NIK, both stay empty: the file does not say whose it is. A NIK that is recorded already is compared first |
| A NIK or family card number that starts with 0, in any layout | No province's code starts with 0, so it is a stand-in, such as those OpenSID makes up. The Family is taken over, that number stays empty and it is reported; what is listed for typing does not hold it either. Rows with the same temporary card number are still one Family. The family form is not changed |
| Rows without a family card number | Prodeskel's are one Family when they are neighbours with the same head, RW and RT. OpenSID's and SIAK's name no head, so each such row is a Family of its own: a head is taken over alone, and anyone else is listed for typing as a Family without a head, for a person to decide |
| A family card number without any digit, such as *BELUM ADA* | It counts as no card number |
| A second sheet of the same layout with its columns and at least one person | The whole file is refused, with words that ask for one file per sheet, since its people would be left out without a line. A sheet that lacks columns, such as *Kode Data* of OpenSID's template, is not a list |
| A birth date that cannot be read, lies in the future, or is missing; a cell that holds an error; a word in a list that nobody matched | The Family is taken over and that field stays empty |
| A birth date or sex that differs from the NIK | Both are taken over as they stand, and the person can be found by it (D-72 warns and does not block) |
| Age | Never read. Prodeskel computes it once and lets it go stale; Pranata computes it from the birth date |

- **Words the file spells its own way.** Hamlets come in several spellings, and Prodeskel's lists are longer than the family card's. Pranata matches what it knows, without regard to capitals, spaces and punctuation, and shows every other word once, with the number of people it concerns and a list to choose from. A name that two Hamlets share but for the word *Dusun* is asked about too. In a Village with RWs the RW and RT lead to the place; the Hamlet's name is then only compared, and a difference is reported.
- **What the file does not have** (father's and mother's name, scripts the person can read) stays empty and stops nothing.
- **Not read:** blood type and ethnicity (D-63), and everything else that D-63 does not name.

*Check:* tests with synthetic files of each layout, in the format the application really exports, with every line of the table above. A real export is never asked for, stored or committed.

### 6.5 Events and the monthly recap

**D-80 Population Events.** After the lock, only these change how many people the Village has:

| Event | Records besides the date |
|---|---|
| Birth | Family, name (may follow later; until then "Belum bernama"), sex, birth place; the parents' names come from the Family |
| Death | Resident, place |
| Arrival | From where; a whole new Family at once, or people joining one |
| Departure | To where; a whole Family at once, or some of its members |

- The date is not in the future. It is also not before an earlier recorded change that it builds on: nobody's place changes before it last changed, and nobody enters a Family before it came into being. The recap replays changes in the order in which they were recorded, so their dates have to follow it (amended 2026-12-29).
- An Arrival finds someone who left earlier by their NIK and reopens their record. For someone recorded as dead it is refused and points to voiding the Death.
- An event is never edited or deleted. A wrong one is voided with a reason, the newest of a Resident first, which puts back what it changed. The void is also refused while a later change relies on the Family that this one created, moved or used again; the answer names the change to void first. Someone whose Birth or first Arrival is voided stays in the database without their NIK and shows nowhere, so that the number is free for the right record (amended 2026-12-29).
- Someone who turns out to be missing after the lock is recorded as an Arrival, and someone who should never have been there as a Departure, both marked "koreksi pencatatan".

*Check:* tests per event, of the void order and of a return.

**D-81 The recap adds up.** For every Hamlet and column, opening plus what was recorded equals closing, and each month opens with the closing of the one before.

| What was recorded | Column of B.3 |
|---|---|
| Birth, Death, Arrival, Departure | *lahir*, *meninggal*, *datang*, *pindah* |
| Internal Move, split or join between two Hamlets | *pindah* in the old Hamlet's row, *datang* in the new one's |
| Corrected sex or citizenship of someone an earlier month counted | *pindah* under the old value, *datang* under the new one |
| Void of anything an earlier month counted | the opposite movement: *datang* after a Death or Departure, *pindah* after a Birth or Arrival, both rows back after a move |

"Earlier" means the Baseline, or a month that is closed or Sent (D-82).

- A change counts in the month of its date. When that month is closed or Sent, or lies before the first recap month, it counts in the first open month. A corrected sex or citizenship has no date of its own and counts in the month in which it is made, or in the first open month if that is later. So a correction made in January counts in January, also while December is still open (amended 2026-12-29).
- An open month is computed from the facts as they stand. A mistake that is voided or corrected before the month is closed leaves no trace in it: a girl typed as a boy and corrected two days later is one girl born. What an earlier month counted is never touched; it is put right by the opposite movement, for a void in the first open month and for a correction in the month of the rule above.
- The number of Families has only an opening and a closing column. It follows Families that come into being, end, or move between Hamlets.
- The Mutation Register of a month lists the events that month counts, births included, so that both books agree. It lists people who came into the Village or left it, and voids of that. Moves between Hamlets, and corrections of sex or citizenship, are only in the columns and notes of B.3, so *datang* and *pindah* there can be higher than the number of lines in B.2 (amended 2026-12-29).
- The notes column explains in words everything beyond an ordinary event of that month: the real date of a late one, moves between Hamlets, corrections and voids. It names no person.
- The screen compares the newest open month's closing with a count of active Residents. A difference is a defect: it is shown and logged as an error, and no month can be closed while it is there. When the recorded changes contradict each other so that a month cannot be computed, the open months show no figures, the same is logged, and recording goes on (amended 2026-12-29).

*Check:* property test (D-91).

**D-82 Closed for signing, final once sent.** The paper the village head signs must be what Pranata keeps, so a month passes through three states:
- **Open.** Its figures follow the facts. A print of it says "KONSEP" on every page.
- **Closed.** Possible once the month has ended and every earlier one is Sent; the Baseline, stored as the month before the first, needs no sending. The recap, that month's Mutation Register and the figures of D-89 are stored together with both PDFs, and those PDFs are what is signed. If a mistake turns up at signing, the month can be reopened; it is then as if it had never been closed.
- **Sent.** Recorded with the date the report went to the district and an optional note. It needs Sudo Mode, and nothing reopens the month. The request says which closing the User looked at, and is refused when the month was reopened and closed again since (amended 2026-12-29). The date is after the last day of the month and not in the future.

The PDFs are stored in the database, so a backup never has the figures without them (amended 2026-12-29). Printing a closed or Sent month always gives the stored PDF. *Check:* tests of each step and refusal; a changed layout leaves a stored print as it was.

**D-83 Temporary Stays.** Recorded apart from Residents, with the fields of B.4 and their host. The departure date is added later. A wrong one is voided with a reason. The identity number is treated like a NIK (D-68). They never count in a recap or a public figure. *Check:* test that the counts do not move.

**D-84 What waits.** The dashboard shows Users with `resident.write`, before the lock, how far each RT is; after it, every month that has ended and is not Sent, and how many Residents have no NIK and Families no card number. *Check:* tests.

### 6.6 Printing

**D-85 PDFs rendered by the API.** Typst is embedded in the API. Layouts and fonts are compiled into the binary, and a layout sees only the data it is given: no network, no files. R3's letters use the same engine. *Check:* a golden test per print compares its text and page count; `cargo deny`; an ADR.

**D-86 Books follow the official forms.**
- Columns, headings and column numbers are those of Appendix A, kept as data, so that a new regulation changes a definition and not a program.
- Each book carries the Village's name with district and regency, its period, and two signatures: "Mengetahui, Kepala Desa" and "Sekretaris Desa". The names come from the active Tenures, with Pj. or Plt.; the print dialog lets the User pick another Official. The secretary has no kind of Position of their own: Pranata takes the first Position whose name begins with "Sekretaris" (amended 2026-12-29). The signers of B.2 and B.3 are chosen at closing.
- Paper is F4 (215 × 330 mm) unless the User picks A4. Wide books are landscape. Every page has its number, the number of pages and the print date.
- In B.1 one Family follows another. "Satu keluarga per halaman" is an option, since the form's instructions ask for it.

*Check:* golden tests; review against the regulation's annex.

**D-87 Printing fits the small server.** One print is rendered at a time; others wait their turn. Every print is rendered in parts of at most 250 rows, which are then joined, because one large table needs more memory than the server can spare (ADR 0012). A Hamlet of 2,000 Residents prints as B.1 within 20 seconds and adds at most 300 MB to the API's memory. R2-B starts by measuring this on the R1 server size, before any layout is written. *Check:* a timed test in CI job `perf`.

**D-88 Prints leave a trace.** Each print about people writes an Audit Entry: which one, its filter, whether it held full numbers, and which Residents were in it. The last part is there from the first print on, because the Audit Log cannot be completed afterwards. For the same reason the entry of B.4, whose people are no Residents, lists the Temporary Stays that were in it (amended 2026-12-29). B.1, B.4, the print of D-94 and lists printed with "Sertakan NIK" hold them; they need `resident.sensitive` and Sudo Mode. *Check:* tests.

**D-94 One resident's data, when they ask.** "Data dan riwayat warga" prints every field of D-63 for one Resident with full numbers, their address and relationship, their events and moves, and what was done with their data: recorded, changed, revealed or printed, each with its date and time. It answers a request under UU 27/2022 art. 32, which is due within 3×24 hours.
- It shows the Role of the User who acted, not their name; the Audit Log has the name.
- It has two tables: "Peristiwa dan perpindahan", what happened to the person, and "Riwayat penggunaan data", what the office did with their data. An event that was voided stays in the first with that mark, and one marked "koreksi pencatatan" (D-80) says so, since nobody came or left. After a void or a late record the two tables can differ, and should (amended 2026-12-29).
- It leaves out the other members of the Family, whose data is their own.
- Checking who asks, and for whom a parent may ask, is the office's work. The checklist of D-66 says so.

*Check:* a golden test; a test that a print, a reveal and a change made by three Users all appear.

### 6.7 Public figures

**D-89 Figures without faces.** The home page section, placed after Region, and `/penduduk` show, with the date they hold for: people, Families, men and women, people and Families per Hamlet, age bands (0–4, 5–14, 15–24, 25–59, 60 and over), education and occupation.
- They are taken and stored at the lock, and again when a month is closed. Those of the lock are shown at once, those of a month once it is Sent. They do not follow daily edits. R2-C stores them from the first lock on; R2-D shows them.
- A month's figures describe the people in its closing column, so the public total equals the reported one. Age is taken on the last day of the month, education and occupation as recorded on the day of closing.
- No figure crosses two properties. An education or occupation with fewer than 5 people is folded into "Lainnya", and so is the next smallest while "Lainnya" stays under 5. Any other figure from 1 to 4 reads "kurang dari 5".
- Since a figure can be subtracted from a total that is shown, hiding only the small one is not enough (amended 2026-12-29 in plan R2-D). Men and women, people per Hamlet, Families per Hamlet and the age bands are each such a group:
  1. With no figure from 1 to 4, all are shown as they are.
  2. When the group adds up to 1 to 4, every figure that is not 0 reads "kurang dari 5".
  3. Otherwise each figure from 1 to 4 reads "kurang dari 5", and the smallest of the others reads "5 atau lebih". Further ones follow, from small to large and of two alike the earlier first, until the hidden figures add up to at least 4 for each small one and 5 for each other one. Then each small one can still be 1, 2, 3 or 4.
  4. When rule 3 runs out of figures, every figure of the group that is not 0 reads "tidak ditampilkan".
- A 0 is shown as 0. A Hamlet where nobody lives is not listed.
- Education and occupation need not add up to the total of people, since some have none recorded. The occupation "Lainnya" (number 99) is part of the line "Lainnya", and so is a stored word that the release does not know. When all that is folded stays under 5 and nothing is left to add, the line reads "Lainnya: kurang dari 5".
- Accepted limits, since none matters in a village of ordinary size (amended 2026-12-29 in plan R2-D). A group that adds up to only a handful of people can be narrowed or read: five age bands with one person each, or five or more Hamlets with one Family each. The rule is public, because this repository is. Someone who uses it, knowing that the smallest of the other figures is the one hidden, can narrow a small figure and, in rare exact ties, read it: [4, 39, 39] shows "kurang dari 5", "5 atau lebih" and 39 with a total of 82, and only 4 fits. The number of people with no education or occupation recorded is the total less the lines, when both are numbers. It may be 1 to 4, but identifies nobody by itself. Each group is hidden on its own, so what one says about another, such as that the Families of a Hamlet are at most its people, is not considered.
- Another accepted limit does matter in a village of ordinary size: "no figure crosses two properties" holds within one month, not between two (amended 2026-12-29 in plan R2-D). Someone who compares two published months can work out a small figure, and what one person is:
  - January shows 5, 212, 430 and 556 people per Hamlet. In February one person has left the first Hamlet, and the page shows "kurang dari 5", "5 atau lebih", 430 and 556, with a total one lower. If nothing else changed, the first Hamlet has 4.
  - In a month whose only change is one departure or death, the groups that counted the person drop by one: Hamlet, sex, education, occupation, when the Family goes too Families, and the age band unless birthdays moved others in or out of it. Whoever knows who left can read that person's education and occupation where those figures are shown as numbers.
  - Showing no history does not prevent this: visitors can note the figures, and web archives keep copies.
- The home page section shows the four totals and the age bands. The figures per Hamlet, education and occupation are on `/penduduk` only (amended 2026-12-29 in plan R2-D).
- Religion, marital status and citizenship are not published.
- Before the lock the section and the page do not exist.

*Check:* tests of the folding; e2e; the budgets of D-07 and D-08 with `/penduduk` in the k6 mix.

### 6.8 Quality and records

**D-90 Demo residents.** `just seed demo` and the e2e seed add synthetic residents: invented names, and numbers that start with 99, which no province has. The demo seed also locks the Baseline and fills an open month with every kind of event and move. The e2e seed stays unlocked, because its first specs type, import and delete Families; a later Playwright project locks it. For the compatibility test, `load/lock.sh` locks it and records every kind of change, so that the previous release is tried on a locked Baseline (amended 2026-12-29). A Sent month cannot be seeded, because a month has to end first; tests with a fixed clock cover it. Both seeds need `demo` (D-65). *Check:* seed test.

**D-91 Proven sums.** The rules of D-72, D-73, D-78, D-80 to D-83 and D-89 are written test-first (D-39). A property test plays random sequences of events, moves, splits, corrections, voids, closings, reopenings and sendings under a fixed clock, and checks that every row balances, that every month opens where the last one closed, that a closed or Sent month never changes, that reopening leaves no trace, and that the newest closing equals a count of active Residents. *Check:* CI job `test`.

**D-92 Kept for good.** After the lock the database lets the application delete no Resident, Family, event, stay or Sent recap, and not the Baseline once anything was recorded. A month that is only closed is deleted when it is reopened (D-82; amended 2026-12-29). A resident's request to delete is answered by correcting the record. The Retention Schedule and Destruction, listed under R2 in the R1 spec, move to R3: letters are the first records that may ever be destroyed. *Check:* test that a delete fails for the app role after the lock.

**D-93 Strict traceability per release.** `check-trace-strict` takes the release it judges, so that R1's gate (item 1 of the checklist in `docs/release.md`) stays green while R2's later plans are unwritten. Until R2-A brings this, the strict check fails wherever this document is present. *Check:* tests of `tools/trace`.

## 7. Plans and their order

Each plan ends in a release that can be deployed on its own.

| Plan | Content | Done when |
|---|---|---|
| **R2-A Protected server** | Encrypted volume, `just unlock`, the switch, the guide, readers first, strict trace per release | Staging has been rebuilt on an encrypted volume and restored; a reboot and an unlock are rehearsed |
| **R2-B Residents and Families** | Permissions, entry, import, search, Check List, filtered lists, one resident's data, the PDF engine | Staff can fill the village from Prodeskel's file and type in the rest; a village with an OpenSID or SIAK file can do the same |
| **R2-C Events and books** | The lock, events, moves, the recap, B.1 to B.4, Temporary Stays | The demo village's open month adds up, and tests with a fixed clock close and send two months in a row |
| **R2-D Public figures** | `/penduduk`, the home page section | The public site shows the figures of the last Sent month |

- **R2-A comes before Sidomukti's production server** (item 9 of the R1 checklist), so that it is encrypted from its first day. A server that exists by then is rebuilt and restored.
- **Entry overlaps building.** Even with an import, correcting and checking a village takes weeks; it starts on R2-B while R2-C is built.
- **R2 is finished** when Sidomukti has locked its Baseline, has sent one Monthly Recap printed from Pranata, and shows its figures on the public site.

## 8. Stack additions (versions checked on crates.io, 2026-12-25)

| Area | Choice | Version |
|---|---|---|
| PDF | typst, typst-layout, typst-pdf (Apache-2.0), with our own `World` | 0.15.1 |
| Joining the parts of a print | lopdf (MIT) | 0.48.0 |
| PDF text in tests | pdf-extract (MIT), as a dev-dependency | 0.12.1 |
| PDF fonts | Liberation Serif and Sans (OFL), bundled | — |
| Spreadsheet import (R2-B) | calamine (MIT) | 0.41.0 |
| Property tests | proptest, as a dev-dependency | checked when added |

`rust_xlsxwriter`, which the R1 spec kept in reserve, is not needed.

## 9. Left to the builder

Plan R2-C settled three of these (2026-12-29). Changes are stored as one table of dated changes, each with what it did, and the recap is computed from them; the plan explains the rules. Stored PDFs live in the database, and waiting prints take turns as R2-B built it. A void that would leave a Family without a head, or with two, asks for the relationships.

- Table, column and endpoint names, following `CONTEXT.md` and the patterns of the existing modules (typed IDs, stale-write check, Audit Entry in the same transaction).
- How the role recognises a second disk, and how CI gets a machine that can test an encrypted volume.
- The source of the family card's lists.
- The layout of screens within the admin's frame, and how `/penduduk` draws its figures without a chart library.

## 10. Facts from the maintainer

1. **Prodeskel's export.** Answered on 2026-12-25: the list of family members can be downloaded as XLS, with one row per person. Appendix B has its columns. So D-79 moves to R2-B. The maintainer looked at the real file; it holds residents' data, so nothing of it, not even a count, enters this repository.
2. **Where the server will be.** Still to come: the provider and country of Sidomukti's production VPS and of its backup bucket. Both must be in Indonesia before the first real resident is typed. Staging may stay where it is: it runs with `demo`.

## 11. Calls made during writing

The maintainer chose the order (population before letters), approach A of 4.1, the list of prints and the print of D-94, and first said that Sidomukti has no file; section 10 corrects that. The rules of D-72, D-78 and D-80 to D-82 restate the archive's glossary and ADR 0003, which the maintainer was shown and did not change. The rest are the author's proposals and can be corrected:

- **What is not collected** (D-63) and that residents cannot be downloaded as a spreadsheet (D-62).
- **Three Permissions** (D-67), with the lock and Sent under `resident.write` and protected by Sudo Mode instead of a fourth one.
- **The first six digits** as the only visible part of a number, and an Audit Entry for every reveal (D-68).
- **No 30-day sign-in** for Users with a population Permission (D-70).
- **The lock can be undone** until something is recorded after it (D-78). The archive never allowed it.
- **Moves between Hamlets, and corrections and voids of what an earlier month counted,** go into the *datang* and *pindah* columns with a note, so that every row balances (D-81). The form has no column of its own for them.
- **A closed state before Sent** (D-82), so that the signed paper and the stored month are the same, and a mistake found at signing can still be put right. The archive had only Sent.
- **A `demo` value of the switch** (D-65), so that staging can be anywhere and never holds real residents.
- **Births in B.2.** The form has no column for them. They are listed among the additions with "Lahir" in the column for where someone came from, so that the register agrees with the recap.
- **F4 paper and the two signatures** as defaults (D-86), and the numbers of D-75 and D-87.
- **A Role instead of a name** in the history a resident receives (D-94).
- **What an import does with a wrong number** (D-79): it leaves the number empty and takes the Family over, instead of leaving the whole Family to be typed.
- **What is public** (D-89): no religion or marital status, figures that follow the last Sent month, and 5 as the smallest number shown.
- **Destruction moves to R3** (D-92).

## Appendix A. Columns of the books

From the annex of Permendagri 47/2016, as transcribed in the archive's `docs/research/village-regulations.md`. Compare with the annex itself before a layout is final; its pages are scans (<https://peraturan.go.id/files/bn1100-2016.pdf>). Plan R2-C compared the columns with a copy of the annex on another village's website, and they agree; that scan could not be reached, so the R2-C checklist in `docs/release.md` still asks for it (amended 2026-12-29).

**B.1 Buku Induk Penduduk**, 16 columns: 1 *nomor urut*; 2 *nama lengkap/panggilan*; 3 *jenis kelamin* (L, P); 4 *status perkawinan* (K married, BK not married, JD widow or divorced woman, DD widower or divorced man); 5 *tempat lahir*; 6 *tanggal lahir*; 7 *agama*; 8 *pendidikan terakhir*; 9 *pekerjaan*; 10 *dapat membaca huruf* (L Latin, D regional, A Arabic, AL, AD, ALD); 11 *kewarganegaraan*; 12 *alamat lengkap*; 13 *kedudukan dalam keluarga* (KK head, Ist wife, AK child, AA adopted child, Pemb helper; others in words; AA is never printed, because the family card's list (D-74) has no word for an adopted child, who is recorded as a child; amended 2026-12-29); 14 *NIK*; 15 *nomor KK*; 16 *keterangan*.

**B.2 Buku Mutasi Penduduk Desa**, per month, 13 columns: 1 number; 2 name; 3 birth place; 4 birth date; 5 sex; 6 citizenship; additions: 7 *datang dari*, 8 date; removals: 9 *pindah ke*, 10 date of the move, 11 place of death, 12 date of death; 13 notes.

**B.3 Buku Rekapitulasi Jumlah Penduduk**, per month, one row per Hamlet and a total, 33 columns:

| Columns | Content |
|---|---|
| 1–2 | Number, Hamlet |
| 3–6 | Opening: WNA L, WNA P, WNI L, WNI P |
| 7–9 | Opening: heads of family (*KK*), family members, people. Members exclude the heads, so 9 = 7 + 8 |
| 10–13 | *Lahir*: WNA L, WNA P, WNI L, WNI P |
| 14–17 | *Datang*: the same four |
| 18–21 | *Meninggal*: the same four |
| 22–25 | *Pindah*: the same four |
| 26–29 | Closing: the same four |
| 30–32 | Closing: heads of family, members, people (32 = 30 + 31). The annex prints "(31+32)" over column 32, a slip; the book prints "(30+31)", as the annex's own instructions say (amended 2026-12-29) |
| 33 | Notes |

**B.4 Buku Penduduk Sementara**, per year, 15 columns: 1 number; 2 name; 3–4 sex (L, P); 5 identity number or document; 6 birth place and date, or age; 7 occupation; 8 *kebangsaan*; 9 *keturunan* (country of origin); 10 arrived from; 11 purpose; 12 name and address of the host; 13 arrival date; 14 departure date; 15 notes.

## Appendix B. Files the import reads

From the archive's `docs/research/import-formats.md`, which also lists the quirks of each file.

**OpenSID** (`.xlsx`, `.xlsm`; sheet `Data Penduduk`; the first row holds the keys, in any order; reading stops at a row with `###` in column B). Used keys: `alamat, dusun, rw, rt, nama, no_kk, nik, sex, tempatlahir, tanggallahir, agama_id, pendidikan_kk_id, pekerjaan_id, status_kawin, kk_level, warganegara_id, nama_ayah, nama_ibu, status_dasar, ket`. Coded columns hold a number or a label. The numbers are Dukcapil's, except that OpenSID's occupations end with 89 *Lainnya*, which is 99 here; a number above it is asked about. Rows whose `status_dasar` is not "HIDUP" are skipped and reported. Pranata's own empty template is this sheet with these keys.

**SIAK** (`.xls`, one header row, one row per person, labels instead of codes). Used columns: `Nomor KK, NIK, Nama Penduduk, Status, Tempat Lahir, Tanggal Lahir, Kelamin, Ayah, Ibu, Status Kawin, SHDK, Agama, Alamat, RW, RT, Pendidikan, Pekerjaan`. RW and RT are numbers without leading zeros. It names no Hamlet: the RW, numbered across the Village, leads to it, and in a Village without RWs the User names the Hamlet of each RW in the file, and of the rows without one. Rows of one Family in two RWs are two places. It has no citizenship either: everyone is taken as WNI, and the report says so. The columns about officers and change dates are personal data of civil servants and are not read. `Status` is the living status: a row is read when it says *Hidup* or nothing, and is otherwise skipped and reported. These words were not seen in a real file.

**Prodeskel** (`.xls`, the old binary format BIFF; sheet `Worksheet`; titles in row 1; one row per person). Columns: `RW, RT, Dusun, Alamat, Kode Keluarga, Nama Kepala Keluarga, No., NIK, Nama Anggota Keluarga, Jenis Kelamin, Hubungan, Tempat Lahir, Tanggal Lahir, Usia, Status, Agama, GDarah, Kewarganegaraan, Etnis / Suku, Pendidikan, Pekerjaan`.

- `Kode Keluarga` is the family card number. It and `NIK` are text that starts with `_`. `Tanggal Lahir` is text, `dd/mm/yyyy`. `RW` and `RT` are numbers.
- `Status` is *Belum Kawin*, *Kawin* or *Janda/Duda*. `Hubungan` is *Kepala Keluarga, Istri, Suami, Anak Kandung, Anak Tiri, Ibu, Mertua, Famili lain* and others. `Pendidikan` follows the pattern *Sedang* or *Tamat* X*/sederajat*: *Tamat* X is X itself, and *Sedang* X is the level finished before X, since the family card asks for the last one finished.
- The same Hamlet is spelled in several ways.
- Seen in real files, and the reason for D-79's table: a NIK of 12 to 18 digits, a NIK that stands twice or equals the family card number, a family card number of 15 digits, a Family without a head, a birth date or sex that differs from the NIK, a stale age.
- Not in the file: father's and mother's name, and scripts the person can read.
- Not read: `Usia`, `GDarah`, `Etnis / Suku`. `Nama Kepala Keluarga` only helps to group rows without a family card number.
