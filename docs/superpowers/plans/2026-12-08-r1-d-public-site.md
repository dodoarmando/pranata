# R1-D Public Site Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A resident on a cheap phone can open every public page of D-03 (home with its twelve sections, profile, region and map, government, APBDes, Indeks Desa, news, announcements, events, gallery, documents, contacts, Pages, search and a real 404), served from the HTML cache, readable without JavaScript, with the accessibility panel, SEO (sitemap, RSS, Open Graph, structured data) and within the public JavaScript budget. The plan first makes room in that budget, then builds the pages, and ends with the extended k6 scenario and Lighthouse on three pages. It also picks up the carry-over the R0, R1-A, R1-B and R1-C plans left for R1-D.

**Architecture:** Everything is in `apps/web`, except one small API addition (Task 10) and one API fix (Task 6). Public routes sit under a pathless layout route `_site` that loads the Village and the menu Pages once and renders the header, footer and accessibility panel. Each public route's `loader` and `component` are split into one lazy chunk (`codeSplittingOptions`). The route options that must stay in the entry chunk (`head`, `validateSearch`, `loaderDeps`) are references to shared functions, so a new route costs the entry only its path and its lazy import. Loaders build a `seo` object. One shared `seoHead` turns it, together with the layout's Village, into title, canonical, Open Graph and JSON-LD tags. Public code calls a fetch-only client generated from the `public` OpenAPI tag, so it can never pull in react-query. It uses lean primitives (`components/ui/site.tsx`) instead of Base UI and tailwind-merge. Interactive parts (accessibility panel, lightbox, map) load on first use. The SSR server keeps working when the API is slow or down: a 5 s fetch timeout, stale-if-error copies in the HTML cache and an Indonesian error page.

**Tech Stack:** As R0 to R1-C (spec section 8). No new npm or Rust package. Orval gets a second project (fetch client) from the same contract. The router's `codeSplittingOptions` are passed through `tanstackStart({ router: { … } })` (checked in `@tanstack/start-plugin-core` 1.169.7's schema). The server routes use `createFileRoute(…)({ server: { handlers: { GET } } })` (TanStack Start server routes).

**Spec:** `docs/superpowers/specs/2026-11-24-pranata-r1-cms-design.md` (D-02, D-03, D-04, D-06, D-07, D-08 as amended by this plan's PR, D-09, D-11, D-12, D-17, D-19, D-20, D-24, D-25, D-26, D-36, D-38, D-57, D-58). Also read `CONTEXT.md` (Village and Website sections), the R0 plan's roadmap row for R1-D, and its "Carry-over to the Public site plan (R1-D)" section, which this plan picks up in full (see the table at the end). `.prototype/public/*.html`, `site.js` and `site.css` are the visual reference (local only, never committed).

## Global Constraints

- Every earlier global constraint still holds:
  - atomic Conventional Commits with a DCO sign-off (`git commit -s`) and the session's trailers;
  - allowed scopes `api, web, infra, ci, tools, deps, adr, spec, plan, release`;
  - `**Decisions:**` on every task; no `.prototype/` commits; no village data in code (D-02);
  - no raw form controls outside `components/ui` (D-38); SQLx compile-time macros with committed `.sqlx/` (D-39);
  - every endpoint names its `operation_id`; after a contract change, run `just gen` and commit `apps/api/openapi.json`, `apps/web/src/api/generated` and (from Task 1) `apps/web/src/api/public` with the API change.
- One task is one PR, branched from `main`. Run the full `just check` before pushing.
- **Public JavaScript budget (D-08, amended):**
  - The shared entry chunk stays at or below 120 KB gzip (`bun run size`, `.size-limit.cjs`).
  - The first load of every public route stays at or below 135 KB gzip, counting every script it loads, modulepreloads included (`e2e/public-smoke.spec.ts`). This was 130 KB until the maintainer raised it on 2026-12-09, during Task 6.
  - Lighthouse mobile performance stays at or above 0.9 on home, a News Post and an Album (Task 11).
  - Every task that adds a public route adds it to `e2e/public-routes.ts`, and records the entry size and the largest per-route total in its PR description.
- **Entry-chunk rules (Task 1).** Each one is checked by review, and the result shows in the size gate:
  - Public route files set `head: seoHead`, and where needed `validateSearch: siteSearch` and `loaderDeps: siteSearchDeps`, all from `@/lib/site/route-options`. They never pass an inline function for these options.
  - Public routes fetch data in `loader`, never in `beforeLoad`.
  - Admin route files set no `head`; their components call `useDocumentTitle(title)`.
- **Public import rules (Biome, Task 1).** These cover `apps/web/src/routes/**` except admin, `apps/web/src/components/site/**` and `apps/web/src/lib/site/**`.
  - Never imported: `@/admin/**`; `@/api/generated/**`; `@tanstack/react-query`; `@base-ui/**`; `lucide-react`; `@/lib/utils`; and `@/components/ui/*` other than `@/components/ui/site`.
  - API calls go through `@/api/public/client`, and types come from `@/api/public/model`.
- Public pages are server-rendered (D-11). Every page shows its main content without JavaScript. Links, filters, tabs and pagination are plain links with query parameters, and search is a GET form, so none of them needs JavaScript.
- **Query parameters.** The HTML cache keys on these names only (Task 3):
  - `halaman`: page number, 1 to 9999;
  - `kategori`: Category id;
  - `waktu`: `lalu`, for past Events;
  - `jenis`: a document or search kind slug, in Task 9's tables;
  - `tahun`: four digits;
  - `q`: search words, only on `/cari`, which the cache bypasses.
- Public routes and their addresses:
  - `/` home;
  - `/profil`, with the anchors `#visi-misi` and `#indeks-desa`;
  - `/wilayah`, `/pemerintahan`, `/apbdes`, `/indeks-desa`;
  - `/berita` and `/berita/$slug`, `/pengumuman` and `/pengumuman/$slug`, `/agenda` and `/agenda/$slug`, `/galeri` and `/galeri/$slug`;
  - `/dokumen`, `/kontak`, `/cari`, `/halaman/$slug`;
  - the server routes `/sitemap.xml`, `/rss.xml` and `/robots.txt`.
  - Any other address renders the 404 page inside the site layout, with status 404.
- Detail loaders go through `loadDetail` (Task 6):
  - a lookup that answers `moved` throws a 301 redirect to the new Slug (D-25);
  - a 404 problem throws `notFound()`;
  - any other error propagates, so stale-if-error can serve a cached copy.
- Home sections and list blocks: a 404 answer (for example `welcome_empty`) or an empty list hides the section (D-58), and any other error fails the render. A degraded page is never cached.
- Dates are shown in the Village's time zone with WIB, WITA or WIT (`lib/village-time.ts`), as Indonesian long dates ("8 Desember 2026"). Rupiah amounts use `lib/rupiah.ts`.
- Every public page works at 390×844 (D-06), has zero axe violations (D-09), makes no third-party request before the visitor asks for the map or a video (D-20), and keeps the CSP nonce rule (D-36). Every new spec runs at 390×844 unless it says otherwise.
- e2e specs read the site seed (Task 2) and never content another spec writes. They sign in at most once per spec, because all specs share the per-IP sign-in burst of 20. Public specs never sign in.
- Public copy is Indonesian and follows `.prototype/public` (headings, labels, empty states). Each task gives the copy it adds.

## Review Focus

1. **The API is slow or down while a link spreads through WhatsApp.** A page rendered before is served from its stale copy with 200 and `x-cache: STALE` for up to 24 h. A page never rendered shows the Indonesian error page with 500 within about 5 s and never hangs. Tests `serves the stale copy when the render fails` and `purge drops stale copies` in `handler.test.ts`, and `server fetch times out after 5 s` in `fetcher.test.ts` (Task 3).
2. **Shared links carry tracking parameters** (`?fbclid=…`, `?utm_source=whatsapp`). They are served from the canonical page's cache entry, and the canonical link carries no query. Tests `tracking parameters share the canonical key` (Task 3) and `canonical keeps only the page's own parameters` in `seo.test.ts` (Task 1).
3. **An old link to an item whose Slug changed.** It answers 301 to the new address. An ended Announcement's old Slug answers 404 instead of a 301 that leads to a 404. Tests `old news slug redirects with 301` in `public-news.spec.ts`, and `ended_announcement_old_slug_is_not_moved` in `apps/api/tests/announcements.rs` (Task 6).
4. **A visitor sets the largest text size and high contrast on a 390-px phone.** Home and a News Post still fit the viewport (`scrollWidth <= clientWidth`), and the menu still opens and closes. The setting survives a reload and applies before first paint. Tests `largest text keeps pages within the viewport` in `public-site.spec.ts` (Task 4, extended to a News Post in Task 6).
5. **Search typed oddly**: empty, one letter, 101 characters, only punctuation (`!!!`), or quotes. The page answers 200 with the hint "Ketik minimal 2 huruf." or with results, never 500. A query longer than 100 characters is cut to 100 before the API call. Test `search tolerates odd input` in `public-info.spec.ts` (Task 9).

---

## File structure (end of R1-D)

New and changed files only.

```
apps/web/
  orval.config.ts                     second project: fetch client of the `public` tag     (Task 1)
  rsbuild.config.ts                   codeSplittingOptions: loader with component           (Task 1)
  .size-limit.cjs, lighthouserc.cjs                                                         (Tasks 1, 11)
  src/api/public/{client.ts,model/}   generated (fetch only)                                (Task 1)
  src/api/fetcher.ts                  5 s server timeout                                    (Task 3)
  src/router.tsx                      defaultPreload "intent", defaultNotFoundComponent     (Tasks 1, 4)
  src/lib/site/
    route-options.ts                  seoHead, siteSearch, siteSearchDeps                   (Task 1)
    seo.ts, origin.ts, structured-data.ts, xml.ts (+ tests)                             (Tasks 1, 6, 10)
    menu.ts, a11y.ts, load-detail.ts, search-params.ts, pagination.ts (+ tests)         (Tasks 4, 6)
  src/components/ui/site.tsx          SiteButton, SiteInput, SiteDialog (lean, no Base UI)  (Task 1)
  src/components/site/
    icons.tsx                         prototype icons, one export each                      (Task 1)
    header.tsx, footer.tsx, menu.tsx, a11y-launcher.tsx, a11y-panel.tsx (lazy),
    not-found.tsx, error-page.tsx, page-hero.tsx, pagination.tsx, chips.tsx,
    rich-text.tsx, share-links.tsx, lazy-village-map.tsx                             (Tasks 3–6)
    home/{hero,announcement-bar,tiles,news,events,gallery,apbdes,region,welcome,
          documents,contacts,partners}.tsx                                              (Task 5)
    lightbox.tsx (lazy)                                                                 (Task 7)
  src/components/village-map.tsx      markers follow --primary, Landmark popups             (Task 5)
  src/lib/youtube-facade.ts           modifier-click and focus                              (Task 6)
  src/server/{handler,html-cache,cache-key}.ts (+ tests)                                (Task 3)
  src/routes/__root.tsx               pre-paint script, error component                     (Tasks 3, 4)
  src/routes/_site/route.tsx          layout: Village, menu Pages, chrome                   (Task 4)
  src/routes/_site/{index,$}.tsx                                                        (Tasks 4, 5)
  src/routes/_site/berita/{index,$slug}.tsx, pengumuman/{index,$slug}.tsx                (Task 6)
  src/routes/_site/agenda/{index,$slug}.tsx, galeri/{index,$slug}.tsx                    (Task 7)
  src/routes/_site/{profil,wilayah,pemerintahan,indeks-desa}.tsx, halaman/$slug.tsx      (Task 8)
  src/routes/_site/{apbdes,dokumen,kontak,cari}.tsx                                      (Task 9)
  src/routes/{sitemap[.]xml,rss[.]xml,robots[.]txt}.ts                                   (Task 10)
  src/admin/document-title.ts; every src/routes/admin/**/*.tsx drops `head`              (Task 1)
  e2e/public-routes.ts, public-smoke.spec.ts                                            (Task 1)
  e2e/seed/{site-seed.ts,client.ts,run.ts}                                              (Task 2)
  e2e/public-site.spec.ts, fresh-site.spec.ts                                           (Task 4)
  e2e/public-home.spec.ts (rewritten)                                                   (Task 5)
  e2e/public-news.spec.ts, public-events.spec.ts, public-village.spec.ts,
      public-info.spec.ts, public-seo.spec.ts                                           (Tasks 6–10)
apps/api/
  src/content/announcements.rs        old Slug moves only while in effect                   (Task 6)
  src/sitemap.rs, src/http/sitemap.rs, tests/sitemap.rs                                 (Task 10)
infra/dev/stack.sh                    admin `isi`, web PRANATA_PUBLIC_ORIGIN                 (Tasks 2, 1)
infra/roles/pranata/templates/web.env.j2   PRANATA_PUBLIC_ORIGIN                            (Task 1)
load/seed.sh (wrapper), load/public.js (extended)                                       (Tasks 2, 11)
biome.json, justfile                                                                    (Tasks 1, 2)
```

Task order: 1 → 2 → 3 → 4 → 5 → 6. Then 7, 8 and 9 need only Task 6 and may run in any order. Task 10 needs 6 to 9, and Task 11 needs 5 to 10.

| Task | Needs | Why |
|---|---|---|
| 2 | 1 | the public client types for the seed constants |
| 3 | 1 | `cacheKey` reads the query names; the error page uses `components/ui/site` |
| 4 | 2, 3 | seed content for the chrome specs; the error page and stale copies |
| 5 | 4 | the layout, `PageHero`, `seoHead` |
| 6 | 5 | the layout and `seoHead`; the home page's shared cards |
| 7–9 | 6 | `loadDetail`, `Chips`, `Pagination`, `RichText`, `ShareLinks` |
| 10 | 6–9 | the sitemap lists every route |
| 11 | 5–10 | the full scenario and the Lighthouse URLs |

---

### Task 1: Public JS headroom and the two-tier budget

**Decisions:** D-08, D-11, D-13, D-38

**Files:**
- Create:
  - `apps/web/src/api/public/` (generated);
  - `src/lib/site/route-options.ts`, `src/lib/site/seo.ts`, `src/lib/site/seo.test.ts`, `src/lib/site/origin.ts`;
  - `src/components/ui/site.tsx`, `src/components/site/icons.tsx`, `src/admin/document-title.ts`;
  - `e2e/public-routes.ts`, `e2e/public-smoke.spec.ts`.
- Modify:
  - `apps/web/orval.config.ts`, `rsbuild.config.ts`, `src/router.tsx`;
  - `src/routes/index.tsx`, `src/routes/admin/route.tsx` and every `src/routes/admin/**/*.tsx` that sets `head`;
  - `src/components/village-map.tsx` (types only), `src/components/site/hero.tsx` (types only);
  - `e2e/public-home.spec.ts`, `.size-limit.cjs`, `biome.json`, `justfile` (`check-contract` paths), `infra/dev/stack.sh`, `infra/roles/pranata/templates/web.env.j2`.

**Interfaces:**
- Baseline, measured on `main` at 4fc6a9b:
  - The entry chunk is 115.8 KB gzip, of which about 110 KB is framework: react-dom 65, router-core 21, seroval 8, react-router 7, react 3, the rest Start, history and store.
  - Admin route stubs and their session import make up about 2.1 KB. Dropping only the admin `head` titles and importing `loadSession` lazily saves about 0.4 KB.
  - The home route's own chunk is 1.65 KB.
  - Record the new numbers in the PR.
- `orval.config.ts` gains a project `publicClient`:
  - input `../api/openapi.json` with `filters: { tags: ["public"] }`;
  - output `client: "fetch"`, `mode: "single"`, `target: "src/api/public/client.ts"`, `schemas: "src/api/public/model"`, `clean: true`;
  - the same `apiFetch` mutator and `fetch.includeHttpResponseReturnType: false`.
  - `just gen` writes both projects, and `check-contract` diffs `apps/web/src/api/public` too.
- `rsbuild.config.ts`: `tanstackStart({ server: { entry: "./server/entry.ts" }, router: { codeSplittingOptions: { defaultBehavior: [["loader", "component"], ["errorComponent"], ["notFoundComponent"]] } } })`.
- `src/router.tsx`: `defaultPreload: "intent"`. This prefetches the route chunk and its data on hover or touch, which hides the loader-split round trip on client navigation.
- `src/lib/site/origin.ts`: `export const siteOrigin: () => string`, an isomorphic function. On the server it returns `process.env.PRANATA_PUBLIC_ORIGIN` without a trailing slash, and throws at first use when the variable is unset. In the browser it returns `window.location.origin`.
  - `infra/dev/stack.sh` passes `PRANATA_PUBLIC_ORIGIN=$origin` to the web container, the same value the API gets. `web.env.j2` gets the same line as `api.env.j2`.
- `src/lib/site/seo.ts`:
  - `export type Seo = { title: string; description?: string | null; path: string; query?: Record<string, string>; image?: MediaRef | null; type?: "website" | "article"; jsonLd?: object[]; noindex?: boolean }`. `path` is the canonical path, `query` holds only the page's own parameters (for example `{ halaman: "2" }`), and `MediaRef` comes from `@/api/public/model`.
  - `export function textFromHtml(html: string | null | undefined): string | null`: tags removed, `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&#39;` decoded, whitespace collapsed; null when empty.
  - `export function buildHead(seo: Seo | undefined, village: { name: string; overview_html?: string | null } | null, origin: string): { meta: …[]; links: …[]; scripts: …[] }`. Per tag:
    - title: `"{seo.title} · Desa {name}"`, except for path `/`, where it is `"Desa {name} — Situs Resmi Pemerintah Desa"`;
    - `description` (or, when absent, `textFromHtml(village.overview_html)`), cut to 160 characters at a word boundary;
    - `link rel="canonical"`: origin, path, then the sorted `query`;
    - `og:title`, `og:description`, `og:url` (the canonical), `og:type`, `og:site_name` ("Desa {name}"), `og:locale` `id_ID`;
    - `og:image`: the absolute URL of the variant closest to 1200 px wide, with its `og:image:width`;
    - `twitter:card`: `summary_large_image` with an image, `summary` without;
    - `robots: noindex` when asked;
    - one `application/ld+json` script per `jsonLd` entry, with `<` escaped as `\u003c`.
  - `buildHead(undefined, null, …)` returns only the default title "Pranata". `export function notFoundHead(village)` returns the title "Halaman tidak ditemukan · Desa {name}" and `robots: noindex`.
- `src/lib/site/route-options.ts`:
  - `export function seoHead(ctx: { matches: { routeId: string; loaderData?: unknown }[]; loaderData?: unknown })`. It reads `seo` from `ctx.loaderData`, and the Village from the match whose `routeId` is `"/_site"` (until Task 4, from `ctx.loaderData.village`), then calls `buildHead(…, siteOrigin())`. When the match has no `seo` because its loader threw `notFound()` (`ctx.match.status === "notFound"`), it returns `notFoundHead(village)`.
  - `export function siteSearch(search: Record<string, unknown>): SiteSearch`. It keeps the string values of `halaman`, `kategori`, `waktu`, `jenis`, `tahun` and `q`, and drops everything else. `type SiteSearch = Partial<Record<"halaman" | "kategori" | "waktu" | "jenis" | "tahun" | "q", string>>`.
  - `export function siteSearchDeps({ search }: { search: SiteSearch }): SiteSearch`.
- `src/components/ui/site.tsx`: lean primitives with no `@base-ui`, no `cva` and no `tailwind-merge`. Classes are joined with a local `join(...parts)`.
  - `SiteButton` (`variant: "primary" | "outline" | "ghost" | "icon"`, native `<button type="button">` unless `type` is given).
  - `SiteInput` (native `<input>`, forwards every attribute).
  - `SiteDialog` (native `<dialog>`):
    - props `open`, `onClose`, `label`, `className`, `children`;
    - it calls `showModal()` when `open` turns true and `close()` when it turns false;
    - Escape and a click on the backdrop call `onClose`;
    - focus returns to the opener on close.
  - These are the only form controls public code uses (D-38, ADR 0008).
- `src/components/site/icons.tsx`: one named export per prototype icon in use (`IconSearch`, `IconMenu`, `IconClose`, `IconArrow`, `IconExternal`, `IconDownload`, `IconPin`, `IconPhone`, `IconMail`, `IconClock`, `IconCalendar`, `IconChevron`, `IconAccess`, `IconImage`, `IconShare`, `IconLink`, `IconLeft`, `IconAlert`, `IconBuilding`, `IconUsers`, `IconNews`, `IconFile`, `IconChart`, `IconMegaphone`). Each takes the path data from `.prototype/public/site.js`, a 24-unit viewBox, `aria-hidden="true"`, `stroke="currentColor"` and `className`. Add icons as later tasks need them.
- `src/admin/document-title.ts`: `export function useDocumentTitle(title: string): void`. It sets `document.title = "{title} · Admin Pranata"` in an effect. Every admin route moves the title of its `head` into its component unchanged, and `src/routes/admin/route.tsx` imports `@/admin/session` inside `beforeLoad`.
- `src/routes/index.tsx` follows the pattern. Its loader returns `{ village, seo: { title: "Beranda", path: "/" } }`, and it sets `head: seoHead`. The description falls back to the overview.
- Generated public types replace `@/api/generated/model` in `village-map.tsx` and `components/site/*` (the shapes are identical).
- `biome.json`:
  - The existing public-route override becomes the public-code override of the Global Constraints, with its `includes` extended to `apps/web/src/components/site/**` and `apps/web/src/lib/site/**`.
  - New `noRestrictedImports` groups, each with the message "Public code stays lean (D-08); see plan R1-D Task 1":
    - `["@/api/generated", "@/api/generated/**"]`;
    - `["@tanstack/react-query"]`;
    - `["@base-ui/**"]`;
    - `["lucide-react"]`;
    - `["@/lib/utils"]`;
    - `["@/components/ui/*", "!@/components/ui/site"]`.
- `e2e/public-routes.ts`: `export function publicRoutes(): { path: string; heading: string | RegExp; text?: string }[]`. It starts as `[{ path: "/", heading: VILLAGE_HEADING }]`, and from Task 2 it reads seed slugs. Later tasks append.
- `e2e/public-smoke.spec.ts` checks each route of `publicRoutes()` at 390×844:
  - `smoke {path}`: status 200, the `h1` matches, and zero axe violations;
  - `{path} renders without javascript` (D-11): in a context with JavaScript disabled, the `h1`, and `text` when given, are visible;
  - `{path} stays within the js budget`: every script response is summed, with `gzipBytes` moved here from `public-home.spec.ts`. The total is at most 130_000, and the test logs `public js {path}: {bytes} bytes gzip in {files} files ({preloads} modulepreload)` (R0 carry-over: the modulepreload count);
  - `{path} makes no third-party requests`.
  - `public-home.spec.ts` loses its budget test and keeps the CSP and header tests.
- `.size-limit.cjs`: the limit stays `"120 KB"`. The comment names the two tiers and points at `public-smoke.spec.ts`.

- [ ] **Step 1: Failing tests.**
  - `src/lib/site/seo.test.ts`:
    - `home title names the village`;
    - `page title gets the village suffix`;
    - `canonical keeps only the page's own parameters` (`{ path: "/berita", query: { halaman: "2" } }` → `https://desa.example/berita?halaman=2`);
    - `description is cut at a word boundary to 160`;
    - `og image picks the variant closest to 1200 and is absolute`;
    - `json-ld escapes the closing script tag` (`"</script>"` never appears in the output);
    - `description falls back to the overview text` (`<p>Desa &amp; warga</p>` → `Desa & warga`);
    - `missing seo gives only the default title`, and `not found head is noindex`.
  - `e2e/public-smoke.spec.ts` with `/` only. It fails until the route uses the new pattern: the "budget" assertion passes today, so the failing part is the `og:url` check `smoke /` adds, `meta[property="og:url"]` = `${ORIGIN}/`.
- [ ] **Step 2: Run** `cd apps/web && bunx rstest run src/lib/site` → FAIL (module missing).
- [ ] **Step 3: Implement.** Do Orval and `just gen` first, then the router and plugin options, the shared route options, the lean primitives, the admin titles and the lint rules. Run `just lint`: any public import that breaks the new rules is fixed, not suppressed.
- [ ] **Step 4: Run** `just check-web`, `just check-contract`, `cd apps/web && bun run build && bun run size` → the entry is at most 120 KB (expect about 115.4 KB). Then `just e2e` → PASS, including `admin-menu.spec.ts` (titles unchanged).
- [ ] **Step 5: Commit** in four commits:
  - `build(web): generate a fetch-only client for the public endpoints`;
  - `perf(web): split route loaders and keep route options shared`;
  - `perf(web): move admin page titles out of the entry chunk`;
  - `test(web): gate every public route at 130 KB of first-load javascript`.

### Task 2: Site seed for e2e, perf and load

**Decisions:** D-02, D-40, D-58

**Files:**
- Create `apps/web/e2e/seed/site-seed.ts`, `e2e/seed/client.ts`, `e2e/seed/run.ts`.
- Modify `load/seed.sh` (it becomes a wrapper), `infra/dev/stack.sh`, `justfile` (`e2e` runs the seed), `e2e/stack.ts`, `e2e/public-routes.ts`, `e2e/public-home.spec.ts`, `e2e/axe.ts`, `e2e/village.spec.ts`.

**Interfaces:**
- `infra/dev/stack.sh` creates a seventh Administrator `isi` ("Admin Isi"), whose link goes to `target/e2e/access-link-seed.txt`. `e2e/stack.ts` exports `SEED_ADMIN_USERNAME = "isi"`, `SEED_ADMIN_PASSWORD = "isi-password-123"` and `seedAdminAccessLink()`.
- `e2e/seed/client.ts`: `export class SeedClient`, built with `static async signIn(origin: string, accessLink: string, username: string, password: string): Promise<SeedClient>`. It redeems the link, signs in once, and keeps the cookie and the CSRF token. It offers:
  - `get<T>(path)`, `post<T>(path, body)`, `put<T>(path, body)`, `patch<T>(path, body)`;
  - `upload(path, kind, file)`;
  - `waitReady(assetId)`, which polls up to 60 s.
  - Paths come from the generated `get…Url()` helpers, so a contract change breaks the seed at type-check time.
  - TLS goes through Bun's `fetch(…, { tls: { rejectUnauthorized: false } })` (Caddy's internal CA).
- `e2e/seed/site-seed.ts`: `export const SEED`, every title and text the specs assert, in synthetic Indonesian with no real village names (D-02). It covers:
  - Village Settings: primary colour `#7a2e0e`, office contact and address, office hours Monday–Thursday 08:00–15:00 and Friday 08:00–11:00, a Facebook link, and **no** `service_url` (D-04);
  - Vision, three missions and an RPJMDes period;
  - the overview `"Ringkasan desa dari benih situs."`;
  - government: an active village head Tenure, an ended earlier head (for the past heads list and D-24), a secretary, and the Institution "Badan Permusyawaratan Desa" (abbreviation "BPD") with two members;
  - Indeks Desa Editions 2023 (IDM scale) and 2024 (Indeks Desa scale);
  - map: office point, facts (area, elevation, distance, borders), two Landmarks and the boundary from `fixtures/boundary-polygon.geojson`;
  - the Category "Pertanian";
  - eleven published News Posts, so the list has two pages at 9 per page:
    - the newest, `"Musyawarah desa tetapkan kegiatan prioritas & anggaran"`, has a cover and a YouTube embed;
    - one has no cover;
    - one is in "Pertanian";
    - one more News Post stays Draft;
  - one News Post published, then given a new Slug explicitly. Its old Slug goes in `site-seed.json` as `movedNewsSlug`;
  - an Announcement in effect (from yesterday to 30 days ahead) and an ended one (from 30 to 2 days ago), both published. The ended one also gets a Slug change, and its old Slug goes in `endedAnnouncementOldSlug`;
  - Events: upcoming (7 days ahead), upcoming and cancelled with a note (10 days ahead), and past (7 days ago);
  - Pages `"Sejarah Desa"` (menu `profile`) and `"Layanan Kependudukan"` (menu `information`);
  - an Album of three photos;
  - the Contact Category "Darurat" with two Important Contacts;
  - a Transparency Document of type `apbdes` for 2026, from `fixtures/doc.pdf`;
  - APBDes 2026: version 1 and the Semester I realisation;
  - two Partners with logos and two Quick Links (`/apbdes`, `/agenda`);
  - the Home Hero: photo, heading `"Desa yang terbuka untuk warganya"` and lead;
  - the Head's Welcome: two paragraphs, the second with a single line break inside, and a portrait.
  - Photos reuse `fixtures/gps-photo.jpg`. Dates are computed from the run time in the Village's zone.
- `e2e/seed/run.ts` (`bun apps/web/e2e/seed/run.ts`):
  - It seeds the main pod through the API in an order that respects references.
  - It then writes `target/e2e/site-seed.json`: `{ newsSlug, newsNoCoverSlug, movedNewsSlug, movedNewsTarget, newsSlugs, announcementSlug, endedAnnouncementOldSlug, eventSlug, cancelledEventSlug, pastEventSlug, pageSlugs: { history, information }, albumSlug, categoryId }`. Detail routes and the lists read these values.
  - When a News Post with `SEED.news[0].title` already exists, it prints "seed: already seeded" and exits 0.
  - It uses one sign-in.
- `load/seed.sh` becomes `exec bun "$root/apps/web/e2e/seed/run.ts"`, so `just perf` and `just load` get the same content. `just e2e` runs it after `stack.sh up`.
- `e2e/stack.ts`: `export function siteSeed(): SiteSeedFile` reads `target/e2e/site-seed.json`. `publicRoutes()` keeps `/` with `VILLAGE_HEADING` until Task 5.
- `public-home.spec.ts` stops reading `OVERVIEW_TEXT`; its no-JS test asserts only `VILLAGE_HEADING`, which no spec writes. That removes its order dependency on `admin-profile.spec.ts` (R0 carry-over). Task 5 moves it to the seeded hero heading and news.
- `e2e/axe.ts`: `analyzeAxe` waits at most 5 s for animations, through `waitForFunction(…, null, { timeout: 5_000 })` with the timeout caught, then analyses anyway (R1-A carry-over).
- `e2e/village.spec.ts`: `test.describe.configure({ mode: "serial", retries: 0 })`. A retry of a serial block starts mid-state, so it fails instead of passing by accident (R1-B carry-over).

- [ ] **Step 1: Failing test.** `public-home.spec.ts` `seeded news post is public`: `request.get("/api/public/news/" + siteSeed().newsSlug)` → 200 and the title `SEED.news[0].title`.
- [ ] **Step 2: Run** `just e2e` → FAIL (nothing seeded).
- [ ] **Step 3: Implement** the client, the seed and the wrappers.
- [ ] **Step 4: Run** `just e2e` → PASS. Run it twice in a row on one stack (`stack.sh up`, then `load/seed.sh` twice) → the second run prints "already seeded". `just perf` → PASS.
- [ ] **Step 5: Commit** in three commits:
  - `test(web): seed the public site content through the api`;
  - `test(web): read the site seed instead of another spec's writes`;
  - `test(web): bound the axe animation wait and stop serial retries`.

### Task 3: SSR resilience and HTML cache fixes

**Decisions:** D-12, D-11, D-36, D-07

**Files:**
- Create `apps/web/src/server/cache-key.ts`, `src/server/cache-key.test.ts`, `src/components/site/error-page.tsx`.
- Modify `src/server/{handler,html-cache,entry}.ts`, `src/server/{handler,html-cache}.test.ts`, `src/api/fetcher.ts`, `src/api/fetcher.test.ts`, `src/routes/__root.tsx`, `src/routes/index.tsx` (503 page), `e2e/admin-profile.spec.ts`.

**Interfaces:**
- `fetcher.ts`: on the server, a request without its own `signal` gets `AbortSignal.timeout(5_000)`. A timeout or a refused connection throws `ApiError(504, null)` with `code` `"api_unavailable"`. The browser path is unchanged (R0 carry-over: SSR fetch timeout).
- `html-cache.ts`:
  - `type CachedPage = { html: string; headers: [string, string][] }`.
  - `set(key, page)`, `get(key): CachedPage | undefined` (fresh only), `getStale(key): CachedPage | undefined`. The last returns an expired copy no older than `staleMs` (24 h by default), and `purgeAll()` drops fresh and stale copies alike.
  - Options gain `staleMs`. The LRU bound counts entries, fresh or stale.
- `handler.ts`:
  - Kept headers: `link` and `cache-control` are stored with the page and sent on a HIT (R0 carry-over).
  - When a cacheable request renders with status 500 or above, or the render throws, and `getStale(key)` has a copy, it answers that copy with 200 and `x-cache: STALE`. Otherwise it answers the render (the error page) with `x-cache: MISS`.
  - A leader render that throws rejects its followers and clears the in-flight entry.
- `cache-key.ts`: `export function cacheKey(url: URL): string | null` (`null` = bypass).
  - It returns `null` for `/cari`, and for any allowlisted parameter whose value fails its pattern:
    - `halaman`: `^[1-9]\d{0,3}$`;
    - `kategori`: a UUID;
    - `waktu`: `lalu`;
    - `jenis`: `^[a-z-]{2,30}$`;
    - `tahun`: `^\d{4}$`.
  - Otherwise the key is the pathname plus the allowlisted parameters sorted by name. Every other parameter is dropped, which closes the R0 cache-busting churn.
  - The handler uses it in place of `pathname + search`.
- `components/site/error-page.tsx`: `ErrorPage`, standalone with no loader data:
  - a skip link, a brand line "Situs desa", and an `h1` "Maaf, halaman ini sedang tidak dapat dimuat.";
  - the text "Coba muat ulang beberapa saat lagi.";
  - links "Muat ulang" (the same URL) and "Kembali ke beranda".
  - `__root.tsx` sets `errorComponent: ErrorPage`, and Start answers 500.
- The 503 page "Situs desa belum disiapkan." gains the skip link and the brand line (R0 carry-over).

- [ ] **Step 1: Failing tests.**
  - `html-cache.test.ts`: `stale copy is served within the stale window and not after`; `purge drops stale copies`.
  - `handler.test.ts`:
    - `hit keeps link and cache-control`;
    - `serves the stale copy when the render fails` (500, and also a throwing render);
    - `serves the error page when there is no stale copy`;
    - `tracking parameters share the canonical key` (`/berita?utm_source=wa` after `/berita` → HIT);
    - `search bypasses the cache`;
    - `a throwing leader render rejects followers and clears inflight` (R0 carry-over).
  - `cache-key.test.ts` has one case per pattern.
  - `fetcher.test.ts`: `server fetch times out after 5 s` (fake timers, a never-resolving fetch → `ApiError` 504 `api_unavailable`).
  - `e2e/admin-profile.spec.ts`: the purge test asserts `x-cache: HIT` on a second GET before the save, then a MISS with the new text after it (R0 carry-over).
- [ ] **Step 2: Run** `cd apps/web && bunx rstest run src/server src/api` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in three commits:
  - `fix(web): time out server api calls after five seconds`;
  - `feat(web): serve stale pages when rendering fails`;
  - `fix(web): key the html cache on the parameters pages read`.

### Task 4: Site layout, header, menu, footer, accessibility panel and 404

**Decisions:** D-03, D-04, D-06, D-09, D-20, D-36, D-38, D-02

**Files:**
- Create:
  - `apps/web/src/routes/_site/route.tsx`, `src/routes/_site/$.tsx`;
  - `src/lib/site/{menu,a11y}.ts` with tests;
  - `src/components/site/{menu,a11y-launcher,a11y-panel,not-found,page-hero}.tsx`;
  - `e2e/public-site.spec.ts`, `e2e/fresh-site.spec.ts`.
- Move `src/routes/index.tsx` to `src/routes/_site/index.tsx`.
- Modify `src/components/site/{header,footer}.tsx`, `src/routes/__root.tsx`, `src/router.tsx`, `src/styles.css`, `playwright.config.ts`.

**Interfaces:**
- `_site/route.tsx`:
  - The loader returns `{ village: VillageProfile | null, menuPages: PublicPageLink[] }` from `getPublicVillage()` and `listPublicPages()` in parallel.
  - On `village_not_initialized` it sets 503 and returns `{ village: null, menuPages: [] }`, and the component shows the 503 page.
  - The component renders the skip link "Langsung ke konten", `SiteHeader`, `<main id="konten">` with `Outlet`, `SiteFooter` and `A11yLauncher`.
  - The wrapper `div` sets `style={{ "--primary": settings.primary_colour }}` when one is set. `styles.css` derives `--primary-dark` and `--ring` from `--primary` with `color-mix`.
  - `notFoundComponent: NotFound`.
- `_site/index.tsx` stops calling `getPublicVillage`; the home reads the Village from the layout (`useLoaderData({ from: "/_site" })`).
- `_site/$.tsx` (splat): its loader throws `notFound()`, so unknown addresses get the 404 inside the layout with status 404. `router.tsx` sets `defaultNotFoundComponent: NotFound` for routes outside `_site`.
- `NotFound`: `h1` "Halaman tidak ditemukan", the text "Alamat yang Anda buka tidak ada atau sudah dipindahkan.", the search form, and links to Beranda, Berita and Kontak. Its head is `notFoundHead` (through `seoHead`, Task 1).
- `lib/site/menu.ts`: `export type MenuEntry = { label: string; to?: string; children?: { label: string; hint?: string; to: string }[] }` and `export function buildMenu(pages: PublicPageLink[]): MenuEntry[]`. The fixed entries follow `.prototype/public/site.js`, and Pages are appended to their `parent_menu` group in API order:
  - "Beranda" `/`;
  - "Profil": Profil Desa `/profil`, Visi & Misi `/profil#visi-misi`, Wilayah & Peta `/wilayah`, then `profile` Pages;
  - "Pemerintahan": `/pemerintahan`, which becomes a group with "Struktur pemerintahan" first when `government` Pages exist;
  - "Data Desa": APBDes `/apbdes`, Indeks Desa `/indeks-desa`, then `village_data` Pages. There is no "Data Penduduk" (D-04);
  - "Informasi": Berita, Pengumuman, Agenda, Galeri, then `information` Pages;
  - "Dokumen" `/dokumen`;
  - "Kontak" `/kontak`.
  - The hints are the prototype's `<small>` texts.
- `SiteHeader({ village, menu })`:
  - topbar "Situs Resmi Pemerintah Desa {name}" and the hours summary from `groupOfficeHours`;
  - brand: the logo, or two initials of the name, with "Desa {name}" and "Kab. {regency}, {province}";
  - `SiteMenu`:
    - `<nav aria-label="Menu utama">`, where groups are `<details>`, one open at a time, closed by an outside click or Escape;
    - on screens under 64 rem, a `SiteButton variant="icon"` with `aria-expanded`, `aria-controls="menu"` and the labels "Buka menu" / "Tutup menu" opens the drawer, and the body does not scroll;
    - the current page has `aria-current="page"`;
  - a link "Cari" to `/cari`;
  - a "Layanan Desa" link (`target="_blank"`, `rel="noopener"`), only when `settings.service_url` is set (D-04).
- `SiteFooter({ village })`:
  - office address, phone and email;
  - "Jam pelayanan" from `groupOfficeHours`;
  - the social links;
  - "Jelajahi" with the prototype's nine links;
  - the "Layanan desa" block only with `service_url`;
  - "© {year} Pemerintah Desa {name}" and "Dikelola dengan Pranata".
- Accessibility panel (D-09):
  - `lib/site/a11y.ts`:
    - `export const A11Y_STORAGE_KEY = "a11y"`;
    - `export type A11yState = { size?: "87.5%" | "112.5%" | "125%"; contrast?: boolean; solid?: boolean; underline?: boolean; spacing?: boolean }`;
    - `export function applyA11y(state: A11yState, root: HTMLElement): void`, which sets `font-size` and the classes `a11y-contrast`, `a11y-solid`, `a11y-underline` and `a11y-spacing`;
    - `export const A11Y_PREPAINT: string`, the minified inline script that reads storage and applies the state, inside `try`.
  - `__root.tsx` renders `<script nonce={NONCE_PLACEHOLDER} suppressHydrationWarning dangerouslySetInnerHTML={{ __html: A11Y_PREPAINT }} />` first in `<head>` (D-36: the handler rewrites the nonce).
  - `A11yLauncher` is a fixed `SiteButton` (label "Buka pengaturan aksesibilitas") that loads `a11y-panel.tsx` with `import()` on first click, or at once when the hash is `#aksesibilitas`.
  - `A11yPanel` copies the prototype panel:
    - its texts: "Aksesibilitas", "Ukuran teks" (A−, A, A+, A++), "Tampilan", "Kontras tinggi", "Matikan efek kaca", "Garis bawahi tautan", "Jarak teks lebih lega", "Pengaturan tersimpan di perangkat ini." and "Atur ulang";
    - the switches are `SiteButton role="switch"`;
    - Escape closes it, and focus goes to the close button on open and back to the launcher on close.
  - `styles.css` ports the prototype's `.a11y-*` rules for the public surface.
- `PageHero({ title, crumbs, lead? })`: the prototype's `page-hero` with the breadcrumb `nav aria-label="Breadcrumb"`. Later pages use it.
- `playwright.config.ts` adds a project `fresh-site` (`testMatch: /fresh-site\.spec\.ts/`, `dependencies: ["chromium"]`). It runs after `setup.spec.ts` has created the Village on the `--no-init` pod.

- [ ] **Step 1: Failing tests.**
  - `menu.test.ts`:
    - `fixed menu without pages`;
    - `pages join their menu in order`;
    - `government pages turn pemerintahan into a group`;
    - `no population entry` (D-04).
  - `a11y.test.ts`: `apply sets size and classes` and `prepaint survives broken storage`. The script is evaluated with a throwing `localStorage`.
  - `e2e/public-site.spec.ts`:
    - `primary colour comes from settings`: the computed `--primary` on the wrapper is `rgb(122, 46, 14)`;
    - `no layanan desa button and no population menu` (D-04);
    - `mobile menu opens, closes on escape and returns focus to its button`;
    - `desktop dropdowns are keyboard operable` at 1280×800: Tab to "Profil", Enter, ArrowDown or Tab into the links, Escape closes;
    - `accessibility panel loads on demand and persists before first paint`: no panel chunk is requested before the click; choose A++ and "Kontras tinggi", then reload; `page.evaluate` at `domcontentloaded` sees `font-size: 125%` and the class;
    - `largest text keeps pages within the viewport` (home);
    - `unknown address is a 404 inside the layout`: `GET /tidak-ada` → status 404, the `h1`, and the header nav present.
  - `e2e/fresh-site.spec.ts` (`NOINIT_ORIGIN`): `fresh site shows only the hero and no population or service button` (D-04, D-58). No `main section` has an `h2` yet, and axe finds zero violations. Task 5 changes the expectation to the hero plus "Akses cepat", the one section that is never empty.
- [ ] **Step 2: Run** `just e2e` → FAIL.
- [ ] **Step 3: Implement.** The copy is the prototype's, with the village data from the API.
- [ ] **Step 4: Run** `just check-web`, `just e2e` → PASS. Run `bun run size` → record the result.
- [ ] **Step 5: Commit** in three commits:
  - `feat(web): add the public site layout with header, menu and footer`;
  - `feat(web): add the accessibility panel, applied before first paint`;
  - `feat(web): answer unknown addresses with a real 404 page`.

### Task 5: Home page sections

**Decisions:** D-58, D-04, D-57, D-24, D-26, D-06, D-09, D-20, D-08

**Files:**
- Create `apps/web/src/components/site/home/{hero,announcement-bar,tiles,news,events,gallery,apbdes,region,welcome,documents,contacts,partners}.tsx` and `src/components/site/lazy-village-map.tsx`.
- Modify `src/routes/_site/index.tsx`, `src/components/village-map.tsx`, `src/components/site/hero.tsx` (deleted once `home/hero.tsx` replaces it), `src/styles.css`, `e2e/public-home.spec.ts`, `e2e/fresh-site.spec.ts`, `e2e/public-routes.ts`, `e2e/admin-profile.spec.ts` (hero locator).

**Interfaces:**
- The home loader calls these in parallel and hides a section on 404 or empty:
  - `listPublicAnnouncements()`;
  - `listPublicNews({ page: 1 })`, first 4;
  - `listPublicEvents({ when: "upcoming" })`, first 3;
  - `listPublicAlbums({ page: 1 })`, first 4;
  - `getPublicApbdes()`, where 404 hides the section;
  - `getPublicVillageMap()`;
  - `getPublicGovernment()`;
  - `getPublicWelcome()`, where 404 `welcome_empty` hides it;
  - `listPublicDocuments({ page: 1 })`, first 3;
  - `getPublicContacts()`, the first 4 contacts across groups;
  - `getPublicPartners()`;
  - `getPublicQuickLinks()`.
  - The Village comes from the layout's loader data, so the home loader does not wait for it. No `getPublicHome` aggregate (R1-C carry-over: Task 11 decides).
- Sections, in D-58 order, each a `<section aria-labelledby>` with an `h2`. The "Semua …" links go to the list pages:
  1. `HomeHero`:
     - the hero photo with `srcset`;
     - the eyebrow "Selamat datang di situs resmi", written in sentence case and set uppercase by CSS `uppercase` (R0 carry-over);
     - `h1`: `home_hero.heading`, or "Desa {name}";
     - the lead, and the button when set;
     - a search form `action="/cari"` with `SiteInput name="q"` (label "Cari informasi desa", placeholder "Cari berita, pengumuman, dokumen…") and `SiteButton type="submit"` "Cari";
     - the Quick Links as chips.
  2. `AnnouncementBar`: the first current Announcement, "Pengumuman" with its title linking to `/pengumuman/{slug}`, and "Semua pengumuman".
  3. `Tiles`: the prototype's five fixed tiles (Profil Desa, Pemerintahan, Berita, Agenda Kegiatan, Dokumen). This section is always shown.
  4. `LatestNews`: "Berita terbaru", the first card large.
  5. `UpcomingEvents`: "Agenda mendatang", with a "Dibatalkan" badge on cancelled ones (D-26).
  6. `Gallery`: "Galeri", with "{n} foto".
  7. `ApbdesSummary`: "APBDes {tahun}", "Versi …", totals for Pendapatan, Belanja and Pembiayaan netto, and bars per bidang from `spending_shares`. Bars are CSS widths, with no chart library.
  8. `Region`:
     - "Wilayah desa": area, elevation, distance, the counts of Hamlets (with `hamlet_term`), RW and RT, and the borders;
     - `LazyVillageMap`;
     - "Petunjuk arah" (`directions_url`, `target="_blank"`), only when the office is set;
     - the section is hidden when there are no facts and no office.
  9. `Welcome`:
     - "Sambutan Kepala Desa": portrait and paragraphs, where a single line break inside a paragraph is kept by `white-space: pre-line` (R1-C carry-over);
     - the signer "{nama} · {jabatan}", with "({mulai}–{selesai})" when the Tenure has ended (D-24);
     - "Perangkat desa" (an `h3`): the head and up to three officials, with the link "Struktur lengkap".
     - The block is hidden when both halves are empty.
  10. `LatestDocuments`: "Dokumen terbaru", with `download="{file.name}"` and the size.
  11. `ImportantContacts`: "Kontak penting", `tel:` links whose `aria-label` is "Telepon {nama}, {nomor}".
  12. `Partners`: "Mitra desa", logos with `alt` = name, a link only when `url` is set.
  - No "Data penduduk" section exists anywhere (D-04).
- `LazyVillageMap({ map, label })`:
  - it renders a static placeholder: the office point label, the attribution text, and a `SiteButton` "Tampilkan peta interaktif";
  - on click, or when an `IntersectionObserver` sees the section within 200 px of the viewport, it imports `@/components/village-map` and renders it with `tile`, `office`, `landmarks` and `boundary`;
  - before that, no Leaflet chunk and no tile request (D-57, D-20, D-08).
- `VillageMap` (R1-B carry-over):
  - The marker SVGs take their fill from `getComputedStyle(container).getPropertyValue("--primary")`, falling back to `#006d4b`.
  - Landmark markers get `title`, `alt`, `keyboard: true` and `bindPopup("<strong>{name}</strong><br>{category label}")`, built with `textContent` so names are escaped. The labels come from `lib/landmark-labels.ts`.
  - The admin map keeps working.

- [ ] **Step 1: Failing tests.** In `e2e/public-home.spec.ts`:
  - `sections appear in order`: the `h2` texts of `main section` equal `["Pengumuman", "Akses cepat", "Berita terbaru", "Agenda mendatang", "Galeri", "APBDes 2026", "Wilayah desa", "Sambutan Kepala Desa", "Dokumen terbaru", "Kontak penting", "Mitra desa"]`, after the hero's `h1`. The tiles' `h2` "Akses cepat" is visually hidden;
  - `cancelled event is labelled` on the home card;
  - `map loads only on interaction`: no request for `leaflet` and no tile host after `networkidle`; after a click on "Tampilkan peta interaktif", tile requests go to the tile host of `getPublicVillageMap`;
  - `directions link has the office coordinates`;
  - `welcome keeps a single line break`: the second paragraph's `innerText` contains `\n`;
  - `welcome is signed by the seeded village head` (D-24);
  - `renders content without javascript` now asserts `SEED.hero.heading` and `SEED.news[0].title`, and `publicRoutes()` switches `/` to `SEED.hero.heading`;
  - `no population section` (D-04).
  - `fresh-site.spec.ts`: `fresh site shows only the hero and no population or service button` now expects the hero plus "Akses cepat".
  - `public-smoke.spec.ts` already covers axe, no-JS and the budget for `/`.
- [ ] **Step 2: Run** `just e2e` → FAIL.
- [ ] **Step 3: Implement.** If the home budget test fails, look first at shared imports (an icon set, a date library, `VillageMap` imported statically), not at the 130 KB limit.
- [ ] **Step 4: Run** `just check-web`, `just e2e`, `just perf` → PASS. Record the home total and the Lighthouse score.
- [ ] **Step 5: Commit** in three commits:
  - `feat(web): build the home page sections in their fixed order`;
  - `feat(web): load the village map on demand on public pages`;
  - `fix(web): colour map markers from the village colour and describe landmarks`.

### Task 6: News and Announcements pages

**Decisions:** D-03, D-25, D-26, D-17, D-19, D-20, D-09, D-06

**Files:**
- Create:
  - `apps/web/src/routes/_site/berita/{index,$slug}.tsx`, `src/routes/_site/pengumuman/{index,$slug}.tsx`;
  - `src/lib/site/{load-detail,pagination,structured-data}.ts` with tests;
  - `src/components/site/{pagination,chips,rich-text,share-links}.tsx`;
  - `e2e/public-news.spec.ts`.
- Modify `src/lib/youtube-facade.ts` and its test, `apps/api/src/content/announcements.rs`, `apps/api/tests/announcements.rs`, `e2e/public-routes.ts`, `e2e/public-site.spec.ts`.

**Interfaces:**
- `lib/site/load-detail.ts`: `export async function loadDetail<T>(lookup: () => Promise<{ result: "found"; item: T } | { result: "moved"; slug: string }>, to: "/berita/$slug" | "/pengumuman/$slug" | "/agenda/$slug" | "/galeri/$slug" | "/halaman/$slug"): Promise<T>`.
  - `moved` → `throw redirect({ to, params: { slug }, statusCode: 301 })`;
  - `ApiError` 404 → `throw notFound()`.
- `lib/site/pagination.ts`:
  - `export function pageParam(value: string | undefined): number`: 1 when absent or invalid.
  - `export function pageLinks(current: number, total: number, perPage: number): (number | "gap")[]`: first, last, current ±1 and gaps.
- `Pagination({ current, total, perPage, label })`: `nav aria-label={label}` with links that keep the other allowlisted parameters, and `aria-current="page"`.
- `Chips({ label, items, current })`: links with `aria-current` (prototype `filters`).
- `RichText({ html })`: the `.rte-content` / `.overview` wrapper for API HTML. It installs the YouTube facade.
- `ShareLinks({ title, url })`: links "WhatsApp" (`https://wa.me/?text=`) and "Facebook" (sharer). "Salin tautan" is a `SiteButton` that uses `navigator.clipboard` and announces "Tautan disalin." in an `aria-live` region. The links are third-party only when clicked.
- `structured-data.ts`:
  - `export function articleJsonLd(post: PublicNewsPost, url: string, village: string): object`: `NewsArticle` with headline, datePublished, dateModified, image and publisher.
  - `export function eventJsonLd(event: PublicEvent, url: string): object`: `Event`, with `eventStatus` `EventCancelled` when cancelled, and `location.name`. Task 7 uses it.
- `/berita`:
  - `PageHero` "Berita desa";
  - a search form `action="/cari"` with a hidden `jenis=berita`;
  - category chips ("Semua" and each `getPublicCategories()` entry, via `?kategori=`);
  - nine cards per page;
  - `Pagination` "Halaman berita";
  - empty: "Belum ada berita." With a page past the end, "Tidak ada berita di halaman ini." and a link to page 1, still 200.
  - `seo.query` keeps `halaman` above 1 and `kategori`.
- `/berita/$slug`:
  - `loadDetail(() => getPublicNews(params.slug), "/berita/$slug")`;
  - breadcrumb, category, date, the cover with its caption, `RichText` and `ShareLinks`;
  - "Berita lainnya": three cards from `listPublicNews({ page: 1 })` other than this one;
  - `seo` `type: "article"` with the cover and `articleJsonLd` (D-19).
- `/pengumuman`: the current Announcements ("Berlaku {mulai}–{selesai}"); empty: "Tidak ada pengumuman yang sedang berlaku."
- `/pengumuman/$slug`: `loadDetail(() => getPublicAnnouncement(params.slug), "/pengumuman/$slug")`, the period and `RichText`.
- API (R1-C carry-over): `getPublicAnnouncement` answers `moved` only when the target Announcement is Published and in effect, and 404 `not_found` otherwise.
- `youtube-facade.ts` (R0 carry-over):
  - a click with Ctrl, Meta, Shift or Alt, or with a non-primary button, is left to the browser;
  - after the swap the iframe gets `tabIndex = 0` and focus.
- `public-routes.ts` adds `/berita`, `/berita/{newsSlug}`, `/berita/{newsNoCoverSlug}`, `/pengumuman` and `/pengumuman/{announcementSlug}`.

- [ ] **Step 1: Failing tests.**
  - `apps/api/tests/announcements.rs`: `ended_announcement_old_slug_is_not_moved` (old Slug of an ended Announcement → 404).
  - Unit tests:
    - `load-detail.test.ts`: `moved becomes a 301`, `404 becomes not found`, `other errors propagate`;
    - `pagination.test.ts`: `page param rejects junk` (`"0"`, `"-1"`, `"2a"` → 1) and `links show gaps`;
    - `structured-data.test.ts`: `article has iso dates and absolute image`;
    - `youtube-facade.test.ts`: `modifier click is left alone`, `iframe takes focus`.
  - `e2e/public-news.spec.ts`:
    - `list pages by nine` (page 2 has two cards);
    - `category chip filters`;
    - `old news slug redirects with 301` (`request.get("/berita/" + movedNewsSlug, { maxRedirects: 0 })` → 301, `location` ends in `/berita/{movedNewsTarget}`);
    - `draft is not listed and is 404`;
    - `news without cover renders no broken image`;
    - `title with ampersand is escaped`;
    - `youtube loads only after a click` (no `youtube-nocookie` request before);
    - `article has open graph and json-ld`;
    - `ended announcement is not listed`;
    - `page past the end shows the empty message`.
  - `public-site.spec.ts` extends `largest text keeps pages within the viewport` to `/berita/{newsSlug}`.
- [ ] **Step 2: Run** `cargo test -p pranata --test announcements`, `cd apps/web && bunx rstest run src/lib`, `just e2e` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in four commits:
  - `fix(api): move an old announcement slug only while it is in effect`;
  - `feat(web): add the news list and news post pages`;
  - `feat(web): add the announcement pages`;
  - `fix(web): leave modifier clicks to the browser on video facades`.

### Task 7: Events, Gallery and Albums

**Decisions:** D-03, D-26, D-19, D-06, D-09, D-38

**Files:**
- Create `apps/web/src/routes/_site/agenda/{index,$slug}.tsx`, `src/routes/_site/galeri/{index,$slug}.tsx`, `src/components/site/lightbox.tsx`, `e2e/public-events.spec.ts`.
- Modify `e2e/public-routes.ts`.

**Interfaces:**
- `/agenda`:
  - `PageHero` "Agenda kegiatan";
  - chips "Akan datang" (no parameter) and "Telah lewat" (`?waktu=lalu`), then the category chips;
  - each card has the date block, the time in the Village zone, the location and the Category, plus the badge "Dibatalkan" with the note (D-26);
  - empty: "Belum ada agenda yang akan datang." / "Belum ada agenda yang telah lewat.";
  - `Pagination` "Halaman agenda".
- `/agenda/$slug`: `loadDetail(() => getPublicEvent(params.slug), "/agenda/$slug")`, a "Dibatalkan" alert at the top when cancelled, `RichText`, `eventJsonLd` (D-19) and `ShareLinks`.
- `/galeri`: album cards with the cover (placeholder `IconImage` when null), "{n} foto", the date, and `Pagination` "Halaman album"; empty "Belum ada album."
- `/galeri/$slug`:
  - `loadDetail(() => getPublicAlbum(params.slug), "/galeri/$slug")` and a photo grid;
  - each photo is an `<a href={largest variant}>` with `aria-label` "Perbesar foto: {caption or 'foto {n}'}", which works without JavaScript;
  - a plain left click (no modifier) prevents the default and loads `lightbox.tsx` with `import()`.
- `Lightbox({ photos, start, onClose })`:
  - `SiteDialog` labelled "Foto", the image with its caption and "{n} dari {total}";
  - `SiteButton`s "Foto sebelumnya", "Foto berikutnya" and "Tutup";
  - ArrowLeft and ArrowRight move between photos, Escape closes, and focus returns to the opened photo link.
- `public-routes.ts` adds `/agenda`, `/agenda?waktu=lalu`, `/agenda/{eventSlug}`, `/agenda/{cancelledEventSlug}`, `/galeri` and `/galeri/{albumSlug}`.

- [ ] **Step 1: Failing tests.** In `e2e/public-events.spec.ts`:
  - `upcoming and past tabs`;
  - `cancelled event is listed with its label and note` (D-26);
  - `event json-ld says cancelled`;
  - `album photos open in the lightbox and arrows move` (count "2 dari 3");
  - `lightbox chunk loads only on click`;
  - `photo link works without javascript` (`href` ends in the largest variant URL);
  - `escape returns focus to the photo`.
- [ ] **Step 2: Run** `just e2e` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(web): add the event pages`, `feat(web): add the gallery and album pages with an on-demand lightbox`.

### Task 8: Profile, region, government, Indeks Desa and Pages

**Decisions:** D-03, D-57, D-24, D-29, D-06, D-09

**Files:**
- Create `apps/web/src/routes/_site/{profil,wilayah,pemerintahan,indeks-desa}.tsx`, `src/routes/_site/halaman/$slug.tsx`, `e2e/public-village.spec.ts`.
- Modify `e2e/public-routes.ts`.

**Interfaces:**
- `/profil` (prototype `profil.html`):
  - `PageHero` "Profil Desa";
  - the overview (`overview_html` in `RichText`);
  - `#visi-misi`: "Visi & Misi", with the vision, the ordered missions and "RPJMDes {mulai}–{selesai}". It is hidden without a vision and missions;
  - `#indeks-desa`: the latest Edition (score, status, dimension bars) and the link "Riwayat Indeks Desa";
  - a side nav "Profil" (the Profil entries of `buildMenu`).
- `/wilayah`: "Wilayah & Peta", with the facts list (as on the home section, plus coordinates), `LazyVillageMap`, the Hamlets list (`hamlet_list` with RW and RT counts), and "Petunjuk arah" (D-57).
- `/pemerintahan` (prototype `pemerintahan.html`):
  - the Head's Welcome block (shared with home);
  - "Perangkat desa yang menjabat": cards with photo or initials, name, title, and "Pj." or "Plt." from `kind`;
  - "Kepala desa dari masa ke masa": `past_village_heads` with periods (D-24);
  - "Lembaga desa": each Institution with its abbreviation, description and members.
- `/indeks-desa`: every Edition, newest first. The scale label is "Indeks Desa (0–100)" or "IDM (0–1)" (D-29, `lib/indeks-desa.ts`). Each shows its status and dimension scores, and the change from the previous Edition on the same scale. Empty: "Belum ada data Indeks Desa."
- `/halaman/$slug`: `loadDetail(() => getPublicPage(params.slug), "/halaman/$slug")`, `PageHero` with the breadcrumb "Beranda › {menu label} › {title}", `RichText`, and the side nav of its menu group (`buildMenu`).
- `public-routes.ts` adds `/profil`, `/wilayah`, `/pemerintahan`, `/indeks-desa`, `/halaman/{pageSlugs.history}` and `/halaman/{pageSlugs.information}`.

- [ ] **Step 1: Failing tests.** In `e2e/public-village.spec.ts`:
  - `profile shows vision, missions and the latest index`;
  - `government lists current officials, past heads and institutions` (the ended head shows its period);
  - `indeks desa labels both scales`;
  - `page sits under its menu` (breadcrumb and side nav);
  - `region map loads on tap and lists hamlets`;
  - `menu lists the seeded pages` (Sejarah Desa under Profil, Layanan Kependudukan under Informasi).
- [ ] **Step 2: Run** `just e2e` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(web): add the profile, region and indeks desa pages`, `feat(web): add the government page and public pages`.

### Task 9: APBDes, documents, contacts and search

**Decisions:** D-03, D-27, D-18, D-57, D-06, D-09

**Files:**
- Create `apps/web/src/routes/_site/{apbdes,dokumen,kontak,cari}.tsx`, `src/lib/site/search-params.ts` and its test, `e2e/public-info.spec.ts`.
- Modify `e2e/public-routes.ts`.

**Interfaces:**
- `lib/site/search-params.ts`:
  - `export const DOCUMENT_TYPE_SLUGS: Record<DocumentType, string>` = `{ apbdes: "apbdes", apbdes_amendment: "apbdes-perubahan", realisation_report: "laporan-realisasi", rkpdes: "rkpdes", rpjmdes: "rpjmdes", village_regulation: "perdes", other: "lainnya" }`.
  - `export type SearchKind = "news_post" | "announcement" | "event" | "page" | "transparency_document"` and `export const SEARCH_KIND_SLUGS: Record<SearchKind, string>` = `{ news_post: "berita", announcement: "pengumuman", event: "agenda", page: "halaman", transparency_document: "dokumen" }`.
  - `export function fromSlug<K extends string>(map: Record<K, string>, slug: string | undefined): K | undefined`.
  - `export function searchQuery(q: string | undefined): { q: string; tooShort: boolean }`: trimmed, cut to 100 characters, and `tooShort` under 2.
- `/apbdes`:
  - `getPublicApbdes({ year })` from `?tahun=`, with year chips from `years`;
  - "APBDes Tahun {tahun}" and "Versi {awal or Perubahan}, ditetapkan {tanggal}" (D-27);
  - income per source, spending per bidang, financing receipts and expenditures, and the computed totals as returned;
  - the realisation per semester with percentages from `basis_points`, when present;
  - all amounts through `lib/rupiah.ts`;
  - 404 with no APBDes: "APBDes belum diterbitkan." at 200.
- `/dokumen`:
  - type chips (`?jenis=` slugs) and year chips (from `years`, `?tahun=`);
  - each document has its title, type label, year and size, and the link "Unduh" with `download="{file.name}"` and `aria-label` "Unduh {judul}";
  - a search form with `jenis=dokumen` to `/cari`;
  - `Pagination` "Halaman dokumen"; empty "Belum ada dokumen."
- `/kontak` (prototype `kontak.html`):
  - the groups with an `h2` each, and `tel:` links;
  - the office card: address, phone, email, hours, and "Buka di peta" with the same `directions_url` (D-57).
- `/cari`:
  - `h1` "Hasil pencarian", and the form again with `q` filled;
  - kind chips (`?jenis=` from `SEARCH_KIND_SLUGS`);
  - when `tooShort`: the hint "Ketik minimal 2 huruf.", with no API call;
  - otherwise `searchPublic({ q, kind, page })`, with hits showing the kind label, title, excerpt and date. Links go to the detail page, or to the file for documents;
  - "Tidak ada hasil untuk “{q}”." when empty;
  - `Pagination` "Halaman hasil";
  - `seo.noindex`. The HTML cache bypasses this route (Task 3).
- `public-routes.ts` adds `/apbdes`, `/dokumen`, `/kontak` and `/cari?q=rapat`.

- [ ] **Step 1: Failing tests.**
  - `search-params.test.ts`: `slugs round trip`, `unknown slug is undefined`, `query is trimmed and cut to 100`.
  - `e2e/public-info.spec.ts`:
    - `apbdes shows version, totals and realisation`;
    - `document link downloads the pdf` (`download` attribute, 200 `application/pdf`);
    - `contacts call by tel and open the map`;
    - `search finds the seeded news`;
    - `search tolerates odd input`: `""`, `"a"`, a 101-character string, `"!!!"` and `"\"apbdes"` → each 200 and no `x-cache: HIT`;
    - `search kind chip narrows to documents`.
- [ ] **Step 2: Run** `just e2e` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(web): add the apbdes, documents and contacts pages`, `feat(web): add the search results page`.

### Task 10: Sitemap, RSS and robots

**Decisions:** D-19, D-26, D-12

**Files:**
- Create:
  - `apps/api/src/sitemap.rs`, `src/http/sitemap.rs`, `tests/sitemap.rs`;
  - `apps/web/src/routes/{sitemap[.]xml,rss[.]xml,robots[.]txt}.ts`;
  - `src/lib/site/xml.ts` and its test, `e2e/public-seo.spec.ts`.
- Modify `apps/api/src/http/mod.rs`, `apps/api/openapi.json`, `apps/web/src/api/generated`, `apps/web/src/api/public`, `src/lib/site/seo.ts` (the RSS link).

**Interfaces:**
- API: `GET /api/public/sitemap` (`getPublicSitemap`) → `PublicSitemap { entries: Vec<SitemapEntry> }`.
  - `SitemapEntry { kind: ContentKind, slug: String, updated_at: OffsetDateTime }`.
  - It covers Published `news_post`, `page`, `album` and `event` items, and `announcement` items in effect (D-26), ordered by kind and then `updated_at` descending, with at most 5000 entries.
  - Before setup it answers 404 `village_not_initialized`.
- `xml.ts`: `export function xmlEscape(text: string): string` (the five XML entities).
- `/sitemap.xml`: `application/xml; charset=utf-8` and `cache-control: public, max-age=300`.
  - It lists the fixed routes (`/`, `/profil`, `/wilayah`, `/pemerintahan`, `/apbdes`, `/indeks-desa`, `/berita`, `/pengumuman`, `/agenda`, `/galeri`, `/dokumen`, `/kontak`).
  - Then one `<url>` per entry, with the path from its kind (`/berita/`, `/halaman/`, `/galeri/`, `/agenda/`, `/pengumuman/`) and `lastmod`. URLs are absolute (`siteOrigin()`).
- `/rss.xml`: RSS 2.0, `application/rss+xml; charset=utf-8`.
  - The channel title is "Berita Desa {name}", the link is the origin, and the language is `id`.
  - It holds the nine latest News Posts (`listPublicNews({ page: 1 })`), each with title, link, guid (the link), `pubDate` in RFC 822, description (the excerpt) and category.
- `/robots.txt`: `User-agent: *`, `Disallow: /admin`, `Disallow: /masuk`, `Disallow: /akses`, `Sitemap: {origin}/sitemap.xml`.
- Each of the three answers 503 with a plain-text body before setup.
- `buildHead` adds `<link rel="alternate" type="application/rss+xml" title="Berita Desa {name}" href="/rss.xml">` on every public page.

- [ ] **Step 1: Failing tests.**
  - `tests/sitemap.rs`:
    - `sitemap_lists_published_items_only`;
    - `sitemap_drops_announcements_out_of_period` (fixed clock);
    - `sitemap_before_setup_is_404`.
  - `xml.test.ts`: `escapes the five entities`.
  - `e2e/public-seo.spec.ts`:
    - `sitemap lists fixed routes and seeded items` (parsed with `DOMParser` in the page; no draft slug);
    - `rss lists nine news posts with absolute links`;
    - `robots points at the sitemap`;
    - `every public page has a canonical and og tags` (loops `publicRoutes()`; `/cari` also has `noindex`);
    - `news post has a twitter card with its cover`.
- [ ] **Step 2: Run** `cargo test -p pranata --test sitemap`, `just e2e` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace`, `just check-sqlx`, `just check-contract`, `just check-web`, `just e2e` → PASS.
- [ ] **Step 5: Commit** in two commits: `feat(api): list published items for the sitemap`, `feat(web): serve the sitemap, rss feed and robots file`.

### Task 11: Extended load scenario and Lighthouse on three pages

**Decisions:** D-07, D-08, D-12, D-03

**Files:** Modify `load/public.js`, `justfile` (`load` mounts `target/e2e`), `apps/web/lighthouserc.cjs`, `.github/workflows/ci.yml` (only if the job needs the extra mount or a longer timeout).

**Interfaces:**
- `load/public.js`:
  - `setup()` reads `/seed/site-seed.json` (via `open()`, with `target/e2e` mounted read-only at `/seed`). It signs in once as `isi` for the publisher scenario.
  - Scenario `visitors` (the existing ramp to 300) picks a page by weight:
    - home 30 %;
    - news list 10 % (pages 1 and 2);
    - news detail 20 %, a random one of `newsSlugs`;
    - album 10 %;
    - search 10 %, `/cari?q=` from a list of five words, so every request misses the cache;
    - events, profile, government, documents and contacts 4 % each.
  - Each visit also fetches one image variant of the page with probability 0.5.
  - Scenario `publisher`: `constant-arrival-rate`, one write every 15 s for the whole run. It toggles the Home Hero lead between two texts with the `updated_at` it read, so every write purges the cache and the next visits miss (R0 carry-over: misses and purges).
  - Thresholds stay as they are: `p(95)<1000` and `rate<0.01`. They also apply per tag `page:search`, so a slow search shows up as its own failure.
- `just load` mounts `target/e2e:/seed:ro,z`.
- `lighthouserc.cjs` collects `/`, `/berita/{newsSlug}` and `/galeri/{albumSlug}` from `target/e2e/site-seed.json`, with the same assertions (performance ≥ 0.9 and accessibility ≥ 0.95 on each).
- Reading the result:
  - When the load gate fails on the home page, the R1-C carry-over's `getPublicHome` aggregate is the next step: stop and report to the maintainer with the k6 summary, and do not add it inside this task.
  - When it fails on search, report with the numbers. The R1-E carry-over on the trigram index takes it from there.

- [ ] **Step 1: Lighthouse set.** Extend `lighthouserc.cjs` and run `just perf`. A score below the gate on any of the three pages is fixed in the page (images, render-blocking CSS, JavaScript), never by lowering the threshold.
- [ ] **Step 2: Implement** the k6 scenario. Run `just load` once against the R1-C scenario first and keep its summary for comparison.
- [ ] **Step 3: Run** `just load` and `just perf` → PASS. Paste the k6 summary (p95 overall and per page tag, error rate, HIT/MISS share if logged) and the three Lighthouse scores into the PR.
- [ ] **Step 4: Commit** in two commits: `test(load): browse every public page kind with purges and misses`, `test(web): run lighthouse on a news post and an album too`.

---

## Carry-over picked up

| Item (source) | Task |
|---|---|
| API down gives a 500 with the English Start error page; add stale-if-error and an Indonesian error page (R0) | 3 |
| The SSR fetch has no timeout; set 5 s (R0) | 3 |
| The purge e2e should assert `x-cache: HIT` before the save (R0) | 3 |
| The k6 scenario only exercises a warm cache; add misses and purges (R0) | 11 |
| Cache-busting query churn (R0) | 3 (`cacheKey`) |
| A cache HIT drops the Link and Cache-Control headers (R0) | 3 |
| Facade: focus handling and modifier-click (R0) | 6 |
| Render the uppercase eyebrow via CSS (R0) | 5 |
| The 503 page lacks a skip link and header (R0) | 3 |
| No test for a throwing leader render (R0) | 3 |
| SSR cookie forwarding once SSR is authenticated (R0) | Not needed in R1: no public route renders signed-in content, and the handler already bypasses the cache when a session cookie is present. It stays open for the first authenticated SSR route (R4 at the earliest) |
| The modulepreload count is not captured (R0) | 1 (`public-smoke.spec.ts` logs it) |
| The e2e tests depend on execution order (R0) | 2 (public specs read the site seed) |
| `analyzeAxe` waits for animations with no timeout (R1-A) | 2 |
| All specs share one client IP against the sign-in burst (R1-A) | 2 (the seed signs in once; public specs never sign in; Global Constraints) |
| Public pages read the R1-B endpoints; primary colour, office hours, `service_url`, `VillageMap` (R1-B) | 4, 5, 8 |
| A generated hook from `api/generated/public` pulls react-query into the public bundle (R1-B) | 1 (fetch-only public client and lint rule) |
| D-08 headroom (R1-B, R1-C) | 1 (two-tier budget, split loaders, shared route options) |
| `VillageMap` markers: hard-coded colours, not interactive (R1-B) | 5 |
| `village.spec.ts` serial retries start mid-state (R1-B) | 2 |
| Public pages read the R1-C endpoints; `moved` becomes a 301 (R1-C) | 5–9 (`loadDetail`) |
| Page addresses `/halaman/{slug}` and document `download` links (R1-C) | 8, 5, 9 |
| The home loader calls section endpoints in parallel; aggregate only if D-07 needs it (R1-C) | 5, 11 |
| Search result pages vary by `?q=` (R1-C) | 3 (bypass), 11 (load) |
| Public JS headroom first; admin `head` and `validateSearch` in the entry (R1-C) | 1 |
| An Announcement out of its period answers `moved` for an old Slug (R1-C) | 6 |
| `getPublicWelcome` single newlines (R1-C) | 5 (`white-space: pre-line`) |

## Carry-over this plan adds

The same PR as this plan adds these lines to the R0 plan's "Carry-over to the Operations and release plan (R1-E)":

- The install guide names the web container's new `PRANATA_PUBLIC_ORIGIN` (canonical URLs, sitemap and RSS). The multi-Installation deploy sets it from `pranata_domain` (R1-D plan, Task 1).
- The demo seed (D-56) and the e2e site seed (`apps/web/e2e/seed`) fill the same kinds; consider building the demo seed on the same order and fixtures (R1-D plan, Task 2).
- The N/N-1 test covers that 0.4.0 ignores the `getPublicSitemap` endpoint and still serves its own home (R1-D plan, Task 10).
- `/sitemap.xml` and `/rss.xml` are not kept in the HTML cache (they are not HTML); if crawler traffic shows up in monitoring, cache them in Caddy or the handler (R1-D plan, Task 10).

It also replaces D-08's text in the spec with the amended budget (see "Calls made in this plan").

## Calls made in this plan

The spec leaves these open, or the maintainer decided them while this plan was written. Correct them before execution if they are wrong.

- **D-08 is amended (maintainer's decision, 2026-12-08).** The framework alone is about 110 KB of the 120 KB entry chunk. So the budget becomes two tiers: the entry chunk stays at or below 120 KB, the first load of every public route at or below 130 KB, and Lighthouse mobile performance at or above 0.9 remains the gate a visitor feels. On 2026-12-09, during Task 6, the maintainer raised the per-route tier to 135 KB. Every route stub lives in the entry chunk, so the remaining routes would have pushed the home page past 130 KB, while its Lighthouse score was 0.99–1.0.
- **React Server Components are not used.** TanStack Start supports them on Rsbuild, but through `@tanstack/react-start-rsc` 0.1.x, which is not a stable release (the "latest stable" rule). Revisit when it reaches 1.0, since static sections would then ship no component code.
- **Loaders are split with their component** into one lazy chunk. This keeps the entry chunk from growing with every route. The cost is one chunk round trip before the loader runs on client navigation, which `defaultPreload: "intent"` hides on hover and touch. The first load, which is what D-07 and Lighthouse measure, is unaffected.
- **The admin route tree is not put behind a lazy boundary.** Removing every admin route from the entry would save only about 1.7 KB and would need a second router. Dropping the admin `head` titles saves about 0.4 KB at no risk, so only that is done.
- Public code gets lean primitives in `components/ui/site.tsx` instead of shadcn and Base UI. They stay inside `components/ui`, so D-38 and ADR 0008 hold. The visual language follows the public prototype rather than the admin.
- Vision and Mission and the latest Indeks Desa are sections of `/profil` (as in the prototype). `/indeks-desa` keeps the full history, and the region has its own page `/wilayah` because D-57 names a region page.
- Filters, tabs and pagination are links (no JavaScript, cacheable). Query names are Indonesian (`halaman`, `kategori`, `waktu`, `jenis`, `tahun`), and document and search kinds have Indonesian slugs in the URL.
- `/cari` bypasses the HTML cache. Random queries would otherwise evict popular pages from the 500-entry LRU. The load test measures the cost.
- Purging drops stale copies too, so an item taken down is never served again from a stale copy, even when the API is down at that moment.
- A page number past the end shows an empty message with 200, not 404, so an old shared link to page 3 still lands on a useful page.
- RSS carries the nine latest News Posts, one public list page, so the contract needs no new parameter.
- The e2e, perf and load runs share one site seed written in TypeScript against the generated URL helpers. The R1-E demo seed (D-56) remains a separate deliverable.
