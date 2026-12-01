# R1-C Website Content Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Village staff can write, submit, publish and unpublish every website item the spec names: News Posts, Announcements, Events, Pages, Albums, Important Contacts and Transparency Documents. Publishers also keep the status-less lists (Categories, Contact Categories, Partners, Quick Links), the Home Hero and the Head's Welcome. Budget officials keep the APBDes Summary. Every item has a public read endpoint ready for the public pages of Plan R1-D, and so does a search across the public content. The admin home becomes a dashboard. The plan also picks up the carry-over the R0, R1-A and R1-B plans left for R1-C.

**Architecture:** All rules live in the `pranata` crate. The seven workflow kinds share one `content_items` table (title, Slug, status, author, timestamps, search text), and each kind keeps its own fields in a detail table keyed by the item id. One `content` module owns the state machine, the edit rules, Slugs and redirects. Generic admin routes under `/api/admin/content/*` list items and move them between states. Each kind adds its own create, read and update routes and its public reads under `/api/public/*`. Status-less lists get their own small tables. Single-record content (Home Hero, Head's Welcome) stays in columns of the `village` row, as R1-B did for village-wide values. Writes that change a public page record an Audit Entry and enqueue the purge job in their transaction (Task 2's shared helpers), and answer without either when nothing changed. The admin screens live under `/admin/situs/*` in `apps/web`.

**Tech Stack:** As R0, R1-A and R1-B (spec section 8), plus the Rust crate `moxcms` 0.9.2 (pure-Rust colour management, Task 1), checked on crates.io on 2026-12-02. Re-check it when you add it and use the latest stable. The PostgreSQL extensions `unaccent` and `pg_trgm` ship with the `postgres` image's contrib modules (Task 19). No new npm package; the shadcn `alert` component is added through the shadcn CLI in Task 18.

**Spec:** `docs/superpowers/specs/2026-11-24-pranata-r1-cms-design.md` (D-03, D-06, D-09, D-12, D-14, D-15, D-16, D-17, D-18, D-23, D-24, D-25, D-26, D-27, D-28, D-31, D-33, D-35, D-38, D-39). Also read `CONTEXT.md` (Website section), the R0 plan's roadmap row for R1-C, and its "Carry-over to the Website content plan (R1-C)" section, which this plan picks up in full (see the table at the end).

## Global Constraints

- Every R0, R1-A and R1-B global constraint still holds:
  - atomic Conventional Commits with a DCO sign-off (`git commit -s`) and the session's trailers;
  - allowed scopes `api, web, infra, ci, tools, deps, adr, spec, plan, release`;
  - `**Decisions:**` on every task; no `.prototype/` commits;
  - no village data in code (D-02); `unsafe_code = "forbid"`; clippy pedantic as errors;
  - SQLx compile-time macros with committed `.sqlx/` (D-39); no raw form controls in feature code (D-38);
  - every endpoint names its `operation_id` in parentheses after the path, used verbatim in `#[utoipa::path]`;
  - after a contract change, `just gen` and commit `apps/api/openapi.json` and `apps/web/src/api/generated` with the API change;
  - every new problem or field `code` gets Indonesian copy in `apps/web/src/lib/errors.ts`, and every new `object_type` an `OBJECT_LABELS` entry in `apps/web/src/lib/audit-labels.ts`. Each task gives the copy and the labels;
  - reorder endpoints take the complete id list and answer 422 `order_mismatch` otherwise (`ordering::check_order`); the screens use `OrderButtons`.
- One task is one PR, branched from `main`. Keep each PR small. Run the full `just check` before pushing.
- Migrations: number each one with the next free number when you write it (the first is `0022_…`). The names in the file structure give purpose and order.
- Rollback (D-50): release N-1 (0.3.0) must keep working on the new schema. Every new column is nullable or has a default, new tables are invisible to N-1, and no column N-1 reads is dropped or renamed. In particular `village.hero_asset_id` stays where it is (Task 18).
- Check order in every admin handler: session (401) → Permission (403 `permission_denied`) → Sudo Mode where required (403 `sudo_required`) → request validation (422) → domain rules (403 `content_not_editable`, 404, 409).
- Permissions (D-23, D-27, D-33):
  - Workflow items: `content.write` or `content.publish` to read the admin lists and to create; the edit and transition rules are Task 7's `content::workflow`.
  - Status-less content (Categories, Contact Categories, Partners, Quick Links, Home Hero, Head's Welcome): reading needs `content.write` or `content.publish`; every write needs `content.publish`.
  - APBDes Summary: `budget.manage` for every admin route.
- D-31: deleting a Published workflow item, an APBDes version or an APBDes realisation needs Sudo Mode (`AuthSession::require_sudo`), with a test per delete route. Deleting Drafts and Submitted items, and entries of the status-less lists, does not.
- D-35 and D-12: every write records an Audit Entry in its transaction and each task's tests assert it. A write that changes what a public endpoint returns also enqueues `Job::PurgePublicCache` there and calls `http::purge::purge_now` before answering. Edits to a Draft or Submitted item change nothing public and do not purge. From Task 2 on, a write that changes nothing records no Audit Entry and does not purge.
- Content kinds (`ContentKind`, snake_case in JSON and in `content_items.kind` and `object_type`): `news_post`, `announcement`, `event`, `page`, `album`, `important_contact`, `transparency_document`. Statuses (`ContentStatus`): `draft`, `submitted`, `published`. UI labels: "Draf", "Diajukan", "Terbit".
- Slugged kinds (D-25), each with its own Slug namespace: `news_post`, `announcement`, `event`, `page`, `album`. Important Contacts and Transparency Documents have no detail page and no Slug.
- Dates and "today" are in the Village's time zone (`village::time_zone`, `state.clock`). Timestamps travel as RFC 3339 UTC; the web app shows them in the Village's zone with WIB, WITA or WIT.
- Text limits used throughout: title 1–150 characters after trimming (`title_length`), captions and short descriptions at most 200 (`text_too_long`). Empty optional strings are stored as null.
- Admin lists page by 20 (`page` from 1), public lists by the number each task names. A list response is `{ items, total }`.
- Public endpoints return only Published items (and, for Announcements, only those in effect). Before setup they answer 404 `village_not_initialized`, like R1-B's.
- Every admin screen works at 1280×800, and the News Post editor and the photo upload of Albums also at 390×844 (D-06). axe passes on every new screen (D-09).
- Admin copy is Indonesian and follows `.prototype/admin/index.html` (screens `hero-beranda`, `sambutan`, `berita`, `berita/baru`, `pengumuman`, `agenda`, `halaman`, `galeri`, `kontak-penting`, `mitra`, `dokumen`, `apbdes`, and the dashboard). The prototype is a local visual reference only.

## Review Focus

1. **A contributor saves a Submitted News Post just after a publisher published it** → the save answers 403 `content_not_editable` (the edit rule is checked under the row lock before the stale-write check) and the Published text is unchanged. Test `author_edit_after_publish_is_refused` in Task 7.
2. **Two items with the same title are published at the same moment** → they get distinct Slugs (`rapat-desa` and `rapat-desa-2`), and neither request answers 500. Test `concurrent_publishes_get_distinct_slugs` in Task 7.
3. **An Announcement on its last day in a Village east of Jakarta**: Village zone `Asia/Jayapura`, Announcement ending 2026-11-25, clock at 2026-11-25T15:30Z (00:30 WIT on the 26th) → no longer listed or searchable, while at 14:30Z it still is. Test `announcement_ends_at_midnight_village_time` in Task 9.
4. **A rupiah amount typed or pasted the Indonesian way** ("2.420.000.000", "Rp 2.420.000.000", "2.420.000.000,00") → parsed exactly as 2 420 000 000; "1.500,50", "-5.000" and amounts above 10¹⁵ are refused before saving. Tests in `rupiah.test.ts` (Task 16). The API refuses the same with `amount_not_whole`, `amount_negative` and `amount_too_large` (Task 15).
5. **A search typed with stray punctuation or quotes** (`"apbdes`, `rapat & desa`, `!!!`, `o'neil`) → 200 with hits or an empty list, never 500 from a tsquery syntax error. Test `search_tolerates_punctuation` in Task 19.

---

## File structure (end of R1-C)

New and changed files only.

```
apps/api/
  migrations/
    NNNN_categories.sql           categories (built-in "Umum"), contact_categories          (Task 6)
    NNNN_content.sql              content_items, slug_redirects, news_posts                 (Task 7)
    NNNN_announcements_events.sql announcements, events                                     (Task 9)
    NNNN_pages.sql                pages                                                     (Task 11)
    NNNN_albums.sql               albums, album_photos                                      (Task 12)
    NNNN_important_contacts.sql   important_contacts                                        (Task 13)
    NNNN_transparency_documents.sql                                                         (Task 14)
    NNNN_apbdes.sql               apbdes_versions, apbdes_realisations                      (Task 15)
    NNNN_partners_quick_links.sql partners, quick_links                                     (Task 17)
    NNNN_home_hero_welcome.sql    hero_* and welcome_* columns on village                   (Task 18)
    NNNN_search.sql               unaccent, pg_trgm, pranata_unaccent(), search indexes     (Task 19)
  src/
    writes.rs                     enqueue_purge, lock_village, invalid, Outcome             (Task 2)
    categories.rs                 Categories and Contact Categories                         (Task 6)
    content/{mod,workflow,slug,news}.rs                                                     (Task 7)
    content/{announcements,events}.rs (Task 9), pages.rs (11), albums.rs (12),
    content/contacts.rs (13), documents.rs (14)
    apbdes/{mod,amounts,compute}.rs                                                         (Task 15)
    partners.rs, quick_links.rs                                                             (Task 17)
    website/{hero,welcome}.rs                                                               (Task 18)
    search.rs                                                                               (Task 19)
    dashboard.rs                                                                            (Task 20)
    http/{categories,content,news,announcements,events,pages,albums,contacts,documents,
          apbdes,partners,quick_links,website,search,dashboard}.rs
  tests/categories.rs, content.rs, news.rs, announcements.rs, events.rs, pages.rs, albums.rs,
        contacts.rs, documents.rs, apbdes.rs, partners.rs, website.rs, search.rs, dashboard.rs
apps/web/src/
  lib/upload-request.ts, local-draft.ts, village-time.ts, rupiah.ts, apbdes.ts,
      document-types.ts, content-labels.ts (+ tests)
  admin/stale-write.tsx                   StaleWriteDialog, useStaleWrite                   (Task 5)
  admin/content/{content-list,status-badge,publication-bar,category-list-dialog}.tsx        (Task 8)
  admin/content/photo-batch-upload.tsx                                                      (Task 12)
  routes/admin/situs/berita/{index,baru,$id}.tsx                                            (Task 8)
  routes/admin/situs/{pengumuman,agenda}/…  (Task 10), halaman/… (11), galeri/… (12),
  routes/admin/situs/kontak.tsx (13), dokumen.tsx (14), apbdes.tsx (16),
  routes/admin/situs/{mitra,tautan-cepat}.tsx (17), {hero,sambutan}.tsx (18)
  routes/admin/index.tsx                  dashboard                                         (Task 20)
  e2e/content.spec.ts, e2e/website.spec.ts, e2e/admin-menu.spec.ts, e2e/helpers/contributor.ts
infra/dev/stack.sh                        admins `situs` and `situs2`                       (Task 8)
```

Task order: 1 → 2 → 6 → 7. Tasks 3, 4 and 5 need only Task 2 and may run in any order. After Task 7, each task needs only the ones listed:

| Task | Needs | Why |
|---|---|---|
| 3 | 2 | the `stronger_role` code |
| 4 | 2 | reopening a Tenure (`updateTenure` with `ends_on: null`) |
| 5 | 1 | the upload timeout copy; the job and media fixes it relies on |
| 8 | 5, 7 | `uploadWithProgress`, `useLocalDraft`, `StaleWriteDialog`; the content routes |
| 9 | 7 | `content::workflow`, Slugs, `ContentSummary` |
| 10 | 8, 9 | `ContentListScreen`, `PublicationBar`; the Announcement and Event routes |
| 11 | 8 | the shared content screens |
| 12 | 8 | the shared content screens; `uploadWithProgress` |
| 13 | 8 | the shared screens; `CategoryListDialog` |
| 14 | 8 | the shared screens |
| 15 | 2 | `writes` helpers |
| 16 | 5, 15 | `StaleWriteDialog`; the APBDes routes |
| 17 | 6, 8 | ordering pattern; nav groups with any-of Permissions |
| 18 | 8, 17 | nav; `StaleWriteDialog`; `is_site_path` |
| 19 | 9, 11, 14 | every searchable kind exists |
| 20 | 9, 11–14, 18 | pending counts over all kinds; the welcome warning |

---

### Task 1: Media, job and rich text fixes from R0

**Decisions:** D-14, D-15, D-16, D-17

**Files:** Modify `apps/api/src/media/{mod,upload,storage,pipeline}.rs`, `src/jobs.rs`, `src/rich_text.rs`, `apps/api/Cargo.toml`, `examples/make_fixtures.rs`, `tests/media.rs`, `tests/jobs.rs`, `tests/rich_text.rs`. Create `tests/fixtures/p3-photo.jpg`.

**Interfaces:**
- Orphan files (R0: an upload whose transaction rolls back leaves its original):
  - `upload_media` and `retry_failed` delete the original they wrote when the transaction then fails (best effort, logged on failure). Only the request that inserted the row writes the file, so this never deletes a file another row owns.
  - `Storage` gains `async fn list(&self, prefix: &str) -> anyhow::Result<Vec<StoredFile>>` with `pub struct StoredFile { pub path: String, pub modified: OffsetDateTime }`.
  - `Job::SweepOrphanFiles` deletes files under `originals/` and `public/` whose hex name has no `media_assets` row and that are older than one hour. Its handler enqueues the next sweep 24 h later. `run_worker` enqueues one at start when no open sweep job exists, under `pg_advisory_xact_lock` so two API processes enqueue one.
- ICC profiles (R0: dropped): `pipeline::process_image` converts pixels to sRGB with `moxcms` when the decoder reports an ICC profile that is not sRGB, then encodes without the profile. A profile `moxcms` cannot parse is treated as sRGB and logged at `warn`.
- Job lease (R0: revisit the fixed 300 s): `pub fn Job::lease_secs(kind: &str) -> f64`: `process_image` and `sweep_orphan_files` 600, `purge_public_cache` 30, anything else 300. `claim` sets `locked_until` from the claimed row's kind. Remove `LEASE_SECS`; the module comment keeps the idempotency rule.
- `process_asset` (R0: no `status = 'pending'` guard): the ready and the failed updates both add `AND status = 'pending'`. When the ready update touches no row, the variants written stay (they are content-addressed) and the handler returns `Ok(())` without error.
- Rich text (D-17):
  - Structural check (R0: none): `validate` drops a node whose parent may not hold it and keeps its children where they fit. Allowed: `listItem` only in `bulletList` and `orderedList`; `tableRow` only in `table`; `tableCell` and `tableHeader` only in `tableRow`; `text` only in `paragraph` and `heading`; block nodes never inside `paragraph` or `heading`.
  - `pub fn plain_text(doc: &RichTextDoc) -> String`: the text of every node, blocks separated by one newline, for excerpts and search (Tasks 7 and 19).
  - The YouTube fallback anchor gets `rel="noopener noreferrer"`, and links whose host is not the site's own get `rel="noopener noreferrer nofollow"` (R0: missing rel).
  - `is_media_url` rejects any path with a `..` segment, an encoded one (`%2e%2e`, any case) included (R0).

- [ ] **Step 1: Failing tests.**
  - `tests/media.rs`:
    - `rolled_back_upload_leaves_no_file`: inject a failure after the file is written (a `Storage` wrapper in `tests/common` that records puts, plus a trigger that raises on the audit insert for a marked name) → 500, and the original no longer exists.
    - `sweep_removes_orphans_only`: an orphan file older than one hour, a fresh orphan, and a file with a row → only the old orphan is gone, and a next sweep job exists 24 h later.
    - `display_p3_photo_is_converted_to_srgb`: `p3-photo.jpg` (a flat colour in Display P3, made by `make_fixtures.rs` with the profile `moxcms` builds, or committed with its source noted in `tests/fixtures/README.md` when `moxcms` cannot encode one) → the processed centre pixel equals `moxcms`'s own P3→sRGB transform of that colour within 2 per channel, and differs from the unconverted value by at least 5 in one channel.
    - `ready_update_needs_pending`: mark an asset `failed` while its job runs (call `process_asset` after setting the status) → the status stays `failed`.
  - `tests/jobs.rs`: `lease_follows_the_kind`: a claimed `purge_public_cache` job has `locked_until` about 30 s ahead, a `process_image` one about 600 s.
  - `tests/rich_text.rs`: `list_item_outside_a_list_is_unwrapped`, `table_cell_outside_a_row_is_dropped`, `paragraph_inside_paragraph_is_flattened`, `plain_text_joins_blocks`, `youtube_fallback_has_rel`, `external_link_has_nofollow`, `media_url_with_dot_segments_is_dropped` (`/media/../originals/x.jpg` and `/media/%2E%2E/x`).
- [ ] **Step 2: Run** `cargo test --workspace --test media --test jobs --test rich_text` → the new tests FAIL.
- [ ] **Step 3: Implement.** Add `moxcms` with `cargo add` after checking its latest stable version.
- [ ] **Step 4: Run** `just check-api` → PASS.
- [ ] **Step 5: Commit** in five commits: `fix(api): remove the original of a rolled-back upload and sweep orphans`, `feat(api): convert colour-managed photos to srgb`, `fix(api): lease jobs by kind`, `fix(api): guard media status updates on pending`, `fix(api): check rich text structure, add link rel and reject dot segments`.

### Task 2: Shared write rules

**Decisions:** D-35, D-12, D-21, D-22, D-29, D-33, D-39

**Files:** Create `apps/api/src/writes.rs`. Modify `src/lib.rs`, `src/village/{profile,settings,map,landmarks,region}.rs`, `src/institutions.rs`, `src/indeks_desa.rs`, `src/government/{positions,officials,tenures}.rs`, `src/access/roles.rs`, `src/audit.rs` (module doc), the matching `src/http/*.rs`, and the tests `village_profile.rs`, `village_settings.rs`, `region.rs`, `government.rs`, `tenures.rs`, `institutions.rs`, `indeks_desa.rs`, `village_map.rs`, `roles.rs`.

**Interfaces:**
- `src/writes.rs` (R1-B carry-over: shared admin code is repeated):
  - `pub async fn enqueue_purge(conn: &mut PgConnection) -> Result<i64, ApiError>`.
  - `pub async fn lock_village(conn: &mut PgConnection) -> Result<(), ApiError>` (404 `village_not_initialized`).
  - `pub fn invalid(field: &str, code: &str) -> FieldError`.
  - `pub enum Outcome<T> { Changed { value: T, purge_job: Option<i64> }, Unchanged(T) }` with `pub fn into_value(self) -> T` and `pub fn purge_job(&self) -> Option<i64>`. Handlers call `purge_now` only for `Some`.
  - Replace the private copies in `village/map.rs`, `village/landmarks.rs`, `institutions.rs` and `indeks_desa.rs`.
- No-op writes (R0 and R1-B carry-over): when `audit::diff` of before and after is empty, the write commits nothing else and returns `Outcome::Unchanged`. This covers `putVillageProfile`, `putVillageSettings`, deactivating or reactivating something already in that state (Region Units, Positions, Officials, Landmarks), and an empty Landmark PATCH. The answer is still 200 with the current value.
- Reorder audit (R1-B carry-over): a reorder records one `Update` with the list's own `object_type` (`region_unit`, `position`, `institution`, `landmark`), `object_id = "order"`, and the summary "{List} reordered". `audit.rs`'s module doc states the convention; every later reorder in this plan follows it.
- `stronger_role` (R1-A carry-over): narrowing or deleting a Role that holds a Permission the actor lacks answers 403 `stronger_role` instead of `permission_not_held`.
- Indeks Desa (R1-B carry-over): after a scale swap, a score for a dimension that is not on the new scale answers field `scores`, code `dimension_invalid`; an unknown status answers field `status`, code `invalid`; an unknown dimension name answers `dimension_invalid`. Deserialise those fields as strings and validate them, instead of failing the whole body with `invalid_json`.
- Tenures (R1-B carry-over: an ended Tenure's end date cannot be cleared): `updateTenure` with `ends_on: null` on an ended Tenure reopens it, under the same row lock and the same checks as `createTenure` (409 `position_has_active_tenure`, `tenure_overlaps`, `position_inactive`, `official_inactive`).
- Web copy: `stronger_role` → "Peran ini memiliki hak akses yang tidak Anda miliki, jadi tidak dapat Anda ubah atau hapus."

- [ ] **Step 1: Failing tests.**
  - `village_profile.rs::unchanged_profile_writes_nothing` and `village_settings.rs::unchanged_settings_write_nothing`: PUT the values just read → 200, no new Audit Entry, no new purge job, `updated_at` unchanged.
  - `region.rs::deactivating_twice_is_quiet`, `government.rs::reactivating_an_active_official_is_quiet`, `village_map.rs::empty_landmark_patch_is_quiet`: 200, no Audit Entry, no purge job.
  - `region.rs::reorder_is_audited_on_the_list`: object type `region_unit`, object id `order`. The same in `government.rs`, `institutions.rs` and `village_map.rs`.
  - `roles.rs::narrowing_a_stronger_role_is_403_stronger_role` and `deleting_a_stronger_role_is_403_stronger_role`.
  - `indeks_desa.rs::leftover_score_after_scale_swap_is_dimension_invalid`, `unknown_status_is_a_field_error`, `unknown_dimension_is_dimension_invalid`.
  - `tenures.rs::clearing_the_end_reopens_the_tenure` and `reopening_beside_an_active_tenure_is_409`.
  - Untested R1-B API paths: `region.rs::hamlet_without_rws_accepts_rts_when_the_level_is_off`, `region.rs::concurrent_rw_creates_keep_numbers_unique` (`tokio::join!`, statuses sorted `[201, 409]`), `government.rs::concurrent_official_renames_both_succeed_with_one_final_name`, `village_map.rs::landmark_outside_the_bounding_box_is_422`, `institutions.rs::institution_writes_enqueue_a_purge_job`.
- [ ] **Step 2: Run** `cargo test --workspace` → the new tests FAIL.
- [ ] **Step 3: Implement.** **Step 4: Run** `just check-api`, `just check-contract` → PASS (`just gen` first).
- [ ] **Step 5: Commit** in five commits: `refactor(api): share the purge, lock and field error helpers`, `fix(api): record nothing for writes that change nothing`, `refactor(api): audit reorders on the list's own type`, `fix(api): name the stronger role refusal and the indeks desa field errors`, `feat(api): reopen an ended tenure by clearing its end date`.

### Task 3: Access screen fixes

**Decisions:** D-31, D-33, D-38, D-09

**Files:** Modify `apps/web/src/admin/sudo.tsx`, `src/admin/sudo-retry.ts`, `src/admin/sudo-retry.test.ts`, `src/routes/admin/akun.tsx`, `src/routes/admin/sistem/{pengguna,peran,log-audit}.tsx`, `src/components/login-carousel.test.ts`, `src/lib/errors.ts`, `src/styles.css`, `apps/web/e2e/access.spec.ts`.

**Interfaces:**
- `withSudo` (R1-A carry-over): a dialog the User closes rejects with `export class SudoCancelled extends Error`. Callers treat it as quiet: no toast, and Keamanan akun does not reopen its add dialog. Only a real `sudo_required` after a confirmed dialog shows its copy.
- Sudo dialog (R1-A carry-over): the title is "Konfirmasi kata sandi" on the password path and "Konfirmasi dengan passkey" once "Gunakan passkey" is chosen. "Gunakan passkey" comes before the footer buttons in DOM order.
- Users screen (R1-A carry-over): "Hapus semua passkey" is not offered on the signed-in User's own row.
- Audit Log (R1-A carry-over): a `from` after `to` shows the `range_invalid` copy under the date fields without sending the request, and an API `range_invalid` answer shows the same copy instead of the generic list error.
- Admin hover token (R1-B carry-over): `styles.css` gives the admin surface `--primary-hover: #404040` (white on it is 10.4:1), so the primary button's hover is visible.
- `stronger_role` copy from Task 2 shows on the Roles screen.

- [ ] **Step 1: Failing tests.**
  - `sudo-retry.test.ts`: a cancelled dialog rejects with `SudoCancelled`; a `sudo_required` after confirmation rejects with the `ApiError`.
  - `login-carousel.test.ts` (R1-A: untested): ArrowRight and ArrowLeft move the slide, wrapping at both ends.
  - `e2e/access.spec.ts`:
    - `cancelling sudo is quiet`: open "Tambah passkey" on Keamanan akun, close the Sudo dialog → no toast, and the add dialog stays closed.
    - `own row offers no passkey removal`.
    - `users screen follows canManage` (R1-A: untested): as a User with `user.manage` but not Administrator, an Administrator's row offers no edit, and the User's own row has the Role picker disabled.
    - `roles screen for role.manage without administrator` (R1-A: untested): such a User sees the Roles screen, and a Role stronger than them shows the `stronger_role` copy when saved.
    - `audit log refuses a reversed range`.
    - axe passes with the Sudo dialog open on the passkey path.
- [ ] **Step 2: Run** `just test-web`, `just e2e` → FAIL. **Step 3: Implement.** **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `fix(web): keep a cancelled sudo quiet and tidy the sudo dialog` and `fix(web): hide own passkey removal, check audit ranges, show the admin hover`.

### Task 4: Village screen fixes

**Decisions:** D-02, D-21, D-22, D-38, D-09

**Files:** Modify `apps/web/src/routes/admin/siapkan.tsx`, `src/routes/admin/desa/{lembaga,wilayah,perangkat}.tsx`, `src/admin/government/{tenure-dialog,error-message}.tsx`, `src/api/fetcher.ts`, `src/api/fetcher.test.ts`, `apps/web/e2e/setup.spec.ts`, `apps/web/e2e/village.spec.ts`.

**Interfaces:**
- `src/api/fetcher.ts`: `export function errorCode(error: unknown): string | null`, the one place that checks for `ApiError` (R1-B carry-over: the helper is repeated). Replace the copies, `admin/government/error-message.ts` included.
- Setup Wizard (R1-B carry-over): each new step moves focus to its heading (`tabIndex={-1}`), and a ghost button "Keluar" signs out from every step.
- Institutions (R1-B carry-over): leaving the screen, or reloading, with unsaved member edits asks "Perubahan anggota belum disimpan. Tinggalkan halaman?" through TanStack Router's `useBlocker` and `beforeunload`.
- Region (R1-B carry-over): an RT badge's accessible name includes its RW ("RT 002 di RW 001"); "Hapus" opens a confirmation dialog "Hapus {label}?" with "Batal" and "Hapus".
- Government (R1-B carry-over):
  - A save that succeeds and whose refresh then fails shows the success toast and an inline "Daftar gagal dimuat ulang." with a "Muat ulang" button, not an error toast.
  - The Tenure dialog of an ended Tenure offers "Kosongkan tanggal selesai" to reopen it (Task 2), and shows the 409 copies when that is refused.
- Untested R1-B web paths become e2e tests here (below).

- [ ] **Step 1: Failing tests.**
  - `fetcher.test.ts`: `errorCode(new ApiError(409, {code: "stale_write"}))` → `"stale_write"`; `errorCode(new Error())` → `null`.
  - `e2e/setup.spec.ts`: `wizard without village.manage shows only the message` (R1-B: untested); `each step focuses its heading`; `sign out from the wizard`.
  - `e2e/village.spec.ts`:
    - `leaving institutions with unsaved members asks first`.
    - `rt badges name their rw` and `delete asks for confirmation`.
    - `government edit, toggle, reorder and photo` and `institutions edit, toggle, reorder and photo` (R1-B: untested).
    - `an ended tenure can be reopened`.
    - `users screen shows the official label` (R1-B: untested).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in three commits: `refactor(web): read api error codes in one place`, `fix(web): focus wizard steps and guard unsaved institution edits`, `fix(web): confirm region deletes, reopen tenures, keep saves apart from refreshes`.

### Task 5: Uploads, local drafts and stale writes

**Decisions:** D-16, D-06, D-38

**Files:** Create `apps/web/src/lib/upload-request.ts`, `src/lib/upload-request.test.ts`, `src/lib/local-draft.ts`, `src/lib/local-draft.test.ts`, `src/admin/stale-write.tsx`. Modify `src/components/image-upload.tsx`, `src/lib/poll.ts`, `src/lib/poll.test.ts`, `src/routes/admin/desa/{profil,pengaturan}.tsx`, `src/lib/errors.ts`, `apps/web/e2e/admin-profile.spec.ts`.

**Interfaces:**
- `src/lib/upload-request.ts` (R0 carry-over: no timeout, fake 45 %, 401 bypass):
  - `export function uploadWithProgress(file: Blob, name: string, kind: "image" | "document", opts?: { onProgress?: (fraction: number) => void; signal?: AbortSignal; timeoutMs?: number }): Promise<MediaAsset>`, built on `XMLHttpRequest` with the CSRF header. `onProgress` reports `upload.onprogress`. `timeoutMs` defaults to 120 000 and rejects with `export class UploadTimeout extends Error`.
  - A 401 goes through `expiryRedirect` exactly as `apiFetch` does. Other errors reject with `ApiError` carrying the problem document.
  - `ImageUpload` uses it and shows the real fraction in `Progress`.
- Polling (R0 carry-over: network errors swallowed): `waitUntilReady` (in `poll.ts`) retries network errors with `pollDelay` until `POLL_TIMEOUT_MS`, then rejects with `export class PollGaveUp extends Error`; the upload shows its copy.
- `src/lib/local-draft.ts` (R0 carry-over: session expiry loses edits):
  - `export function saveLocalDraft<T>(key: string, value: T, baseToken: string): void`, `export function readLocalDraft<T>(key: string): { value: T; baseToken: string; savedAt: string } | null`, `export function clearLocalDraft(key: string): void`. Keys are `pranata:draft:{screen}:{id}`.
  - `export function useLocalDraft<T>(key: string, value: T, baseToken: string | null, dirty: boolean)`: saves at most once a second while `dirty`, and returns `{ pending: { value, savedAt } | null, restore(): T, discard(): void }`. A successful save calls `clearLocalDraft`.
  - Banner on the editor: "Ada perubahan yang belum tersimpan dari {waktu}." with "Pulihkan" and "Buang".
- `src/admin/stale-write.tsx` (R1-B carry-over: a stale write dead-ends):
  - `export function useStaleWrite<T>(opts: { refetch: () => Promise<{ updated_at: string }>; resend: (token: string) => Promise<T> })` returning `{ dialog: ReactNode; onError(error: unknown): boolean }`. `onError` opens the dialog on `stale_write` and returns true.
  - `StaleWriteDialog`: title "Data sudah diubah orang lain", text "Sejak Anda membuka halaman ini, pengguna lain sudah menyimpan perubahan.", buttons "Muat versi terbaru" (refetch and drop the local edits) and "Simpan perubahan saya" (refetch the token and resend).
  - Village Settings and Profil desa use it; Profil desa also uses `useLocalDraft`.
- Web copy (`MESSAGES` keys used by the web app only):
  - `upload_timeout` → "Unggahan terlalu lama. Periksa sinyal lalu coba lagi."
  - `upload_poll_gave_up` → "Koneksi terputus saat memproses berkas. Coba lagi."

- [ ] **Step 1: Failing tests.**
  - `upload-request.test.ts` with a fake `XMLHttpRequest`: progress 0.5 then 1 reaches `onProgress`; no response within `timeoutMs` → `UploadTimeout`; a 401 calls the redirect; a 413 rejects with code `file_too_large`.
  - `poll.test.ts`: two network errors then `ready` → resolves; errors until the timeout → `PollGaveUp`.
  - `local-draft.test.ts`: save, read back with `baseToken` and `savedAt`; `clearLocalDraft` removes it; a corrupted entry reads as `null`.
  - `e2e/admin-profile.spec.ts`:
    - `stale profile offers keep or discard`: open the profile in two pages, save in the first, edit and save in the second → the dialog; "Simpan perubahan saya" saves, and the public home shows the second text.
    - `expired session keeps the draft`: edit the overview, clear the cookies, reload → after signing in again, the banner offers the text back.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in three commits: `fix(web): upload with real progress, a timeout and the central redirect`, `feat(web): keep unsaved edits in a local draft`, `feat(web): offer keep or discard on a stale write`.

### Task 6: Categories and Contact Categories API

**Decisions:** D-28, D-23, D-35, D-39

**Files:** Create `apps/api/migrations/NNNN_categories.sql`, `src/categories.rs`, `src/http/categories.rs`, `tests/categories.rs`. Modify `src/ids.rs` (`CategoryId`, `ContactCategoryId`), `src/http/mod.rs`, `src/lib.rs`.

**Interfaces:**
- Migration:
  - `categories(id uuid pk default uuidv7(), name text not null check (char_length(btrim(name)) between 1 and 40), is_builtin boolean not null default false, position integer not null default 0, created_at timestamptz not null default now())`, unique `lower(name)`, and a unique partial index on `is_builtin WHERE is_builtin` (one built-in).
  - Insert the built-in Category "Umum" (D-28), position 0.
  - `contact_categories(id, name 1–40, position, created_at)`, unique `lower(name)`.
  - Later tables reference both with `ON DELETE RESTRICT`.
- Rules (`src/categories.rs`):
  - Names trimmed, 1–40 (`name_length`), unique ignoring case (409 `category_name_taken`, `contact_category_name_taken`). At most 30 of each (field `name`, code `too_many_items`).
  - The built-in Category may be renamed but not deleted (409 `category_builtin`).
  - Deleting a referenced row answers 409 `category_in_use` or `contact_category_in_use`: map the foreign key violation (SQLSTATE `23503`), so later tasks need no extra check.
  - `pub async fn default_category(conn) -> anyhow::Result<CategoryId>` returns the built-in one (Tasks 7 and 9).
- Endpoints (reads: `content.write` or `content.publish`; writes: `content.publish`):
  - `GET /api/admin/categories` (`listCategories`) → `Category[]` `{ id, name, is_builtin }` in `position` order.
  - `POST /api/admin/categories {name}` (`createCategory`) → 201, placed last. `PATCH /api/admin/categories/{id} {name}` (`updateCategory`). `DELETE /api/admin/categories/{id}` (`deleteCategory`) → 204. `PUT /api/admin/categories/order {ids}` (`reorderCategories`) → 204.
  - The same five for Contact Categories: `listContactCategories`, `createContactCategory`, `updateContactCategory`, `deleteContactCategory`, `reorderContactCategories` under `/api/admin/contact-categories`.
  - `GET /api/public/categories` (`getPublicCategories`) → `{ id, name }[]`, for the public filters.
  - Unknown ids → 404 `category_not_found`, `contact_category_not_found`.
- Audit: `object_type` `category` and `contact_category`. Every write purges (names show on public pages).
- Web copy:
  - `category_name_taken` → "Nama kategori sudah dipakai." `contact_category_name_taken` → the same text.
  - `category_builtin` → "Kategori Umum tidak dapat dihapus, tetapi namanya dapat diubah."
  - `category_in_use` → "Kategori ini masih dipakai, jadi tidak dapat dihapus."
  - `contact_category_in_use` → "Kategori ini masih memiliki kontak, jadi tidak dapat dihapus."
  - `category_not_found` → "Kategori tidak ditemukan." `contact_category_not_found` → the same.
  - `OBJECT_LABELS`: `category` → "Kategori", `contact_category` → "Kategori kontak".

- [ ] **Step 1: Failing tests** in `tests/categories.rs`:
  - `umum_exists_and_cannot_be_deleted` (D-28): `listCategories` starts with it; delete → 409 `category_builtin`; rename → 200.
  - `names_are_unique_ignoring_case`, `thirty_one_categories_is_422`.
  - `reorder_needs_the_full_list`.
  - `writes_need_content_publish`: a `content.write` User → 200 on the lists, 403 on every write.
  - `writes_are_audited_and_purge`.
  - The same set for Contact Categories in the same file.
- [ ] **Step 2: Run** `cargo test --workspace --test categories` → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract` → PASS.
- [ ] **Step 5: Commit** `feat(api): keep categories and contact categories`.

### Task 7: Publication workflow and News Posts API

**Decisions:** D-23, D-25, D-28, D-31, D-17, D-12, D-35, D-39

**Files:** Create `apps/api/migrations/NNNN_content.sql`, `src/content/{mod,workflow,slug,news}.rs`, `src/http/{content,news}.rs`, `tests/content.rs`, `tests/news.rs`. Modify `src/ids.rs` (`ContentId`), `src/audit.rs` (`AuditAction::Withdraw`), `src/http/mod.rs`, `src/lib.rs`.

**Interfaces:**
- Migration:
  - `content_items(id uuid pk default uuidv7(), kind text not null check (kind in (…the seven kinds…)), title text not null check (char_length(btrim(title)) between 1 and 150), slug text check (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$' and char_length(slug) <= 80), status text not null default 'draft' check (status in ('draft','submitted','published')), author_id uuid not null references users, submitted_at timestamptz, first_published_at timestamptz, published_at timestamptz, search_text text not null default '', created_at timestamptz not null default now(), updated_at timestamptz not null default now())`.
  - Checks: `status <> 'published' OR (published_at IS NOT NULL AND first_published_at IS NOT NULL)`.
  - `CREATE UNIQUE INDEX content_items_slug ON content_items (kind, slug) WHERE slug IS NOT NULL`; index `(kind, status, published_at DESC)`.
  - `slug_redirects(kind text not null, slug text not null, item_id uuid not null references content_items ON DELETE CASCADE, created_at timestamptz not null default now(), PRIMARY KEY (kind, slug))`.
  - `news_posts(item_id uuid pk references content_items ON DELETE CASCADE, category_id uuid not null references categories ON DELETE RESTRICT, body jsonb not null, cover_asset_id uuid references media_assets, cover_caption text check (char_length(cover_caption) <= 200))`.
- `src/content/workflow.rs`, pure functions, written test-first (D-39):
  - `pub struct Actor { pub id: UserId, pub can_write: bool, pub can_publish: bool }` with `impl From<&CurrentUser>`.
  - `pub struct ItemState { pub author: UserId, pub status: ContentStatus }`.
  - `pub enum Transition { Submit, Withdraw, Publish, Unpublish }`.
  - `pub fn can_edit(actor: &Actor, item: &ItemState) -> Result<(), ApiError>`: a publisher edits anything; a writer only their own Draft or Submitted item; otherwise 403 `content_not_editable`.
  - `pub fn can_delete(actor: &Actor, item: &ItemState) -> Result<DeleteNeeds, ApiError>` with `pub enum DeleteNeeds { Nothing, Sudo }`: Draft or Submitted → as `can_edit`; Published → publisher only (`content_not_editable` otherwise) and `Sudo` (D-31).
  - `pub fn transition(actor: &Actor, item: &ItemState, t: Transition) -> Result<ContentStatus, ApiError>`:
    - `Submit`: Draft → Submitted, by the author (writer or publisher).
    - `Withdraw`: Submitted → Draft, by the author or a publisher.
    - `Publish`: Draft or Submitted → Published, publisher only.
    - `Unpublish`: Published → Draft, publisher only.
    - A wrong state → 409 `invalid_transition`; a missing Permission → 403 `permission_denied`; a writer acting on someone else's item → 403 `content_not_editable`.
- `src/content/slug.rs` (D-25):
  - `pub fn slugify(title: &str) -> String`: lower-case; Latin letters with diacritics folded to ASCII (map the Latin-1 and Latin Extended-A letters by table, no new crate); every other run of non-alphanumerics → one `-`; trimmed of `-`; cut at 80 characters on a `-` boundary when possible. An empty result becomes the kind's fallback (`berita`, `pengumuman`, `agenda`, `halaman`, `album`).
  - `pub async fn assign(conn, kind, id, title) -> Result<String, ApiError>`: on the first publish only, takes the first free of `base`, `base-2`, `base-3`, … that is neither a current Slug nor a redirect of that kind. It runs in the publishing transaction after `SELECT … FOR UPDATE` of the item, and retries once on a unique violation of `content_items_slug` (Review Focus 2).
  - `pub async fn change(conn, kind, id, new: &str) -> Result<(), ApiError>`: format → 422 field `slug`, code `slug_invalid`; taken by another item or another item's redirect → 409 `slug_taken`; item never published → 409 `slug_not_fixed`. The old Slug becomes a redirect to the item. Changing back to one of the item's own redirects removes that redirect.
  - `pub async fn resolve(db, kind, slug) -> anyhow::Result<Option<Resolved>>` with `pub enum Resolved { Current(ContentId), Moved { slug: String } }`; only Published items resolve.
- `src/content/mod.rs`:
  - `ContentKind`, `ContentStatus` (Global Constraints), `ContentSummary { id, kind, title, status, slug: Option<String>, author: { id, display_name }, updated_at, first_published_at: Option<OffsetDateTime>, can_edit: bool, category: Option<CategoryRef>, starts_on: Option<Date>, ends_on: Option<Date>, starts_at: Option<OffsetDateTime>, ends_at: Option<OffsetDateTime>, cancelled: bool, parent_menu: Option<PageMenu> }`. The per-kind fields stay null until their task fills them (leave a `// Task N` comment on each).
  - `pub fn search_text(parts: &[&str]) -> String` joins the non-empty parts with newlines; every kind sets `search_text` on each write.
  - `pub fn excerpt(text: &str, max: usize) -> String`: at most `max` characters, cut on a word boundary, with "…" when cut.
  - `pub async fn lock_item(conn, id, kind: Option<ContentKind>) -> Result<LockedItem, ApiError>`: `SELECT … FOR UPDATE`; unknown id, or a kind other than the route's → 404 `content_not_found`.
  - A `stale_write` check on every update and transition that carries `updated_at`.
- Generic endpoints (`content.write` or `content.publish`):
  - `GET /api/admin/content?kind=&status=&q=&mine=&page=` (`listContent`) → `{ items: ContentSummary[], total, counts: { draft, submitted, published } }`. `kind` is required. `q` matches the title (case-insensitive substring). `mine=true` keeps the User's own items. Newest `updated_at` first. `counts` is per status for the kind and the `q` filter.
  - `POST /api/admin/content/{id}/submit` (`submitContent`), `/withdraw` (`withdrawContent`), `/publish` (`publishContent`), `/unpublish` (`unpublishContent`), each `{ updated_at }` → 200 `ContentSummary`.
    - Publishing sets `published_at` (and `first_published_at` the first time), assigns the Slug for Slugged kinds, and runs the kind's publish check (`pub async fn publish_check(conn, kind, id) -> Result<(), ApiError>` in `content/mod.rs`, a `match` that each later task extends). News Posts: an empty body → 422 field `body`, code `body_required`; a cover that is not ready → 422 `cover_not_ready`.
    - Publish and unpublish purge; submit and withdraw do not.
  - `DELETE /api/admin/content/{id}` (`deleteContent`) → 204. `can_delete`; `Sudo` → `session.require_sudo`. Deleting a Published item purges. Detail rows and redirects go with it (cascade).
  - `PUT /api/admin/content/{id}/slug {slug, updated_at}` (`changeContentSlug`) → 200 `ContentSummary`, `content.publish` only, Slugged kinds only (otherwise 404 `content_not_found`). Purges.
- News Posts:
  - `pub struct NewsPost { id, title, body: Value, category: CategoryRef, cover: Option<MediaRef>, cover_caption: Option<String>, status, slug: Option<String>, author: { id, display_name }, first_published_at, updated_at, can_edit: bool }`. `cover` is reported for pending images too (their variants are empty), so the editor can show progress.
  - `POST /api/admin/news-posts {title, body, category_id: null|uuid, cover_asset_id, cover_caption}` (`createNewsPost`) → 201 `NewsPost`, Draft, author = the User. A null category is the built-in one (D-28).
  - `GET /api/admin/news-posts/{id}` (`getNewsPost`). `PUT /api/admin/news-posts/{id}` with every field and `updated_at` (`putNewsPost`).
  - Validation: `title_length`; the body through `rich_text::validate` (field `body`, codes `body_invalid` and `body_too_large`); an unknown category → field `category_id`, code `category_not_found`; a cover that is not an image asset → field `cover_asset_id`, code `photo_not_image`; `cover_caption` at most 200 (`text_too_long`).
  - `search_text`: title, plain text of the body, category name.
  - `GET /api/public/news?category=&page=` (`listPublicNews`) → `{ items: PublicNewsSummary[], total }`, 9 per page, newest `first_published_at` first: `{ slug, title, excerpt (160), category: { id, name }, cover: Option<MediaRef>, published_at: first_published_at }`.
  - `GET /api/public/news/{slug}` (`getPublicNews`) → `PublicNewsLookup`, serialised `{ "result": "found", "item": PublicNewsPost }` or `{ "result": "moved", "slug": "…" }` (R1-D answers 301 for `moved`); 404 `not_found` otherwise. `PublicNewsPost { slug, title, html, category, cover, cover_caption, published_at, updated_at }`, `html` from `rich_text::to_html`.
- Audit: `object_type = kind`; actions `Create`, `Update`, `Submit`, `Withdraw` (new, `withdraw`), `Publish`, `Unpublish`, `Delete`; a Slug change is an `Update` with the `slug` field.
- Web copy:
  - `content_not_found` → "Konten tidak ditemukan."
  - `content_not_editable` → "Anda tidak dapat mengubah konten ini. Konten yang sudah terbit atau milik orang lain hanya dapat diubah oleh penerbit."
  - `invalid_transition` → "Status konten sudah berubah. Muat ulang halaman."
  - `title_length` → "Judul 1–150 karakter."
  - `body_required` → "Isi tidak boleh kosong."
  - `body_invalid` → "Isi tidak valid. Periksa kembali isiannya." `body_too_large` → "Isi terlalu besar."
  - `cover_not_ready` → "Foto sampul masih diproses. Tunggu sebentar."
  - `photo_not_image` → "Berkas ini bukan foto."
  - `slug_invalid` → "Alamat hanya boleh berisi huruf kecil, angka, dan tanda hubung."
  - `slug_taken` → "Alamat ini sudah dipakai."
  - `slug_not_fixed` → "Alamat ditetapkan saat konten pertama kali terbit."
  - `OBJECT_LABELS`: `news_post` → "Berita". The audit action label `withdraw` → "Menarik kembali" (in the action labels of `audit-labels.ts`).

- [ ] **Step 1: Failing tests.**
  - Unit tests in `content/workflow.rs` (D-23), one per row of the rules above, at least: `writer_edits_own_draft`, `writer_cannot_edit_others_draft`, `writer_cannot_edit_own_published`, `publisher_edits_anything`, `writer_submits_own_draft`, `writer_cannot_publish`, `publisher_publishes_submitted_and_draft`, `withdraw_by_author_and_publisher`, `unpublish_returns_to_draft`, `publish_twice_is_invalid_transition`, `published_delete_needs_sudo`.
  - Unit tests in `content/slug.rs`: `slugify("Musyawarah Desa: RKPDes 2027!") == "musyawarah-desa-rkpdes-2027"`, `slugify("Pélatihan  Batik") == "pelatihan-batik"`, `slugify("!!!") == ""`, a 200-character title cuts at or before 80 on a `-`.
  - `tests/content.rs`:
    - `contributor_flow` (D-23): a writer creates, edits and submits; editing after submit is allowed; a publisher publishes → `first_published_at` and the Slug are set, one `publish` Audit Entry and one purge job exist.
    - `author_edit_after_publish_is_refused` (Review Focus 1): the writer's PUT after the publish → 403 `content_not_editable`; the body is unchanged.
    - `publisher_edit_is_live` (D-23): a publisher's PUT on a Published post → the public endpoint shows it, and a purge job exists.
    - `slug_stays_when_title_changes` (D-25): publish, rename, unpublish, republish → the Slug is unchanged.
    - `explicit_slug_change_redirects` (D-25): change → the old Slug resolves to `moved`; changing back removes the redirect.
    - `slug_cannot_take_another_items_redirect` → 409 `slug_taken`.
    - `concurrent_publishes_get_distinct_slugs` (Review Focus 2): two posts with the same title, published through `tokio::join!` → both 200 with `x` and `x-2`.
    - `deleting_published_needs_sudo` (D-31): without Sudo → 403 `sudo_required`; after reauthentication → 204, the public endpoint answers 404, and a `delete` Audit Entry exists.
    - `deleting_a_draft_needs_no_sudo`.
    - `draft_edits_do_not_purge`.
    - `stale_transition_is_409`.
    - `list_counts_and_filters`: `counts` per status, `mine`, `q`.
    - `content_routes_need_a_content_permission`: a `village.manage`-only User → 403.
  - `tests/news.rs`: `null_category_is_umum` (D-28), `public_list_shows_published_only`, `public_detail_renders_sanitised_html` (a `javascript:` link is dropped, D-17), `empty_body_cannot_be_published`, `pending_cover_blocks_publish`, `unknown_category_is_422`, `deleting_a_used_category_is_409` (Task 6's mapping).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the workflow and Slug modules first (their unit tests), then the tables and routes.
- [ ] **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): add the publication workflow with stable slugs` and `feat(api): write and publish news posts`.

### Task 8: Content screens and the News Post editor

**Decisions:** D-23, D-06, D-38, D-31, D-28, D-09

**Files:** Create `apps/web/src/admin/content/{content-list,status-badge,publication-bar,category-list-dialog}.tsx`, `src/lib/content-labels.ts`, `src/lib/content-labels.test.ts`, `src/routes/admin/situs/berita/{index,baru,$id}.tsx`, `apps/web/e2e/content.spec.ts`, `apps/web/e2e/helpers/contributor.ts`. Modify `src/admin/nav.ts`, `src/admin/nav.test.ts`, `src/lib/audit-labels.ts`, `src/lib/errors.ts`, `infra/dev/stack.sh`.

**Interfaces:**
- `src/admin/nav.ts`: `NavItem.permission` becomes `Permission | Permission[] | null` (an array means any of them); `AdminPath` gains each new route as its task adds it. Situs web → "Berita" `/admin/situs/berita` (`["content.write", "content.publish"]`).
- `src/lib/content-labels.ts`: `STATUS_LABELS` (`draft` "Draf", `submitted` "Diajukan", `published` "Terbit"), `KIND_LABELS` (`news_post` "Berita", `announcement` "Pengumuman", `event` "Agenda", `page` "Halaman", `album` "Album", `important_contact` "Kontak penting", `transparency_document` "Dokumen transparansi"), and `export function availableActions(item: { status; author_id; }, me: { id; permissions }): Action[]`, mirroring `content::workflow` for the buttons (the API stays the authority).
- `src/admin/content/content-list.tsx`: `export function ContentListScreen(props: { kind: ContentKind; title: string; description: string; newLabel: string; newTo: AdminPath; columns: ContentColumn[]; tabs?: ContentTab[]; rowTo: (id: string) => string })`. It renders the heading, the tabs with counts (default "Semua", "Draf", "Diajukan", "Terbit"), the title search ("Cari judul"), a table, the row menu from `availableActions`, and a pager "{n} {kind}". Every later content list uses it.
- `src/admin/content/publication-bar.tsx`: `export function PublicationBar(props: { summary: ContentSummary; dirty: boolean; onSave: () => Promise<void>; onChanged: (s: ContentSummary) => void })`:
  - Buttons from `availableActions`: "Simpan draf" (Draft) or "Simpan", "Ajukan", "Tarik kembali", "Terbitkan", "Batalkan terbit", and "Hapus" in a menu. "Terbitkan" and "Ajukan" save first when `dirty`.
  - "Hapus" asks "Hapus {judul}?"; on a Published item it runs through `withSudo` (D-31).
  - Once the item has a Slug: "Alamat: /{prefix}/{slug}" and, for publishers, "Ubah alamat" (a dialog with the hint "Alamat lama tetap diarahkan ke alamat baru.").
  - At 390 px it becomes a sticky bottom bar with the primary action and a menu for the rest (D-06).
- `src/admin/content/category-list-dialog.tsx`: `export function CategoryListDialog(props: { title: string; hooks: CategoryHooks })`, a list with rename, delete, "Naikkan"/"Turunkan" and "Tambah kategori"; `CategoryHooks` wraps the five generated hooks, so Task 13 reuses it for Contact Categories.
- Screens:
  - `/admin/situs/berita`: `ContentListScreen` with columns "Judul" (author below), "Kategori", "Status", "Terbit pertama"; description "Kabar bertanggal di situs, masing-masing dalam satu kategori."; button "Tulis berita".
  - `/admin/situs/berita/baru` and `/admin/situs/berita/$id` (prototype `berita/baru`): "Judul", "Isi" (`RichTextEditor`), card "Kategori berita" (`Select`, default "Umum", and for publishers "Kelola kategori" opening `CategoryListDialog`), card "Foto sampul" (`ImageUpload`, "JPEG, PNG atau WebP, maksimal 10 MB.") with "Keterangan foto". The header shows "Draf tersimpan · {jam}" after a save. It uses `useLocalDraft` and `useStaleWrite` (Task 5). A User who cannot edit sees the fields read-only with the `content_not_editable` copy as a note.
- `infra/dev/stack.sh`: the main pod also creates the Administrators `situs` ("Admin Situs") and `situs2` ("Admin Situs Dua") and writes `target/e2e/access-link-website.txt` and `access-link-website-2.txt` (Task 10 and later e2e specs use `situs2` in `e2e/website.spec.ts`, to keep sign-ins per spec low).
- `e2e/helpers/contributor.ts`: `export async function createContributor(api: APIRequestContext, opts: { username: string; permissions: Permission[] }): Promise<{ username: string; password: string }>` creates a Role and a User through the admin API with an Administrator's session (Sudo first), redeems the Access Link and sets a password.

- [ ] **Step 1: Failing tests.**
  - `content-labels.test.ts`: `availableActions` for a writer on their Draft → save, submit, delete; on their Published item → none; for a publisher on a Submitted item → save, publish, withdraw, delete.
  - `nav.test.ts`: an item with `["content.write", "content.publish"]` shows for either Permission.
  - `e2e/content.spec.ts` (serial; `beforeAll` signs in `situs` and creates the contributor "kontributor" with `content.write`):
    - `contributor writes and submits on a phone` (D-06, 390×844): title, body, a photo from `e2e/fixtures/gps-photo.jpg`, "Ajukan" → status "Diajukan"; the contributor no longer sees "Terbitkan".
    - `publisher publishes and the public api shows it`: `situs` opens the post, "Terbitkan" → `GET /api/public/news/{slug}` answers `found`.
    - `deleting a published post asks for sudo` (D-31).
    - `categories are managed from the editor`: add "Pertanian", pick it, save.
    - axe passes on the list and on the editor at 1280×800 and 390×844.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(web): add the shared content list and publication bar` and `feat(web): write and publish news posts`.

### Task 9: Announcements and Events API

**Decisions:** D-26, D-23, D-25, D-28, D-35, D-39

**Files:** Create `apps/api/migrations/NNNN_announcements_events.sql`, `src/content/{announcements,events}.rs`, `src/http/{announcements,events}.rs`, `tests/announcements.rs`, `tests/events.rs`. Modify `src/content/mod.rs` (`ContentSummary` fields, `publish_check`), `src/http/mod.rs`.

**Interfaces:**
- Migration:
  - `announcements(item_id uuid pk references content_items ON DELETE CASCADE, body jsonb not null, starts_on date not null, ends_on date not null, check (ends_on >= starts_on))`.
  - `events(item_id uuid pk references content_items ON DELETE CASCADE, category_id uuid not null references categories ON DELETE RESTRICT, body jsonb not null, cover_asset_id uuid references media_assets, location text not null check (char_length(btrim(location)) between 1 and 150), starts_at timestamptz not null, ends_at timestamptz not null, cancelled_at timestamptz, cancellation_note text check (char_length(cancellation_note) <= 200), check (ends_at > starts_at))`.
- Time (D-26): `pub fn today(zone: TimeZone, now: OffsetDateTime) -> Date` in `content/announcements.rs`. An Announcement is in effect when `starts_on <= today <= ends_on`. `pub enum Effect { Upcoming, Current, Ended }`.
- Announcements:
  - `Announcement { id, title, body, starts_on, ends_on, effect, status, slug, author, first_published_at, updated_at, can_edit }`.
  - `POST /api/admin/announcements` (`createAnnouncement`), `GET /api/admin/announcements/{id}` (`getAnnouncement`), `PUT …/{id}` (`putAnnouncement`), with `title, body, starts_on, ends_on` (+ `updated_at` on PUT). `ends_on < starts_on` → field `ends_on`, code `range_invalid`. Dates may lie in the past or the future.
  - `listContent?kind=announcement&effect=current|upcoming|ended` filters by effect; `ContentSummary.starts_on` and `ends_on` are filled.
  - `GET /api/public/announcements` (`listPublicAnnouncements`) → in effect only, newest `starts_on` first (the first is the home bar's): `{ slug, title, excerpt (200), starts_on, ends_on }[]`.
  - `GET /api/public/announcements/{slug}` (`getPublicAnnouncement`) → `PublicAnnouncementLookup` as Task 7's shape; outside its period → 404 `not_found`.
  - Becoming in effect or ending at midnight needs no write: the HTML cache's 5-minute TTL (D-12) bounds the delay.
- Events:
  - `Event { id, title, body, category, cover, location, starts_at, ends_at, cancelled: bool, cancellation_note, status, slug, author, first_published_at, updated_at, can_edit }`.
  - `POST /api/admin/events` (`createEvent`), `GET …/{id}` (`getEvent`), `PUT …/{id}` (`putEvent`) with `title, body, category_id, cover_asset_id, location, starts_at, ends_at`. `ends_at <= starts_at` → field `ends_at`, code `range_invalid`. A null category is the built-in one (D-28).
  - `POST /api/admin/events/{id}/cancel {note, updated_at}` (`cancelEvent`) and `POST …/reinstate {updated_at}` (`reinstateEvent`) → 200 `Event`; the edit rules of `can_edit` apply. Already cancelled → 409 `event_cancelled`; not cancelled → 409 `event_not_cancelled`. A Published Event purges.
  - `listContent?kind=event&when=upcoming|past`: upcoming is `ends_at >= now`; `ContentSummary.starts_at`, `ends_at`, `cancelled` and `category` are filled.
  - `GET /api/public/events?when=upcoming|past&category=&page=` (`listPublicEvents`), 9 per page; upcoming by `starts_at` ascending, past descending; cancelled ones stay listed with `cancelled: true` (D-26): `{ slug, title, location, starts_at, ends_at, category, cover, cancelled }`.
  - `GET /api/public/events/{slug}` (`getPublicEvent`) → `PublicEventLookup`, with `html`, `cancelled` and `cancellation_note`.
- `publish_check`: Events with a cover not ready → 422 `cover_not_ready`.
- `search_text`: Announcements: title, body. Events: title, body, location, category name.
- Audit: `announcement`, `event`; cancel and reinstate are `Update` with the summaries "Event cancelled" and "Event reinstated".
- Web copy:
  - `event_cancelled` → "Agenda ini sudah dibatalkan."
  - `event_not_cancelled` → "Agenda ini tidak sedang dibatalkan."
  - `OBJECT_LABELS`: `announcement` → "Pengumuman", `event` → "Agenda".

- [ ] **Step 1: Failing tests** (a fixed clock through `state.clock`):
  - `tests/announcements.rs`:
    - `shown_only_within_its_period` (D-26): before, during and after → public list empty, listed, empty; the detail answers 404 outside.
    - `announcement_ends_at_midnight_village_time` (Review Focus 3): Village zone `Asia/Jayapura`, as written there.
    - `effect_filter_in_the_admin_list`.
    - `end_before_start_is_422`.
    - `drafts_are_never_public`.
  - `tests/events.rs`:
    - `cancelled_event_stays_listed` (D-26): publish, cancel with a note → the public list keeps it with `cancelled: true`; reinstate → false.
    - `cancel_twice_is_409`.
    - `writer_cannot_cancel_a_published_event` → 403 `content_not_editable`.
    - `upcoming_and_past_split_on_the_end_time`: an event running now is upcoming.
    - `null_category_is_umum` (D-28).
    - `end_not_after_start_is_422`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): publish announcements within their period` and `feat(api): schedule and cancel events`.

### Task 10: Announcements and Events screens

**Decisions:** D-26, D-23, D-38, D-09

**Files:** Create `apps/web/src/lib/village-time.ts`, `src/lib/village-time.test.ts`, `src/routes/admin/situs/pengumuman/{index,baru,$id}.tsx`, `src/routes/admin/situs/agenda/{index,baru,$id}.tsx`, `apps/web/e2e/website.spec.ts`. Modify `src/admin/nav.ts`.

**Interfaces:**
- `src/lib/village-time.ts`:
  - `export function toZonedInput(iso: string, zone: string): { date: string; time: string }` and `export function fromZonedInput(date: string, time: string, zone: string): string` (RFC 3339 UTC), using `Intl.DateTimeFormat` offsets; the three Indonesian zones have no daylight saving.
  - `export function zoneAbbreviation(zone: string): "WIB" | "WITA" | "WIT"`.
  - `export function formatPeriod(startsOn: string, endsOn: string): string` ("12 Nov – 25 Nov 2026", the year once when both share it).
- Nav (Situs web, any of `content.write`/`content.publish`): "Pengumuman" `/admin/situs/pengumuman`, "Agenda" `/admin/situs/agenda`, after "Berita".
- Announcements (prototype `pengumuman`): description "Tampil di beranda hanya selama masa berlakunya."; button "Buat pengumuman"; columns "Judul", "Berlaku" (`formatPeriod`), "Status"; tabs "Semua", "Berlaku", "Akan berlaku", "Berakhir", "Draf". The status column shows the effect ("Berlaku", "Akan berlaku", "Berakhir") for Published items and the workflow status otherwise. Editor: "Judul", "Isi", "Berlaku mulai", "Berlaku sampai" (`Input type="date"`), and `PublicationBar`.
- Events (prototype `agenda`): description "Kegiatan desa terjadwal dengan waktu mulai, selesai, dan lokasi."; button "Tambah agenda"; columns "Judul" (location below), "Waktu" ("Jum, 20 Nov 2026 · 08.00–11.00 WIB"), "Status"; tabs "Akan datang", "Telah lewat", "Draf". Editor: "Judul", "Kategori" (with "Kelola kategori"), "Lokasi", "Mulai" and "Selesai" (date and time inputs in the Village's zone, with its abbreviation as suffix), "Isi", "Foto sampul". A Published Event's menu has "Batalkan agenda" (a dialog with "Catatan pembatalan", optional) or "Batalkan pembatalan"; a cancelled Event shows the badge "Dibatalkan".

- [ ] **Step 1: Failing tests.**
  - `village-time.test.ts`: `fromZonedInput("2026-11-25", "23:30", "Asia/Jayapura") === "2026-11-25T14:30:00Z"`; `toZonedInput` reverses it; `zoneAbbreviation("Asia/Makassar") === "WITA"`; `formatPeriod("2026-12-20", "2027-01-02") === "20 Des 2026 – 2 Jan 2027"`.
  - `e2e/website.spec.ts` (serial; `beforeAll` signs in `situs2`):
    - `announcement period decides its tab`: one current and one future Announcement, both published → the tabs "Berlaku" and "Akan berlaku" list one each.
    - `event cancelled stays with a badge`: publish, cancel with a note → "Dibatalkan" in the list; `GET /api/public/events` lists it with `cancelled: true`.
    - axe passes on both lists and both editors.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** `feat(web): manage announcements and events`.

### Task 11: Pages

**Decisions:** D-23, D-25, D-03, D-38, D-39

**Files:** Create `apps/api/migrations/NNNN_pages.sql`, `src/content/pages.rs`, `src/http/pages.rs`, `tests/pages.rs`, `apps/web/src/routes/admin/situs/halaman/{index,baru,$id}.tsx`. Modify `src/content/mod.rs` (`ContentSummary.parent_menu`), `src/http/mod.rs`, `apps/web/src/admin/nav.ts`, `apps/web/e2e/website.spec.ts`.

**Interfaces:**
- Migration: `pages(item_id uuid pk references content_items ON DELETE CASCADE, parent_menu text not null check (parent_menu in ('profile','government','village_data','information')), body jsonb not null, menu_position integer not null default 0)`.
- `pub enum PageMenu { Profile, Government, VillageData, Information }` (snake_case). Labels on the web: "Profil", "Pemerintahan", "Data Desa", "Informasi" (the prototype's public menus).
- A Page's public address is `/halaman/{slug}` whatever its menu; the menu only places it in the navigation. Moving a Page to another menu therefore never breaks a link.
- Endpoints: `POST /api/admin/pages {title, body, parent_menu}` (`createPage`) → placed last in its menu; `GET /api/admin/pages/{id}` (`getPage`); `PUT …/{id}` (`putPage`), a menu change places it last in the new menu; `PUT /api/admin/pages/order {parent_menu, ids}` (`reorderPages`) → 204, `content.publish`, the ids of every Page in that menu (any status).
- `listContent?kind=page&menu=`; `ContentSummary.parent_menu` filled; sorted by menu then `menu_position` when `menu` is given.
- `publish_check`: an empty body → 422 `body_required`.
- Public: `GET /api/public/pages` (`listPublicPages`) → `{ slug, title, parent_menu }[]` in menu order, for the navigation; `GET /api/public/pages/{slug}` (`getPublicPage`) → `PublicPageLookup` with `{ slug, title, html, parent_menu, updated_at }`.
- `search_text`: title, body. Audit: `page`; reorder per Task 2's convention (`object_id = "order"`).
- Nav: "Halaman" `/admin/situs/halaman`, after "Agenda".
- Screen (prototype `halaman`): description "Konten tanpa tanggal di bawah menu induk yang tetap."; button "Buat halaman"; columns "Judul" (address below once it has one), "Menu induk", "Status"; a `Select` "Menu induk" filter above the table; with a menu selected, publishers get `OrderButtons` per row. Editor: "Judul", "Menu induk" (`Select`), "Isi", `PublicationBar`.
- `OBJECT_LABELS`: `page` → "Halaman".

- [ ] **Step 1: Failing tests.**
  - `tests/pages.rs`: `page_keeps_its_address_across_menus` (D-25), `reorder_within_a_menu`, `reorder_needs_every_page_of_the_menu` → 422 `order_mismatch`, `public_navigation_lists_published_pages_in_order`, `empty_page_cannot_be_published`.
  - `e2e/website.spec.ts`: `page is placed and ordered under its menu`: two Pages under "Profil", move the second up, publish both → `GET /api/public/pages` returns them in the new order. axe passes on the list and the editor.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): publish pages under fixed menus` and `feat(web): manage pages`.

### Task 12: Albums and the sign-in carousel

**Decisions:** D-23, D-25, D-16, D-06, D-38, D-39

**Files:** Create `apps/api/migrations/NNNN_albums.sql`, `src/content/albums.rs`, `src/http/albums.rs`, `tests/albums.rs`, `apps/web/src/admin/content/photo-batch-upload.tsx`, `src/routes/admin/situs/galeri/{index,baru,$id}.tsx`. Modify `src/content/mod.rs` (`publish_check`), `src/http/mod.rs`, `apps/web/src/components/login-carousel.tsx`, `src/routes/masuk.tsx`, `src/admin/nav.ts`, `apps/web/e2e/website.spec.ts`.

**Interfaces:**
- Migration: `albums(item_id uuid pk references content_items ON DELETE CASCADE, description text check (char_length(description) <= 500), held_on date)`; `album_photos(album_id uuid not null references albums (item_id) ON DELETE CASCADE, asset_id uuid not null references media_assets, caption text check (char_length(caption) <= 200), position integer not null, PRIMARY KEY (album_id, asset_id))`.
- Rules: at most 300 photos per Album (field `asset_ids`, code `too_many_photos`); only image assets (`photo_not_image`); adding an asset already in the Album is ignored. Photo operations follow `can_edit` on the Album and purge when it is Published; they do not change the Album's `updated_at`, so an open Album form never turns stale because of them.
- Endpoints:
  - `POST /api/admin/albums {title, description, held_on}` (`createAlbum`), `GET /api/admin/albums/{id}` (`getAlbum`) → `Album { id, title, description, held_on, photos: AlbumPhoto[], status, slug, author, first_published_at, updated_at, can_edit }` with `AlbumPhoto { asset: MediaAsset, caption }` in order; `PUT …/{id}` (`putAlbum`).
  - `POST /api/admin/albums/{id}/photos {asset_ids}` (`addAlbumPhotos`) → 200 `Album`, appended in the given order.
  - `PATCH /api/admin/albums/{id}/photos/{asset_id} {caption}` (`updateAlbumPhoto`), `DELETE …/photos/{asset_id}` (`removeAlbumPhoto`) → 204, `PUT …/photos/order {ids}` (`reorderAlbumPhotos`) → 204. A photo not in the Album → 404 `album_photo_not_found`.
  - `publish_check`: no ready photo → 422 `album_empty`.
  - `listContent?kind=album` items carry `cover: Option<MediaRef>` (first ready photo) and `photo_count` (add both to `ContentSummary` as optional fields).
  - `GET /api/public/albums?page=` (`listPublicAlbums`), 12 per page, newest `first_published_at` first: `{ slug, title, held_on, cover, photo_count }` (ready photos only).
  - `GET /api/public/albums/{slug}` (`getPublicAlbum`) → `PublicAlbumLookup` with `{ slug, title, description, held_on, photos: { photo: MediaRef, caption }[] }`, ready photos only.
  - `GET /api/public/sign-in-photos` (`getSignInPhotos`) → at most 5 `{ photo: MediaRef, caption }`: the first ready photo of each of the 5 most recently published Albums, captioned with the Album's title (R1-A carry-over).
- `search_text`: not searched (D-18 lists no Albums); set it to the title anyway.
- Web:
  - `PhotoBatchUpload` (`photo-batch-upload.tsx`): `export function PhotoBatchUpload(props: { onUploaded: (assetIds: string[]) => void })`. Pick many photos (camera allowed on phones), downscale each (`downscaleImage`), upload two at a time with `uploadWithProgress`, a `Progress` per file, and "Coba lagi" on a failed one. When a batch ends it calls `onUploaded` with the ids in the picked order.
  - Nav: "Galeri" `/admin/situs/galeri`, after "Halaman".
  - List (prototype `galeri`): description "Album foto. Galeri di situs menampilkan semua album yang terbit."; "Buat album"; tabs "Semua", "Terbit", "Draf"; a grid of cards with cover, title, "{n} foto" and the status badge.
  - Editor: "Judul", "Tanggal kegiatan", "Keterangan"; the photo grid with a caption `Input` per photo, `OrderButtons` and "Hapus foto"; `PhotoBatchUpload`; `PublicationBar`. At 390×844 the grid is two columns and the upload button is full width (D-06).
  - `LoginCarousel` takes `slides` from `getSignInPhotos` when it returns any photo, and the built-in slides otherwise. The images use the variant nearest 960 px and are lazy except the first.
- Web copy:
  - `album_empty` → "Tambahkan minimal satu foto yang sudah selesai diproses sebelum menerbitkan."
  - `too_many_photos` → "Satu album paling banyak 300 foto."
  - `album_photo_not_found` → "Foto tidak ditemukan di album ini."
  - `OBJECT_LABELS`: `album` → "Album".

- [ ] **Step 1: Failing tests.**
  - `tests/albums.rs`: `album_needs_a_ready_photo_to_publish`, `photos_keep_their_order_and_captions`, `duplicate_photo_is_ignored`, `document_cannot_be_a_photo`, `public_album_hides_pending_photos`, `writer_cannot_change_photos_of_a_published_album`, `sign_in_photos_come_from_published_albums` (a Draft Album's photos never appear), `photo_writes_on_a_published_album_purge`.
  - `e2e/website.spec.ts`:
    - `album uploaded from a phone` (D-06, 390×844): two photos, a caption, publish → the public album lists both.
    - `sign-in carousel shows the album photo`: an anonymous `/masuk` shows an image whose `src` is a variant of the first photo.
    - axe passes on the grid and the editor.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in three commits: `feat(api): publish photo albums`, `feat(web): upload and arrange album photos`, `feat(web): show published album photos on the sign-in carousel`.

### Task 13: Important Contacts

**Decisions:** D-23, D-38, D-39

**Files:** Create `apps/api/migrations/NNNN_important_contacts.sql`, `src/content/contacts.rs`, `src/http/contacts.rs`, `tests/contacts.rs`, `apps/web/src/routes/admin/situs/kontak.tsx`. Modify `src/http/mod.rs`, `apps/web/src/admin/nav.ts`, `apps/web/e2e/website.spec.ts`.

**Interfaces:**
- Migration: `important_contacts(item_id uuid pk references content_items ON DELETE CASCADE, contact_category_id uuid not null references contact_categories ON DELETE RESTRICT, phone text not null, description text check (char_length(description) <= 200))`. The title holds the name.
- Phone: 3 to 20 characters of digits, spaces, `+`, `-`, `(` and `)`, with at least three digits (emergency numbers such as 113 are valid) → otherwise field `phone`, code `phone_invalid`. `pub fn tel_uri(phone: &str) -> String`: `tel:` plus the digits, keeping a leading `+`.
- Endpoints: `POST /api/admin/important-contacts {title, phone, description, contact_category_id}` (`createImportantContact`), `GET …/{id}` (`getImportantContact`), `PUT …/{id}` (`putImportantContact`). An unknown category → field `contact_category_id`, code `contact_category_not_found`.
- `listContent?kind=important_contact` fills `ContentSummary.category` from the Contact Category (as a `CategoryRef`) and adds `phone: Option<String>`.
- `GET /api/public/contacts` (`getPublicContacts`) → `{ category: { id, name }, contacts: { name, phone, tel, description }[] }[]`, categories in their order, names ascending, empty categories left out.
- Web:
  - Nav: "Kontak penting" `/admin/situs/kontak`, after "Galeri".
  - Screen (prototype `kontak-penting`): description "Nomor telepon yang mungkin dibutuhkan warga, dikelompokkan per kategori."; "Tambah kontak"; columns "Nama", "Kategori", "Telepon", "Status". Items open in a `Dialog` (no separate route): "Nama", "Telepon" (`inputMode="tel"`), "Kategori", "Keterangan", and the `PublicationBar` actions in the dialog footer. For publishers, "Kelola kategori kontak" opens `CategoryListDialog` with the Contact Category hooks.
- `OBJECT_LABELS`: `important_contact` → "Kontak penting".

- [ ] **Step 1: Failing tests.**
  - `tests/contacts.rs`: `emergency_number_is_valid` (`113`), `letters_are_phone_invalid`, `public_contacts_group_by_category_order`, `tel_uri_keeps_the_plus`, `deleting_a_used_contact_category_is_409`, `drafts_are_not_public`.
  - `e2e/website.spec.ts`: `contact is grouped under its category`: create the category "Kesehatan" from the dialog, add "Puskesmas", publish → `GET /api/public/contacts` lists it there. axe passes with the dialog open.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): publish important contacts by category` and `feat(web): manage important contacts`.

### Task 14: Transparency Documents and public PDFs

**Decisions:** D-23, D-15, D-16, D-38, D-39

**Files:** Create `apps/api/migrations/NNNN_transparency_documents.sql`, `src/content/documents.rs`, `src/http/documents.rs`, `tests/documents.rs`, `apps/web/src/lib/document-types.ts`, `src/lib/document-types.test.ts`, `src/routes/admin/situs/dokumen.tsx`. Modify `src/media/mod.rs`, `src/content/mod.rs` (`publish_check`, transitions), `src/http/mod.rs`, `apps/web/src/admin/nav.ts`, `apps/web/e2e/website.spec.ts`.

**Interfaces:**
- Migration: `transparency_documents(item_id uuid pk references content_items ON DELETE CASCADE, document_type text not null check (document_type in ('apbdes','apbdes_amendment','realisation_report','rkpdes','rpjmdes','village_regulation','other')), fiscal_year smallint not null check (fiscal_year between 2000 and 2100), description text check (char_length(description) <= 300), file_asset_id uuid not null references media_assets)`.
- Public PDFs (R0 carry-over: PDFs need public serving):
  - `pub fn document_public_path(hex: &str) -> String` → `public/{hex[0..2]}/{hex}.pdf`, served by Caddy and the dev middleware at `/media/{hex[0..2]}/{hex}.pdf`.
  - `pub async fn media::publish_document(state, asset_id) -> anyhow::Result<String>` copies the original to the public path (idempotent) and returns the URL. It runs before the publishing transaction commits; when the commit fails, the copy is removed unless another Published document uses the asset.
  - `pub async fn media::withdraw_document(state, asset_id) -> anyhow::Result<()>` deletes the public copy when no Published Transparency Document references the asset any more. It runs after unpublish, delete, or a file replacement on a Published document commits.
  - Known limit, stated in the module doc: a client or proxy that cached the immutable URL keeps its copy after withdrawal.
- Endpoints: `POST /api/admin/transparency-documents {title, document_type, fiscal_year, description, file_asset_id}` (`createTransparencyDocument`), `GET …/{id}` (`getTransparencyDocument`) → with `file: { id, original_name, bytes, public_url: Option<String> }`, `PUT …/{id}` (`putTransparencyDocument`). A file that is not a `document` asset → field `file_asset_id`, code `file_not_pdf`; `fiscal_year` outside 2000–2100 → `year_invalid`.
- `listContent?kind=transparency_document&year=` adds `document_type`, `fiscal_year` and `file_bytes` to `ContentSummary` (optional fields).
- `GET /api/public/documents?type=&year=&page=` (`listPublicDocuments`) → `{ items: { title, document_type, fiscal_year, description, file: { url, bytes, name }, published_at }[], total, years: number[] }`, 20 per page, newest fiscal year then newest published first; `name` is `{slugify(title)}.pdf` for the download attribute.
- `search_text`: title, description, the Indonesian type label, the year.
- `apps/web/src/lib/document-types.ts`: `DOCUMENT_TYPE_LABELS` (`apbdes` "APBDes", `apbdes_amendment` "APBDes Perubahan", `realisation_report` "Laporan realisasi", `rkpdes` "RKPDes", `rpjmdes` "RPJMDes", `village_regulation` "Peraturan desa", `other` "Lainnya") and `DOCUMENT_GROUPS` for the public filter (prototype `dokumen.html`): "APBDes" (`apbdes`, `apbdes_amendment`), "Laporan realisasi" (`realisation_report`), "Perencanaan" (`rkpdes`, `rpjmdes`), "Peraturan desa" (`village_regulation`), with `export function groupOf(type): string | null`. Also `export function formatBytes(n: number): string` ("1,2 MB", "980 KB").
- Web:
  - Nav: "Dokumen transparansi" `/admin/situs/dokumen`, after "Kontak penting".
  - Screen (prototype `dokumen`): description "Dokumen anggaran dan perencanaan resmi per tahun anggaran."; "Unggah dokumen"; columns "Judul", "Jenis", "Tahun anggaran", "Berkas" (`formatBytes`), "Status"; tabs "Semua", "Terbit", "Draf"; a year filter. Items open in a `Dialog`: a `FilePicker` for `.pdf` (uploaded with `uploadWithProgress(…, "document")`, progress shown), "Judul", "Jenis", "Tahun anggaran", "Keterangan", and the `PublicationBar` actions.
- Web copy: `file_not_pdf` → "Berkas harus berupa PDF." `OBJECT_LABELS`: `transparency_document` → "Dokumen transparansi".

- [ ] **Step 1: Failing tests.**
  - `tests/documents.rs`: `publishing_makes_the_pdf_public` (the public path exists with the original bytes), `unpublishing_withdraws_the_pdf`, `shared_file_stays_while_another_document_is_published`, `replacing_the_file_of_a_published_document_moves_the_copy`, `image_is_file_not_pdf`, `public_list_filters_by_type_and_year`, `deleting_a_published_document_needs_sudo` (D-31).
  - `document-types.test.ts`: `groupOf("rpjmdes") === "Perencanaan"`; `formatBytes(1_258_291) === "1,2 MB"`.
  - `e2e/website.spec.ts`: `published document downloads as pdf`: upload `apps/api/tests/fixtures/doc.pdf` (copy it to `e2e/fixtures/`), publish → a GET of the file URL answers 200 `application/pdf`; unpublish → 404. axe passes with the dialog open.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): publish transparency documents and serve their pdfs` and `feat(web): manage transparency documents`.

### Task 15: APBDes Summary API

**Decisions:** D-27, D-31, D-35, D-12, D-39

**Files:** Create `apps/api/migrations/NNNN_apbdes.sql`, `src/apbdes/{mod,amounts,compute}.rs`, `src/http/apbdes.rs`, `tests/apbdes.rs`. Modify `src/ids.rs` (`ApbdesVersionId`), `src/http/mod.rs`, `src/lib.rs`.

**Interfaces:**
- Migration:
  - `apbdes_versions(id uuid pk default uuidv7(), fiscal_year smallint not null check (fiscal_year between 2000 and 2100), number smallint not null check (number >= 1), adopted_on date not null, <the 14 amount columns>, created_at timestamptz not null default now(), updated_at timestamptz not null default now(), UNIQUE (fiscal_year, number))`.
  - `apbdes_realisations(fiscal_year smallint not null, semester smallint not null check (semester in (1, 2)), <the 14 amount columns>, updated_at timestamptz not null default now(), PRIMARY KEY (fiscal_year, semester))`.
  - The 14 amount columns, each `bigint not null default 0 check (… between 0 and 1000000000000000)`: `income_pad`, `income_dana_desa`, `income_tax_share`, `income_add`, `income_province_aid`, `income_regency_aid`, `income_other`, `spending_governance`, `spending_development`, `spending_community`, `spending_empowerment`, `spending_emergency`, `financing_receipts`, `financing_expenditures`.
- `src/apbdes/amounts.rs`: `pub struct Amounts { pub income: Income, pub spending: Spending, pub financing: Financing }` with `Income { pad, dana_desa, tax_share, add, province_aid, regency_aid, other }`, `Spending { governance, development, community, empowerment, emergency }`, `Financing { receipts, expenditures }`, all `i64`. `pub const MAX_AMOUNT: i64 = 1_000_000_000_000_000`. `pub fn Amounts::lines(&self) -> [(&'static str, i64); 14]`, keys like `income.pad`, used by validation, overruns and the audit diff.
- Amount input: each amount is read as a JSON number. A fraction → field `amounts.{line}`, code `amount_not_whole`; below 0 → `amount_negative`; above `MAX_AMOUNT` → `amount_too_large` (D-27). All field errors come back together.
- `src/apbdes/compute.rs`, pure and written test-first (D-27, D-39):
  - `pub struct Totals { pub income: i64, pub spending: i64, pub surplus: i64, pub net_financing: i64, pub remaining: i64 }`; `surplus = income − spending` and `net_financing = receipts − expenditures` may be negative; `remaining = surplus + net_financing` (SiLPA). `pub fn totals(a: &Amounts) -> Totals`, with checked arithmetic (the bound keeps every sum inside `i64`).
  - `pub fn basis_points(part: i64, whole: i64) -> Option<i64>`: `part × 10 000 / whole`, rounded half up, `None` when `whole == 0`. Spending shares and realisation percentages use it.
  - `pub fn overruns(budget: &Amounts, real: &Amounts) -> Vec<&'static str>`: the keys whose realisation exceeds the budget.
  - `pub fn decreases(first: &Amounts, second: &Amounts) -> Vec<&'static str>`: keys where cumulative Semester II is below Semester I.
- Versions (D-27): number 1 is the initial APBDes, every later number an amendment (Perubahan). Earlier versions are kept when an amendment is added.
  - `adopted_on` must fall in the fiscal year or the year before (field `adopted_on`, code `adopted_on_outside_year`) and not before the previous version's date (`adopted_before_previous`).
  - Corrections to any version are allowed and audited. Only the latest version may be deleted (409 `version_not_latest`), with Sudo Mode (D-31).
- Realisation (D-27): per fiscal year and semester, cumulative (Semester I up to 30 June, Semester II up to 31 December), compared with the latest version. It needs at least one version (409 `apbdes_no_version`).
- Endpoints (all `budget.manage`):
  - `GET /api/admin/apbdes` (`listApbdesYears`) → `{ fiscal_year, versions: { id, number, adopted_on }[], semesters: number[] }[]`, newest year first.
  - `GET /api/admin/apbdes/{year}` (`getApbdesYear`) → `ApbdesYear { fiscal_year, versions: ApbdesVersion[], realisations: ApbdesRealisation[], warnings: ApbdesWarning[] }`. `ApbdesVersion { id, number, adopted_on, amounts, totals, updated_at }`; `ApbdesRealisation { semester, amounts, totals, updated_at }`; `ApbdesWarning { semester, line, kind: "overrun" | "decreased" }` (D-27: warnings, not errors).
  - `POST /api/admin/apbdes/{year}/versions {adopted_on, amounts}` (`createApbdesVersion`) → 201 `ApbdesVersion` with the next number, under a lock on the year (`pg_advisory_xact_lock` on the year), so two amendments never share a number.
  - `PUT /api/admin/apbdes/versions/{id} {adopted_on, amounts, updated_at}` (`putApbdesVersion`).
  - `DELETE /api/admin/apbdes/versions/{id}` (`deleteApbdesVersion`) → 204; deleting the last version of a year also deletes its realisations, in the same transaction.
  - `PUT /api/admin/apbdes/{year}/realisations/{semester} {amounts, updated_at: null|string}` (`putApbdesRealisation`): `null` creates, otherwise the stale check applies. `DELETE …/realisations/{semester}` (`deleteApbdesRealisation`), with Sudo Mode.
  - Unknown ids → 404 `apbdes_version_not_found`; an unknown year on GET → 404 `apbdes_year_not_found`; a bad year or semester in the path → 422 `year_invalid` or field `semester`, code `invalid`.
  - `GET /api/public/apbdes?year=` (`getPublicApbdes`) → the newest year with a version unless `year` is given; 404 `apbdes_year_not_found` when none: `{ fiscal_year, years: number[], version: { number, adopted_on }, amounts, totals, spending_shares: { line, basis_points }[], realisation: Option<{ semester, amounts, totals, basis_points: { line, value: Option<i64> }[] }> }`, the realisation being the latest semester recorded.
- Every write purges. Audit: `apbdes_version` (object id the version id) and `apbdes_realisation` (object id `{year}-{semester}`), with `audit::diff` over the 14 lines.
- Web copy:
  - `amount_not_whole` → "Jumlah harus dalam rupiah penuh, tanpa sen."
  - `amount_negative` → "Jumlah tidak boleh negatif."
  - `amount_too_large` → "Jumlah terlalu besar."
  - `adopted_on_outside_year` → "Tanggal penetapan harus pada tahun anggaran ini atau tahun sebelumnya."
  - `adopted_before_previous` → "Tanggal penetapan tidak boleh sebelum versi sebelumnya."
  - `version_not_latest` → "Hanya versi terakhir yang dapat dihapus."
  - `apbdes_no_version` → "Isi APBDes tahun ini dulu sebelum realisasinya."
  - `apbdes_version_not_found` → "Versi APBDes tidak ditemukan." `apbdes_year_not_found` → "APBDes tahun ini belum diisi."
  - `OBJECT_LABELS`: `apbdes_version` → "APBDes", `apbdes_realisation` → "Realisasi APBDes".

- [ ] **Step 1: Failing tests.**
  - Unit tests in `apbdes/compute.rs` (TDD, D-27): `totals_of_the_prototype_year` (income 2 420 000 000, spending 2 377 000 000, receipts 45 000 000 → surplus 43 000 000, net financing 45 000 000, remaining 88 000 000); `deficit_is_negative`; `basis_points_round_half_up` (`basis_points(792, 2377) == Some(3332)`); `basis_points_of_zero_whole_is_none`; `overrun_lists_the_line`; `semester_two_below_one_is_a_decrease`; `max_amounts_do_not_overflow`.
  - `tests/apbdes.rs`:
    - `first_version_is_initial_and_amendments_follow`: two POSTs → numbers 1 and 2; both kept.
    - `adoption_date_rules` → both 422 codes.
    - `amount_validation_reports_every_line`: a fraction, a negative and an oversized amount in one body → three field errors.
    - `realisation_needs_a_version`, `realisation_overrun_is_a_warning` (200 with a warning).
    - `only_the_latest_version_is_deleted_with_sudo` (D-31): the first → 409 `version_not_latest`; the latest without Sudo → 403 `sudo_required`; with Sudo → 204.
    - `deleting_a_realisation_needs_sudo` (D-31).
    - `concurrent_amendments_get_distinct_numbers`.
    - `budget_routes_need_budget_manage`: a `content.publish` User → 403 everywhere (D-27).
    - `public_apbdes_shows_the_latest_version_and_semester`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `compute.rs` first, then the rest. **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): compute apbdes totals and shares` and `feat(api): keep apbdes versions and realisations`.

### Task 16: APBDes screen

**Decisions:** D-27, D-38, D-31, D-09

**Files:** Create `apps/web/src/lib/rupiah.ts`, `src/lib/rupiah.test.ts`, `src/lib/apbdes.ts`, `src/lib/apbdes.test.ts`, `src/routes/admin/situs/apbdes.tsx`. Modify `src/admin/nav.ts`, `apps/web/e2e/website.spec.ts`.

**Interfaces:**
- `src/lib/rupiah.ts`:
  - `export function parseRupiah(text: string): number | null`: strips an optional `Rp`, spaces and dots used as thousands separators; accepts a trailing `,00` or `,0`; refuses any other decimal part, a minus sign, letters, and values above 10¹⁵ (Review Focus 4). Empty text → 0.
  - `export function formatRupiah(n: number): string` ("Rp 2.420.000.000") and `export function formatPlain(n: number): string` ("2.420.000.000") for inputs.
- `src/lib/apbdes.ts`: `LINE_LABELS` for the 14 keys (prototype `apbdes` and D-27: "Pendapatan Asli Desa (PAD)", "Dana Desa", "Bagi hasil pajak dan retribusi", "Alokasi Dana Desa (ADD)", "Bantuan keuangan provinsi", "Bantuan keuangan kabupaten/kota", "Pendapatan lain-lain", "Penyelenggaraan Pemerintahan Desa", "Pelaksanaan Pembangunan Desa", "Pembinaan Kemasyarakatan", "Pemberdayaan Masyarakat", "Penanggulangan Bencana, Keadaan Darurat dan Mendesak", "Penerimaan pembiayaan", "Pengeluaran pembiayaan"), `export function totals(a: Amounts): Totals` and `export function basisPoints(part: number, whole: number): number | null` mirroring Task 15 so the screen updates while typing, and `export function versionLabel(number: number): string` ("APBDes", "APBDes Perubahan", "APBDes Perubahan ke-2").
- Nav: "Ringkasan APBDes" `/admin/situs/apbdes` (`budget.manage`), the last item of Situs web.
- Screen (prototype `apbdes`), description "Ringkasan APBDes per tahun anggaran, dalam rupiah penuh.":
  - A year `Select` and "Tahun anggaran baru" (asks the year). A year without versions shows "Isi APBDes awal" leading to an empty version form.
  - Tabs: one per version ("APBDes", "Perubahan", …, newest selected), then "Realisasi". The selected version shows "Ditetapkan {tanggal}" and a "Tanggal penetapan" input.
  - Cards "Pendapatan" (7 inputs), "Belanja per bidang" (5 inputs with share bars and percentages), "Pembiayaan" (2 inputs and "Pembiayaan netto"), and a summary card "Jumlah pendapatan", "Jumlah belanja", "Surplus/defisit", "Sisa lebih (SiLPA)". Inputs use `inputMode="numeric"`, `parseRupiah` on blur, `formatPlain` for display, and the copy of a parse failure under the field.
  - "Simpan" saves the selected version (with `useStaleWrite`). "Tambah perubahan APBDes" creates the next version prefilled with the latest amounts. "Hapus versi ini" shows on the latest version only, through `withSudo`.
  - "Realisasi": a `Select` "Semester I (sampai 30 Juni)" / "Semester II (sampai 31 Desember)", the same 14 inputs, each with the budget and the percentage beside it, and a warning badge "Melebihi anggaran" or "Lebih kecil dari Semester I" from the API's warnings.
- Web copy for parse failures (web only): `rupiah_invalid` → "Tulis jumlah dalam rupiah penuh, mis. 2.420.000.000."

- [ ] **Step 1: Failing tests.**
  - `rupiah.test.ts` (Review Focus 4): `parseRupiah("2.420.000.000") === 2_420_000_000`, the same for `"Rp 2.420.000.000"` and `"2.420.000.000,00"`; `parseRupiah("1.500,50") === null`; `parseRupiah("-5.000") === null`; `parseRupiah("1.000.000.000.000.001") === null`; `formatRupiah(45_000_000) === "Rp 45.000.000"`.
  - `apbdes.test.ts`: the prototype totals from Task 15; `basisPoints(792, 2377) === 3332`; `versionLabel(3) === "APBDes Perubahan ke-2"`.
  - `e2e/website.spec.ts`: `apbdes year with an amendment and realisation`: create 2026, fill the prototype figures, save, add an amendment, record Semester I with income above target → the "Melebihi anggaran" badge; `GET /api/public/apbdes` names version 2. axe passes on both tabs.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** `feat(web): fill in the apbdes summary`.

### Task 17: Partners and Quick Links

**Decisions:** D-23, D-35, D-38, D-39

**Files:** Create `apps/api/migrations/NNNN_partners_quick_links.sql`, `src/partners.rs`, `src/quick_links.rs`, `src/http/{partners,quick_links}.rs`, `tests/partners.rs`, `apps/web/src/routes/admin/situs/{mitra,tautan-cepat}.tsx`. Modify `src/ids.rs` (`PartnerId`, `QuickLinkId`), `src/http/mod.rs`, `src/lib.rs`, `apps/web/src/admin/nav.ts`, `apps/web/e2e/website.spec.ts`.

**Interfaces:**
- Migration:
  - `partners(id uuid pk default uuidv7(), name text not null check (char_length(btrim(name)) between 1 and 100), logo_asset_id uuid not null references media_assets, url text check (char_length(url) <= 500), position integer not null default 0, created_at timestamptz not null default now())`.
  - `quick_links(id uuid pk default uuidv7(), label text not null check (char_length(btrim(label)) between 1 and 30), target text not null check (char_length(target) <= 200), position integer not null default 0, created_at timestamptz not null default now())`.
- Rules: at most 30 Partners and 6 Quick Links (`too_many_items`). A Partner logo must be a ready image (`logo_not_ready`); its URL is optional, `https` only (`url_invalid`). A Quick Link target is a path of the public site: starts with `/`, not `//`, no scheme, no whitespace, optionally with `?` or `#` (field `target`, code `link_target_invalid`). `pub fn is_site_path(target: &str) -> bool` lives in `quick_links.rs` (Task 18 reuses it).
- Endpoints (reads: `content.write` or `content.publish`; writes: `content.publish`):
  - `GET /api/admin/partners` (`listPartners`) → `Partner[]` `{ id, name, logo: MediaRef, url }`; `POST {name, logo_asset_id, url}` (`createPartner`); `PATCH /{id}` (`updatePartner`); `DELETE /{id}` (`deletePartner`) → 204; `PUT /order {ids}` (`reorderPartners`).
  - The same five for Quick Links under `/api/admin/quick-links` (`listQuickLinks`, `createQuickLink`, `updateQuickLink`, `deleteQuickLink`, `reorderQuickLinks`), with `{ id, label, target }`.
  - Unknown ids → 404 `partner_not_found`, `quick_link_not_found`.
  - `GET /api/public/partners` (`getPublicPartners`) and `GET /api/public/quick-links` (`getPublicQuickLinks`), in order.
- Every write purges. Audit `partner`, `quick_link`.
- Web:
  - Nav: "Mitra" `/admin/situs/mitra` and "Tautan cepat" `/admin/situs/tautan-cepat` (`content.publish`), after "Kontak penting".
  - "Mitra" (prototype `mitra`): description "Logo di jalur mitra beranda, dalam urutan yang Anda tentukan."; "Tambah mitra"; a grid of cards with the logo, the name, `OrderButtons` and a menu ("Ubah", "Hapus"). The dialog asks "Nama mitra", "Logo" (`ImageUpload`) and "Situs web (opsional)".
  - "Tautan cepat": description "Pintasan di bawah kotak pencarian beranda, paling banyak 6."; a table "Teks", "Tujuan" with `OrderButtons`; the dialog asks "Teks" and "Tujuan" with the hint "Alamat di situs ini, diawali /, mis. /berita atau /halaman/sejarah."
- Web copy:
  - `link_target_invalid` → "Tujuan harus alamat di situs ini, diawali /."
  - `partner_not_found` → "Mitra tidak ditemukan." `quick_link_not_found` → "Tautan tidak ditemukan."
  - `OBJECT_LABELS`: `partner` → "Mitra", `quick_link` → "Tautan cepat".

- [ ] **Step 1: Failing tests.**
  - `tests/partners.rs` (both lists): `partner_logo_must_be_ready`, `partner_url_must_be_https`, `seventh_quick_link_is_422`, `quick_link_target_must_be_a_site_path` (`https://x.id`, `//x.id`, `javascript:alert(1)`, `berita` → 422; `/berita?kategori=umum` → 201), `reorder_needs_the_full_list`, `writes_need_content_publish`, `writes_are_audited_and_purge`, `public_lists_are_ordered`.
  - `e2e/website.spec.ts`: `partner and quick link appear in order`: add two of each, move the second up → the public endpoints return the new order. axe passes on both screens with a dialog open.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): keep partners and quick links` and `feat(web): manage partners and quick links`.

### Task 18: Home Hero and Head's Welcome

**Decisions:** D-24, D-23, D-35, D-12, D-38, D-39

**Files:** Create `apps/api/migrations/NNNN_home_hero_welcome.sql`, `src/website/{mod,hero,welcome}.rs`, `src/http/website.rs`, `tests/website.rs`, `apps/web/src/components/ui/alert.tsx` (shadcn CLI), `src/routes/admin/situs/{hero,sambutan}.tsx`. Modify `src/village/{mod,profile}.rs`, `src/http/village.rs`, `tests/village_profile.rs`, `apps/web/src/routes/admin/desa/profil.tsx`, `src/admin/nav.ts`, `apps/web/e2e/admin-profile.spec.ts`, `apps/web/e2e/website.spec.ts`.

**Interfaces:**
- Migration on `village`: `hero_heading text check (char_length(hero_heading) <= 120)`, `hero_lead text check (… <= 300)`, `hero_button_label text check (… <= 30)`, `hero_button_target text check (… <= 500)`, `hero_updated_at timestamptz not null default now()`, `welcome_text text check (char_length(welcome_text) <= 3000)`, `welcome_portrait_asset_id uuid references media_assets`, `welcome_updated_at timestamptz not null default now()`. The hero photo stays in `hero_asset_id`.
- The hero photo moves from the profile to the Home Hero: `Profile` and `ProfileUpdate` drop `hero`; the profile screen drops its photo card. `VillageProfile.hero` (public) stays, read from the same column, so R0's home keeps working until R1-D.
- Home Hero (status-less, D-23):
  - `GET /api/admin/home-hero` (`getHomeHero`) → `HomeHero { photo: Option<MediaRef>, heading, lead, button_label, button_target, updated_at }`.
  - `PUT /api/admin/home-hero {photo_asset_id, heading, lead, button_label, button_target, updated_at}` (`putHomeHero`), `content.publish`. Button label and target both or neither (field `button_label`, code `button_incomplete`); the target is a site path (`is_site_path`, Task 17) or an `https` URL (`link_target_invalid`); a photo that is not a ready image → `hero_not_ready` (reused); stale → 409.
  - `VillageProfile` (public) gains `home_hero: PublicHomeHero { photo, heading, lead, button: Option<{ label, target }> }`.
- Head's Welcome (D-24):
  - `pub struct WelcomeSigner { name, title, kind: TenureKind, starts_on: Date, ends_on: Option<Date> }` built from `government::village_head()`: `current`, else `last`, else none.
  - `GET /api/admin/welcome` (`getHeadsWelcome`) → `HeadsWelcome { text: Option<String>, portrait: Option<MediaRef>, signer: Option<WelcomeSigner>, warning: Option<WelcomeWarning>, updated_at }`, `WelcomeWarning` = `head_tenure_ended` (only `last` exists) or `no_village_head` (neither).
  - `PUT /api/admin/welcome {text, portrait_asset_id, updated_at}` (`putHeadsWelcome`), `content.publish`. Text trimmed, at most 3000 characters (`text_too_long`); a portrait not ready → `photo_not_ready` (reused).
  - `GET /api/public/welcome` (`getPublicWelcome`) → `{ paragraphs: string[], portrait, signer: Option<WelcomeSigner> }`, the text split on blank lines; 404 `welcome_empty` when there is no text (D-58 hides the section; R1-D). The signer of an ended Tenure is shown with its real name and period (D-24).
  - R1-B's Tenure writes already purge, so a change of village head reaches the cached home.
- Audit: `object_type = "village"`, summaries "Home hero updated" and "Head's welcome updated".
- Web:
  - Nav: "Hero beranda" `/admin/situs/hero` and "Sambutan Kepala Desa" `/admin/situs/sambutan` (`content.publish`), the first two items of Situs web.
  - "Hero beranda" (prototype `hero-beranda`): description "Foto dan teks pembuka di bagian atas beranda situs."; a "Lihat situs" link and "Simpan"; card "Foto hero" (`ImageUpload`, hint "Minimal 1920 × 1080 px. Sisi gelap untuk teks.") and card "Teks hero" ("Judul", "Subjudul", "Teks tombol", "Tujuan tombol").
  - "Sambutan Kepala Desa" (prototype `sambutan`): description "Sambutan singkat dengan foto potret Kepala Desa di beranda."; on `head_tenure_ended` a warning `Alert` "Sambutan Kepala Desa perlu diperbarui" / "Teks masih ditandatangani {nama}, yang masa jabatannya berakhir {tanggal}."; on `no_village_head` "Belum ada Kepala Desa yang tercatat." with a link "Catat di Perangkat desa"; card "Foto Kepala Desa" (`ImageUpload`, "PNG latar transparan, potret setengah badan."); card "Teks sambutan" with "Penanda tangan: {nama} · {jabatan}" read-only (hint "Diambil dari perangkat desa yang sedang menjabat.") and "Sambutan" (`Textarea`, 7 rows).
  - Both use `useStaleWrite`.
- Web copy: `button_incomplete` → "Isi teks tombol dan tujuannya, atau kosongkan keduanya." `welcome_empty` → "Sambutan belum diisi."

- [ ] **Step 1: Failing tests.**
  - `tests/website.rs`:
    - `hero_round_trip_and_public` and `hero_button_needs_both_parts`, `hero_target_must_be_a_site_path_or_https`.
    - `hero_needs_content_publish`: a `village.manage`-only User → 403 (D-23).
    - `welcome_is_signed_by_the_current_head` (D-24): with an active village head Tenure → signer is that Official, no warning.
    - `ended_head_warns_and_still_signs` (D-24): end the Tenure → admin warning `head_tenure_ended`; the public signer keeps the name with `starts_on` and `ends_on`.
    - `no_head_has_no_signer`.
    - `empty_welcome_is_404_publicly`.
  - `tests/village_profile.rs`: the existing tests drop `hero` from their bodies; `profile_no_longer_takes_a_hero` (an extra `hero_asset_id` key is ignored, and the hero is unchanged).
  - `e2e/admin-profile.spec.ts`: the photo step moves to "Hero beranda"; the public home still shows the new photo through the cache.
  - `e2e/website.spec.ts`: `welcome warns when the head's tenure has ended`: record and end a village head Tenure through the API → the warning names them. axe passes on both screens.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in three commits: `feat(api): keep the home hero and move its photo off the profile`, `feat(api): sign the head's welcome from the village head tenure`, `feat(web): edit the home hero and the head's welcome`.

### Task 19: Search API

**Decisions:** D-18, D-26, D-39

**Files:** Create `apps/api/migrations/NNNN_search.sql`, `src/search.rs`, `src/http/search.rs`, `tests/search.rs`. Modify `src/http/mod.rs`, `src/lib.rs`.

**Interfaces:**
- Migration:
  - `CREATE EXTENSION IF NOT EXISTS unaccent; CREATE EXTENSION IF NOT EXISTS pg_trgm;` Both are trusted extensions, so the database owner that runs migrations may create them. Say so in a comment, and confirm it with `just infra-test`, which migrates as the owner.
  - `CREATE FUNCTION pranata_unaccent(text) RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT AS $$ SELECT public.unaccent('public.unaccent'::regdictionary, $1) $$;` (`unaccent` itself is only stable, so indexes need this wrapper.)
  - `CREATE INDEX content_items_search ON content_items USING gin (to_tsvector('simple', pranata_unaccent(search_text))) WHERE status = 'published';`
  - `CREATE INDEX content_items_title_trgm ON content_items USING gin (pranata_unaccent(lower(title)) gin_trgm_ops) WHERE status = 'published';`
  - Grant `EXECUTE` on the function to the app role.
- `GET /api/public/search?q=&kind=&page=` (`searchPublic`):
  - `q` trimmed, 2–100 characters → otherwise 422 field `q`, code `query_length`. `kind` optional: `news_post`, `page`, `announcement`, `event` or `transparency_document` (D-18); any other value → field `kind`, code `invalid`.
  - Match: `to_tsvector('simple', pranata_unaccent(search_text)) @@ websearch_to_tsquery('simple', pranata_unaccent($q))`, or `word_similarity(pranata_unaccent(lower($q)), pranata_unaccent(lower(title))) >= 0.5` for typos. `websearch_to_tsquery` never raises on user syntax (Review Focus 5).
  - Only Published items of those kinds; Announcements only in effect (D-26).
  - Rank: `ts_rank` plus the similarity, newest `published_at` breaking ties. 10 per page.
  - → `{ items: SearchHit[], total }`, `SearchHit { kind, title, slug: Option<String>, file_url: Option<String>, excerpt, date: Option<Date> }`. The excerpt (200) is cut from the text around the first word of the query that appears, folded the same way, or from the start; `date` is the first publication, the Event's start date, or the Announcement's start.
- Web copy: `query_length` → "Kata pencarian 2–100 karakter."

- [ ] **Step 1: Failing tests** in `tests/search.rs`, with published items titled and written in Indonesian:
  - `finds_by_word`: "musyawarah" finds "Musyawarah desa tetapkan 18 kegiatan prioritas".
  - `finds_with_a_typo`: "musyawrah" and "posyandu melatii" find their items.
  - `ignores_accents_and_case`: "PELATIHAN" and "pélatihan" find "Pelatihan UMKM".
  - `searches_bodies_and_documents`: a word only in a News Post's body; "rkpdes 2027" finds the Transparency Document and gives its `file_url`.
  - `drafts_and_expired_announcements_are_not_found`.
  - `kind_filter_narrows`.
  - `search_tolerates_punctuation` (Review Focus 5): `"apbdes`, `rapat & desa`, `!!!`, `o'neil` → 200.
  - `short_or_long_query_is_422`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just infra-test` → PASS.
- [ ] **Step 5: Commit** `feat(api): search published content with typo tolerance`.

### Task 20: Dashboard and the admin menu smoke test

**Decisions:** D-23, D-03, D-24, D-09, D-39

**Files:** Create `apps/api/src/dashboard.rs`, `src/http/dashboard.rs`, `tests/dashboard.rs`, `apps/web/e2e/admin-menu.spec.ts`. Modify `src/http/mod.rs`, `src/lib.rs`, `apps/web/src/routes/admin/index.tsx`, `src/admin/layout.tsx` (`AdminHome`), `src/admin/nav.test.ts`.

**Interfaces:**
- `GET /api/admin/dashboard` (`getDashboard`), any signed-in User → `Dashboard`, each section present only with its Permission:
  - `village: Option<{ name, code, district, regency, province, head_name: Option<String> }>` for everyone once set up.
  - `pending_content: Option<{ total, by_kind: { kind, count }[] }>`, Submitted items, for `content.publish` (D-23: "Konten menunggu terbit").
  - `my_content: Option<{ draft, submitted }>`, the User's own items, for `content.write` without `content.publish`.
  - `incomplete_village: Option<IncompleteItem[]>` for `village.manage` (R1-B carry-over), `IncompleteItem { code, hamlet: Option<String> }` with codes `logo_missing`, `missions_missing`, `hamlet_head_missing` (one per active Hamlet whose head Position has no active Tenure, or has no head Position), `village_head_missing`, `office_location_missing`.
  - `ending_announcements: Option<{ id, title, ends_on, days_left }[]>`: Published Announcements in effect that end within 7 days, for `content.write` or `content.publish`.
  - `welcome_warning: Option<WelcomeWarning>` for `content.publish` (D-24).
  - `recent_changes: Option<AuditRow[]>`, the last 5, for `audit.read`.
  - `active_users: Option<{ active, total }>` for `user.manage`.
- Screen `/admin` (prototype dashboard, columns from its third column, without population and letters): heading "Selamat datang, {nama}" with today's date; cards:
  - Village card: initial or logo, name, "Kec. {district}, Kab. {regency}, {province}", "Kode desa {code} · Kepala Desa {head_name}".
  - "Konten menunggu terbit": the total, and "{n} berita · {m} pengumuman …" from `by_kind` (only non-zero kinds), linking to each list's "Diajukan" tab. A contributor sees "Konten saya" with "{draft} draf · {submitted} diajukan".
  - "Data desa perlu dilengkapi": one warning line per item, each a link: "Logo desa belum diunggah" (Pengaturan desa), "Misi belum diisi" (Profil desa), "Kepala {term} {hamlet} belum tercatat" (Perangkat desa), "Kepala Desa belum tercatat" (Perangkat desa), "Lokasi kantor desa belum ditandai di peta" (Peta). Hidden when empty.
  - "Pengumuman segera berakhir": title, "Berakhir {tanggal}", badge "{n} hari" (warning); hidden when empty.
  - "Sambutan Kepala Desa perlu diperbarui" when `welcome_warning` is set, linking to the screen.
  - "Perubahan terbaru": the last 5 Audit Entries as "{actor} {action label} {object label}" with relative time, and "Log audit" linking there.
  - "Pengguna aktif": "{active}" with "dari {total} pengguna".
- `e2e/admin-menu.spec.ts` (D-03): as `e2e` (an Administrator), visit every item of `visibleNav(ALL_PERMISSIONS)` → each answers with its `h1` and axe passes (D-09). The spec reads `NAV` from `src/admin/nav.ts`, so new items are covered without editing it.
- `nav.test.ts`: no Situs web item is left with `to: null`.

- [ ] **Step 1: Failing tests.**
  - `tests/dashboard.rs`:
    - `publisher_sees_pending_counts` (D-23): two Submitted News Posts and one Submitted Announcement → total 3, by kind 2 and 1.
    - `contributor_sees_own_counts_only`.
    - `incomplete_village_lists_what_is_missing`: a fresh Village → logo, missions, village head and office location; add a Hamlet without a head → `hamlet_head_missing` with its name.
    - `ending_announcements_within_seven_days` (fixed clock).
    - `sections_follow_permissions`: a User with only `audit.read` gets `recent_changes` and nothing else but `village`.
  - `e2e/admin-menu.spec.ts` as above.
  - `e2e/website.spec.ts`: `dashboard shows pending content`: submit a News Post as the contributor → the publisher's dashboard card counts it, and its link opens the "Diajukan" tab.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): summarise the admin dashboard by permission` and `feat(web): show the admin dashboard and smoke-test every menu item`.

---

## Carry-over from R0, R1-A and R1-B, mapped

| Carry-over item (Website content plan) | Task |
|---|---|
| An orphan file is left when the upload transaction rolls back | 1 (delete on rollback, daily sweep) |
| ICC colour profiles are dropped | 1 (converted to sRGB) |
| PDFs need public serving | 14 |
| Revisit the fixed 300 s job lease | 1 (lease per kind) |
| `process_asset` ready and reject updates lack a pending guard | 1 |
| No structural schema check for rich text | 1 |
| The YouTube anchor lacks a rel attribute | 1 |
| `is_media_url` accepts `..` | 1 |
| A no-op PUT writes an audit entry and purges | 2 |
| Upload polling swallows network errors | 5 |
| An imperative upload that gets a 401 bypasses the central redirect | 5 |
| Weak-signal uploads have no timeout and a fake progress | 5 |
| Session expiry loses edits | 5 (local draft) |
| D-31: deleting published content requires Sudo Mode, a test per route | 7, 14, 15 (and every content kind through `deleteContent`) |
| The sign-in carousel shows built-in slides | 12 |
| Head's Welcome signs with `village_head().current` and warns on `last` | 18 |
| The dashboard card "Data desa perlu dilengkapi" | 20 |
| Cancelling Sudo shows an error toast and reopens the add dialog | 3 |
| The Sudo dialog title and the tab order of "Gunakan passkey" | 3 |
| "Hapus semua passkey" on the User's own row | 3 |
| `stronger_role` instead of `permission_not_held` | 2 (API), 3 (screen) |
| A reversed range on the Audit Log shows the generic error | 3 |
| Untested R1-A UI rules (canManage, own Role picker, role.manage, carousel keys) | 3 |
| A stale write on Village Settings dead-ends in the 409 copy | 5 (`StaleWriteDialog`, used by every later form) |
| The Setup Wizard does not move focus and offers no sign-out | 4 |
| Leaving Institutions loses unsaved member edits | 4 |
| No-op deactivate, reactivate and empty Landmark PATCH | 2 |
| Reorders audited with `object_type` village | 2 (each list by its own type) |
| Region: RT badges read alike, "Hapus" without confirmation | 4 |
| Government: an ended Tenure's end cannot be cleared; refresh after save errors | 2 (API), 4 (screen) |
| Indeks Desa: leftover score and unknown status or dimension codes | 2 |
| The admin primary button's hover is almost invisible | 3 |
| Shared admin code repeated (`enqueue_purge`, `invalid`, `lock_village`, `errorCode`) | 2 (API), 4 (web) |
| Untested R1-B paths | 2 (API), 4 (web) |

## Carry-over this plan adds

The same PR as this plan adds these lines to the R0 plan's carry-over sections:

- To R1-D:
  - The public pages read `listPublicNews`, `getPublicNews`, `listPublicAnnouncements`, `getPublicAnnouncement`, `listPublicEvents`, `getPublicEvent`, `listPublicPages`, `getPublicPage`, `listPublicAlbums`, `getPublicAlbum`, `getPublicContacts`, `listPublicDocuments`, `getPublicApbdes`, `getPublicPartners`, `getPublicQuickLinks`, `getPublicCategories`, `getPublicWelcome`, `searchPublic` and `VillageProfile.home_hero`. A detail lookup that answers `moved` becomes a 301 to the new Slug.
  - Page addresses are `/halaman/{slug}`; `listPublicPages` places them under their menu.
  - The home loader calls the section endpoints in parallel; add a `getPublicHome` aggregate only if the D-07 load test needs it.
  - Document links carry `download="{file.name}"`.
  - Search result pages vary by query: decide how the HTML cache treats `?q=` (R0's cache-busting carry-over).
- To R1-E:
  - The demo seed (D-56) fills the R1-C content: Categories, News Posts in several states, current and ended Announcements, upcoming, past and cancelled Events, Pages under each menu, Albums with photos, Important Contacts by category, Transparency Documents with PDFs, two APBDes years with an amendment and realisations, Partners, Quick Links, the Home Hero and the Head's Welcome.
  - The install guide notes that migrations create the trusted extensions `unaccent` and `pg_trgm` as the database owner (Task 19).
  - The N/N-1 test covers that 0.3.0 still reads `village.hero_asset_id` and ignores the new tables.

## Calls made in this plan

The spec leaves these open. They are this plan's proposals; correct them before execution if they are wrong.

- The seven workflow kinds share one `content_items` table with a detail table per kind, so the workflow, Slugs, the admin list, search and the dashboard are written once.
- A Submitted item can be withdrawn to Draft by its author or returned by a publisher. Writers may still edit their own Submitted items; the item stays Submitted.
- Items are deleted for real (they are not on D-21's list). Drafts and Submitted items need no Sudo; Published ones do (D-31). Entries of the status-less lists (Partners, Quick Links, Categories, Contact Categories) are deleted without Sudo; they are settings of the site rather than published content.
- The APBDes Summary has no workflow: a version or a realisation is public as soon as `budget.manage` saves it, like the status-less content of D-23. Realisation belongs to the fiscal year and is compared with the latest version, so a Semester II report is read against the amended budget. The initial APBDes may be adopted in the year before the fiscal year.
- Announcements are dated by day and Events by time; both are read in the Village's time zone. Expiry relies on the HTML cache's 5-minute TTL rather than a scheduled purge.
- Pages live at `/halaman/{slug}` whatever their menu, so moving a Page never breaks its link and no Slug can collide with a fixed public route. The fixed menus are the prototype's four: Profil, Pemerintahan, Data Desa, Informasi.
- Important Contacts and Transparency Documents have no detail page and no Slug. Documents are listed and downloaded; their PDF becomes public only while a Published document uses it.
- The Home Hero photo moves from "Profil desa" to "Hero beranda" and is edited with `content.publish`, because D-23 lists the Home Hero as status-less content.
- Album photos are added in batches from the phone, two uploads at a time; photo changes do not touch the Album's stale-write token.
- Categories are managed from the editors ("Kelola kategori") rather than from their own menu items, which keeps the Situs web menu at the prototype's items plus "Tautan cepat" (spec section 9; anti-goal of a growing menu).
- Search covers the kinds D-18 names. Albums, Important Contacts and Partners are not searchable.
- Colour-managed photos are converted to sRGB before the profile is stripped, rather than keeping the profile, so every browser shows the same colours and the variants stay small.
