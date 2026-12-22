# R1-F Hardening Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close every follow-up that R1-A to R1-E deferred, so the R1 release starts from a code base with no known open defect. The order puts first what a visitor sees: the regency name, the map credit, slow search, the APBDes year error and duplicate list keys. Then come background-job hygiene, untested access paths, e2e independence, public-site hardening and tidy-ups. Last come the small tooling, infra and docs fixes the R1-E reviews parked.

**Architecture:** No new subsystem. Changes stay inside the existing modules. The API gains one job kind (`withdraw_document`) and a sweep chain that cannot break. Its search predicate becomes index-friendly, and its app pool runs without JIT. The web app gains a few small shared helpers (`regencyLabel`, `keyed`, `OfficialCard`, `pickVariant`) that replace repeated code. The e2e specs set up their own data through the API instead of reading state left by an earlier test. Infra, CI and docs get the R1-E deferred minors.

**Tech Stack:** As R0 to R1-E (spec section 8). No new dependency. The PostgreSQL facts this plan relies on are checked in the PostgreSQL 19 docs before Task 2 is coded (Context7 or postgresql.org): `pg_trgm`'s `%>` operator and its GIN support, `pg_trgm.word_similarity_threshold` set through `set_config(…, true)`, and the `jit` setting.

**Spec:** `docs/superpowers/specs/2026-11-24-pranata-r1-cms-design.md` (D-02, D-06, D-07, D-08, D-09, D-11, D-12, D-14 to D-19, D-21, D-23 to D-25, D-28, D-31, D-33 to D-36, D-38 to D-43, D-45, D-46, D-49 to D-51, D-54 to D-58). Also read:
- the R0 plan's roadmap row for R1-F and its section "Carry-over to the Hardening plan (R1-F)";
- the R1-E SDD ledger's "Deferred minors", "Parked" and "Carry to R1-F" lines. This plan's table "Carry-over picked up" copies each of them, so the ledger can be deleted once this plan is on `main`.

## Corrections made during execution

Where execution proved this plan wrong. The sentences these corrections touch are fixed below.

- Task 2: PostgreSQL 19 has `jit` off by default, so cold statistics plus JIT did not cause the slow search. The measured cost was the per-row work of the typo arm (520 ms, then 6 to 22 ms, at 20 000 rows). The `jit = off` pin stays as a guard. The 5.0 s itself did not reproduce on the demo seed.
- Task 3: `documents sharing a file both show` guards rendering only; it passes on the old code, because a fresh document load never reconciles duplicate keys. Unit tests guard the call sites.
- Task 4: a failed and a ready asset cannot share bytes (`media_assets.sha256` is unique). The real case is an identical upload that turns a failed asset back to pending, so the sweep decides and deletes under the asset's row lock.
- Task 5: the function is `validate_with` (the existing one is `validate`), and it rejects a document past a limit; it does not drop it.
- Task 6: `grants::for_role` replaces only the single-Role queries. `load_for_user`, `session::find` and `roles::details` keep one statement each, so that they read one snapshot and listing Roles stays one query; they share `Grants::from_row`.
- Task 7: only `reorder` is shared; there is no `list_ordered`, because D-39 wants literal SQL in each module.
- Task 9: `textFromHtml` is in `lib/site/seo.ts`.
- Task 10: `/`, `/kontak` and `/wilayah` all load the map without the boundary; the interactive map fetches it in the browser. The failure message takes focus only after a tap. The `kontak` check is in `ssr-smoke.test.ts`.
- Task 11: `pickVariant` takes the variants and a target width. The `content-labels.ts` import stays: the public models lack two types that the module needs.
- Task 12: a retry already kept its pick index; the defect was that the end-of-batch reorder skipped a retried photo.
- Task 13: `alreadySeeded` asks for the first seeded News Post, not the Village, which every main pod has. `just e2e` tears its pod down, so it cannot run twice on one pod. The two IDM Editions (2022, 2023) and the Tenure dates stay fixed: they are history.
- Task 14: the arrange helper uses Playwright's request context, not `seed/client.ts`: Node's `fetch` cannot trust the pod's internal CA that way. A setup project saves the sessions.
- Task 15: the D-38 rule had no lint fixture test to copy, and `admin-shell.test.ts` already covered `/masuk/` and `/akses/`.
- Task 16: `config.rs` needed no change; the misleading message was in `check-split-version.sh`. The private-package message says the package must be public, because that lookup is anonymous.
- Task 17: the lookup meant is in `release_checks.yml`, not `deploy.yml`, and was already right. The pre-split tests run in a container of their own.
- Task 18: ghcr answers 401 or 403 for a private package. `podman image prune --all` does not stop `just rollback`, which then downloads the release again.

## Global Constraints

- Every earlier global constraint still holds:
  - atomic Conventional Commits with a DCO sign-off (`git commit -s`) and the session's trailers;
  - allowed scopes are `api, web, infra, ci, tools, deps, adr, spec, plan, release`;
  - every task has a `**Decisions:**` line;
  - never commit `.prototype/`;
  - no village data in code (D-02), except under the paths `tools/no-village-data.sh` allows;
  - no raw form controls outside `components/ui` (D-38);
  - use SQLx compile-time macros with committed `.sqlx/` (D-39);
  - after a contract change, run `just gen` and commit the result;
  - CI `run:` steps are one-line `just` recipes (D-43);
  - secrets never go into the repository, argv or the chat;
  - run `podman image prune -f` after every `podman build` (maintainer rule); never `prune -a`.
- One task is one PR, branched from `main`, unless the maintainer again picks stacked branches with one rebase merge (as in R1-D and R1-E). Run the full `just check` before pushing. Infra tasks also run `just check-infra` and `just infra-test`.
- **Rollback one release (D-50).** Release N-1 is 0.6.x and must keep running on this plan's schema. This plan adds no column. It drops one index (Task 6), which no 0.6.x query needs (that task checks this first). It adds one job kind (Task 4): 0.6.x does not know `withdraw_document`, so such a job fails its 8 attempts under 0.6.x. That is harmless, because the orphan sweep removes the stale PDF, as it does today.
- **A carry-over line may already be done.** Earlier work, or a later refactor, may already have fixed a line. Before you change code for a line, check that it still holds. If it does not, list the line in the PR as "already done" with the commit or file that shows it. Do not invent a change for it.
- Copy: admin and public copy is Indonesian; infra copy is English.
- **Release grouping.** Release PR #130 (0.6.1) stays open on purpose. Tasks 1–3 land first, so 0.6.1 ships them with the #129 fix. Merging #130 is the maintainer's call.

## Review Focus

1. **The first search after a bulk content load.** The demo seed has just run, statistics are cold, and a visitor searches `/cari?q=musyawarah`. The page answers well inside the 5 s SSR timeout, with no 500. Tests: `app_connections_run_without_jit` and `search_predicate_can_use_both_indexes` in `apps/api/tests/search.rs` (Task 2).
2. **A village in a city (Kota) or with a two-word regency prefix.** The header, footer, contact page and dashboard read "Kota Pekanbaru" or "Kab. Administrasi Kepulauan Seribu", never "Kab. Kota …" or "Kab. Kabupaten …". Test `regencyLabel keeps Kota and shortens every Kabupaten` in `apps/web/src/lib/region-labels.test.ts` (Task 1).
3. **Two Transparency Documents share one PDF, or two missions read the same.** Every item renders once, in order, on `/`, `/dokumen` and `/cari`, with no item dropped or repeated after hydration. Tests `keyed suffixes repeats` in `apps/web/src/lib/site/keys.test.ts` and `documents sharing a file both show` in `apps/web/e2e/public-info.spec.ts` (Task 3).
4. **An image job exhausts its retries on a transient error** (full disk, storage down). The raw upload still carries GPS data, and it must not stay on disk. The next sweep deletes it, but keeps the file when an identical upload has turned the asset back to pending. Tests `sweep_deletes_the_raw_upload_of_a_failed_image`, `sweep_keeps_the_raw_upload_of_a_retried_image` and `sweep_waits_for_a_retry_in_flight` in `apps/api/tests/media.rs` (Task 4).
5. **Storage refuses the delete when a document is withdrawn.** The PDF stops being public within minutes, not about 25 hours. Test `failed_withdrawal_is_retried_by_a_job` in `apps/api/tests/documents.rs` (Task 4).

---

## File structure (end of R1-F)

New and changed files only; tidy-up moves are named in their task.

```
apps/api/
  src/search.rs, src/db.rs                          index-friendly predicate; app pool without JIT   (Task 2)
  src/jobs.rs, src/media/mod.rs                     sweep chain, failed raw uploads, WithdrawDocument (Task 4)
  src/content/documents.rs                          withdrawal retried as a job                       (Task 4)
  src/media/pipeline.rs                             tone-curve check                                  (Task 5)
  src/rich_text.rs                                  limits as a parameter                             (Task 5)
  src/access/{mod,grants}.rs, src/auth/{passkey,session,throttle}.rs,
  src/http/{auth,passkeys,audit,session_cookie}.rs                                                     (Task 6)
  migrations/0034_drop_login_failures_username_at.sql                                                (Task 6)
  src/access/user_officials.rs (moved), src/government/mod.rs, src/ordering.rs, src/content/slug.rs   (Task 7)
  src/http/map.rs, src/village/map.rs               `boundary=false` on the public map               (Task 10)
  tests/common/mod.rs                               FlakyStorage                                      (Task 4)
apps/web/
  src/lib/region-labels.ts                          regencyLabel                                      (Task 1)
  src/lib/site/{optional,keys}.ts                   absorb list; keyed                                (Task 3)
  src/components/site/official-card.tsx             shared Pj./Plt. card                              (Task 3)
  src/server/{handler,entry}.ts, src/api/fetcher.ts, src/lib/site/origin.ts                          (Task 8)
  src/lib/site/{seo,structured-data,xml}.ts, src/routes/{robots[.]txt,rss[.]xml,sitemap[.]xml}.ts    (Task 9)
  src/components/site/{lazy-village-map,village-map}.tsx, src/lib/site/coordinates.ts               (Task 10)
  src/components/site/{menu,a11y-launcher,a11y-panel}.tsx, src/lib/media.ts (pickVariant),
  src/lib/site/filters.ts                                                                             (Task 11)
  src/admin/content/{album-photos,content-list}.tsx, src/components/ui/{separator,field}.tsx          (Task 12)
  e2e/**                                            independent specs                                 (Tasks 13, 14)
  e2e/seed/{run,site-seed}.ts, seed/demo/content.ts                                                   (Task 13)
tools/trace/trace.ts (+ test), tools/ci/*.sh (+ tests), justfile, .github/workflows/ci.yml           (Tasks 15, 16)
infra/{deploy,rollback}.yml, infra/roles/pranata/tasks/*.yml, infra/test/{run.sh,retention.py}     (Task 17)
infra/README.md, docs/release.md, apps/api/data/SOURCE.md                                             (Task 18)
```

---

### Task 1: Regency names and the map credit read right

**Decisions:** D-02, D-57

The dataset stores regencies with their prefix ("Kabupaten Pelalawan", "Kota Pekanbaru"; see `apps/api/data/SOURCE.md`). Four places print "Kab. " in front of the name, so the public header reads "Kab. Kabupaten Pelalawan". Esri has renamed Maxar to Vantor in its imagery credit.

**Files:**
- Modify: `apps/web/src/lib/region-labels.ts` (+ test), `apps/web/src/components/site/header.tsx`, `apps/web/src/components/site/footer.tsx`, `apps/web/src/routes/_site/kontak.tsx`, `apps/web/src/admin/dashboard.tsx`, `apps/web/src/server/ssr-smoke.test.ts`.
- Modify: `apps/api/src/village/map.rs`, `apps/api/tests/village_map.rs`.

**Interfaces:**
- `export function regencyLabel(regency: string): string` in `region-labels.ts`:
  - a leading `Kabupaten ` becomes `Kab. `;
  - `Kota …` and any other name are returned unchanged;
  - the result is trimmed.

  The four call sites print `regencyLabel(regency)` and drop their literal `Kab. `. `siapkan.tsx` keeps the full dataset name, because there the operator confirms the dataset row.
- The `esri_world_imagery` attribution in `village/map.rs` becomes the `copyrightText` that Esri's service publishes today. Read it from `https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer?f=json`. At the time of writing it is expected to read `Source: Esri, Vantor, Earthstar Geographics, and the GIS User Community`. Keep the `Tiles © Esri — ` prefix and copy the rest verbatim. If Esri still says Maxar, change nothing, and note that in the PR.

- [ ] **Step 1: Write the failing tests.**
  - `region-labels.test.ts`, test `regencyLabel keeps Kota and shortens every Kabupaten`:
    - `"Kabupaten Pelalawan"` → `"Kab. Pelalawan"`;
    - `"Kabupaten Administrasi Kepulauan Seribu"` → `"Kab. Administrasi Kepulauan Seribu"`;
    - `"Kota Pekanbaru"` → `"Kota Pekanbaru"`;
    - `"Kota Administrasi Jakarta Pusat"` → unchanged.
  - `ssr-smoke.test.ts`: the home HTML contains `Kab. Pelalawan` and does not contain `Kab. Kabupaten`.
  - `village_map.rs`: the expected attribution string becomes Esri's current text.
- [ ] **Step 2: Run** `cd apps/web && bun run test -- region-labels`, then `cargo test -p pranata --test village_map` → FAIL.
- [ ] **Step 3: Implement** `regencyLabel` and the call sites, then the attribution.
- [ ] **Step 4: Run** `just check` → PASS.
- [ ] **Step 5: Commit** in two commits:
  - `fix(web): print the regency once, as Kab. or Kota`;
  - `fix(api): credit Vantor in the Esri imagery attribution`.

### Task 2: The first search answers fast

**Decisions:** D-18, D-07

After the demo seed, the first search took 5.0 s in PostgreSQL. The web's 5 s SSR timeout then turned `/cari?q=musyawarah` into a 500. There were two suspects for the diagnosis to tell apart:
- **JIT.** PostgreSQL 19 has `jit` off by default, so it was not the cause. A server that enables it could still spend seconds in LLVM on a small VPS.
- **The predicate.** `word_similarity(…) >= $6` in an `OR` cannot use `content_items_title_trgm`, so every search scans the published rows.

This task fixes the predicate, and pins `jit` off as a guard.

**Files:**
- Modify: `apps/api/src/search.rs`, `apps/api/src/db.rs`, `apps/api/tests/search.rs`, `apps/api/.sqlx/`.

**Interfaces:**
- `db::connect(app_url)` sets `jit = off` on every connection of the runtime pool (`PgPoolOptions::after_connect` running `SET jit = off`). A comment says why: OLTP queries on a 2 vCPU VPS, where a JIT compile costs more than the query. The migration pool keeps the default.
- `search::public` runs its two queries in one read transaction. The transaction first runs `SELECT set_config('pg_trgm.word_similarity_threshold', $1, true)`, with `SIMILARITY_MIN` as text (`"0.5"`).
- In both queries, the typo arm becomes `pranata_unaccent(lower(c.title)) %> pranata_unaccent(lower($3))`. This is the commutator form of `<%`, with the indexed expression on the left. The `ORDER BY` keeps `word_similarity(…)` for ranking. The full-text arm is unchanged, because it already matches `content_items_search`.

- [ ] **Step 1: Diagnose and record.**
  1. Bring up the stack: `just db-up`, `just dev`, then `just seed demo http://localhost:3000`.
  2. As the app role, run `EXPLAIN (ANALYZE, BUFFERS, SETTINGS)` of today's search query for `musyawarah`, twice.
  3. Paste both plans into the PR, with the total time, any `JIT:` block and its timing, and the scan nodes.
- [ ] **Step 2: Write the failing tests** in `tests/search.rs`:
  - `app_connections_run_without_jit`: `SHOW jit` on a connection from `db::connect` → `off`;
  - `search_predicate_can_use_both_indexes`: in a transaction with `SET LOCAL enable_seqscan = off` and the threshold set, `EXPLAIN (FORMAT JSON)` of the new `WHERE` clause (copied into the test as a literal, next to a comment naming `search::public`) names both `content_items_search` and `content_items_title_trgm`;
  - `typo_threshold_is_still_one_half`: a published title `Musyawarah Desa Contoh` matches `musyawara` and does not match `rapat`. The existing typo tests keep passing unchanged.
- [ ] **Step 3: Run** `cargo test -p pranata --test search` → the first two FAIL.
- [ ] **Step 4: Implement**, then run `cargo sqlx prepare --workspace -- --all-targets`.
- [ ] **Step 5: Run** `just check-api` → PASS. Repeat Step 1's measurement on the new code, and paste the new plans and times into the PR.
- [ ] **Step 6: Commit** in two commits:
  - `perf(api): run the app pool without jit`;
  - `perf(api): let the search typo arm use the trigram index`.

### Task 3: Public page fixes: APBDes years, list keys, acting marks

**Decisions:** D-58, D-24, D-08, D-09

**Files:**
- Modify: `apps/web/src/lib/site/optional.ts` (+ test), `apps/web/src/routes/_site/apbdes.tsx`, `apps/web/src/server/ssr-smoke.test.ts`, `apps/web/e2e/route-errors.spec.ts`.
- Create: `apps/web/src/lib/site/keys.ts` (+ `keys.test.ts`), `apps/web/src/components/site/official-card.tsx`.
- Modify every public list keyed by text, a name, a title or a file URL. Today that is:
  - `components/site/home/{documents,contacts,partners,welcome,apbdes}.tsx`, `components/site/head-welcome.tsx`;
  - `routes/_site/{dokumen,cari,profil,pemerintahan,apbdes}.tsx`;
  - `components/site/region-facts.tsx`, `components/site/menu.tsx`.

  Run `grep -rn "key={" apps/web/src/components/site apps/web/src/routes/_site` for the current list.
- Modify: `apps/web/src/routes/_site/pemerintahan.tsx`, `apps/web/src/components/site/home/welcome.tsx`, `apps/web/e2e/seed/site-seed.ts`, `apps/web/e2e/public-home.spec.ts`, `apps/web/e2e/public-village.spec.ts`, `apps/web/e2e/public-info.spec.ts`.

**Interfaces:**
- `export async function optional<T>(answer: Promise<T>, absorb: readonly number[] = [404]): Promise<T | null>`. The APBDes loader passes `[404, 422]`, so an out-of-range `?tahun=` (`0000`, `9999`) shows the page's existing "no data" state with status 200.
- `export function keyed<T>(items: readonly T[], keyOf: (item: T) => string): { key: string; item: T }[]` in `lib/site/keys.ts`. The first occurrence of a key is kept as it is; later ones get `~2`, `~3`, and so on.
  - A list whose key is a slug, or unique by construction (`run.days`, `link.to`, `chip.key`, `edition scale-year`), keeps its key.
  - Every other list renders through `keyed`.
- `export function OfficialCard({ holder }: Readonly<{ holder: PublicHolder }>)` and the `KIND_MARKS` table move from `pemerintahan.tsx` to `components/site/official-card.tsx`. The home welcome section renders its cards with it, so the home page shows "Pj." and "Plt." as `/pemerintahan` does. The two pages stay inside the 135 KB per-route budget (`public-smoke.spec.ts`); the R1-D estimate was +446 B on `/`.
- The e2e site seed gains:
  - a second Transparency Document that reuses the first one's PDF;
  - one official's Tenure recorded as `acting`.

  Adjust any existing assertion that counted documents.
- The "page whose own loader fails" check moves from e2e to `ssr-smoke.test.ts`, because `/apbdes?tahun=0000` no longer fails. A new case answers 500 from the fake API for `/api/public/news…` and renders `/berita`. It asserts:
  - status 500;
  - exactly one `<main`, one `id="konten"` and one `<header`;
  - the h1 `Maaf, halaman ini sedang tidak dapat dimuat.`;
  - the skip link `Langsung ke konten`;
  - `nav aria-label="Menu utama"`;
  - a `Muat ulang` link to `/berita`.

  The e2e test of that case becomes `an APBDes year out of range shows no data`: status 200, the page's no-data copy, and no axe violation.

- [ ] **Step 1: Write the failing tests:**
  - `optional.test.ts`: `a 422 is absorbed only when asked`;
  - `keys.test.ts`: `keyed suffixes repeats` (`["a","b","a","a"]` → keys `["a","b","a~2","a~3"]`, with the items in order);
  - `ssr-smoke.test.ts`: `a page whose loader fails renders the error inside the layout`;
  - `route-errors.spec.ts`: `an APBDes year out of range shows no data`;
  - `public-info.spec.ts`: `documents sharing a file both show` (both titles on `/dokumen`, and on `/` when the home section shows them);
  - `public-home.spec.ts` and `public-village.spec.ts`: `official cards carry the acting mark` (the seeded acting official's card shows `Plt.` on `/` and on `/pemerintahan`).
- [ ] **Step 2: Run** `cd apps/web && bun run test`, then `just e2e` → the new tests FAIL.
- [ ] **Step 3: Implement** `optional`'s absorb list, `keyed` and its call sites, then `OfficialCard`, then the seed additions.
- [ ] **Step 4: Run** `just check`, then `just e2e` → PASS, including `public-smoke.spec.ts`'s budgets.
- [ ] **Step 5: Commit** in three commits:
  - `fix(web): show no data for an apbdes year out of range`;
  - `fix(web): keep list keys unique when items repeat`;
  - `feat(web): mark acting and appointed officials on the home page`.

### Task 4: Background jobs leave nothing behind

**Decisions:** D-14, D-16, D-15

**Files:**
- Modify: `apps/api/src/jobs.rs`, `apps/api/src/media/mod.rs`, `apps/api/src/content/documents.rs`, `apps/api/src/main.rs` (only if `run_worker` is called there with its interval), `apps/api/tests/common/mod.rs`, `apps/api/tests/jobs.rs`, `apps/api/tests/media.rs`, `apps/api/tests/documents.rs`.

**Interfaces:**
- **Raw uploads of failed images.** In `media::still_orphaned`, a file under `originals/` counts as orphaned when no asset owns its hex, and also when every asset that owns it is a `failed` image. Public PDFs keep their own rule (`sweep_public_pdf`). The grace period is unchanged.
- **The sweep chain.**
  - `handle` no longer queues the next sweep.
  - `claim_and_run_with` queues it in the same transaction that marks a `SweepOrphanFiles` job done, with `run_at = now() + SWEEP_INTERVAL`, and only when that done-update applied (`rows_affected() == 1`).
  - `run_worker_every(state, shutdown, interval, sweep_check: Duration)` calls `ensure_sweep_scheduled` at start and then every `sweep_check`. `run_worker` passes `SWEEP_CHECK_INTERVAL = Duration::from_secs(3600)`. So a chain that failed 8 times is restarted within an hour, without a worker restart.
- **Retried withdrawals.**
  - New variant `Job::WithdrawDocument { asset_id: Uuid }`, with a lease of 300 s, handled by `media::withdraw_document`.
  - `documents::withdraw_file` enqueues it when the inline withdrawal fails, using its own connection. When even the enqueue fails, it logs at `error` with both errors; the sweep remains the last resort.
  - The doc comment says so.
- **Test harness.** `tests/common/mod.rs` gains `pub struct FlakyStorage` (wraps `LocalStorage`) with `pub fn fail_deletes(&self, n: usize)`. The next `n` deletes fail with an error, and everything else passes through.

- [ ] **Step 1: Write the failing tests:**
  - `media.rs`: `sweep_deletes_the_raw_upload_of_a_failed_image` (an image asset marked failed by exhausting its attempts, its original aged past the grace period → deleted by `sweep_orphans`);
  - `media.rs`: `sweep_keeps_the_raw_upload_of_a_retried_image` (an identical upload turns the failed asset back to pending → the file stays) and `sweep_waits_for_a_retry_in_flight`;
  - `jobs.rs`: `next_sweep_is_queued_with_the_done_mark` (a succeeding sweep handler → the done row and exactly one new open sweep 24 h ahead);
  - `jobs.rs`: `a_stale_sweep_result_queues_nothing` (the attempt number moved on → no new sweep);
  - `jobs.rs`: `the_worker_restarts_a_failed_sweep_chain` (`run_worker_every` with `sweep_check` 50 ms; the open sweep is marked failed → an open sweep exists again within 1 s);
  - `documents.rs`: `failed_withdrawal_is_retried_by_a_job` (`FlakyStorage` fails one delete; unpublish → a `withdraw_document` job exists; running it deletes the public PDF);
  - `documents.rs`: `a_failed_publish_commit_withdraws_the_copy` and `concurrent_publish_and_withdraw_of_a_shared_file_keep_it_public` (two documents share a PDF; one is withdrawn while the other publishes → the copy exists at the end). These are the test gaps R1-C Task 14 named.
- [ ] **Step 2: Run** `cargo test -p pranata --test media --test jobs --test documents` → the new tests FAIL. The last two may already pass; if so, keep them as regression tests and say so in the PR.
- [ ] **Step 3: Implement**, then run `cargo sqlx prepare --workspace -- --all-targets`.
- [ ] **Step 4: Run** `just check-api` → PASS.
- [ ] **Step 5: Commit** in three commits:
  - `fix(api): sweep the raw upload of an image that failed for good`;
  - `fix(api): queue the next orphan sweep with the done mark and recheck hourly`;
  - `fix(api): retry a failed pdf withdrawal as a job`.

### Task 5: Image colour and rich-text limits

**Decisions:** D-16, D-17

**Files:**
- Modify: `apps/api/src/media/pipeline.rs` (+ its unit tests), `apps/api/src/rich_text.rs`, `apps/api/tests/rich_text.rs`, `apps/api/tests/media.rs`.
- Create, if no suitable fixture exists: `apps/api/tests/fixtures/srgb-primaries-gamma18.jpg`. It is an image whose ICC profile has the sRGB colorants with a gamma 1.8 curve. Build it once with the `lcms2`/`moxcms` API in a throwaway test helper, and commit the file with a note in the fixture's test on how it was made.

**Interfaces:**
- `has_srgb_colorants` becomes `fn is_srgb(profile: &ColorProfile, srgb: &ColorProfile) -> bool`. It is true only when both the colorants and the red, green and blue tone-response curves match sRGB (within the tolerance the colorant check uses today). Any other profile is converted to sRGB.
- `rich_text`:
  - `pub struct Limits { pub max_nodes: usize, pub max_depth: usize }`, with `pub const LIMITS: Limits` holding today's 200 000 and 32;
  - `pub fn validate_with(doc: &Value, limits: Limits) -> …`, with today's return type;
  - the existing public function calls it with `LIMITS`.

  The node-limit test uses `Limits { max_nodes: 100, .. }` and a 101-node document. The 200 001-node document that peaked near 290 MB RSS, and once crashed a full test run with SIGSEGV, goes away. One test keeps pinning the production value (`LIMITS.max_nodes == 200_000`).

- [ ] **Step 1: Write the failing tests:**
  - `media.rs`: `srgb_primaries_with_another_curve_are_converted` (the fixture's output pixels differ from the input's, as they would after a gamma 1.8 → sRGB conversion; a plain sRGB JPEG is still passed through untouched);
  - `rich_text.rs`: `node_limit_rejects_a_document_past_the_limit` with the small limit.
- [ ] **Step 2: Run** `cargo test -p pranata --test media --test rich_text` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check-api` → PASS.
- [ ] **Step 5: Commit** in two commits:
  - `fix(api): convert profiles whose tone curves are not srgb`;
  - `test(api): test the rich text node limit through a small limit`.

### Task 6: Access: untested paths and one way to load grants

**Decisions:** D-31, D-33, D-34, D-39, D-50

**Files:**
- Modify: `apps/api/src/access/mod.rs`, `apps/api/src/access/roles.rs`, `apps/api/src/access/users.rs`, `apps/api/src/auth/session.rs`, `apps/api/src/auth/passkey.rs`, `apps/api/src/auth/throttle.rs`, `apps/api/src/http/auth.rs`, `apps/api/src/http/passkeys.rs`, `apps/api/src/http/audit.rs`.
- Create: `apps/api/src/access/grants.rs`, `apps/api/migrations/0034_drop_login_failures_username_at.sql`.
- Tests: `apps/api/tests/{access,passkeys,sudo,throttle,audit_log,health}.rs`.

**Interfaces:**
- `access::grants`:
  - `pub async fn for_role(conn: &mut PgConnection, role: RoleId) -> anyhow::Result<Grants>`, where `Grants` holds the Role's id, name, `is_administrator` and its `PermissionSet` (the type the four loaders return today, whatever its current name);
  - it replaces the single-Role queries; `access::load_for_user`, `session::find` and `roles::details` keep their own statement and share `Grants::from_row`;
  - the Audit Log's role names and the HTTP answers are unchanged.
- `passkey::lock_active_user` reuses `users::lock_target`'s query: move it into a `pub(crate)` function in `access/users.rs`, so there is one query.
- The import cycle between `http/auth.rs` and `http/passkeys.rs` ends. What both use (the session cookie helpers and the sign-in answer) moves into a new `http/session_cookie.rs`, and each module imports only from there.
- `http/audit.rs`:
  - `ListQuery` and `ExportQuery` share `struct FilterQuery` through `#[serde(flatten)]`;
  - `limit` stays a string in the contract, on purpose: a bad value then answers the field error `limit`/`invalid` instead of a 400. A comment says so.

  Run `just gen` and confirm the contract diff is empty or names only the shared schema.
- Migration `0034`: `DROP INDEX IF EXISTS login_failures_username_at_idx;`. Before writing it, run `git show v0.6.0:apps/api/src/auth/throttle.rs` and check that every 0.6.0 query on `login_failures` filters by `kind`. If one does not, do not add the migration. Instead, record in the PR that the index is still needed by N-1.
- Doc and string fixes:
  - `finish_registration`'s `# Errors` names the removed-session 401;
  - throttle docs and log context say "sign-in or Sudo" where both kinds apply.

- [ ] **Step 1: Write the failing or missing tests** (several may pass at once; they pin behaviour before the refactor):
  - `access.rs`: `redeem_races_deactivation` and `issue_link_races_deactivation` (lock order: whichever commits first wins, and the other answers its documented code; use `common::wait_for_a_lock_wait`);
  - `passkeys.rs`: `passkey_sign_in_past_the_ip_limit_is_throttled`, `registration_finish_after_deactivation_mid_ceremony_is_refused`, `sudo_finish_after_its_passkey_was_deleted_is_refused`;
  - `health.rs`: `body_over_two_megabytes_answers_413` (the global limit);
  - `passkeys.rs`: drop the unneeded `h.admin`/`drop` in the test the R1-E review named.
- [ ] **Step 2: Run** `cargo test -p pranata --test access --test passkeys --test health`. Record which tests failed, then fix each real defect test-first before going on.
- [ ] **Step 3: Refactor** to `access::grants`, `lock_target`, `http/session_cookie.rs` and `FilterQuery`, with no behaviour change. Then run `cargo sqlx prepare --workspace -- --all-targets` and `just gen`.
- [ ] **Step 4: Add** migration `0034` (after its check), then run `just check-api` and `just compat` → PASS.
- [ ] **Step 5: Commit** one commit per change:
  - `test(api): cover lock order and passkey edge paths`;
  - `refactor(api): load role grants in one place`;
  - `refactor(api): share the user row lock between access and passkeys`;
  - `refactor(api): break the auth and passkeys import cycle`;
  - `refactor(api): share the audit log filter query`;
  - `fix(api): drop the login failure index that ignores kind`.

### Task 7: API tidy-ups from R1-B and R1-C

**Decisions:** D-21, D-24, D-25, D-28, D-35, D-39

**Files:**
- Move the User–Official link helpers out of `apps/api/src/access/users.rs` into `apps/api/src/access/user_officials.rs`.
- Modify: `apps/api/src/government/mod.rs`, `apps/api/src/partners.rs`, `apps/api/src/quick_links.rs`, `apps/api/src/categories.rs`, `apps/api/src/ordering.rs`, `apps/api/src/content/slug.rs` and its callers, the R1-C OpenAPI type of the Contact Category reference.
- Tests: `apps/api/tests/{categories,partners,website,apbdes}.rs`.

**Interfaces:**
- `government::current()` and `held_titles()` read with their own narrow queries (the current Tenure per Position, and titles only) instead of loading the full list.
- `ordering`:
  - `pub async fn reorder(…)` serves the three status-less ordered lists (Partners, Quick Links, Categories);
  - each module keeps its own row type and audit `object_type`;
  - choose the generic shape from the three current copies, and do not widen it beyond them.
- `slug::change` assumes its callers' validation (it is `pub(crate)` and documented as such), and the checks it repeats go away. The 301 tests from D-25 stay green.
- The Contact Category reference in the contract is typed `ContactCategoryId`, not `CategoryId`. Run `just gen`. The web types follow.
- Deeper audit assertions: each create, update, reorder and delete test in `categories.rs`, `partners.rs`, `website.rs` and `apbdes.rs` also asserts the Audit Entry's `object_type`, `object_id` and diff keys.

- [ ] **Step 1: Write the deeper audit assertions.** Run `cargo test -p pranata --test categories --test partners --test website --test apbdes` and record any failure: that is a real defect, fixed test-first in this task.
- [ ] **Step 2: Refactor** in the order above, keeping `just check-api` green after each.
- [ ] **Step 3: Commit** one commit per item:
  - `refactor(api): move user and official links into their own module`;
  - `perf(api): read the current government without the full list`;
  - `refactor(api): share ordered-list reads and reorders`;
  - `refactor(api): drop slug change checks its callers already make`;
  - `fix(api): type the contact category reference as its own id`;
  - `test(api): assert audit entries in full for the website lists`.

### Task 8: HTML cache and SSR fetch hardening

**Decisions:** D-12, D-11, D-08

**Files:**
- Modify: `apps/web/src/server/handler.ts` (+ `handler.test.ts`), `apps/web/src/server/entry.ts`, `apps/web/src/api/fetcher.ts` (+ `fetcher.test.ts`), `apps/web/src/lib/site/origin.ts`.

**Interfaces:**
- A STALE answer sends `cache-control: no-store`, not the replayed original: an expired copy must not be cached downstream as fresh. HIT keeps replaying `link` and `cache-control`.
- A HEAD request uses the cache like a GET: same key, `x-cache` state and headers, no body. A HEAD miss renders and stores, as a GET would.
- `fetcher.ts`:
  - an `AbortError` or `TimeoutError` raised while reading the response body becomes the same `ApiError` as a failed fetch (`code: "api_unavailable"`);
  - `optional()` therefore rethrows it, and the page shows the error page, never a half page.
- `entry.ts` checks `PRANATA_PUBLIC_ORIGIN` at start and exits with `PRANATA_PUBLIC_ORIGIN is not set` when it is missing. `siteOrigin()`'s server branch keeps its throw as a guard.
- Test gaps in `handler.test.ts`:
  - `a follower of a failing leader gets the stale copy` (and an error when there is none);
  - `a render started before a purge is not stored`.

- [ ] **Step 1: Write the failing tests:**
  - `handler.test.ts`: `stale answers are not cacheable downstream`, `head uses the cache`, and the two gap tests above;
  - `fetcher.test.ts`: `an aborted body read is api_unavailable`;
  - a test of the start check: an entry test, or a `just` smoke that starts the server without the variable and expects exit code 1 and the message.
- [ ] **Step 2: Run** `cd apps/web && bun run test` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check`, then `just e2e` → PASS.
- [ ] **Step 5: Commit** in four commits:
  - `fix(web): never let a stale page be cached downstream`;
  - `fix(web): serve head requests from the html cache`;
  - `fix(web): report an aborted api body as api unavailable`;
  - `fix(web): check the public origin at start`.

### Task 9: SEO outputs

**Decisions:** D-19, D-02

**Files:**
- Modify: `apps/web/src/lib/site/seo.ts` (+ test), `apps/web/src/lib/site/structured-data.ts` (+ test), `apps/web/src/lib/site/xml.ts` (+ test), `apps/web/src/lib/site/search-params.ts` (+ test).
- Modify: `apps/web/src/routes/robots[.]txt.ts`, `apps/web/src/routes/rss[.]xml.ts`, `apps/web/src/routes/sitemap[.]xml.ts`, `textFromHtml` in `apps/web/src/lib/site/seo.ts`.
- Modify: `apps/api/src/sitemap.rs`, `apps/api/tests/sitemap.rs`.

**Interfaces:**
- Description `clip(text, 160)`:
  - cuts at the last word boundary that fits in 159 characters plus `…`;
  - a word that ends exactly at character 159 is kept.
- `textFromHtml` puts a space only at block-level tag boundaries (`p`, `h1`–`h6`, `li`, `br`, `td`, `th`, `blockquote`, `div`), so `<p>Ka<em>ta</em></p>` gives `Kata`.
- `searchQuery` cuts at 100 characters and then trims, so a query never ends in a space the API would trim into a different cache key.
- Open Graph: wherever `og:image` is set, `og:image:alt` is set too, from the image's alt text or the page title.
- RSS: the channel has `<atom:link href="{origin}/rss.xml" rel="self" type="application/rss+xml"/>`, with the Atom namespace declared.
- `robots.txt` is built from `siteOrigin()` only and makes no API call.
- Sitemap, at the 5000-entry cut: the API orders entries by `lastmod` descending across kinds before cutting, so the newest content survives. The home page and the fixed pages come first and always stay.
- `tests/sitemap.rs` adds `submitted_items_are_left_out`, `albums_are_listed` and `unpublished_items_are_left_out`.

- [ ] **Step 1: Write the failing tests** named above, plus:
  - `clip keeps a word ending at 159`;
  - `textFromHtml joins inline tags`;
  - `searchQuery trims after cutting`;
  - `og image has alt`;
  - `rss has atom self link`;
  - `robots needs no api`.
- [ ] **Step 2: Run** `cd apps/web && bun run test`, then `cargo test -p pranata --test sitemap` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check`, then `just e2e` → PASS (`public-seo.spec.ts` included).
- [ ] **Step 5: Commit** one commit for the API sitemap (`fix(api): keep the newest entries when the sitemap is cut`), and one per web output (`fix(web): …`).

### Task 10: The public map

**Decisions:** D-57, D-09, D-08

**Files:**
- Modify: `apps/api/src/http/map.rs`, `apps/api/src/village/map.rs`, `apps/api/tests/village_map.rs`.
- Modify: `apps/web/src/components/site/lazy-village-map.tsx`, `apps/web/src/components/village-map.tsx`, `apps/web/src/lib/landmark-labels.ts`, `apps/web/src/routes/_site/{kontak,wilayah}.tsx`, `apps/web/e2e/public-village.spec.ts`.
- Create: `apps/web/src/lib/site/coordinates.ts`, with `coordinates` moved there from `lazy-village-map.tsx`.

**Interfaces:**
- `GET /api/public/village/map?boundary=false`: the same answer with `boundary: null`. Without the parameter, or with any other value, the boundary is included, as today. This is an additive contract change, so 0.6.x ignores it. Run `just gen`. The `/`, `/kontak` and `/wilayah` loaders pass `{ boundary: "false" }`; the interactive map fetches the boundary in the browser.
- `LazyVillageMap`:
  - while the map chunk loads, its container has `aria-busy="true"`;
  - on a load failure it shows "Peta gagal dimuat." and a `Coba lagi` button (from `components/ui`), and, when a tap asked for the map, moves focus to that message;
  - its live region (`role="status"`) is rendered empty from the first paint and filled later, so screen readers announce the change.
- The boundary stroke uses the computed `--primary` colour, as the markers do; `#006d4b` is only the fallback.
- An unknown Landmark category renders `Lainnya`: `landmarkLabel(category: string): string` falls back to `CATEGORY_LABELS.other`.

- [ ] **Step 1: Write the failing tests:**
  - `village_map.rs`: `public_map_without_boundary`;
  - `landmark-labels.test.ts` (new): `unknown category reads Lainnya`;
  - `public-village.spec.ts`: `map load failure offers a retry` (block the map chunk with `page.route`, assert the message has focus and the button is the next tab stop, unblock, click → the map renders) and, in `ssr-smoke.test.ts`, `/, /kontak and /wilayah ask for the map with boundary=false only`.
- [ ] **Step 2: Run** the tests → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check`, then `just e2e` → PASS.
- [ ] **Step 5: Commit** in four commits:
  - `feat(api): let the public map leave out the boundary`;
  - `fix(web): skip the boundary on the contact and region pages`;
  - `fix(web): give the lazy map a busy state and a retry`;
  - `fix(web): colour the boundary with the village colour and name unknown landmarks`.

### Task 11: Public chrome, image variants and helper tidy-ups

**Decisions:** D-09, D-08, D-06

**Files:**
- Modify: `apps/web/src/components/site/{menu,a11y-launcher,a11y-panel,header,media-image}.tsx`, `apps/web/src/lib/media.ts` (+ test), `apps/web/src/lib/site/{seo,structured-data}.ts`, `apps/web/src/lib/content-labels.ts`, `apps/web/src/routes/_site/{profil,berita/index,agenda/index,galeri/index,dokumen,pengumuman/index}.tsx`.
- e2e: `apps/web/e2e/{public-site,public-news}.spec.ts`.

**Interfaces:**
- **Escape.** One `keydown` listener on `document`, owned by the site layout, closes whichever of the drawer and the a11y panel is open, the last opened first. The per-component listeners go away.
- **Drawer.** The drawer's `top` is recomputed on `resize` and `orientationchange`, not only when it opens.
- **Image variants.** `pickVariant(variants, target)` in `lib/media.ts` is the one chooser: the smallest variant at least as wide, else the widest. `seo.ts`, `structured-data.ts` and `media-image.tsx` call it (four copies become one).
- **Helpers.**
  - `lib/site/filters.ts` holds the category-chip and year-option helpers that the list routes repeat. Name them after what the current copies do; the copies go away.
  - `profil.tsx` finds its menu group by `PageMenu` value (`profile`, or whatever the generated enum names it), not by the label "Profil".
- **e2e.**
  - The a11y persistence test blocks module scripts (`page.route("**/*.js", r => r.abort())` after the first load), reloads, and asserts the saved settings are applied. That proves the pre-paint script, not hydration, applied them.
  - `the lightbox opens a new tab on modifier click` (Ctrl or Meta click on a gallery photo leaves the page in place).
  - The lightbox-chunk test asserts the one chunk whose name contains `lightbox`, not any new script.

- [ ] **Step 1: Write the failing tests:** `media.test.ts` `pickVariant picks the smallest variant at least as wide`, and the e2e tests above. For the Escape and drawer behaviour, write an e2e at 390 px: open the panel, open the drawer, press Escape twice, and assert each closes in turn; then rotate the viewport and assert the drawer's top equals the header's bottom.
- [ ] **Step 2: Run** them → FAIL.
- [ ] **Step 3: Implement.** The public entry chunk must not grow: compare `bun run size` before and after, and paste both into the PR.
- [ ] **Step 4: Run** `just check`, then `just e2e` → PASS.
- [ ] **Step 5: Commit** one commit per item (`fix(web): …` for behaviour, `refactor(web): …` for tidy-ups, `test(web): …` for test-only changes).

### Task 12: Admin accessibility, album uploads and UI tidy-ups

**Decisions:** D-09, D-38, D-16, D-23

**Files:**
- Modify: `apps/web/src/admin/content/{album-photos,photo-batch-upload,content-list,publication-bar}.tsx`, `apps/web/src/lib/attach-queue.ts` (+ test), `apps/web/src/components/ui/{separator,field}.tsx`.
- e2e: `apps/web/e2e/website.spec.ts`, `apps/web/e2e/content.spec.ts`.

**Interfaces:**
- **Album uploads.**
  - A photo retried after a failed attach takes its place by pick order, not by readiness: a retried photo is placed next to its batch neighbours by the pick index, which a retry keeps.
  - When the admin leaves the album screen mid-batch, the remaining attaches still finish. The pick-order reorder then runs once all attaches settle, from the queue, not from the unmounted screen.
  - If that cannot be done without a mounted screen, the screen instead warns before leaving while a batch is running ("Unggahan belum selesai. Tinggalkan halaman?"). Record which one was built.
- **`ContentListScreen`** reads `?tab=` on every navigation (from the route's search), not only at mount.
- **`separator.tsx` and `field.tsx`** use the `data-orientation=horizontal|vertical` attributes Base UI sets, instead of the never-matching `data-horizontal`/`data-vertical`. Check the current Base UI docs for the attribute name before changing it.
- **Accessibility sweep (e2e, axe zero violations):**
  - each `/admin/situs/{berita,pengumuman,agenda,halaman,galeri}/baru`;
  - the read-only editor (a Published post opened by a Contributor);
  - the 390 px publication bar's menu, opened.

- [ ] **Step 1: Write the failing tests:**
  - `attach-queue.test.ts`: `a retried photo keeps its pick position`;
  - `website.spec.ts`: `album keeps pick order after a failed attach`, `the new-item screens have no axe violations`, `the read-only editor has no axe violations`;
  - `content.spec.ts`: `the publication bar menu on a phone works and has no axe violations`, `switching tabs by link updates the list`.
- [ ] **Step 2: Run** `cd apps/web && bun run test`, then `just e2e` → FAIL where a defect exists. Record which ones passed at once.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check`, then `just e2e` → PASS.
- [ ] **Step 5: Commit** one commit per item.

### Task 13: Seed and public e2e independence

**Decisions:** D-40, D-56, D-07

**Files:**
- Modify: `apps/web/e2e/seed/run.ts`, `apps/web/e2e/seed/site-seed.ts`, `infra/dev/stack.sh`, `apps/web/seed/demo/content.ts`, `apps/web/e2e/public-news.spec.ts`, `apps/web/e2e/demo-seed.spec.ts`, the refusal spec that uses the fixed username `tautan`, the k6 scenario under `load/`.

**Interfaces:**
- `alreadySeeded` is true only when the first seeded News Post is public and `site-seed.json` exists. `stack.sh up` deletes a stale `site-seed.json` before seeding a fresh pod.
- The demo seed's dates and fiscal years are relative to the day it runs: this year and last year for APBDes and Indeks Desa, and Events around today. Fixed years go away, so the seed does not go stale.
- `public-news.spec.ts` reads the published total from the API, or from the seed's record, instead of assuming at most 18 posts.
- The refusal spec's username gets a per-run suffix (`tautan-${Date.now().toString(36)}`), so a CI retry does not collide.
- The k6 image picker reads `srcset` and requests the variant a 390 px screen would pick.
- `public-news.spec.ts`'s 3 s `waitForTimeout` (the hydration-reload check) becomes an assertion: no second `document` request within that window (`page.waitForEvent("request", …)` raced against a 3 s timer, expecting the timer).

- [ ] **Step 1: Change** the seed and `stack.sh` first, then seed a pod that has a stale `site-seed.json` → the record is replaced.
- [ ] **Step 2: Change** the specs and the k6 picker. Run `just e2e`, `just seed-check` and `just load` → PASS.
- [ ] **Step 3: Commit** one commit per item (`test(web): …`, `fix(web): …` for the seed, `fix(infra): …` for `stack.sh`).

### Task 14: Admin e2e specs stand on their own

**Decisions:** D-40, D-09

The admin specs run as serial stories: a retry starts mid-story, and one test's leftovers break the next. Each test should arrange its own data through the API.

**Files:**
- Modify: `apps/web/e2e/access.spec.ts`, `apps/web/e2e/village.spec.ts`, `apps/web/e2e/content.spec.ts`, `apps/web/e2e/website.spec.ts`, `apps/web/e2e/admin-profile.spec.ts`.
- Create: `apps/web/e2e/helpers/arrange.ts`.

**Interfaces:**
- `e2e/helpers/arrange.ts` exports API-level setup built on Playwright's `APIRequestContext`:
  - `aSignedInUser(…)` and `aRole(…)`: a fresh User of a fresh Role with the named Permissions;
  - `aPosition()`, `anOfficial()`, `aHamlet()`, `aNewsPost(state)`, `anAlbum()`, and the like.

  Each names its objects with a per-test suffix (`testInfo.testId` shortened), so tests never share an object they change. Only add the helpers the specs need.
- Sign-in budget. All specs share one client IP against the per-IP burst of 20 sign-ins. API arranges use cached administrator sessions, one per admin spec (`storageState` written by a setup project). Only tests whose subject is signing in sign in through the UI.
- Serial mode stays only in `setup.spec.ts` (the wizard is a story on an empty Installation) and `demo-seed.spec.ts`, both with `retries: 0` and a comment saying why. The other admin specs drop `test.describe.configure({ mode: "serial" })`.
- Fixed waits go away:
  - `access.spec.ts`'s two 500 ms waits become assertions that no toast and no dialog appear (`expect(…).toHaveCount(0)` after the next settled network idle);
  - `admin-profile.spec.ts`'s two 1500 ms waits use `expect.poll` on the local draft, or on the autosave request count.
- `moveUp`: the reorder helper waits for the response of its own reorder route (method and path), not for any write.

- [ ] **Step 1: Convert one spec at a time,** in this order: `access`, `village`, `content`, `website`, `admin-profile`. After each, run that spec alone with `--repeat-each=3` and then in a full `just e2e` → PASS. Commit per spec: `test(web): make the <name> specs independent`.
- [ ] **Step 2: Run** `just e2e` three times in a row, then with `--workers=2` once → PASS every time. Paste the timings into the PR.

### Task 15: Trace and web build tooling

**Decisions:** D-42, D-41, D-43

**Files:**
- Modify: `tools/trace/trace.ts`, `tools/trace/trace.test.ts`, `apps/web/package.json`, `justfile`, `biome.json`, `apps/web/tsconfig.json` (or a new `apps/web/tsconfig.scripts.json`), `apps/web/src/server/admin-shell.test.ts`.

**Interfaces:**
- Trace fences follow CommonMark:
  - an opening fence may be indented up to three spaces and is three or more backticks or tildes;
  - the closing fence uses the same character, at least as long, and has no info string;
  - an unclosed fence runs to the end of the file, and the report then names that file and line as a warning on stderr.
- The magic `line.slice(14)` becomes a named prefix constant.
- Tests:
  - `unclosed fence warns and swallows the rest`;
  - `tildes inside a backtick fence do not close it`;
  - `four-backtick fence holds a three-backtick block`;
  - `Task 10 is not read as Task 1`;
  - `a roadmap row inside a fence is not a roadmap row`.
- `apps/web` `test` no longer builds twice in `check-web`: `just check-web` builds once and runs the test script with a flag (or a second script, `test:built`) that skips the build.
- `scripts/*.ts` (`dev.ts`, `place-admin-assets.ts`) are type-checked by `bun run typecheck`.
- `place-admin-assets.ts` gets a test: it copies `dist/admin/admin-app/**` to `dist/client/admin-app/**`, and fails when the source is missing.
- The admin Biome override and the D-38 rule get a lint fixture test: a file that breaks each, and the expected lint error.
- `admin-shell.test.ts` covers `/masuk/` and `/akses/` (trailing slash) as admin paths (it already did).
- The `justfile` `playwright-install` comment sits above its own recipe.

- [ ] **Step 1: Write the failing tests,** then implement each item. Run `bun test tools/trace`, `just check-trace-strict`, `just lint` and `just check-web` → PASS.
- [ ] **Step 2: Commit** one commit per item (`fix(tools): …`, `build(web): …`, `test(web): …`).

### Task 16: CI and release tooling minors

**Decisions:** D-43, D-45, D-46, D-50

**Files:**
- Modify: `.github/workflows/ci.yml`, `justfile`, `tools/ci/publish-images.test.sh`, `tools/ci/check-split-version.sh` (+ test), `tools/ci/previous-release.sh` (+ test), `infra/dev/stack.sh`.

**Interfaces:**
- `publish-images.test.sh` refuses to run unless `podman info --format '{{.Store.GraphRoot}}'` is the temporary graph root it set, because a remote podman ignores `CONTAINERS_STORAGE_CONF`.
- `ci.yml`: `test-publish-images` runs after `images-save`.
- `check-split-version.sh` also checks before the tag `v<split>` exists: on a release PR whose version equals `pranata_split_migrate_since`, `MigrationConfig` must be present in the tree.
- `just compat` runs the cheap guards (`check-split-version`, the previous-release lookup) before building images, and installs Playwright browsers only once (drop the duplicate install between the recipe and the job).
- `previous-release.sh`:
  - when ghcr answers 401 or 403, it prints `<registry>/pranata-<name> is private or missing; this lookup is anonymous, so the package must be public`;
  - when the N image is missing, `assert_runs_release` fails with a message, instead of passing on an empty own-ID.
- The image-identity failure path in the compat swap is run once end to end: a test feeds a wrong image ID and expects the named failure.
- `check-split-version.sh`: when `config.rs` is not at its path, it says so, instead of claiming the release was cut without the split step.
- `check-workflows.sh` no longer flags `;&|<>` inside a `#` comment.

- [ ] **Step 1: Write the failing tests** in `check-split-version.test.sh`, `previous-release.test.sh` and add a case for a comment line to the `check-workflows` self-test. Run `just test-ci-scripts` → FAIL.
- [ ] **Step 2: Implement.** Run `just test-ci-scripts`, `just lint`, `just compat` → PASS. Push and check that CI is green.
- [ ] **Step 3: Commit** one commit per item (`ci: …`, `fix(tools): …`, `fix(api): …`).

### Task 17: Infra minors

**Decisions:** D-49, D-50, D-51, D-36

**Files:**
- Modify: `infra/deploy.yml`, `infra/rollback.yml`, `infra/roles/pranata/tasks/{switch_release,ssh,base}.yml`, `infra/roles/pranata/templates/Caddyfile.j2`, `infra/test/run.sh`, `infra/test/retention.py`, `infra/check.sh`, `infra/roles/pranata/tasks/firewall.yml` or the ruleset checker that holds `harmless()`.

**Interfaces:**
- The variable lookups of a deploy (`release_checks.yml`) use `default=''`, so a missing variable reaches the play's own `fail_msg`.
- Rescue path: restoring `.pranata-version` in the rescue block is its own task with `ignore_errors: false` and a distinct failure message (`could not restore .pranata-version after a failed switch`), so it cannot mask `pranata_switch_failed`.
- `run.sh`:
  - the refusal test restores `.kept` before its assertion is judged, so a failed assertion still restores it;
  - `expect_sign_in` prints the actual output when it is not `1`;
  - the postgres image comes from `defaults/main.yml` through a small `yq`-free reader shared with the backup-keep parsing: one function `default_of <key>` that uses `python3 -I -c` with `yaml.safe_load`, replacing both `sed` readers;
  - the secret-rotation test also asserts that the Podman secret's `UpdatedAt` changed.
- Caddy: the port-80 redirect also strips `Server` (`header -Server` in that site block). The infra test asserts there is no `Server: Caddy` on port 80.
- The IPv6 override is compared as a normalised address (`ipaddress.ip_address`), not as a plain string.
- `pranata_in_container` is asserted in `check.sh`'s container case.
- `ssh.yml` reads the home directory with `ansible.builtin.getent` and `register:`, then uses `pranata_getent.ansible_facts.getent_passwd`, instead of the injected `getent_passwd` fact that ansible-core 2.24 deprecates.
- `harmless()` in the ruleset checker handles a dict `right` (a set or a map) without a `TypeError`.
- `retention.py`: test the count 0 case (`keep_monthly: 0` keeps no monthly snapshot). The restic wrong-password test (`run.sh`) deletes its password file on both outcomes.
- Two tests that R1-E left as "rendered only":
  - `in-place upgrade of a pre-split Installation`: provision with `pranata_version` below the split, then deploy the current version, and assert the migrate unit and both env files;
  - `rollback below the split through the role`: deploy the current version, run `just rollback`, and assert that the old `api.env` shape is back and the API is healthy.

  Both go in `infra/test/run.sh`, in a second container of their own.

- [ ] **Step 1: Write the failing assertions** in `run.sh`, `check.sh` and `retention.py`. Run `just check-infra` → FAIL where expected.
- [ ] **Step 2: Implement.** Run `just check-infra` and `just infra-test` → PASS. The village network can be very slow; if `infra-test` stalls on downloads, record it and re-run when the network recovers, before the PR is merged.
- [ ] **Step 3: Commit** one commit per item (`fix(infra): …`, `test(infra): …`).

### Task 18: Docs: release checklist, guide fixes and dataset check

**Decisions:** D-54, D-46, D-51, D-02, D-55

**Files:**
- Modify: `docs/release.md`, `infra/README.md`, `infra/inventory.example.yml`, `apps/api/data/SOURCE.md`, `docs/superpowers/plans/2026-11-24-r0-walking-skeleton.md`.

**Interfaces:**
- `docs/release.md`, R1 checklist step 3: provision staging from the new release's checkout, with `pranata_version` set to the previous release (so staging starts on N-1), then run `just seed demo` from the same new checkout. The release that is being tested owns the seed recipe. Link R0 Task 18 and the R0 exit checklist from item 3.
- `infra/README.md`:
  - the restore pipe runs under `set -o pipefail`;
  - the restore rehearsal ends with `restic check` on the copied repository;
  - the image-cleanup advice is `podman image prune -f` (dangling only), with a warning that `--all` deletes the previous release's image, so `just rollback` must download it again;
  - `just create-admin` asks for the vault password, with the reason;
  - a private ghcr package answers 401 or 403, and what to do about it;
  - the Esri attribution note matches Task 1.
- `infra/inventory.example.yml`: `pranata_version` gets a placeholder (`"X.Y.Z"`) and the comment "the release to run; see the GitHub releases page", instead of a version that goes stale.
- `SOURCE.md`: try once more to read the national totals from the Kepmendagri No. 300.2.2-2430 Tahun 2025 attachment, or from the data.go.id recap.
  - If one can be read, record the figures, the source URL and the date. When they match 75,266 desa and 8,496 kelurahan, say they are confirmed. When they differ, stop and report to the maintainer, because the dataset would need to be rebuilt.
  - If neither can be read, record the attempt and the date, and keep the secondary-source note.
- The R0 plan gains a section "Watch items for R2" after the R1-F carry-over, with the three watch items from this plan's "Carry-over this plan adds", and what execution added. The plan PR has already added the "Picked up by the R1-F plan" line and the new roadmap row.

- [ ] **Step 1: Make the edits.** Run `just check` (it includes the docs checks and `check-village-data`) → PASS.
- [ ] **Step 2: Commit** one commit per file group (`docs(release): …`, `docs(infra): …`, `docs(api): …`, `docs(plan): …`).

---

## Carry-over picked up

From the R0 plan's "Carry-over to the Hardening plan (R1-F)" and the R1-E SDD ledger. The ledger's lines are copied here, so it can be deleted once this plan is on `main`.

| Item (source) | Task |
|---|---|
| A job that exhausts its retries leaves the raw upload on disk (R0) | 4 |
| Password-free Sudo checks the signature counter against the copy taken at start (R1-A) | Accepted limit, documented in `auth/passkey.rs`; no change |
| Untested lock-order and passkey paths (R1-A) | 6 |
| Region dataset counts against the official annex (R1-B) | 18 |
| R1-A tidy-ups: grants in four places, `lock_active_user`, auth/passkeys cycle, audit queries (R1-A) | 6 |
| R1-B tidy-ups: User–Official helpers, `government::current()`/`held_titles()` (R1-B) | 7 |
| e2e independence, fixed waits, flaky admin specs (R1-C) | 14 |
| Orphan sweep scheduling (R1-C) | 4 |
| Failed post-commit PDF withdrawal; tests for a failed publish commit and a concurrent publish and withdrawal (R1-C) | 4 (retried as a job instead of an alert) |
| Search typo arm prevents index use (R1-C); first search after the seed took 5 s (R1-E ledger) | 2 |
| Colour management compares colorants only (R1-C) | 5 |
| SIGSEGV in `tests/rich_text.rs` (R1-C) | 5 (node limit tested through a small limit) |
| Accessibility sweep: `/admin/situs/*/baru`, read-only editor, 390 px publication bar (R1-C) | 12 |
| Album uploads: retry position, leaving mid-batch (R1-C) | 12 |
| R1-C tidy-ups: ordered lists, `slug::change`, `?tab=`, `data-horizontal`, Contact Category type, deeper audit assertions (R1-C) | 7, 12 |
| `/sitemap.xml` and `/rss.xml` not in the HTML cache (R1-D) | Not done: the condition ("if crawler traffic shows up in monitoring") has not happened; stays a watch item for R2 |
| `/apbdes?tahun=<odd year>` answers 500; give `route-errors` a stable source (R1-D) | 3 |
| Home official cards lack Pj./Plt. (R1-D) | 3 |
| Bun srvx `FileHandle closed during garbage collection` crash (R1-D) | Not done: not seen since; the e2e job now keeps the pod's logs (R1-E Task 3), so a recurrence is captured; investigate then |
| Public-site hardening: LazyVillageMap, a11y pre-paint e2e, Escape, drawer top, STALE cache-control, AbortError, HEAD, `siteOrigin()`, boundary on `/kontak` and `/wilayah`, unknown categories, boundary stroke, React keys (R1-D) | 10, 11, 11, 11, 8, 8, 8, 8, 10, 10, 10, 3 |
| Public-site tidy-ups: image pickers, category and year helpers, `coordinates`, profil menu label, content-labels import, `searchQuery`, sitemap cut order, RSS self link, `robots.txt`, `clip`, `textFromHtml`, `og:image:alt` (R1-D) | 11, 11, 10, 11, 11, 9, 9, 9, 9, 9, 9, 9 |
| Public-site test gaps: handler follower and purge, sitemap cases, Pj./Plt. seed, lightbox modifier-click and chunk, ≤18 posts, `alreadySeeded`, `moveUp`, k6 `srcset` (R1-D) | 8, 9, 3, 11, 11, 13, 13, 14, 13 |
| "Kab. Kabupaten" in the header (R1-E ledger) | 1 |
| Esri credit Maxar → Vantor (R1-E ledger) | 1 |
| Duplicate React key when documents share a file (R1-E ledger) | 3 |
| `docs/release.md` checklist step 3 runs the stub seed recipe (R1-E final review, parked) | 18 |
| Trace: indented and four-backtick fences, info-string close, unclosed fence, missing tests, `slice(14)` (R1-E Task 1) | 15 |
| `test` script builds twice in check-web; no checks for `place-admin-assets.ts` or the admin Biome override; `/masuk/` trailing slash; `scripts/*.ts` not type-checked (R1-E Task 2) | 15 |
| Intermediate commit breaks /admin; `bun.lock` re-hoist inside a refactor commit; stale Task 2 plan text (R1-E Task 2) | Not done: history; nothing to change on `main` |
| `playwright-install` comment misplaced; check-workflows flags comments (R1-E Task 3) | 15, 16 |
| check-workflows is line-based, no yq (R1-E Task 3) | Accepted: the workflows are kept simple on purpose (D-43) |
| `publish-images.test.sh` graph-root guard; `test-publish-images` before `images-save` (R1-E Task 4) | 16 |
| `finish_registration` doc; no 2 MB → 413 test; throttle strings; passkeys test leftovers; `login_failures_username_at_idx` (R1-E Task 5) | 6 |
| `deploy.yml` lookup default; `expect_sign_in` message; postgres image via sed; rotation test; pre-split in-place upgrade; rollback below the split through the role (R1-E Task 6) | 17 |
| Rescue `.pranata-version` restore unguarded; refusal test `.kept` restore (R1-E Task 7) | 17 |
| Port-80 `Server: Caddy`; IPv6 override as a string; `pranata_in_container` not asserted; deprecated `getent_passwd` (R1-E Task 8) | 17 |
| `harmless()` TypeError on a dict (R1-E Task 8) | 17 |
| Builder stages re-run each build (R1-E Task 8, pre-existing) | Not done: build speed only, no defect; revisit if CI time becomes a problem |
| `pranata_backup_keep` sed parsing; `retention.py` count 0; restic password file (R1-E Task 9) | 17 |
| Duplicate Playwright install in compat; ghcr pull assumes public packages; `assert_runs_release` empty own-ID; image-check failure path not run (R1-E Task 10) | 16 |
| Refusal spec's fixed username `tautan`; fixed seed years (R1-E Task 11) | 13 |
| Restore pipe without pipefail; rehearsal not verified by `restic check`; example inventory version goes stale; `podman image prune --all` advice (R1-E Task 12) | 18 |
| R0 Task 18 and the exit checklist not linked (R1-E Task 13) | 18 |
| Fix wave: `check-split-version` only after the tag; `config.rs` rename message; compat builds before the cheap guard; private ghcr 401 hint; create-admin needs the vault password (R1-E final review, parked) | 16, 16, 16, 16 and 18, 18 |
| `cz-shortcut-listen` hydration warning (R1-E ledger) | Not a bug: the ColorZilla browser extension adds it |

## Carry-over this plan adds

The same PR as this plan changes the R0 plan's roadmap row for R1-F to read:

`| R1-F Hardening | The R1-A to R1-E follow-ups: domain and UI fixes, tidy-ups, untested paths, e2e independence, public-site hardening, and the R1-E tooling, infra and docs minors | D-02, D-06, D-07, D-08, D-09, D-11, D-12, D-14, D-15, D-16, D-17, D-18, D-19, D-21, D-23, D-24, D-25, D-28, D-31, D-33, D-34, D-35, D-36, D-38, D-39, D-40, D-41, D-42, D-43, D-45, D-46, D-49, D-50, D-51, D-54, D-55, D-56, D-57, D-58 |`

It also adds, under "Carry-over to the Hardening plan (R1-F)", the line `- Picked up by the R1-F plan (docs/superpowers/plans/2026-12-19-r1-f-hardening.md, see its mapping table); the R1-E ledger's deferred minors are in the same table.`

R2 watch items, which are not R1 work:
- caching `/sitemap.xml` and `/rss.xml` if crawlers show up in monitoring;
- the Bun srvx crash if it recurs;
- builder-stage caching if CI time grows.

Task 18 records them in the R0 plan under a new heading, "Watch items for R2".

## Calls made in this plan

The spec leaves these open. Correct them before execution if they are wrong.

- **R1-F also takes the R1-E ledger's deferred minors** (tooling, infra, docs), not only the R0 plan's R1-F list. Otherwise they would stay only in a git-ignored ledger. So the roadmap row's scope widens.
- **The app pool runs without JIT,** and the search typo arm uses `%>`. The predicate was the cost; `jit` is already off by default in PostgreSQL 19, and the pin is a guard.
- **A failed PDF withdrawal is retried as a job instead of raising an alert.** Pranata has no in-app alerting; monitoring is push-based pings and an uptime check (spec section 9). A retry closes the window in minutes, and an `error` log remains when even the enqueue fails.
- **The raw upload of a failed image is deleted by the sweep,** not by the job's last failure. One place deletes files, and it already handles shared bytes and the grace period.
- **List keys:** repeats get a `~n` suffix through `keyed`. The public schemas get no new `id` fields, so there is no contract change for a rendering concern.
- **The in-layout error check moves to the SSR smoke test,** because a fixed APBDes year no longer fails, and there is no other natural failing loader. That block loses its axe check: no e2e path makes a public loader fail on its own once the APBDes bug is fixed. The SSR test still pins its structure (one main, one header, the skip link and the menu), which is what axe found wrong before. If a later route gains a natural loader failure, move the axe check back to e2e.
- **`login_failures_username_at_idx` is dropped in R1** only if 0.6.0's queries all filter by `kind` (Task 6 checks this first).
- **The admin e2e specs become independent,** with an API-level arrange helper and cached admin sessions. Only `setup.spec.ts` and `demo-seed.spec.ts` stay serial, with no retries.
- **Tasks 1–3 go first** so that release 0.6.1 (#130) ships them.
