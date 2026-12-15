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
   that commit as their `org.opencontainers.image.revision` label, and pushes
   those exact images. What users run is what CI tested. The artifact is kept
   for 3 days, so a release cut later than that cannot publish.

## When CI failed on the release commit

The images job then stops with "CI did not pass for <sha>; nothing published".
Fix the problem on `main` and let release-please cut the next patch release,
which publishes its own tested images. Never re-run the release by hand with a
rebuild: that would publish images CI did not test.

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
then `infra/dev/stack.sh swap` replaces the api and web with the previous
release's published images (the newest `v*` tag before the change,
`tools/ci/previous-release.sh`). That release then has to report its version,
serve the seeded home page and a News Post, sign in its Administrator, and
publish a new News Post. A migration that breaks N-1 fails this job.

The same holds for configuration. When release N changes a file that N-1
cannot read, the template keeps the old form for releases below a version
gate, as `api.env.j2` and `pranata-migrate.container` do with
`pranata_split_migrate_since`. A rollback renders the files for the release it
moves to.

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
write`. The images carry the `org.opencontainers.image.source` label so ghcr
links them to the repository. If a push is refused, link the package to the
repository in its settings.

## Bot commits and the commit rules

- Renovate commits are signed off with the bot identity and use the
  `build(deps)` type and scope, so DCO and commitlint accept them.
- release-please's release commit has no sign-off. `commitlint.config.ts`
  skips exactly the title `chore(release): X.Y.Z`. Anyone can write that title,
  so reviewers must not approve a human commit that uses it; real release
  commits come only from the release pull request.
