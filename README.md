# Pranata

Pranata is a village website and administration product for Indonesian villages: a public site for residents and an admin area where village staff manage records and site content. Each village runs its own installation.

The domain glossary is in [CONTEXT.md](CONTEXT.md). Decisions and designs live in [docs/](docs/).

## Layout

- `apps/api`: Rust API.
- `apps/web`: TanStack Start web app.
- `infra/`: the Ansible role and playbooks that install and update a village's server, and the local test pod.
- `load/`: the k6 load test and the script that fills the test site with content.
- `docs/`: architecture decision records, specs and plans.
- `tools/`: repository tooling.

## Requirements

- Rust 1.100.1 (pinned by `rust-toolchain.toml`)
- [Bun](https://bun.sh)
- [just](https://just.systems)
- [Podman](https://podman.io)

## Getting started

```sh
bun install   # installs tooling and sets up git hooks
just          # lists the available recipes
```

## Local development

You also need `sqlx-cli` for `just db-migrate`:

```sh
cargo install sqlx-cli --locked --no-default-features --features rustls,postgres
```

1. Start PostgreSQL in a Podman container on `127.0.0.1:55432`, then apply the migrations:

   ```sh
   just db-up
   just db-migrate
   ```

2. Run the API (`127.0.0.1:8080`) and the web dev servers together. Leave it running and use a second terminal for the next steps.

   ```sh
   just dev
   ```

   Open everything at `http://localhost:3000`. That dev server renders the public site, forwards `/api` to the API and serves uploaded photos at `/media`, so no Caddy is needed. The admin (`/admin`, `/masuk` and `/akses`) is a separate client-only app (ADR 0010) on a second dev server, port 3001, which the first one proxies to. The dev-only settings are in `infra/dev/env.sh`. A variable you export yourself takes precedence.

   The API does not migrate the database on start. After pulling changes that add a migration, run `just db-migrate` again before `just dev`.

3. Create the first Administrator. The command prints an Access Link, valid for 24 hours and usable once:

   ```sh
   just dev-create-admin admin "Admin Desa"
   ```

   To skip steps 4 to 6 and look at a filled site, let the demo seed set the password, run the Setup Wizard for a demo village from the bundled dataset and add synthetic content through the API. Announcements, Events, the budget and the plans are dated from the day it runs. It also adds 60 invented Families, locks them as the Baseline and records events, moves and Temporary Stays of this month, because `infra/dev/env.sh` sets `PRANATA_RESIDENT_DATA` to `demo`. It only works on an empty database (no Village yet) and reads its credentials from the environment, never from the command line:

   ```sh
   export PRANATA_SEED_USERNAME=admin
   read -r -s -p "Password (10 to 128 characters): " PRANATA_SEED_PASSWORD; echo; export PRANATA_SEED_PASSWORD
   read -r -p "Access Link: " PRANATA_SEED_ACCESS_LINK; export PRANATA_SEED_ACCESS_LINK
   just seed demo http://localhost:3000
   ```

   Then sign in at `/masuk` with that username and password, and continue with step 7.

4. Open the Access Link in a browser and set a password (10 to 128 characters). Then sign in at `/masuk`. While no Village exists, the admin sends you to **Siapkan desa** (the Setup Wizard): enter a 10-digit code from the bundled region dataset (`apps/api/data/region-codes.csv.gz`), for example `14.05.03.2002`, press **Periksa** to check the names it finds, choose what the village calls its Hamlets, and press **Siapkan desa**. `just dev-village-init 14.05.03.2002` does the same from the command line.

5. Describe the village under **Desa**: **Profil desa** (overview, Vision and Mission), **Wilayah** (Hamlets, RW and RT), **Peta** (office location, village facts, boundary and Landmarks), **Perangkat desa** (Positions, Officials and Tenures), **Lembaga desa** (Institutions), **Indeks Desa** (yearly Editions) and **Pengaturan desa** (logo, colour, contacts, office hours, social links). After you save, `http://localhost:3000/` shows the profile changes.

6. Fill the website. **Konten situs** is what you write often: **Berita**, **Pengumuman**, **Agenda**, **Galeri** and **Halaman**. **Halaman depan** is the home page: **Foto pembuka** (photo and heading), **Sambutan Kepala Desa** (signed from the village head's Tenure), **Tautan cepat** and **Mitra**. **Informasi publik** is **Dokumen transparansi** (PDFs), **Ringkasan APBDes** (needs the `budget.manage` Permission) and **Kontak penting**. News Posts, Announcements, Events, Pages, Albums, Important Contacts and Transparency Documents move from **Draf** to **Diajukan** to **Terbit**: a User with only `content.write` writes and submits, a User with `content.publish` publishes. The admin home (`/admin`) starts with what waits for you, such as content to publish and village data still missing. The menu unfolds one group at a time; the button at the top left shrinks it to icons, and **Lihat situs** at the top right opens the public page the screen feeds.

7. Open the public site at `http://localhost:3000/`. The home page shows its sections in a fixed order and hides any section that has no content yet. The other public addresses are:
   - `/profil`, `/wilayah`, `/pemerintahan`, `/apbdes` and `/indeks-desa`;
   - `/berita`, `/pengumuman`, `/agenda` and `/galeri`, each with a detail page;
   - `/dokumen` and `/kontak`;
   - `/penduduk`, the population figures, only once the Baseline is locked and while `PRANATA_RESIDENT_DATA` is not `off`;
   - `/cari?q=…` for search, and `/halaman/{slug}` for a Page.

   The site also serves `/sitemap.xml`, `/rss.xml` and `/robots.txt`. Each public page is rendered on the server, and every link loads a whole new page. The accessibility button in the header changes the text size and contrast. The village map loads only when you tap it or scroll to it (on `/wilayah`, only when you tap it); when it cannot load, a button tries again.

8. Try the access screens under **Sistem**: **Pengguna** (Users, with Access Links for new Users and the Official each User is linked to), **Peran** (Roles built from the Permission catalogue) and **Log audit** (Audit Log). Sensitive actions ask for your password again when you have not confirmed it in the last 10 minutes. Add a passkey under **Keamanan akun** in the account menu; browsers allow passkeys on `http://localhost`.

9. Try **Kependudukan**: **Penduduk** (search, filters, prints), **Keluarga** and **Penduduk sementara**. After the lock, as in the demo seed's village, it also has **Peristiwa**, **Rekap bulanan** and **Cetak buku dan daftar**; before it, in a village of your own (steps 4 to 6), **Data awal** (every RT, how far it is, its Check List, and the lock). The screens are labelled "Data contoh", because `infra/dev/env.sh` sets `PRANATA_RESIDENT_DATA` to `demo`; start `PRANATA_RESIDENT_DATA=off just dev` to see an Installation without them. To try the import, which the lock ends, open **Data awal**, **Impor dari berkas** and choose [`apps/api/tests/fixtures/import/prodeskel.xls`](apps/api/tests/fixtures/import/prodeskel.xls), a synthetic file of Prodeskel's layout. First add the places that the file names (**Desa**, **Wilayah**): RT 1, 2 and 3 under RW 1, and RT 1 under RW 2; then 10 of its 15 Families are ready to take and the others show what an import leaves for typing.

To start over with an empty database, remove the container with its volume and the uploaded files, then repeat from step 1. Do the same if `just db-migrate` reports that an applied migration changed:

```sh
podman rm -fv pranata-db
rm -rf target/dev-media
```

`just` lists the other recipes. `just test` runs the tests and needs the database from step 1. `just e2e` runs the end-to-end tests against the production images behind Caddy. It fills the site with synthetic content through the API first (`load/seed.sh`), and `just perf` and `just load` use the same content; `just load` then locks its Baseline (`load/lock.sh`), so that the population page is there to visit, and `just perf` also loads 6,000 invented residents, locks them, records 200 events and measures search, the recap and the prints. `just compat` checks that the previous release still runs on the new database schema, which is what makes a rollback safe (see [docs/release.md](docs/release.md)), and `just seed-check` runs the demo seed on a fresh installation. `just infra-vm-test plain` and `just infra-vm-test encrypted` install Pranata on a Debian 13 virtual machine and reboot it; they need Linux with KVM and QEMU. These recipes build container images; afterwards, `podman image prune -f` removes the untagged layers they leave behind.

## Installing for a village

One Installation serves one village on its own VPS. [infra/README.md](infra/README.md) takes you from a fresh VPS and a domain to a running Installation with its first Administrator. Start with [What to buy or prepare](infra/README.md#what-to-buy-or-prepare): a VPS, a domain, an S3-compatible bucket at another provider, and an uptime-check service. For the village's population data it goes on with [Lock the initial data](infra/README.md#lock-the-initial-data) and [Every month](infra/README.md#every-month).

## Contributing

Commits follow [Conventional Commits](https://www.conventionalcommits.org) and must carry a DCO sign-off (`git commit -s`). Hooks installed by lefthook enforce this locally; `just check-commits` runs the same check over a range.

## Licence

AGPL-3.0. See [LICENSE](LICENSE).
