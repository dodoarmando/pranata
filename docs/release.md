# Releasing

Releases are cut by release-please from Conventional Commits on `main`. One
version covers the whole repository. Nothing is deployed from CI (D-60); a
release only publishes images.

## Flow

1. Merging to `main` makes release-please open or update a release pull request
   titled `chore(release): X.Y.Z`. It bumps `.release-please-manifest.json`,
   `apps/api/Cargo.toml`, the `pranata` entry in `Cargo.lock`, the root and
   `apps/web` `package.json` files, and writes `CHANGELOG.md`.
2. Merging that pull request creates the tag `vX.Y.Z` and a GitHub release.
3. The same workflow then publishes `ghcr.io/dodoarmando/pranata-api` and
   `pranata-web`, tagged `X.Y.Z` and `latest`. It does not build anything:
   `just publish-images X.Y.Z` finds the `ci.yml` run of the release commit,
   waits for it, downloads its `images` artifact, checks that both images carry
   that commit as their `org.opencontainers.image.revision` label and `X.Y.Z`
   as their `org.opencontainers.image.version` label, and pushes those exact
   images. What users run is what CI tested. The artifact is kept for 3 days,
   so a release cut later than that cannot publish.

   CI labels every image it builds with the version in
   `.release-please-manifest.json`, which the release commit has already
   bumped, and with `org.opencontainers.image.source` set to the repository
   (`PRANATA_IMAGE_SOURCE` in the `build` job; the justfile defaults it to
   `https://github.com/dodoarmando/pranata` for local builds). `just
   check-images` fails when either label is missing or differs, locally and in
   CI alike.

## When CI failed on the release commit

The images job then stops with "CI did not pass for <sha>; nothing published".
Unless one of the two cases below applies, fix the problem on `main` and let
release-please cut the next patch release, which publishes its own tested
images. Never re-run the release by hand with a rebuild: that would publish
images CI did not test.

When that CI run was **cancelled** rather than failed (a runner lost, a timeout
in the queue, someone pressed Cancel), the commit was never judged. Re-run that
CI run (Actions, the `ci.yml` run of the release commit, "Re-run all jobs", or
`gh run rerun <run-id>`), then re-run the release workflow's `images` job.
That is not a rebuild: the job waits for the re-run CI run to pass and
publishes the images it built and tested for the same commit. Do it within the
3 days the `images` artifact is kept. If the re-run CI fails, follow the
paragraph above.

A run that failed only for an **outside reason** counts as cancelled. The log of
every failed job must name that reason: a download that timed out, a name that
did not resolve, a registry's pull limit. A failed test, check or build of ours
is never one, however flaky it looks. Then re-run only the failed jobs
(`gh run rerun <run-id> --failed`), so the images stay the ones the first
attempt built, and re-run the `images` job once they pass.

`just check-versions` (run by the `lint` job) fails when those files disagree
with the manifest, so `--version`, `/api/healthz` and the image tag always match.

## Rollback and migrations

A deploy migrates the database before the new release starts, and a rollback
never undoes a migration. So every migration follows expand/contract (D-50):

- **Expand** in release N: add a table, or a column that is nullable or has a
  default the previous release's inserts can live with. Never rename or drop
  anything, and never tighten a constraint, that release N-1 still reads or
  writes.
- **Contract** in a later release, once no supported release uses the old
  shape: drop the old column or table then.

Rollback is supported one release back: release N-1 must keep running on
release N's schema. The `compat` CI job proves it on every change. `just
compat` starts the pod with the change's images, which migrate and seed it,
locks its Baseline and records changes (`load/lock.sh`), then
`infra/dev/stack.sh swap` replaces the api and web with the previous release's
published images. `tools/ci/previous-release.sh` picks that release:
the newest `vX.Y.Z` tag before the change whose api and web images are both on
ghcr.io. It skips, and names, a tag whose images are not published yet (the
release workflow pushes them minutes after release-please tags) or never were
(CI failed on that release commit), and fails only when no reachable release
is published or the registry cannot be asked. That release then has to report
its version, serve the seeded home page and a News Post, sign in its
Administrator, publish a new News Post, show the locked residents, print the
books of the open month, and correct a Family and record and void a death on the
newer schema. A migration that breaks N-1 fails this job.

`apps/web/e2e/compat.spec.ts` describes what release N-1 does, and publishing a
release moves N-1 on. So when a release changes a screen or a refusal that the
spec looks at, the job passes on the release pull request and fails on the next
commit. Read which release the job names first ("compat: previous release is"):
if the failure is what that release does on purpose, change the spec in a pull
request of its own; otherwise it is a real break.

The same holds for configuration. When release N changes a file that N-1
cannot read, the template keeps the old form for releases below a version
gate, as `api.env.j2` and `pranata-migrate.container` do with
`pranata_split_migrate_since`. A rollback renders the files for the release it
moves to.

### Version gates

A version gate names the first release that has the code its template needs.
It is right only if that release really has it, so:

- **A release never separates a version-gated template change from the code
  it gates.** Do not merge a release pull request while one of the two is on
  `main` and the other is not; if a release must go out first, move the gate
  to the release that will have both, in the same pull request as the code.

`pranata_split_migrate_since: "0.6.0"` is the split gate. 0.6.0 was released
with the split migrate step (`MigrationConfig`) that it gates.

`tools/ci/check-split-version.sh` guards that gate. `just compat` runs it and
the previous-release lookup before it builds the images, so the `compat` job
fails early. Once the tag `v<pranata_split_migrate_since>` exists, the script
fails when that tag's `apps/api/src/config.rs` has no `MigrationConfig`: the
role would render the split `api.env` and migrate unit for a release that still
migrates inside `serve`, and a deploy of it, or a rollback to it, would start it
without the owner URL. While the tag does not exist yet, the script checks the
tree itself when `apps/api/Cargo.toml` already has the gate's version, as on the
release pull request, and fails if `MigrationConfig` is missing there. If
`config.rs` is not at that path, at the tag or in the tree, it says so instead;
update the path in the script.

To go back further than one release, do not deploy the old version over the
new schema: restore the backup taken before the deploy onto an Installation
of that version (`infra/README.md`, "Going back more than one release", which
follows "Disaster restore onto a fresh VPS"). `just deploy` takes no backup
itself, and the nightly backup is the latest automatic one, so before a
deploy that migrates, the operator runs a backup by hand (`infra/README.md`,
"Back up before a deploy that migrates").

## The install guide before R1 (D-54)

Before R1 is released, someone other than the author follows
`infra/README.md` on a fresh VPS, and the result is recorded in the release
pull request. Fix anything that tripped them in the guide.

## R1 release checklist

The R1 release is a gate the maintainer runs once, when a staging VPS, a
domain and an S3-compatible bucket exist. Work through the items in order and
record each result in the R1 release pull request. An item is done when its
evidence is pasted or linked there.

1. **Decision traceability is strict.** `just check-trace-strict R1` prints
   `trace (strict, R1): ok`. The argument keeps later releases' open plans out
   of R1's gate.
2. **`compat` is a required check on `main`.** GitHub offers `compat` as a
   required check only after the job has reported once on `main`. So merge the
   branch that adds it first, and wait for one run on `main`. Then add the CI
   job `compat` (run locally as `just compat`) to the required status checks
   in the branch protection of `main`. Evidence: `gh api
   repos/{owner}/{repo}/branches/main/protection` lists `compat` under
   `required_status_checks`. Read-only; never change protection from a script.
3. **Staging runs the previous release, filled by the demo seed.** Items 3 to
   6 use two published releases: the newest, called the new release below,
   and the one before it, the previous release. Staging starts on the previous
   one so that item 6's rollback has a recorded version to return to. This item
   starts [R0
   Task 18](superpowers/plans/2026-11-24-r0-walking-skeleton.md#task-18-staging-installation-and-r0-exit);
   item 4 finishes it, down to its [exit
   checklist](superpowers/plans/2026-11-24-r0-walking-skeleton.md#task-18-staging-installation-and-r0-exit)
   (Step 6).
   - Provision the staging Installation from `infra/README.md`, with one
     difference: check out the **new** release's tag, and set `pranata_version`
     to the **previous** release, without the `v`. Provisioning installs
     `pranata_version` on an empty Installation.
   - Right after provisioning, before anyone opens the Access Link, fill it
     with the demo seed of the **previous** release, the one that runs there: a
     seed calls the endpoints of its own release, and the new one stops half-way
     where the previous release lacks one. `just seed-check` in CI has tried the
     new release's seed. Check out the previous release's tag and run `bun
     install` (see [A staging or demo
     Installation](../infra/README.md#a-staging-or-demo-installation)): set
     `PRANATA_SEED_USERNAME`, `PRANATA_SEED_PASSWORD` and
     `PRANATA_SEED_ACCESS_LINK` in the environment, then run `just seed demo
     https://<staging>`. It refuses an Installation that already has a Village
     (exit 3), so it runs before anything else creates one. Its Village,
     photos and documents are what items 4 and 5 back up, check and restore.
     Then check out the new release's tag again.
   - On a phone, the home page, `/berita`, `/dokumen`, `/apbdes`, `/galeri` and
     `/cari?q=musyawarah` of staging load and show the demo content. This check
     is by hand: the end-to-end specs run only against the local test pod.
4. **R0 Task 18 is done** on that Installation.
   - Its Step 3 from a real phone: sign in at `/masuk` with the seed's username
     and password, edit the profile, upload a photo, and confirm the public
     home page updates.
   - A backup runs and the restore check passes on staging (see [Run a backup
     now and list snapshots](../infra/README.md#run-a-backup-now-and-list-snapshots)).
     The restore check fails on a database without a Village, which is why
     item 3 seeds first.
   - The R0 exit checklist is ticked. Where it says version `0.1.x`, read the
     previous release.
5. **A disaster restore is rehearsed** on a scratch VPS from the staging
   backup, following [Rehearse a disaster
   restore](../infra/README.md#rehearse-a-disaster-restore). The seeded News
   Posts and Transparency Documents give it an image and a PDF to check.
6. **Deploy and rollback work on staging.** Back up first (see [Back up before
   a deploy that migrates](../infra/README.md#back-up-before-a-deploy-that-migrates)).
   Then `just deploy staging <new release>`, and `just rollback staging`,
   which returns staging to the previous release; both succeed. Deploy the new
   release again afterwards, so that staging ends on it. Paste the output.
7. **The stranger test (D-54) passes.** Someone other than the maintainer
   follows `infra/README.md` on a fresh VPS until they have a running
   Installation and its first Administrator, without help. Record their notes
   (where they got stuck, how long it took) in the release pull request, and
   fix every stuck point in the guide before the release.
8. **The images come from CI.** The release pull request's images are
   published by `just publish-images` from the CI run of the release commit
   (see [Flow](#flow)). Link the release workflow log.
9. **Sidomukti runs R1.** The production Installation runs the R1 version, its
   content is entered (no demo seed), and the WordPress site points to it.
   This is the R1 exit in section 7 of the R1 spec.

## R2-A checklist

R2-A is the release with encrypted servers ([ADR 0011](adr/0011-encrypted-home-unlocked-by-hand.md)).
Work through the items in order and record each result in its release pull
request.

1. **The virtual machine tests pass.** Both `infra-vm` jobs, `plain` and
   `encrypted`, are green on the pull request, and so is `just infra-test` (CI
   job `infra-test`).
2. **Both `infra-vm` jobs are required checks on `main`.** As for `compat`
   (item 2 above), a job can be made required only after it has reported there
   once. Then add `infra-vm (plain)` and `infra-vm (encrypted)` to the required
   status checks. Evidence: `gh api
   repos/{owner}/{repo}/branches/main/protection` lists both.
3. **Staging was rebuilt on an encrypted home** with
   `pranata_resident_data: demo` and restored from its backup, following
   [Encrypt an Installation that already
   runs](../infra/README.md#encrypt-an-installation-that-already-runs).
4. **Staging has new backup credentials**: a new restic password and a new
   bucket key, with the old key revoked ([Change the backup's
   credentials](../infra/README.md#change-the-backups-credentials)).
5. **A reboot is timed.** `sudo reboot` on staging, then `just unlock staging`:
   record how long the site was down.
6. **Staging was also unlocked once from a phone**, with `sudo pranata-unlock`
   in an SSH app.
7. **Every Installation that stays unencrypted was provisioned once** with this
   release (`just provision <host>`, at a quiet hour). A deploy changes the
   application only: this run brings PostgreSQL's shorter log lines and the new
   disk check, and restarts PostgreSQL and the API.
8. **Sidomukti's production server is provisioned with an encrypted home from
   the start.**

## R2-B checklist

R2-B is the release that stores residents: import, the family screen, search
and prints. Work through the items in order and record each result in its
release pull request.

1. **The items of the R2-A checklist are done.**
2. **CI is green, and its numbers are in the pull request.** The `perf` job
   measures search and prints with 6,000 invented residents; copy its lines that
   start with `load:` into the pull request. The `compat` job signs in a User
   with `resident.write` on the previous release, 0.10.0, and both `infra-vm`
   jobs check that `pranata_resident_data` reaches the API.
3. **Staging runs with `pranata_resident_data: demo` and was filled.** Do this
   before the data is locked, because the lock ends typing and import. From R2-C
   on the demo seed locks the village it fills, so use a village that 0.11.0's
   seed filled, a restored backup that is not locked, or [one set up by
   hand](../infra/README.md#a-staging-or-demo-installation). First see that
   Desa, Wilayah has the places that
   [`prodeskel.xls`](../apps/api/tests/fixtures/import/prodeskel.xls) names, and
   add those that are missing:

   | Hamlet | RW | RTs     |
   | ------ | -- | ------- |
   | Mawar  | 1  | 1, 2, 3 |
   | Melati | 2  | 1       |

   The village has to use RWs. RW numbers are unique across the village, so an
   RW 1 or RW 2 that is there already, in whatever Hamlet, gets the missing RTs;
   the import then takes its Families over and notes that the Hamlet differs.
   The file also names RT 9 of RW 1, which must not exist: its Family is listed
   for typing. Then fill staging once by the import of that file and once by
   typing five Families from invented family cards. Write down the minutes per
   Family. Every NIK and family card number typed starts with `99`.
4. **Deploy and rollback work on staging.** Back up first. Then `just deploy
   staging <new release>` and `just rollback staging`; a User with
   `resident.write` can sign in after the rollback. Deploy the new release again
   afterwards.
5. **One RT's Check List was printed on F4 paper and is readable.**
6. **The Prodeskel steps are compared with the real application.** The import
   screen and [the guide](../infra/README.md#fill-the-village-from-prodeskel)
   take them from a handbook found online, not from Prodeskel itself. Correct
   both if the menu or the buttons differ.
7. **The guide's list [Before the first real
   resident](../infra/README.md#before-the-first-real-resident) is complete for
   the first village** before anyone types or imports the first resident.
8. **The maintainer imports the real file there, and only there.** Not on
   staging or on a developer's computer, and nothing of it, not even a count,
   enters this repository or a pull request.
9. **SIAK's `Status` words are checked, if a village with a SIAK file turns
   up.** Compare them with [Appendix
   B](superpowers/specs/2026-12-25-pranata-r2-population-design.md#appendix-b-files-the-import-reads)
   of the R2 design: they were not seen in a real file. The file itself stays
   with the village.

## R2-C checklist

R2-C is the release with the lock, events, the monthly recap and the books. Work
through the items in order and record each result in its release pull request.
The guide's sections [Lock the initial
data](../infra/README.md#lock-the-initial-data) and [Every
month](../infra/README.md#every-month) have the steps.

1. **The items of the R2-B checklist are done.** Its item 3 comes first of all:
   the lock ends typing and import on that village.
2. **CI is green, and its numbers are in the pull request.** The `perf` job
   locks 6,000 invented residents, records 200 events and measures the recap and
   the books; copy its block that starts with `figures:`. The `compat` job runs
   0.11.0 on a locked Baseline, and `seed-check` runs the new demo seed.
3. **Staging went through the lock**, by hand and not by the demo seed. Its data
   blocked the lock at first, and the list said why. The lock was undone once
   and made again, with this month as the first. After the first event
   **Batalkan penguncian** was gone.
4. **Staging went through every kind of change**: a birth, a death, an arrival,
   the return of someone who had left, a departure, a move to another Hamlet, a
   split and a join; and a void of one of each. **Rekap bulanan** shows no
   difference afterwards, and both books of the open month say KONSEP on every
   page.
5. **Deploy and rollback work with a locked Baseline.** Back up first. `just
   rollback staging` returns to 0.11.0: residents can be looked up, and a save
   is refused because the data is locked. After `just deploy staging <new
   release>` the events and the recap are there again. What else to expect of
   0.11.0 is in [Manual rollback](../infra/README.md#manual-rollback); repeat
   that list in the notes of the GitHub release.
6. **Each book was printed on F4 and is readable**: B.1, B.2, B.3 and B.4, with
   several pages where the data allows it.
7. **Each book was held beside the official scan of the annex** of Permendagri
   47/2016 (<https://peraturan.go.id/files/bn1100-2016.pdf>): the columns, their
   numbers, the groups above them and the signatures. Until now they were only
   compared with a copy on another village's website. B.3 prints "(30+31)" over
   column 32 on purpose, where that copy says "(31+32)".
8. **One month was closed, reopened, closed again and sent on staging**, once a
   month had ended there. This is the first time that these steps run from the
   screen on a real server, as no seed can end a month. The stored PDFs were the
   same on a second print. An event that was recorded after the closing with a
   date in that month counts in the next one.
9. **The restore of an older backup was rehearsed on staging.** Before the
   closing in item 8, back up staging and keep that backup [with a
   tag](../infra/README.md#lock). Then record an event and a move dated in the
   month that will be closed, and close and send it. Restore the tagged backup
   onto a scratch VPS, as in [Rehearse a disaster
   restore](../infra/README.md#rehearse-a-disaster-restore) with staging in place
   of the village. In the copy command put that snapshot's ID in place of
   `--tag pranata latest`: restic refuses an ID together with a tag there. The
   copy has a new ID, so restore `latest` from then on. Then follow [After
   restoring an older
   backup](../infra/README.md#after-restoring-an-older-backup). Every figure of
   the month agrees with the signed B.3.
10. **The first village locks only after** each of its RTs with Families was
    checked on paper by its RT head, and after a [restore was
    rehearsed](../infra/README.md#rehearse-a-disaster-restore) from a backup of
    that Installation. Items 8 and 9 are done before that village closes its
    first month. No figure of the village enters this repository or a pull
    request.

## R2-D checklist

R2-D is the release with the public population figures. Work through the items in
order and record each result in its release pull request. The guide's section
[The figures on the public site](../infra/README.md#the-figures-on-the-public-site)
says what to expect. Item 1 is done on the release pull request before it is
merged. The other items need the released images, so they come after the
release; record their results in the same pull request.

1. **CI is green, and two numbers are in the pull request:** the p95 of the page
   `population` from the `load` job, and the script size of `/penduduk` from the
   `e2e` job.
2. **Staging was rebuilt on an encrypted home**, as item 3 of the R2-A checklist
   has it. This was left until all of R2 was built. Provision it with 0.12.0, so
   that there is a release to roll back to. The demo seed of 0.12.0 locks the
   village it fills, so for item 3 of the R2-B list, which needs an unlocked
   one, [set the village up by
   hand](../infra/README.md#a-staging-or-demo-installation).
3. **This release was deployed to staging.**
4. **The lists of R2-B, R2-C and this one were gone through, in that order.**
   Read item 5 first: its checks are made during the R2-C list. The rollback in
   item 5 of the R2-C list returns to 0.12.0 here, not to 0.11.0: events and the
   recap keep working, and the public figures are gone until this release is
   deployed again.
5. **The public figures work on staging.** Look while going through the R2-C
   list, as the undo is gone after its first event. The figures appear with the
   lock and vanish with the undo in its item 3. In its item 8, closing the month
   leaves them as they are and marking it sent changes them. At the end, set
   `pranata_resident_data: "off"`, run `just provision staging` and [restart the
   web server](../infra/README.md#switching-residents-off-again): the figures
   are gone. Then set `demo` again and provision.
6. **R2 is finished** ([section 7 of the R2
   design](superpowers/specs/2026-12-25-pranata-r2-population-design.md#7-plans-and-their-order))
   when the first village has locked its Baseline, has sent one Monthly Recap
   printed from Pranata, and shows its figures on the public site. No figure of
   the village enters this repository or a pull request.

## The first release was pinned to 0.1.0

The first release used `"release-as": "0.1.0"` on the package entry, because the
manifest already said `0.1.0` while no tag existed. The pin was removed right
after v0.1.0, so release-please now computes each version from the commits.
Only add `release-as` again to force a specific version, and remove it in the
pull request that follows that release.

## Maintainer setup (one time)

Pull requests opened with the default `GITHUB_TOKEN` do not trigger other
workflows, so the release pull request would never get its required checks.
Create a token and store it as the repository secret `RELEASE_PLEASE_TOKEN`:

- Fine-grained personal access token, resource owner `dodoarmando`, repository
  access limited to `dodoarmando/pranata`, with repository permissions
  Contents: read and write, Pull requests: read and write, Issues: read and
  write (release-please manages labels), and Metadata: read. Or a GitHub App
  installed on the repository with the same permissions, with a step that mints
  its token.
- Without the secret the workflow falls back to `GITHUB_TOKEN`. That also needs
  Settings, Actions, General, "Allow GitHub Actions to create and approve pull
  requests" turned on, and the release pull request then needs its checks
  triggered by hand (push an empty commit to its branch from a real account).

The first push of the two ghcr packages uses `GITHUB_TOKEN` with `packages:
write`. The images carry the `org.opencontainers.image.source` label (see
[Flow](#flow)) so ghcr links them to the repository. If a push is refused,
link the package to the repository in its settings.

## Bot commits and the commit rules

- Renovate commits are signed off with the bot identity and use the
  `build(deps)` type and scope, so DCO and commitlint accept them.
- release-please's release commit has no sign-off. `commitlint.config.ts`
  skips exactly the title `chore(release): X.Y.Z`. Anyone can write that title,
  so reviewers must not approve a human commit that uses it; real release
  commits come only from the release pull request.
