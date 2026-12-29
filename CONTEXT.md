# Pranata

Pranata is a village website and administration product for many Indonesian villages: a public site for residents plus an admin area where village staff run the village's records and site content. Each village runs its own Installation.

This glossary names the domain. Code, tests and documents use these terms; the Indonesian words appear only in the UI.

## Language

### Deployment

**Installation**:
One running deployment of Pranata on its own VPS, serving exactly one Village with its own database.
_Avoid_: Tenant, instance, site

**Village**:
The single Indonesian village (desa) an Installation belongs to and publishes for.
_Avoid_: Desa (in code), tenant, client, organisation

**Setup Wizard**:
The first-run flow in which the first Administrator enters the Village Code and the Village's settings; an Installation without a completed Setup Wizard serves nothing else.
_Avoid_: Onboarding, install script

### Village

**Village Code**:
The Village's 10-digit government region code (Kepmendagri), which fixes its name, its district, regency and province, and its time zone from a dataset bundled with Pranata.
_Avoid_: Kode desa (in code), village ID

**Village Settings**:
The Village's own choices that are not fixed by its Village Code: logo, primary colour, Hamlet naming, office hours, contact details, social links, and the optional external service URL.
_Avoid_: Config, preferences

**Vision and Mission**:
The Village's current vision statement and ordered missions, together with the RPJMDes period they belong to.
_Avoid_: Visi misi (in code), goals

**Region Unit**:
Any node of the Village's internal region tree: a Hamlet, an RW, or an RT. It is deactivated, never deleted, once in use.
_Avoid_: Area, zone, wilayah (in code)

**Hamlet**:
The top-level Region Unit below the Village, called dusun by default and by a Village-chosen name elsewhere (banjar, jorong, lingkungan).
_Avoid_: Dusun (in code), district, sub-village

**RW**:
The optional middle Region Unit, belonging to one Hamlet and numbered uniquely across the Village.
_Avoid_: Rukun warga (in code), block

**RT**:
The lowest Region Unit, belonging to one RW (or to one Hamlet when the Village has no RW level) and numbered uniquely within it.
_Avoid_: Rukun tetangga (in code), neighbourhood

**Position**:
A post in the Village government that Officials hold, such as village head, secretary, or the head of one Hamlet.
_Avoid_: Jabatan (in code), role, title

**Tenure**:
One period during which an Official holds a Position, either permanently (definitif), as a temporary appointee (Pj.), or as an acting holder (Plt.); a Position has at most one active Tenure, and Tenures are never deleted.
_Avoid_: Term, assignment, masa jabatan (in code)

**Official**:
A person holding or having held a Tenure in the Village government (perangkat desa). An Official need not be a User.
_Avoid_: Staff, officer, perangkat (in code)

**Institution**:
A body outside the Village government (BPD, LPM, PKK, BUMDes and the like) with an ordered list of members, none of whom sign letters.
_Avoid_: Organisation, lembaga (in code)

**Indeks Desa Edition**:
The ministry's score, status and dimension scores for the Village for one data-collection year, on either the Indeks Desa scale (0–100) or the older IDM scale (0–1).
_Avoid_: Ranking, IDM score (for current editions)

**Landmark**:
A place of public interest shown on the village map, such as a school, health post, mosque or field, with a name, category and coordinates; deactivated, never deleted, once published.
_Avoid_: POI, place, marker, titik penting (in code)

### Population

**Resident**:
A person recorded as living in the Village, with an NIK when one is known; once the Baseline is locked never deleted, only made inactive by a Death, a Departure, or the Void of the Birth or Arrival that added them.
_Avoid_: Citizen, person, warga, penduduk (in code)

**NIK**:
A person's 16-digit national identity number, unique across every Resident the Installation has ever recorded.
_Avoid_: ID number, KTP number

**Family**:
One family card (Kartu Keluarga): its number, which may not be known yet, its head, and its address at one RT; every active Resident belongs to exactly one.
_Avoid_: Household, KK (in code), keluarga (in code)

**Check List**:
The printed list of one RT's Families, without NIK or family card numbers, that the RT head marks by hand before the Baseline is locked.
_Avoid_: Verification form, daftar periksa (in code)

**Baseline**:
The population as it stood when the Village locked its initial data, which is the opening balance of the first Monthly Recap; after it, people join only through Births and Arrivals. The lock can be undone until the first change is recorded after it.
_Avoid_: Initial data (once locked), go-live, opening import

**Population Event**:
A dated Birth, Death, Arrival or Departure of one Resident: after the Baseline, the only thing that changes how many people the Village has. It is ended by a Void, never edited or deleted.
_Avoid_: Event (reserved for village activities), mutation, peristiwa (in code)

**Birth**:
The Population Event that adds a newborn to a Family of the Village, wherever the birth took place.
_Avoid_: Kelahiran, lahir (in code)

**Death**:
The Population Event that makes a Resident inactive because they died.
_Avoid_: Kematian, meninggal (in code)

**Arrival**:
The Population Event that adds a person moving into the Village, reopening their earlier Resident record if they once lived here.
_Avoid_: Kedatangan, datang (in code), move in

**Departure**:
The Population Event that makes a Resident inactive because they moved out of the Village.
_Avoid_: Kepindahan, pindah (in code), move out, transfer

**Internal Move**:
A dated change of a Family's RT inside the Village, because the Family moved or because the region tree changed; it is not a Population Event.
_Avoid_: Region correction, transfer, mutation

**Split or Join**:
A dated change in which members of one or more Families form a new Family or enter an existing one; it is not a Population Event (`regroup` in code).
_Avoid_: Transfer, household change, pisah KK (in code)

**Void**:
The taking back, with a reason, of a Population Event, Internal Move, Split or Join, or Temporary Stay that was wrong. The record stays and is marked, and a Void is never taken back.
_Avoid_: Cancel, delete, undo (reserved for the lock), batal (in code)

**Record Correction**:
A mark on an Arrival or Departure which says that nobody moved: the person had been missing from the records, or should never have been in them.
_Avoid_: Correction (a changed field of a Resident), koreksi pencatatan (in code)

**Monthly Recap**:
The per-Hamlet count of Residents and Families for one month with everything that changed it (Permendagri 47/2016 book B.3).
_Avoid_: Monthly report, rekap (in code)

**Closed**:
The state of a Monthly Recap whose figures and prints are fixed so that they can be signed; it can be reopened until it is Sent.
_Avoid_: Final, locked (reserved for the Baseline), ditutup (in code)

**Sent**:
The state of a closed Monthly Recap that has been reported to the district; it is never reopened, and a later change dated in that month counts in the first open month.
_Avoid_: Final, submitted (reserved for website items), terkirim (in code)

**Resident Register**:
The book of all active Residents, Family by Family (Permendagri 47/2016 book B.1).
_Avoid_: Buku induk (in code), population list

**Mutation Register**:
The month-by-month book of Population Events that are not voided, and of the void of an event that an earlier month counted (Permendagri 47/2016 book B.2).
_Avoid_: Buku mutasi (in code), event log

**Temporary Stay**:
One stay in the Village by a person who is not a Resident, from arrival to departure, recorded with their host; voided with a reason, never deleted, and never part of a population count.
_Avoid_: Temporary Resident, visitor, guest, penduduk sementara (in code)

**Temporary Stay Register**:
The yearly book of Temporary Stays that are not voided, in order of arrival (Permendagri 47/2016 book B.4).
_Avoid_: Buku penduduk sementara (in code), guest book

**Public Figures**:
The counts of the Baseline or of the last Sent Monthly Recap as the public site shows them, with small ones folded or hidden.
_Avoid_: Statistics, demographics

### Website

**Draft**:
The state of a website item that is saved but not shown on the public site.
_Avoid_: Unpublished, pending

**Submitted**:
The state of a Draft that its author, who cannot publish, has handed in for someone with the publish Permission to review.
_Avoid_: Pending, in review, awaiting approval

**Published**:
The state of a website item that is shown on the public site; unpublishing returns it to Draft.
_Avoid_: Live, active, terbit (in code)

**Slug**:
The URL name of a website item, fixed when the item is first Published; a later explicit change keeps the old Slug as a redirect.
_Avoid_: Permalink, path

**News Post**:
A dated report on the public site, filed under one Category.
_Avoid_: Post, article, berita (in code)

**Announcement**:
A notice with a start and end date, shown on the home page only while it is in effect.
_Avoid_: Notice, pengumuman (in code)

**Event**:
A scheduled village activity with a start and end time, location and Category, which may be cancelled while staying listed.
_Avoid_: Activity, agenda (in code)

**Page**:
Undated free-form content placed under one of the public site's fixed parent menus.
_Avoid_: Static page, halaman (in code)

**Album**:
An ordered set of photos, each with an optional caption, from one village occasion.
_Avoid_: Gallery (for a single album), galeri (in code)

**Important Contact**:
A phone number residents may need, with a short description, grouped by Contact Category.
_Avoid_: Contact, kontak penting (in code)

**Contact Category**:
A Village-defined, ordered label that Important Contacts are grouped under on the public site; one in use is kept.
_Avoid_: Category (reserved for News Posts and Events), kategori kontak (in code)

**Partner**:
An organisation whose logo appears, in a Village-chosen order, in the home page partner strip.
_Avoid_: Sponsor, mitra (in code)

**Transparency Document**:
An official planning, budget or regulation file published for download, tagged with a document type and fiscal year.
_Avoid_: Attachment, file, dokumen (in code)

**APBDes Summary**:
The public summary of one fiscal year's village budget: its version and adoption date, income per source, spending per bidang, financing, and optionally its realisation per semester; totals are computed, amounts are whole rupiah.
_Avoid_: Budget, anggaran (in code)

**Category**:
A Village-defined label shared by News Posts and Events, with a built-in default.
_Avoid_: Tag, topic, kategori (in code)

**Quick Link**:
A Village-chosen shortcut to a page of the public site, shown under the home page search box.
_Avoid_: Popular search, tag, tautan cepat (in code)

**Home Hero**:
The photo, heading, lead text and button at the top of the home page.
_Avoid_: Banner, slider

**Head's Welcome**:
The village head's welcome text and portrait, signed by the active Tenure of the village head Position.
_Avoid_: Greeting, sambutan (in code)

**Media Asset**:
An uploaded image or document, stored once with its metadata stripped, from which display variants are derived.
_Avoid_: File, upload, attachment

### Access

**Permission**:
One action the system allows or denies, drawn from a fixed catalogue defined by Pranata itself.
_Avoid_: Right, privilege, hak akses (in code)

**Role**:
A named set of Permissions that a Village defines for itself.
_Avoid_: Group, peran (in code)

**Administrator**:
The built-in Role that always holds every Permission and cannot be edited; an Installation always has at least one active User with it.
_Avoid_: Admin, superuser, root

**User**:
A person who signs in to the admin area on behalf of the Village with a username that is never changed or reused, holding exactly one Role; never deleted, only deactivated.
_Avoid_: Account, staff, operator, pengguna (in code)

**Session**:
A signed-in User's server-side login, identified by a cookie.
_Avoid_: Token, login

**Sudo Mode**:
A short window after re-authentication during which a User may perform sensitive actions.
_Avoid_: Elevated mode, admin mode

**Passkey**:
A WebAuthn credential a User registers to sign in without a password.
_Avoid_: Security key, biometric login

**Access Link**:
A single-use, short-lived link an Administrator (or the server CLI, for the first Administrator) hands to a User so they can set their own password, used both for a new User and to restore a User's access.
_Avoid_: Invite, reset link, magic link, temporary password

**Audit Entry**:
One immutable record of who did what to which object, when, and what changed.
_Avoid_: Activity, history, event

**Audit Log**:
The complete, append-only collection of Audit Entries for an Installation.
_Avoid_: Activity log, history

## Reserved for later releases

These terms are defined in the archived attempt and will be restated here when their release is designed: Letter Type, Layout, Service Letter, Recorded Letter, Letter Number, Issued, Cancelled, Verification Code, Outgoing Letter Agenda, Retention Schedule, Destruction (R3); Letter Request, Complaint (R4).
