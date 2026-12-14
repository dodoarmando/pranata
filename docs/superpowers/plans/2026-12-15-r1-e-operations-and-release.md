# R1-E Operations and Release Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Pranata releasable as R1. A release is published only from images CI has tested. Rolling back one release is proven by a CI test. One command moves one Installation or all of them, and another moves one back. An Installation runs with least-privilege database access, hardened units and a retention-tested backup. The demo seed fills an empty Installation. A stranger can follow the install guide, and the R1 release has a checklist that ends with strict decision traceability. Before R2 adds admin screens, the admin also moves out of the public entry chunk into its own single-page app.

**Architecture:** Most of the work is in `infra/`, `tools/`, `.github/workflows/` and the `justfile`. There are two app changes. First, `apps/web` gains a second Rsbuild build: the admin, `/masuk` and `/akses` become a client-only TanStack Router app, and the Start server serves its HTML shell with a nonce, so admin routes no longer add to the public entry chunk. Second, `apps/api` gets small hardening fixes: request IDs, body limits, a separate Sudo failure counter and a passkey race. The demo seed is TypeScript and runs from the operator's machine against an Installation's admin API. It shares its client with the e2e site seed.

**Tech Stack:** As R0 to R1-D (spec section 8). One new dev dependency: `@tanstack/router-plugin` (Rspack plugin for the admin app's file routes). Check its latest stable version on npm, and match the `@tanstack/react-router` minor already in `bun.lock` (Renovate groups `@tanstack/*`). Rsbuild's `security.nonce` puts the nonce placeholder on the admin shell's script tags (checked in the Rsbuild docs). Podman secrets (`Secret=` in Quadlet) carry the Postgres superuser password.

**Spec:** `docs/superpowers/specs/2026-11-24-pranata-r1-cms-design.md` (D-01, D-08, D-10, D-11, D-13, D-15, D-16, D-30, D-31, D-34, D-36, D-37, D-38, D-40 to D-56, D-58 to D-60). Also read the R0 plan's roadmap row for R1-E and its "Carry-over to the Operations and release plan (R1-E)" section. This plan takes the operations, release, security and CI part of that section, and moves the rest to a new R1-F plan (see "Carry-over picked up" and "Carry-over this plan adds" at the end). Read `infra/README.md`, ADR 0009 and `docs/release.md` before the infra tasks.

## Global Constraints

- Every earlier global constraint still holds:
  - atomic Conventional Commits with a DCO sign-off (`git commit -s`) and the session's trailers;
  - allowed scopes are `api, web, infra, ci, tools, deps, adr, spec, plan, release`;
  - every task has a `**Decisions:**` line;
  - never commit `.prototype/`;
  - no village data in code (D-02), except under the paths `tools/no-village-data.sh` allows; Task 11 adds `apps/web/seed/demo/` to them;
  - no raw form controls outside `components/ui` (D-38);
  - use SQLx compile-time macros with committed `.sqlx/` (D-39);
  - after a contract change, run `just gen` and commit the result.
- One task is one PR, branched from `main`. Run the full `just check` before pushing. Infra tasks also run `just check-infra` and `just infra-test`.
- **Rollback one release (D-50).** Every migration in this plan follows expand/contract. A new column is nullable or has a default the previous release's inserts can live with. Release N-1 must keep running on N's schema and with N's configuration files. When a configuration change would break N-1, the template keeps the old value for releases below `pranata_split_migrate_since` (Task 6). Rollback is supported one release back. Going further back means restoring a backup (Task 12 documents this).
- **CI calls only `just` recipes (D-43).** From Task 3 on, a `run:` step in `.github/workflows/*.yml` is a single line `just <recipe> [args]`, and `just lint` checks this. Job-level `env:` and `with:` are allowed.
- **CI holds no SSH key and deploys nothing (D-60).** The release workflow publishes images only.
- **Secrets never go into the repository, a command line (argv) or the chat.** They live in the operator's ansible-vault file, in `0600` env files owned by `pranata`, or in Podman secrets.
- Infra copy (task names, failure messages, README) is English. Admin and public copy is Indonesian.
- The R1 release itself (Task 13) waits for a staging VPS, a domain and an S3-compatible bucket. Tasks 1–12 must not depend on them.

## Review Focus

1. **A rollback lands on a release with an older code base after a migration.** Release N-1 starts on N's schema and N's env files. It serves the seeded home page and a News Post. Its admin signs in, saves a new News Post and publishes it, and the post appears on the public site. Test `previous release runs on the new schema` in `apps/web/e2e/compat.spec.ts` (Task 10), with the per-version `api.env` asserted in `infra/check.sh` (Task 6).
2. **`just deploy all` when one village's VPS is unreachable or fails its health check.** The run stops at that host and names it. The hosts before it stay on the new version, and the hosts after it are not touched. Tests `deploy all stops at an unreachable host` and `deploy all leaves later hosts alone` in `infra/test/run.sh` (Task 7).
3. **A staff member reloads a deep admin address, or follows an old `/masuk?ke=…` link, after the admin split.** The server answers 200 with the admin shell, `cache-control: no-store`, a fresh nonce on every script, and the same CSP as before. The shell never enters the public HTML cache. An unknown `/admin/…` address shows the admin's own 404, not the public one. Tests `admin deep link reloads into the app`, `admin shell is never cached`, and `unknown admin address shows the admin 404` in `e2e/admin-shell.spec.ts` (Task 2).
4. **The demo seed is run against a real village's Installation by mistake, or a second time.** It signs in, sees that a Village exists, and exits with status 3 before writing anything. The Audit Log length stays the same. Test `demo seed refuses an Installation with a Village` in `e2e/demo-seed.spec.ts` (Task 11).
5. **Someone types wrong passwords against an Administrator's username.** Signing in locks after 10 failures, but the signed-in Administrator can still pass Sudo. Ten wrong Sudo passwords lock only Sudo, not signing in. Tests `sign_in_failures_do_not_lock_sudo` and `sudo_failures_do_not_lock_sign_in` in `apps/api/tests/sudo.rs` (Task 5).

---

## File structure (end of R1-E)

New and changed files only.

```
tools/trace/trace.ts, trace.test.ts                 fences, colon-less tasks, 4-digit ids   (Task 1)
apps/web/
  rsbuild.admin.config.ts                           admin SPA build → dist/admin            (Task 2)
  tsconfig.json, tsconfig.admin.json                one Register per router                 (Task 2)
  src/admin-app/{main.tsx,index.html,router.tsx}    admin entry, router, shell template     (Task 2)
  src/admin-routes/                                 moved from src/routes/admin, masuk, akses (Task 2)
  src/admin-routeTree.gen.ts                        generated                               (Task 2)
  src/server/admin-shell.ts (+ test), handler.ts    serve the shell with a nonce            (Task 2)
  src/router.tsx                                    public only                             (Task 2)
  scripts/place-admin-assets.ts                     dist/admin/admin-app → dist/client       (Task 2)
  e2e/admin-shell.spec.ts                                                                    (Task 2)
  seed/client.ts                                    moved from e2e/seed/client.ts           (Task 11)
  seed/demo/{run.ts,content.ts,photos/,photos/SOURCES.md}                                   (Task 11)
  e2e/compat.spec.ts, e2e/demo-seed.spec.ts                                                 (Tasks 10, 11)
apps/api/
  build.rs                                          rerun when migrations change            (Task 10)
  src/http/request_id.rs, src/error.rs, src/auth/{throttle,sudo,passkey}.rs                 (Task 5)
  migrations/0033_login_failure_kind.sql                                                    (Task 5)
  src/config.rs, src/main.rs                        per-command configuration               (Task 6)
  Containerfile                                     numeric USER, EXPOSE, OCI labels        (Task 3)
apps/web/Containerfile                              admin shell, OCI labels                 (Tasks 2, 3)
infra/
  roles/pranata/templates/pranata-migrate.container, migrate.env.j2, pranata-db.network     (Task 6)
  roles/pranata/templates/{pranata-api,pranata-web,pranata-postgres,pranata-caddy}.container (Tasks 6, 8)
  roles/pranata/templates/{api.env.j2,Caddyfile.j2}                                         (Tasks 6, 8)
  roles/pranata/tasks/{app,podman,base,dns_check}.yml                                       (Tasks 6–8)
  roles/pranata/defaults/main.yml                                                           (Tasks 6–8)
  rollback.yml                                                                              (Task 7)
  test/run.sh, test/retention.py                                                            (Tasks 6–9)
  dev/stack.sh                                      migrate step, logs, swap                (Tasks 3, 6, 10)
  check.sh                                          api.env per release                     (Task 6)
  README.md                                                                                 (Tasks 5–9, 12)
docs/adr/0009-caddy-on-the-host-network.md          purge hook note                         (Task 12)
docs/adr/0010-admin-single-page-app.md                                                      (Task 2)
docs/release.md                                     N-1 rule, R1 checklist                  (Tasks 10, 13)
tools/ci/{check-workflows,check-images,publish-images,previous-release}.sh                  (Tasks 3, 4, 10)
tools/no-village-data.sh                                                                    (Task 11)
.github/workflows/{ci,release}.yml                                                          (Tasks 3, 4, 10)
justfile                                                                                    (Tasks 1–11)
```

---

### Task 1: Trace parser reads what a human reads

**Decisions:** D-42

**Files:** Modify `tools/trace/trace.ts`, `tools/trace/trace.test.ts`.

**Interfaces:**
- Produces: `check(specs, plans, strict)` keeps its signature and result type. These parsing rules change:
  - A heading `### Task N` with or without a colon (`### Task 3: Foo`, `### Task 3 Foo`, `### Task 3`) opens a task that needs a `**Decisions:**` line.
  - Lines inside a fenced block (a line starting with ```` ``` ```` or `~~~` opens it, the same marker closes it) are ignored: their headings, `**Decisions:**` lines and roadmap rows count for nothing.
  - An ID is `D-` followed by digits on word boundaries (`/\bD-\d+\b/g`), both in the spec definitions and in plans. `D-1234` is therefore read as `D-1234`, which no spec defines, so it is reported under `unknown`.

- [ ] **Step 1: Write the failing tests** in `trace.test.ts`:
  - `task heading without a colon still needs decisions`: a plan with `### Task 2 Foo` and no Decisions line → `tasksWithoutDecisions` equals `["Task 2 Foo"]`;
  - `headings inside a fence are not tasks`: a fenced `### Task 9: Example` → `tasksWithoutDecisions` is empty;
  - `decisions inside a fence are not citations`: a fenced `**Decisions:** D-01` is the only citation of D-01 → `missing` contains `D-01`;
  - `four-digit ids are not read as three-digit ones`: `**Decisions:** D-1234` with D-123 defined → `missing` contains `D-123`, and `unknown` contains `D-1234`.
- [ ] **Step 2: Run** `bun test tools/trace` → the four new tests FAIL.
- [ ] **Step 3: Implement** the three rules in `cite` and `defined`.
- [ ] **Step 4: Run** `bun test tools/trace`, `just check-trace` → PASS. Then run `just check-trace-strict`: it fails only on D-56 until this plan's PR lands, and passes after it. Paste the output into the PR.
- [ ] **Step 5: Commit** `fix(tools): read colon-less task headings and skip fenced blocks in trace`.

### Task 2: The admin becomes its own single-page app

**Decisions:** D-08, D-11, D-10, D-13, D-36, D-38, D-41

This is the maintainer's 2026-12-15 answer to the R1-D question about entry-chunk growth. Today every admin route stub sits in the public entry chunk, which is at 118.54 of 120 KB. R2 to R4 add many admin screens. So the admin, `/masuk` and `/akses` leave the TanStack Start route tree, and their growth stops touching the public entry chunk.

**Files:**
- Create: `apps/web/rsbuild.admin.config.ts`, `apps/web/tsconfig.admin.json`, `apps/web/src/admin-app/{main.tsx,router.tsx,index.html}`, `apps/web/src/admin-routes/__root.tsx`, `apps/web/src/server/admin-shell.ts` (+ `admin-shell.test.ts`), `apps/web/scripts/place-admin-assets.ts`, `apps/web/e2e/admin-shell.spec.ts`, `docs/adr/0010-admin-single-page-app.md`.
- Move (`git mv`, then fix imports): `src/routes/admin/**` → `src/admin-routes/admin/**`; `src/routes/masuk.tsx`, `src/routes/akses.tsx` → `src/admin-routes/`.
- Modify: `src/router.tsx` (drop the admin error switch; public routes only), `src/server/handler.ts`, `src/server/entry.ts`, `package.json` (scripts, dev dependency), `rsbuild.config.ts` (dev proxy), `tsconfig.json`, `biome.json` (import boundary), `Containerfile`, `justfile` (`dev`, `typecheck`), `.size-limit.cjs` (only the comment).

**Interfaces:**
- Admin build, from `rsbuild.admin.config.ts`:
  - entry `src/admin-app/main.tsx`; HTML template `src/admin-app/index.html` (title "Pengelola Situs", `lang="id"`);
  - `security.nonce` set to `NONCE_PLACEHOLDER` from `@/lib/nonce` (the value the public server already replaces);
  - `output.assetPrefix: "/admin-app/"`, `output.distPath.root: "dist/admin"`, and every asset kind under `admin-app/` (`js: "admin-app/js"`, `css: "admin-app/css"`, `font`, `image`, `media` the same way);
  - plugins: `pluginReact()` and `tanstackRouter({ target: "react", autoCodeSplitting: true, routesDirectory: "./src/admin-routes", generatedRouteTree: "./src/admin-routeTree.gen.ts" })` from `@tanstack/router-plugin/rspack`, under `tools.rspack.plugins`.
- `bun run build` = `rsbuild build && rsbuild build -c rsbuild.admin.config.ts && bun scripts/place-admin-assets.ts`. The last script copies `dist/admin/admin-app/` to `dist/client/admin-app/`, so srvx serves the assets as static files with the long cache. The HTML stays at `dist/admin/index.html`, outside the static root, so it is only ever served through the handler, with its CSP.
- `bun run dev` runs both dev servers: the public one on 3000, and the admin one on 3001 (`rsbuild dev -c rsbuild.admin.config.ts --port 3001`). The public dev server's `server.proxy` forwards `/admin`, `/masuk`, `/akses` and `/admin-app` to 3001, next to the existing `/api` proxy.
- `src/server/admin-shell.ts`:
  - `export function isAdminPath(pathname: string): boolean` is true for `/admin`, `/admin/…`, `/masuk` and `/akses`, with or without a trailing slash, and false for `/administrasi` or `/masukan`;
  - `export function createAdminShell(html: string): (nonce: string) => Response` answers 200 with `content-type: text/html; charset=utf-8`, `cache-control: no-store`, the `Content-Security-Policy` from `csp.ts` built for that nonce, and every `NONCE_PLACEHOLDER` replaced.
- `handler.ts`: an admin path is answered by the shell before any cache lookup, purge check or render. `entry.ts` reads `dist/admin/index.html` once at start, and fails at start if the file is missing.
- `src/admin-app/router.tsx`:
  - `export function getAdminRouter()` builds a router from `admin-routeTree.gen.ts` with `parseSearch`/`stringifySearch` from `@/lib/plain-search`, `defaultErrorComponent: AdminRouteError` and `defaultNotFoundComponent: AdminNotFound` (a new screen in `src/admin/not-found.tsx` with the copy "Halaman tidak ditemukan" and a link "Kembali ke dasbor" to `/admin`);
  - it declares `Register` for the admin router.
- `src/admin-routes/__root.tsx`: a plain root route with no document shell (`<Outlet />` only). The admin's `route.tsx` keeps its `beforeLoad` session check, redirects and `AppQueryProvider`. `ssr: false` is gone, because nothing renders admin pages on the server any more.
- Type checking: `tsconfig.json` excludes `src/admin`, `src/admin-routes`, `src/admin-app` and `src/admin-routeTree.gen.ts`. `tsconfig.admin.json` extends it, includes those paths plus the shared `src/components`, `src/lib`, `src/hooks` and `src/api`, and excludes `src/routes`, `src/router.tsx`, `src/routeTree.gen.ts` and `src/server`. `bun run typecheck` runs `tsc --noEmit && tsc --noEmit -p tsconfig.admin.json`.
- Links that cross between the apps are plain `<a href>` (document loads): public ↔ admin, and admin → a public preview. Admin code never imports from `src/routes/**`, and public code never imports from `src/admin*/**`. The Biome rule from R1-D gets the `src/admin-routes/**` and `src/admin-app/**` patterns added.
- Budget: the public entry chunk shrinks (no admin stubs, no admin error switch). The PR records the entry chunk and the largest per-route first load before and after.

- [ ] **Step 1: Spike the build.** Add the admin config with a stub `main.tsx`, run `bun run build`, and check that `dist/admin/index.html` carries the nonce placeholder on its script tags and that `dist/client/admin-app/` holds the assets. If the Start plugin and a second config cannot coexist (for example, one overwrites the other's `dist/`), stop and report before moving any route.
- [ ] **Step 2: Write the failing tests.**
  - `admin-shell.test.ts`:
    - `admin paths are recognised` (the true and false cases above);
    - `shell gets the nonce on every script and no-store`;
    - `shell carries the CSP for its nonce`.
  - `handler.test.ts`: `admin path skips the cache` (two requests to `/admin/situs`; the render function is never called, and the cache stays empty).
  - `e2e/admin-shell.spec.ts`:
    - `admin deep link reloads into the app` (sign in, open `/admin/situs/berita`, reload, the list heading shows);
    - `admin shell is never cached` (two GETs of `/admin` → `cache-control: no-store` and no `x-cache` header);
    - `unknown admin address shows the admin 404` (`/admin/tidak-ada` shows "Halaman tidak ditemukan" inside the admin layout);
    - `masuk keeps its redirect target` (`/masuk?ke=%2Fadmin%2Fsitus` signs in and lands on `/admin/situs`).
- [ ] **Step 3: Run** `bun run --filter @pranata/web test`, `just e2e` → the new tests FAIL.
- [ ] **Step 4: Move the routes and implement** the shell serving, the two tsconfigs and the dev proxy. Fix the `Link to` targets that crossed between the apps.
- [ ] **Step 5: Update `Containerfile`** to copy `dist/admin/index.html` to `/app/dist/admin/index.html`. Update `justfile` `dev` if the script change needs it.
- [ ] **Step 6: Write ADR 0010.** It records the choice (a second, client-only app in the same package and the same image), the reason (the entry chunk is a shared budget that admin growth must not spend), the rejected options (a lazy admin subtree in one router, which saves the stubs only partly and still grows; raising the D-08 tier) and the consequence (crossing between public and admin is a document load).
- [ ] **Step 7: Run** `just check-web`, `bun run size`, `just e2e`, `just perf` → PASS. Every existing admin e2e spec passes unchanged except where a selector depended on the Start document shell. Paste the before and after sizes into the PR.
- [ ] **Step 8: Commit** in three commits:
  - `refactor(web): move the admin, masuk and akses routes into their own app`;
  - `feat(web): serve the admin shell with a nonce outside the html cache`;
  - `docs(adr): record the admin as a separate single-page app`.

### Task 3: CI runs only `just`, keeps its logs and labels its images

**Decisions:** D-43, D-45, D-40, D-48

**Files:** Modify `.github/workflows/ci.yml`, `justfile`, `infra/dev/stack.sh`, `apps/api/Containerfile`, `apps/web/Containerfile`, `.trivyignore`. Create `tools/ci/check-workflows.sh`, `tools/ci/check-images.sh`.

**Interfaces:**
- New recipes. Each replaces an inline `run:` block of today's `ci.yml`, with the same behaviour:
  - `ci-commits`: the commit-range logic; reads `EVENT`, `BASE_REF` and `PUSH_BEFORE` from the environment;
  - `db-init`: the `psql … -f infra/dev/postgres-init.sql` step;
  - `podman-rootless`: runs `tools/ci/setup-rootless-podman.sh`;
  - `images-save` and `images-load`: write and read `images.tar.gz`;
  - `playwright-install`: `cd apps/web && bunx playwright install chromium`, without `--with-deps`, because the runner image already carries Chrome's libraries and the apt mirrors failed the job twice;
  - `check-images tag="local"`: runs `tools/ci/check-images.sh`.
- `actions/cache` (pinned by SHA) caches `~/.cache/ms-playwright` in the e2e, perf and compat jobs, keyed on `hashFiles('bun.lock')`.
- `tools/ci/check-workflows.sh <file>…` fails, naming the file and line, when a `run:` is not one line starting with `just `. `just lint` runs it on `ci.yml`; Task 4 adds `release.yml` once its steps are recipes.
- `infra/dev/stack.sh logs <dir>` writes `podman ps -a --pod`, and each pod container's `podman logs` with timestamps, into `<dir>`. `just e2e`, `just perf`, `just load` and `just seed-check` call it into `target/e2e/logs` when the run fails, before tearing down. The CI jobs upload `target/e2e/logs` together with their reports.
- The pod keeps `--memory=2g` and no restart policy. It is the D-07 budget, and a crash must fail the run visibly. `stack.sh` says so in a comment, which closes the "review the pod's memory and restart policy" item.
- Images. Both Containerfiles take `ARG VERSION` and `ARG REVISION` and set these labels:
  - `org.opencontainers.image.title` (`pranata-api` or `pranata-web`);
  - `org.opencontainers.image.version` (`$VERSION`) and `org.opencontainers.image.revision` (`$REVISION`);
  - `org.opencontainers.image.licenses` (`AGPL-3.0-or-later`; check `LICENSE` and `Cargo.toml` agree);
  - `org.opencontainers.image.source`, when `PRANATA_IMAGE_SOURCE` is set (as today).

  `just images tag` passes `--build-arg VERSION={{tag}}` and `--build-arg REVISION=$(git rev-parse HEAD)`. The api image runs as `USER 65532:65532` and declares `EXPOSE 8080`.
- `tools/ci/check-images.sh <tag>` fails unless both images have `User` `65532:65532`, the exposed port (8080 or 3000) and the five labels, with `revision` equal to `git rev-parse HEAD`. The `build` job runs `just check-images` after `just scan-images`.
- `.trivyignore`: re-check CVE-2026-107494 and CVE-2026-124709 (libssl3t64). Delete each line whose fix has reached the base image. Keep a line only with its justification and today's date.

- [ ] **Step 1: Write the failing check.** Add `tools/ci/check-workflows.sh` and run it → FAIL, listing today's inline steps.
- [ ] **Step 2: Implement** the recipes and rewrite `ci.yml` to use them. `check-workflows.sh` → PASS.
- [ ] **Step 3: Write** `tools/ci/check-images.sh`, and run `just images && just check-images` → FAIL (no labels, api user `nonroot`).
- [ ] **Step 4: Implement** the Containerfile changes → PASS. Run `just scan-images` after the `.trivyignore` review → PASS.
- [ ] **Step 5: Implement** `stack.sh logs` and the failure hooks. Make the e2e run fail on purpose once locally (stop the api container mid-run) and check that `target/e2e/logs` holds the api's log.
- [ ] **Step 6: Push and check** that every CI job is green, that the cache is restored on a second run, and that the required check names are unchanged.
- [ ] **Step 7: Commit** in three commits:
  - `ci: run every workflow step through just`;
  - `ci: keep the pod's logs when an image-based job fails`;
  - `build(api): run as uid 65532, expose 8080 and label both images`.

### Task 4: A release publishes the images CI tested

**Decisions:** D-46, D-60, D-45

**Files:** Modify `.github/workflows/release.yml`, `justfile`, `docs/release.md`. Create `tools/ci/publish-images.sh`.

**Interfaces:**
- `just publish-images version`, which runs `tools/ci/publish-images.sh <version>`. It needs `GH_TOKEN`, `GITHUB_SHA`, `GHCR_USER` and `GHCR_TOKEN` in the environment, and does this:
  1. finds the `ci.yml` run of `GITHUB_SHA` with event `push` (`gh run list --workflow ci.yml --commit "$GITHUB_SHA" --event push --json databaseId,status,conclusion`), retrying for up to 2 minutes until it appears;
  2. waits for it with `gh run watch <id> --exit-status`, and fails with "CI did not pass for <sha>; nothing published" when it does not succeed;
  3. downloads its `images` artifact (`gh run download <id> -n images`) and loads it;
  4. checks that both images carry `org.opencontainers.image.revision` equal to `GITHUB_SHA`;
  5. tags `localhost/pranata-{api,web}:local` as `ghcr.io/dodoarmando/pranata-{api,web}:<version>` and `:latest`, and pushes them;
  6. with `PRANATA_PUBLISH_DRY_RUN=1`, it stops after step 4 and prints what it would push.
- `release.yml`, job `images`: drops the build and runs `just publish-images "$VERSION"` with `permissions: { contents: read, packages: write, actions: read }` and `timeout-minutes: 90`. It still deploys nothing.
- The CI `images` artifact is the one `build` saves; its retention goes from 1 to 3 days, so a slow release still finds it.
- `just lint` now runs `check-workflows.sh` on `release.yml` too, and the steps `release-please` keeps (its action) need no `run:`.
- `docs/release.md` says what is published and where it comes from, and what to do when CI failed on the release commit: fix it on main and let release-please cut the next patch, never re-run the release by hand with a rebuild.

- [ ] **Step 1: Write the script** with the dry-run mode. Run it locally against the CI run of the current `main` HEAD: `GITHUB_SHA=$(git rev-parse origin/main) PRANATA_PUBLISH_DRY_RUN=1 just publish-images 0.0.0-dryrun` → it finds the run, loads the images, matches the revision and prints the push plan. This only works once Task 3's labels are on main. Before that it fails at step 4 with the revision message, which is the expected failure.
- [ ] **Step 2: Rewire `release.yml`** and update `docs/release.md`.
- [ ] **Step 3: Run** `just lint` (the workflow check) → PASS. Paste the dry-run output into the PR. The first real use is the next release (Task 13 records it).
- [ ] **Step 4: Commit** `ci: publish the images CI built and tested instead of rebuilding them`.

### Task 5: API hardening: request IDs, body limits, Sudo counter, passkey race

**Decisions:** D-37, D-31, D-34, D-30

**Files:** Modify `apps/api/src/http/request_id.rs`, `apps/api/src/error.rs` (or the JSON extractor that maps body rejections today), `apps/api/src/auth/throttle.rs`, `apps/api/src/http/auth.rs`, `apps/api/src/auth/passkey.rs`, `infra/README.md` ("A locked account"). Create `apps/api/migrations/0033_login_failure_kind.sql`. Tests: `apps/api/tests/health.rs`, `apps/api/tests/village_map.rs`, `apps/api/tests/sudo.rs`, `apps/api/tests/throttle.rs`, `apps/api/tests/passkeys.rs`.

**Interfaces:**
- Request IDs. A caller's `x-request-id` is kept only when it is 1 to 64 characters of `[A-Za-z0-9._-]`. Otherwise it is replaced by a new UUID, and the rejected value is neither logged nor echoed.
- Body limits. A request body over a route's limit answers 413 `file_too_large` (the existing `ApiError::TooLarge`), never 400 `invalid_json`. This covers the global limit and the 5 MB boundary route.
- Separate failure counters. Migration `0033`: `ALTER TABLE login_failures ADD COLUMN kind text NOT NULL DEFAULT 'sign_in' CHECK (kind IN ('sign_in', 'sudo'))`, and an index on `(username, kind, at)`.
  - `pub enum FailureKind { SignIn, Sudo }` in `throttle.rs`;
  - `check(db, username, kind, now)`, `record_failure(db, username, kind, now)` and `clear(conn, username, kind)`;
  - a successful sign-in or an Access Link redemption clears `SignIn` only; a successful Sudo clears `Sudo` only;
  - window and limit are unchanged (15 minutes, 10).

  Release N-1 inserts without `kind`, so its rows default to `sign_in`. It counts both kinds together, as it does today, which is acceptable.
- Passkey race. `finish_registration`, after locking the User row, also checks that the requesting session still exists. When it does not, it answers like any request whose session was removed (401, `unauthenticated`, as `session::find` answers), and inserts nothing.

- [ ] **Step 1: Write the failing tests:**
  - `health.rs`: `odd request ids are replaced` (a 65-character ID, one with a space, and one with a newline escape each get a UUID back) and `well formed request id is echoed`;
  - `village_map.rs`: replace R1-B's pinned `oversized_boundary_answers_invalid_json` with `oversized_boundary_answers_413`;
  - `sudo.rs`: `sign_in_failures_do_not_lock_sudo`, `sudo_failures_do_not_lock_sign_in` and `ten_sudo_failures_lock_sudo`;
  - `throttle.rs`: `successful_sign_in_keeps_sudo_failures`;
  - `passkeys.rs`: `registration_finish_after_remove_all_passkeys_is_refused` (start a registration, run "Hapus semua passkey" for that User, then finish → 401, and the User has no passkey).
- [ ] **Step 2: Run** `cargo test -p pranata --test health --test village_map --test sudo --test throttle --test passkeys` → FAIL.
- [ ] **Step 3: Implement** the changes, then run `cargo sqlx prepare --workspace -- --all-targets`.
- [ ] **Step 4: Run** `just check-api` → PASS.
- [ ] **Step 5: Update** `infra/README.md` "A locked account": Sudo has its own counter, so a locked sign-in does not block a signed-in Administrator's admin writes.
- [ ] **Step 6: Commit** in four commits:
  - `fix(api): bound and validate caller-supplied request ids`;
  - `fix(api): answer 413 for an oversized request body`;
  - `fix(api): count sudo failures apart from sign-in failures`;
  - `fix(api): refuse a passkey registration whose session was removed`.

### Task 6: Least-privilege database access on an Installation

**Decisions:** D-10, D-48, D-49, D-50

**Files:**
- Modify `apps/api/src/config.rs`, `apps/api/src/main.rs`.
- Modify the role: `templates/{api.env.j2,pranata-api.container,pranata-web.container,pranata-postgres.container,pranata.network}`, `tasks/{app.yml,podman.yml}`, `defaults/main.yml`.
- Create in the role: `templates/{pranata-migrate.container,migrate.env.j2,pranata-db.network}`.
- Modify `infra/check.sh`, `infra/test/run.sh`, `infra/dev/stack.sh`, `infra/inventory.example.yml`, `infra/README.md`, `justfile` (`db-up` image).

**Interfaces:**
- Per-command configuration:
  - `Config::from_env()` serves `serve` and no longer requires `PRANATA_MIGRATION_DATABASE_URL`;
  - `pub struct MigrationConfig { pub migration_database_url: String }` with `MigrationConfig::from_env()` serves `migrate`, `village init` and `user create-admin`; `user create-admin` also reads `PRANATA_PUBLIC_ORIGIN`, if it prints the link from it today;
  - `serve` no longer migrates.

  Every place that ran `serve` expecting migrations runs `migrate` first: `just dev` (the comment already asks for `just db-migrate`), `stack.sh`, and `infra/test/run.sh`.
- Quadlet units:
  - `pranata-migrate.container`: image `pranata-api:{{ pranata_release }}`, `Exec=migrate`, `EnvironmentFile=%h/.config/pranata/migrate.env` (only `PRANATA_MIGRATION_DATABASE_URL`, mode `0600`), `Network=pranata-db.network`, the api's `ReadOnly`/`NoNewPrivileges`/`DropCapability` lines, `[Service] Type=oneshot`, `TimeoutStartSec=1800`;
  - `pranata-api.container`: `Requires=` and `After=pranata-migrate.service`. A start of the api re-runs the migrations first, and the api's own `TimeoutStartSec=120` then covers only the server start. This closes the "120 s against long migrations" item.
- `api.env.j2` drops the owner URL when `pranata_release is version(pranata_split_migrate_since, '>=')`, and keeps it for older releases, so a rollback to a release whose `serve` still migrates keeps working.
  - New default `pranata_split_migrate_since: "0.6.0"`. Before merging, set it to the version release-please will give the first release containing this task (check the open release PR).
  - `infra/check.sh` renders `api.env.j2` for `pranata_release` `0.5.0` and for `pranata_split_migrate_since`, and fails unless only the first contains `PRANATA_MIGRATION_DATABASE_URL`.
- Networks:
  - `pranata-db.network` (`Internal=true`) joins postgres, migrate and api;
  - `pranata.network` joins api and web;
  - postgres keeps its alias `postgres` on the db network, and api keeps `api` on the app network;
  - web cannot reach postgres (D-10).
- Postgres superuser:
  - new required inventory secret `pranata_db_superuser_password`; the derived default is removed, and provisioning fails early with a message naming the variable when it is empty;
  - it is stored as the Podman secret `pranata-db-superuser` (created through the module with `no_log`; replaced when the value changes);
  - the unit uses `Secret=pranata-db-superuser,type=env,target=POSTGRES_PASSWORD`, with no `Environment=POSTGRES_PASSWORD`;
  - the README tells existing test Installations to add the variable, using the value they derive today, and shows the command that prints it.
- `psql` calls in `app.yml` and `podman.yml` pass SQL that holds a password on stdin (`podman exec -i … psql -f -` with the module's `stdin:`), never in `--command` or argv.
- Images pinned to a full version. `pranata_postgres_image`, `stack.sh` and `justfile` `db-up` use `docker.io/library/postgres:19.N`, the newest 19 minor on Docker Hub, checked on the registry when this task runs. Renovate's existing regex manager tracks it once the tag is full.

- [ ] **Step 1: Write the failing tests:**
  - `config.rs` unit tests: `serve_config_needs_no_migration_url` and `migration_config_needs_only_its_url`;
  - `infra/check.sh`: the per-release `api.env` assertion;
  - `infra/test/run.sh`:
    - `web is not on the database network` (`podman network inspect` membership);
    - `no unit or env file holds the superuser password` (grep of `~pranata/.config` for the test value);
    - `api env has no owner url`;
    - `migrate unit has a 30 minute start timeout` (`systemctl --user show pranata-migrate -p TimeoutStartUSec` → `30min`).
- [ ] **Step 2: Run** `cargo test -p pranata config`, `just check-infra`, `just infra-test` → FAIL.
- [ ] **Step 3: Implement** the API split, then the role changes, `stack.sh` and `run.sh`.
- [ ] **Step 4: Run** `just check-api`, `just check-infra`, `just infra-test`, `just e2e` → PASS.
- [ ] **Step 5: Update** `infra/README.md` (secrets, the new unit, the two networks) and `infra/inventory.example.yml`.
- [ ] **Step 6: Commit** in four commits:
  - `refactor(api): give migrate and serve their own configuration`;
  - `feat(infra): run migrations in their own unit with the owner credentials`;
  - `feat(infra): keep postgres on an internal network away from the web server`;
  - `fix(infra): pass the superuser password as a podman secret and sql on stdin`.

### Task 7: Deploy, roll back and move many Installations

**Decisions:** D-50, D-60, D-01

**Files:** Create `infra/rollback.yml`. Modify `infra/deploy.yml`, `infra/roles/pranata/tasks/podman.yml`, `justfile`, `infra/test/run.sh`, `infra/inventory.example.yml`, `infra/README.md` ("Deploy a new version", "Manual rollback").

**Interfaces:**
- `just rollback host`, which runs `infra/rollback.yml -l <host>`:
  - reads `~pranata/.pranata-version`, and fails with "no recorded previous version on <host>; deploy a version with just deploy instead" when it is missing or empty;
  - moves to that version through `release.yml`, then writes the version it left into `.pranata-version`, so a second rollback returns to where the first started;
  - goes through the same health wait and the same `ROLLBACK FAILED` report as a deploy.
- `deploy.yml` keeps `serial: 1` and adds `max_fail_percentage: 0`. A failed or unreachable host stops the run. Hosts already done stay on the new version. A last task on `localhost` (`run_once`) prints "Deployed <version> to: <hosts>" for the hosts that finished.
- `podman.yml` restart decisions read each unit's result by name, not by position:
  - the loop registers `pranata_units`;
  - a host fact `pranata_changed_units` holds the names of the changed items (`pranata_units.results | selectattr('changed') | map(attribute='item') | list`);
  - each `when:` tests membership (`'pranata-web.container' in pranata_changed_units`);
  - the same holds for the env files.

  No `results[N]` remains in the role (`infra/check.sh` greps for it).
- `inventory.example.yml` shows two villages under `pranata`, each with its own `pranata_domain` in `host_vars`, and a comment on how `just deploy all 0.6.0` moves them one by one.

- [ ] **Step 1: Write the failing tests** in `infra/test/run.sh`, after the existing rollback test. Each is a named block that prints its name:
  - `rollback returns to the recorded version`: deploy `local2` (the same images under a second tag), run `just rollback`, and health reports `local`; a second `just rollback` → `local2`;
  - `deploy all stops at an unreachable host`: an inventory with the test container and `unreachable` (`ansible_host: 127.0.0.2`, port 1); the run fails naming `unreachable`, and the test container moved to the new version;
  - `deploy all leaves later hosts alone`: the same inventory with `unreachable` first; the test container's version is unchanged;
  - `rollback failure is reported`: `.pranata-version` points at the tag `missing`, and a deploy of a tag whose health check fails → the output contains `ROLLBACK FAILED on`.
- [ ] **Step 2: Run** `just infra-test` → FAIL.
- [ ] **Step 3: Implement** `rollback.yml`, the deploy changes and the named restart decisions.
- [ ] **Step 4: Run** `just check-infra`, `just infra-test` → PASS.
- [ ] **Step 5: Update** the README sections and the example inventory.
- [ ] **Step 6: Commit** in three commits:
  - `feat(infra): roll back to the recorded previous version with just rollback`;
  - `feat(infra): stop a multi-installation deploy at the first failed host`;
  - `refactor(infra): decide restarts by unit name instead of loop index`.

### Task 8: Provisioning hardening: DNS, sysctl, Caddy, firewall and SSH

**Decisions:** D-49, D-36, D-48, D-15, D-34

**Files:** Create `infra/roles/pranata/tasks/dns_check.yml`. Modify `infra/roles/pranata/tasks/{main.yml,base.yml}`, `templates/{Caddyfile.j2,pranata-caddy.container}`, `defaults/main.yml`, `infra/dev/Caddyfile` (same routes and timeouts), `infra/test/run.sh`, `infra/README.md` ("The certificate is not issued", "Security notes").

**Interfaces:**
- DNS pre-check (`dns_check.yml`, run before Caddy starts):
  - runs when `pranata_tls == 'acme'` and `pranata_dns_check` (default `true`);
  - resolves `pranata_domain` with `getent ahostsv4`/`ahostsv6`, and fails unless one address equals `pranata_public_ip` (default: `ansible_default_ipv4.address`);
  - the failure message names the domain, what it resolves to and what was expected, and says that Let's Encrypt would otherwise rate-limit failed attempts.
- sysctl tolerance:
  - `base.yml` sets the fact `pranata_in_container` from `ansible_virtualization_role == 'guest' and ansible_virtualization_type in ['container', 'podman', 'docker', 'systemd-nspawn', 'lxc']`;
  - a sysctl failure is tolerated only then, not by TLS mode.
- Caddy:
  - unit: `ReadOnly=true`, `NoNewPrivileges=true`, `DropCapability=ALL`, with its data and config volumes as today;
  - Caddyfile global `servers { timeouts { read_header 10s idle 2m } }`;
  - `header -Server`;
  - `request_body { max_size 25MB }` inside `handle /api/*`, above the API's own 20 MB document limit;
  - the routes and headers otherwise stay as today.
- Firewall and SSH in the test:
  - the test container starts with `--cap-add=NET_ADMIN`; if rootless Podman on the CI runner cannot load nft rules even so, stop and report rather than skipping the assertion;
  - `run.sh` runs the role's `firewall.yml` and `ssh.yml` tasks (today it skips them) and asserts:
    - `firewall allows only ssh, http and https` (`nft list ruleset` has the input policy drop and accepts exactly the SSH port, 80 and 443);
    - `ssh accepts the key and refuses passwords` (`ssh -i` with the test key runs `true`; `sshd -T` shows `passwordauthentication no`).
- Forged client addresses. `run.sh` adds `forged forwarded-for is replaced`: a failed sign-in sent through 443 with `X-Forwarded-For: 203.0.113.9` is counted for the address `peer-echo.py` reports, not for `203.0.113.9`. This tests Caddy's behaviour, not only the `trusted_proxies` grep.
- Media headers stay `public, max-age=31536000, immutable` (D-15). The existing header check keeps passing.

- [ ] **Step 1: Write the failing tests** in `infra/test/run.sh` (the four named blocks above, plus `caddy hides its server header` and `caddy unit is read-only` (`podman inspect` → `ReadonlyRootfs` true)). In `check.sh`, add an assertion that the DNS check fails on a domain that resolves elsewhere: run `dns_check.yml` against localhost with `pranata_domain: example.invalid`.
- [ ] **Step 2: Run** `just check-infra`, `just infra-test` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check-infra`, `just infra-test`, `just e2e` (dev Caddyfile) → PASS.
- [ ] **Step 5: Update** the README sections.
- [ ] **Step 6: Commit** in three commits:
  - `feat(infra): check the domain points at the server before asking for a certificate`;
  - `fix(infra): tolerate sysctl failures only inside a container`;
  - `feat(infra): harden the caddy unit and its timeouts, and test the firewall and ssh`.

### Task 9: Backup retention is tested

**Decisions:** D-51, D-53

**Files:** Modify `infra/roles/pranata/templates/backup.sh.j2` (the policy moves to a variable), `defaults/main.yml`, `infra/test/run.sh`, `infra/README.md` ("What runs"). Create `infra/test/retention.py`.

**Interfaces:**
- `defaults/main.yml`: `pranata_backup_keep: { daily: 7, weekly: 4, monthly: 12 }`. `backup.sh.j2` builds its `restic forget` flags from it. `backup.sh` gains `--forget-only`, which runs only the forget and prune step, with the same flags.
- `infra/test/retention.py` (standard library only, run with `python3 -I`):
  - takes snapshot times on stdin as JSON (`restic snapshots --json`) and the policy as arguments;
  - prints the times restic must keep: the newest snapshot of each of the newest 7 days, 4 ISO weeks and 12 months, counted once each, in the UTC calendar restic uses for `--group-by host,tags`.
- Test `backup retention keeps 7 daily, 4 weekly and 12 monthly`:
  - creates 120 snapshots of a tiny directory in the Garage repository, tagged `pranata`, one per day at 12:00 UTC (`restic backup --time`);
  - runs `backup.sh --forget-only` as the Pranata user;
  - compares `restic snapshots --json` with `retention.py`'s output.
- Test `backup repository refuses a wrong password`: `restic snapshots` with another password fails (the D-53 promise that backups are encrypted from R1).

- [ ] **Step 1: Write** `retention.py` and the two tests. Run `just infra-test` → FAIL (`--forget-only` does not exist).
- [ ] **Step 2: Implement** the variable and `--forget-only`.
- [ ] **Step 3: Run** `just check-infra`, `just infra-test` → PASS.
- [ ] **Step 4: Commit** `test(infra): check backup retention and encryption against the test bucket`.

### Task 10: Release N-1 runs on release N's schema

**Decisions:** D-50, D-45, D-40

**Files:** Create `apps/api/build.rs`, `tools/ci/previous-release.sh`, `apps/web/e2e/compat.spec.ts`. Modify `infra/dev/stack.sh` (`swap`), `justfile` (`compat`), `apps/web/playwright.config.ts` (project `compat`), `.github/workflows/ci.yml` (job `compat`), `docs/release.md`.

**Interfaces:**
- `apps/api/build.rs` prints `cargo:rerun-if-changed=migrations`.
- `tools/ci/previous-release.sh` prints the version of the newest `v*` tag reachable from `HEAD~1`, without the `v` (`git describe --tags --abbrev=0 --match 'v[0-9]*' HEAD~1`). It fails with a clear message when no tag is reachable. CI checks out with `fetch-depth: 0`.
- `infra/dev/stack.sh swap <version>`:
  - pulls `ghcr.io/dodoarmando/pranata-{api,web}:<version>` and tags them `localhost/pranata-{api,web}:<version>`;
  - stops and removes the pod's api and web containers;
  - runs that version's `migrate`;
  - starts its `serve` and web with the same names, env and mounts;
  - waits as `up` does;
  - passes both database URLs, because N-1 may still migrate inside `serve` (Task 6).
- `just compat`:
  1. `stack.sh up` with the local images (N), then `load/seed.sh`;
  2. `stack.sh swap $(tools/ci/previous-release.sh)`;
  3. `bunx playwright test --project compat`;
  4. `stack.sh logs` on failure, then tear down.
- `e2e/compat.spec.ts` (`previous release runs on the new schema`):
  - `/api/healthz` reports the previous version;
  - `/` shows the seeded Home Hero title;
  - `/berita/{newsSlug}` from `site-seed.json` answers 200;
  - signing in as the seed admin works;
  - creating and publishing a News Post through the admin API answers 2xx, and its public page shows the title.
- CI job `compat` (`needs: build`) loads the images artifact and runs `just playwright-install` and `just compat`. The maintainer adds `compat` to the required checks (Task 13 lists it).
- `docs/release.md`, section "Rollback and migrations":
  - the expand/contract rule;
  - rollback is supported one release back and proven by `compat`;
  - a configuration change that N-1 cannot read is gated by version in its template (Task 6's pattern);
  - an older target means restoring the backup taken before the deploy.

- [ ] **Step 1: Write** `compat.spec.ts`, `previous-release.sh` and `stack.sh swap`, then run `just compat` locally → it runs against `0.5.0`. It must PASS on today's main. If it fails, the failure is a real compatibility defect: stop and report it.
- [ ] **Step 2: Prove the gate bites.** On a throwaway branch, add a migration that renames a column 0.5.0 reads, and run `just compat` → FAIL. Paste the failure into the PR, and do not commit the migration.
- [ ] **Step 3: Add** `build.rs`, the CI job and the `docs/release.md` section.
- [ ] **Step 4: Run** `just lint`, `just compat` → PASS. CI's `compat` job is green.
- [ ] **Step 5: Commit** in three commits:
  - `build(api): rebuild when a migration file changes`;
  - `test(web): run the previous release on the new schema`;
  - `ci: gate every change on the previous release running on its schema`.

### Task 11: Demo seed for an empty Installation

**Decisions:** D-56, D-02, D-58, D-16

**Files:**
- Move `apps/web/e2e/seed/client.ts` → `apps/web/seed/client.ts`, and update `e2e/seed/run.ts`.
- Create `apps/web/seed/demo/{run.ts,content.ts}`, `apps/web/seed/demo/photos/*.jpg`, `apps/web/seed/demo/photos/SOURCES.md`, `apps/web/e2e/demo-seed.spec.ts`.
- Modify `justfile` (`seed`, `seed-check`), `tools/no-village-data.sh` (allow `^apps/web/seed/demo/`), `apps/web/playwright.config.ts` (project `demo-seed`), `.github/workflows/ci.yml` (e2e job runs `just seed-check`), `tsconfig.json` (include `seed`).

**Interfaces:**
- `just seed kind origin`. Only `demo` is accepted; any other kind fails with "seed: unknown kind <kind>; only demo exists". It runs `bun apps/web/seed/demo/run.ts --origin <origin>` with:
  - `PRANATA_SEED_USERNAME` (required) and `PRANATA_SEED_PASSWORD` (required), read from the environment, never from argv;
  - optionally `PRANATA_SEED_ACCESS_LINK`: when set, the link is redeemed with that password first (the first Administrator's link from provisioning);
  - `PRANATA_SEED_INSECURE_TLS=1` for the e2e pod's internal CA only.
- Exit codes:
  - 0, after printing "seed: demo content added to <origin>";
  - 3 when the Installation already has a Village (`/api/auth/me` → `setup_required` is false), with "seed: <origin> already has a Village; the demo seed only fills an empty Installation". It writes nothing before that check;
  - 1 for anything else, naming the request that failed. A failed run leaves a partial Installation, and the message says to start from a fresh database.
- What it fills (D-56; the R1-B and R1-C carry-over lists), through the admin API in this order:
  1. the Setup Wizard with the Village Code `14.05.03.2017` (the identity comes from the dataset);
  2. Village Settings (logo, colour, Hamlet naming "Dusun", office hours, contacts, social links; no `service_url`, so D-04 stays visible);
  3. Vision and Mission with an RPJMDes period; the region tree (4 Hamlets, RWs, RTs);
  4. Positions, Officials and Tenures, including two past village heads and one Pj.;
  5. Institutions with members;
  6. Indeks Desa Editions on both scales (2022 and 2023 IDM, 2024 and 2025 Indeks Desa);
  7. the map: office location, a boundary from `e2e/fixtures/boundary-polygon.geojson`, and Landmarks;
  8. Categories; News Posts (published, submitted and draft; one with a changed Slug); current and ended Announcements; upcoming, past and cancelled Events; Pages under each menu; two Albums with photos;
  9. Important Contacts by category; Transparency Documents with `e2e/fixtures/doc.pdf`; two APBDes years, one with an amendment and Semester I and II realisations; Partners; Quick Links; Home Hero; Head's Welcome.

  All people, texts and figures are invented. Photos go through the normal upload, so the server pipeline strips their metadata (D-16).
- `content.ts` holds the data as typed constants. `run.ts` holds the order and the calls, and reuses `SeedClient` and the generated URL helpers.
- Photos: eight landscape or building photos, with no identifiable people, each 1 MB or less. They are either the maintainer's own, or CC0 or public domain from Wikimedia Commons. `SOURCES.md` lists the file, source URL, author and licence of each. If the maintainer provides none, take CC0 ones and list them.
- `just seed-check`:
  - runs `stack.sh up --no-init`;
  - runs the seed with the no-init pod's Access Link → exit 0;
  - runs `bunx playwright test --project demo-seed` against it;
  - runs the seed again → exit 3;
  - runs `stack.sh logs` on failure, then `down --no-init`.

  The CI e2e job runs it after `just e2e`.
- `e2e/demo-seed.spec.ts`:
  - `demo seed fills every home section` (the twelve D-58 sections in order, each visible);
  - `past village heads are listed` (`/pemerintahan`);
  - `apbdes shows the amended version` ("Versi Perubahan");
  - `demo seed refuses an Installation with a Village` (reads the Audit Log total through the admin API before and after the second run; the totals are equal).

- [ ] **Step 1: Move `client.ts`** and run `just e2e` → PASS (nothing else changes). Commit `refactor(web): share the seed client between the e2e and demo seeds`.
- [ ] **Step 2: Write** `demo-seed.spec.ts` and `just seed-check` with a stub `run.ts` that exits 0. Run `just seed-check` → FAIL (empty home).
- [ ] **Step 3: Implement** `content.ts` and `run.ts`, and add the photos with `SOURCES.md`.
- [ ] **Step 4: Run** `just seed-check`, `just check-village-data`, `just check-web` → PASS. Also open the seeded pod at 390×844 and check each public page by eye. Attach two screenshots (home and `/pemerintahan`) to the PR.
- [ ] **Step 5: Commit** in two commits:
  - `feat(web): fill an empty installation with the demo seed`;
  - `ci: check the demo seed on a fresh installation`.

### Task 12: An install guide a stranger can follow

**Decisions:** D-54, D-01, D-52, D-47, D-53, D-59

**Files:** Modify `infra/README.md`, `docs/adr/0009-caddy-on-the-host-network.md` (one paragraph under "Consequences"), `README.md` (link to the guide's new "What to buy" section).

**Interfaces:** Documentation only. The guide must cover each item below, and the PR description ticks each one with its section:
- "What to buy or prepare" names what each part must offer, without prices or a recommended vendor, and says the choice is the operator's:
  - a VPS: Debian 13, 2 GB RAM, 1–2 vCPU, a public IPv4, root or sudo over SSH;
  - a domain, with an A record pointing at the VPS;
  - an S3-compatible bucket at a different provider from the VPS (Indonesia preferred), with an endpoint URL, region, access key ID and secret key;
  - an uptime-check service.
- Every R0 docs nit for the stranger test:
  - a journalctl `_UID` fallback;
  - that the Access Link appears inside the debug msg;
  - the 10–128 character password rule;
  - the adduser flag ambiguity;
  - `sudo -H`;
  - the vault flag;
  - the sudo and python3 prerequisites.
- A "Rehearse a disaster restore" checklist: restore onto a scratch VPS, then check the public home, an image, a PDF and a sign-in.
- The first run:
  - Ansible creates only the first Administrator;
  - the Setup Wizard creates the Village;
  - `just seed demo` is for staging and demos, never for a village's production site.
- Caddy on the host network, the 127.0.0.1-only ports and the free-port requirement (ADR 0009). ADR 0009 also names the web cache purge hook on 127.0.0.1:3000 (it still needs the purge token).
- `PRANATA_PUBLIC_ORIGIN` and where it comes from (`pranata_domain`, `pranata_https_port`).
- The trusted extensions `unaccent` and `pg_trgm`, which migrations create as the database owner.
- The tile source: OpenStreetMap by default; `esri_world_imagery` only after the operator has read Esri's terms of use (link to Esri's terms page); attribution is always shown.
- Monitoring (D-52):
  - site up, as an external HTTP check of `https://<domain>/api/healthz` every 5 minutes, expecting 200 and `"status":"ok"`;
  - the backup, restore-check and disk pings;
  - what each alert means and its first step.
- Updates: `just deploy <host|all> <version>`, `just rollback <host>`, the one-release-back rule, and the restore for anything older.
- Encryption: backups are encrypted by restic; disks are not encrypted in R1 (ADR 0005).

- [ ] **Step 1: Write the changes.**
- [ ] **Step 2: Fresh-eyes check.** A reviewer with no other context (a fresh subagent) reads only `infra/README.md` and lists every step where they would have to guess. Fix each one. Paste the list and the fixes into the PR.
- [ ] **Step 3: Run** `just check` → PASS.
- [ ] **Step 4: Commit** in two commits:
  - `docs(infra): make the installation guide followable by a stranger`;
  - `docs(adr): name the cache purge hook among the loopback services`.

### Task 13: R1 release checklist

**Decisions:** D-42, D-54, D-55, D-59, D-03, D-46, D-44

This task is a gate run by the maintainer. It waits for a staging VPS, a domain and a bucket (R0 Task 18 is still open for the same reason). The agent part is Step 1. The other steps are done with the maintainer, and the result is recorded in the R1 release PR.

**Files:** Modify `docs/release.md` (section "R1 release checklist"), and the R0 plan's "R0 exit checklist" (tick its items).

**Interfaces:** `docs/release.md` gains the checklist below. Each item names the command or the evidence that proves it:
1. `just check-trace-strict` → `trace (strict): ok`.
2. Required checks on `main` include `compat` (`gh api repos/{owner}/{repo}/branches/main/protection` lists it).
3. R0 Task 18 is done:
   - the staging Installation is provisioned from `infra/README.md`;
   - a backup runs and the restore check passes on staging;
   - the R0 exit checklist is ticked.
4. A disaster restore is rehearsed on a scratch VPS from the staging backup (Task 12's checklist).
5. `just deploy staging <version>` and `just rollback staging` both succeed on staging. The output is pasted.
6. `just seed demo https://<staging>` fills staging. The e2e smoke of D-03 (`public-smoke.spec.ts` with `PLAYWRIGHT_BASE_URL`) passes against it.
7. The D-54 stranger test: someone other than the maintainer follows `infra/README.md` on a fresh VPS until they have a running Installation and its first Administrator, without help. Their notes (where they got stuck, how long it took) are recorded in the R1 release PR, and every stuck point is fixed in the guide before the release.
8. The release PR's images are published by `just publish-images` from the CI run (Task 4). The release workflow log is linked.
9. Sidomukti's production Installation runs the R1 version, its content is entered (no demo seed), and the WordPress site points to it. This is the R1 exit in spec section 7.

- [ ] **Step 1: Write the checklist** into `docs/release.md`, and run item 1 and item 2's command. Commit `docs(release): add the r1 release checklist`.
- [ ] **Step 2–9: Work through items 3–9 with the maintainer** as the infrastructure becomes available. Record each result in the R1 release PR.

---

## Carry-over picked up

From the R0 plan's "Carry-over to the Operations and release plan (R1-E)". The items this table does not list move to R1-F (see the next section).

| Item (source) | Task |
|---|---|
| Trace parser: colon-less tasks, fenced blocks, D-1234 (R0) | 1 |
| `migrate` and `village init` need unrelated config (R0) | 6 |
| `x-request-id` is not validated or bounded (R0) | 5 |
| No numeric USER, no `EXPOSE 8080`, no OCI labels (R0) | 3 |
| The release workflow rebuilds images instead of publishing the tested ones (R0) | 4 |
| `.pranata-version` is never read; no `just rollback` (R0) | 7 |
| Superuser password via `Environment=` and derived from other secrets (R0) | 6 |
| psql passwords in argv (R0) | 6 |
| Restarts use loop-index logic (R0) | 7 |
| The sysctl tolerance is tied to the TLS mode (R0) | 8 |
| A single network is shared by db, web and caddy (R0) | 6 (Caddy is on the host network since ADR 0009) |
| Caddy needs hardening (R0) | 8 |
| `postgres:19` floats (R0) | 6 |
| No DNS pre-check before ACME (R0) | 8 |
| Some CI steps run outside `just` (R0) | 3 |
| Untested ssh happy path, ROLLBACK FAILED rescue, nft check, 120 s start timeout against long migrations (R0) | 8, 7, 8, 6 |
| No retention test for the backups (R0) | 9 |
| The API serves with owner DB credentials (R0) | 6 |
| Docs nits for the stranger install test (R0) | 12 |
| Remove `release-as` after 0.1.0 (R0) | Already done (`release-please-config.json` has none) |
| Two libssl HIGH findings skipped by `scan-images` (R0) | 3 |
| Caddy on the host network in the guide, the stranger test and the multi-Installation deploy (R1-A) | 12, 13, 7 |
| Rollback to 0.1.0 breaks `user create-admin`; every User gets 0.1.0's admin; passkeys and throttle stop (R1-A) | 10: rollback is supported one release back, proven by `compat`, so 0.1.0 is no longer a rollback target; `docs/release.md` says so |
| Sudo shares the sign-in failure counter (R1-A) | 5 |
| A passkey registration can finish after "Hapus semua passkey" (R1-A) | 5 |
| `infra/test/run.sh` sends no forged `X-Forwarded-For` (R1-A) | 8 |
| ADR 0009 should name the web cache purge hook (R1-A) | 12 |
| No `build.rs` with `rerun-if-changed=migrations` (R1-A) | 10 |
| An oversized body answers 400 `invalid_json` (R1-A) | 5 |
| The e2e job keeps no container logs; review pod memory and restart policy (R1-B) | 3 |
| CI installs Playwright with `--with-deps` (R1-B) | 3 |
| Esri terms of use and attribution note (R1-B) | 12 |
| Demo seed fills the R1-B data (R1-B) and the R1-C content (R1-C) | 11 |
| The stranger install test follows the new first run (R1-B) | 12, 13 |
| Install guide notes `unaccent` and `pg_trgm` (R1-C) | 12 |
| N/N-1 for 0.3.0 (`hero_asset_id`, the R1-C schema, the `sweep_orphan_files` job) and for 0.4.0 (`getPublicSitemap`) (R1-C, R1-D) | 10: the gate always tests the release before, so these past pairs are covered by the rule, not re-tested |
| `PRANATA_PUBLIC_ORIGIN` in the guide; the multi-Installation deploy sets it from `pranata_domain` (R1-D) | 12 (the role already sets it) |
| Build the demo seed on the e2e seed's order and fixtures (R1-D) | 11 (shared client and fixtures; own content) |
| Decide entry-chunk growth before R2 (R1-D) | 2 |
| `/masuk` and `/akses` fall back to the bare public error block (R1-D) | 2 (they move into the admin app and get its error screen) |

## Carry-over this plan adds

The same PR as this plan changes the R0 plan:

- Adds a roadmap row: `| R1-F Hardening | The R1-A to R1-D follow-ups that are not operations: domain and UI fixes, tidy-ups, untested paths, e2e independence, public-site hardening | D-09, D-14, D-16, D-17, D-18, D-21, D-23, D-24, D-25, D-31, D-33, D-38, D-39, D-40, D-57 |`. R1-F's plan is written after this one, with the writing-plans skill, and is executed before the R1 release (Task 13).
- Splits "Carry-over to the Operations and release plan (R1-E)":
  - the items in the table above stay there, followed by "Picked up by the R1-E plan";
  - every other item moves, word for word, to a new section "Carry-over to the Hardening plan (R1-F)";
  - that is: the job that leaves the raw upload on disk; password-free Sudo's counter copy (accepted, documented); the untested lock-order paths; the region dataset counts; the R1-A and R1-B tidy-ups; e2e independence; orphan sweep scheduling; the failed PDF withdrawal alert; the search trigram index; colour management; the SIGSEGV watch; the accessibility sweep; album uploads; the R1-C tidy-ups; `/sitemap.xml` and `/rss.xml` caching; `/apbdes?tahun=` odd years; the home Pj./Plt. mark; the Bun srvx crash; and the public-site hardening, tidy-ups and test gaps.

## Calls made in this plan

The spec leaves these open, or the maintainer decided them while this plan was written (2026-12-15). Correct them before execution if they are wrong.

- **R1-E is split, and R1-F is added (maintainer's decision).** R1-E keeps the roadmap scope (N/N-1, multi-Installation deploy, monitoring docs, demo seed, the stranger test, the release checklist) and the operations, release, security and CI carry-over. R1-F takes the other follow-ups. Both stay in the roadmap and the carry-over lists, so nothing becomes an untracked issue.
- **The admin becomes a separate single-page app (maintainer's decision).** It is in the same package and image, with its own Rsbuild config, router and HTML shell (Task 2, ADR 0010). URLs stay the same.
- **The demo seed is TypeScript over the admin API (maintainer's decision).** It runs from the operator's machine (D-60), uses the real business rules and image pipeline, and needs no server-side code. It takes credentials from the environment only.
- **The Sidomukti Village Code is `14.05.03.2017`** (Pangkalan Kuras, Pelalawan, in the bundled dataset). The `justfile` example `14.05.03.2002` is a different village and stays as a neutral example.
- **Rollback is supported one release back.** The `compat` gate proves it for every change. Older targets restore a backup.
- **Release images come from the CI run of the release commit.** The release workflow waits for that run instead of rebuilding.
- **The superuser password becomes its own inventory secret** instead of being derived. Existing test inventories must add it once (Task 6 shows how).
- **Caddy limits request bodies to 25 MB on `/api`.** The API's own per-route limits stay the real rules.
- **The e2e pod keeps 2 GB and no restart policy.** It is the D-07 budget, and a crash must fail visibly.
- **Monitoring stays push-based plus an external uptime check of `/api/healthz`.** The guide names what a check needs, not a vendor (spec section 9).
