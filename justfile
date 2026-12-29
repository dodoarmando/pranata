set shell := ["bash", "-euo", "pipefail", "-c"]

# Dev defaults for sqlx macros and tests (trust auth, dev container only).
export DATABASE_URL := env("DATABASE_URL", "postgres://postgres@127.0.0.1:55432/pranata")

# The repository the images' source label names, so ghcr links the packages to it.
# CI sets it to its own repository; `images` and `check-images` both use it.
export PRANATA_IMAGE_SOURCE := env("PRANATA_IMAGE_SOURCE", "https://github.com/dodoarmando/pranata")

# List available recipes.
default:
    @just --list

# Install JavaScript dependencies (tooling, git hooks and the web app).
install:
    bun install --frozen-lockfile

# The web dev server (port 3000) proxies /api to the API, serves /media from the
# media directory, and proxies the admin app's addresses to its own dev server
# (port 3001). Values come from infra/dev/env.sh and are dev-only.
# Run the API and the web dev servers together (needs `just db-up db-migrate`).
dev:
    #!/usr/bin/env bash
    set -euo pipefail
    source infra/dev/env.sh
    mkdir -p "$PRANATA_MEDIA_DIR"
    trap 'kill 0' EXIT
    cargo run -q -- serve &
    bun run --filter @pranata/web dev &
    wait -n

# Dev only: create the Village from a code in the bundled dataset, e.g. 14.05.03.2002.
dev-village-init code:
    @source infra/dev/env.sh && cargo run -q -- village init --code {{ quote(code) }}

# Dev only: create a User and print their Access Link (open it within 24 hours).
dev-create-admin username name:
    @source infra/dev/env.sh && cargo run -q -- user create-admin {{ quote(username) }} --name {{ quote(name) }}

# Start the local database container (no-op in CI, where a service container is used).
db-up:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -n "${CI:-}" ]; then
        echo "db-up: CI is set, skipping (CI provides its own postgres)"
        exit 0
    fi
    if podman container exists pranata-db; then
        podman start pranata-db >/dev/null
    else
        podman run -d --name pranata-db \
            -e POSTGRES_HOST_AUTH_METHOD=trust \
            -e POSTGRES_DB=pranata \
            -p 127.0.0.1:55432:5432 \
            -v "{{ justfile_directory() }}/infra/dev/postgres-init.sql:/docker-entrypoint-initdb.d/00-init.sql:ro,z" \
            docker.io/library/postgres:19.0 >/dev/null
    fi
    until podman exec pranata-db pg_isready -U postgres -d pranata -h 127.0.0.1 >/dev/null 2>&1; do
        sleep 1
    done
    echo "db-up: postgres ready on 127.0.0.1:55432"

# Apply the database init SQL (roles and grants) to the dev or CI database.
db-init:
    psql "postgres://postgres@127.0.0.1:55432/pranata" -v ON_ERROR_STOP=1 -f infra/dev/postgres-init.sql

# Apply database migrations with the owner role. The default URL holds the
# dev-only owner password from infra/dev/postgres-init.sql; real installations
# set MIGRATION_DATABASE_URL. (sqlx-cli, so it works before the crate compiles).
db-migrate:
    sqlx migrate run --source apps/api/migrations --database-url "${MIGRATION_DATABASE_URL:-postgres://pranata_owner:pranata_owner_dev@127.0.0.1:55432/pranata}"

# Generate the OpenAPI contract, then the web API client from it (Orval).
gen:
    SQLX_OFFLINE=true cargo run -q -- openapi | bunx biome format --stdin-file-path=apps/api/openapi.json > apps/api/openapi.json.tmp
    mv apps/api/openapi.json.tmp apps/api/openapi.json
    bun run --filter @pranata/web gen

# Run all tests.
test: test-api test-web

# Run every check available so far (infra checks join in later tasks).
check: check-api check-web check-trace check-village-data

# Validate commit messages from a ref to HEAD.
check-commits from="origin/main":
    bunx commitlint --from {{ from }} --to HEAD

# Reads EVENT, BASE_REF and PUSH_BEFORE from the environment (the workflow sets them).
# CI: validate the commits of a pull request or push.
ci-commits:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "${EVENT:?set EVENT}" = "pull_request" ]; then
        from="origin/${BASE_REF:?set BASE_REF}"
    elif [ "${PUSH_BEFORE:?set PUSH_BEFORE}" = "0000000000000000000000000000000000000000" ]; then
        # First push of a branch: check everything after the root commit.
        from="$(git rev-list --max-parents=0 HEAD | tail -n 1)"
    else
        from="$PUSH_BEFORE"
    fi
    just check-commits "$from"

# Lint without a database: Biome, rustfmt, clippy on the offline sqlx data, village data.
lint:
    bunx biome ci
    cargo fmt --all --check
    SQLX_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings
    tools/no-village-data.sh
    tools/ci/check-workflows.sh .github/workflows/ci.yml .github/workflows/release.yml .github/actions/*/action.yml

# Verify the committed sqlx offline data matches the queries (needs a migrated database).
check-sqlx:
    cargo sqlx prepare --workspace --check -- --all-targets

# Check dependency advisories, licences, bans and sources (deny.toml).
deny:
    cargo deny check advisories licenses bans sources

# Verify every release-managed version file agrees with .release-please-manifest.json.
check-versions:
    tools/ci/check-versions.sh

# Typecheck the web app: the public site and the admin app, each with its own router.
typecheck:
    bun run --filter @pranata/web typecheck

# Run API checks: format, clippy pedantic, sqlx offline data, tests.
check-api:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo sqlx prepare --workspace --check -- --all-targets
    cargo test --workspace --locked

# Run web checks: Biome, typecheck, production build, unit tests on that build.
check-web:
    bunx biome ci
    bun run --filter @pranata/web typecheck
    bun run --filter @pranata/web build
    bun run --filter @pranata/web test:built

# Verify the committed OpenAPI contract and generated web client are up to date.
check-contract:
    #!/usr/bin/env bash
    set -euo pipefail
    just gen
    paths=(apps/api/openapi.json apps/web/src/api/generated apps/web/src/api/public)
    if [ -n "$(git status --porcelain -- "${paths[@]}")" ]; then
        echo "check-contract: generated output differs from what is committed; run 'just gen' and commit the result" >&2
        git status --short -- "${paths[@]}" >&2
        exit 1
    fi
    echo "check-contract: up to date"

# Verify every design decision is cited by a plan task, the roadmap or Not built.
check-trace:
    bun tools/trace/trace.ts

# Install the pinned Ansible toolchain and collections into target/infra.
[private]
infra-tools:
    #!/usr/bin/env bash
    set -euo pipefail
    venv=target/infra
    stamp="$venv/.installed"
    if [ ! -f "$stamp" ] || [ infra/requirements.txt -nt "$stamp" ] || [ infra/requirements.yml -nt "$stamp" ]; then
        python3 -m venv "$venv"
        "$venv/bin/pip" install --quiet -r infra/requirements.txt
        ANSIBLE_CONFIG="{{ justfile_directory() }}/infra/ansible.cfg" "$venv/bin/ansible-galaxy" collection install --upgrade -r infra/requirements.yml -p "$venv/collections"
        touch "$stamp"
    fi

# Lint the Ansible role and playbooks, check their syntax, and dry-run the rendered Quadlet units.
check-infra: infra-tools
    @infra/check.sh

# Run decision traceability in strict mode (roadmap-only citations fail), for one release if named.
check-trace-strict release="":
    bun tools/trace/trace.ts --strict {{ release }}

# Run web unit tests.
test-web:
    bun run --filter @pranata/web test

# Run API tests (needs `just db-up`).
test-api:
    cargo test --workspace --locked

# Recovery: create an Administrator when the first run stopped before it did; prints the Access Link once.
create-admin host username name: infra-tools
    PRANATA_ADMIN_USERNAME={{ quote(username) }} PRANATA_ADMIN_NAME={{ quote(name) }} \
    PATH="{{ justfile_directory() }}/target/infra/bin:$PATH" ANSIBLE_CONFIG="{{ justfile_directory() }}/infra/ansible.cfg" \
        ansible-playbook -i "${PRANATA_INVENTORY:?set PRANATA_INVENTORY to your inventory file}" infra/create-admin.yml -l {{ host }}

# Provision a disposable Debian 13 + systemd container with the role and check the Installation.
infra-test: infra-tools images
    infra/test/run.sh

# Provision and reboot a disposable Debian 13 virtual machine (needs Linux with KVM and QEMU): just infra-vm-test plain|encrypted
infra-vm-test kind: infra-tools images
    infra/test/vm.sh {{ kind }}

# Provision one Installation (or `all`) from the inventory named by $PRANATA_INVENTORY.
provision host: infra-tools
    PATH="{{ justfile_directory() }}/target/infra/bin:$PATH" ANSIBLE_CONFIG="{{ justfile_directory() }}/infra/ansible.cfg" \
        ansible-playbook -i "${PRANATA_INVENTORY:?set PRANATA_INVENTORY to your inventory file}" infra/provision.yml -l {{ host }}

# Deploy a version to one Installation (or `all`); a failed health check rolls it back.
deploy host version: infra-tools
    PATH="{{ justfile_directory() }}/target/infra/bin:$PATH" ANSIBLE_CONFIG="{{ justfile_directory() }}/infra/ansible.cfg" \
        ansible-playbook -i "${PRANATA_INVENTORY:?set PRANATA_INVENTORY to your inventory file}" infra/deploy.yml -l {{ host }} -e pranata_version={{ version }}

# Move one Installation (or `all`) back to the version its last deploy or rollback recorded.
rollback host: infra-tools
    PATH="{{ justfile_directory() }}/target/infra/bin:$PATH" ANSIBLE_CONFIG="{{ justfile_directory() }}/infra/ansible.cfg" \
        ansible-playbook -i "${PRANATA_INVENTORY:?set PRANATA_INVENTORY to your inventory file}" infra/rollback.yml -l {{ host }}

# After a reboot: open the encrypted home of one Installation (or `all`) and wait until its site answers.
unlock host: infra-tools
    PATH="{{ justfile_directory() }}/target/infra/bin:$PATH" ANSIBLE_CONFIG="{{ justfile_directory() }}/infra/ansible.cfg" \
        ansible-playbook -i "${PRANATA_INVENTORY:?set PRANATA_INVENTORY to your inventory file}" infra/unlock.yml -l {{ host }}

# Fail when real village data leaks outside allowed paths.
check-village-data:
    tools/no-village-data.sh

# Build the api and web images for linux/amd64 (podman). PRANATA_SKIP_IMAGES=1 reuses
# loaded ones. The version label is the release in .release-please-manifest.json, not
# the tag: release images are CI's `local` ones, published as they are (D-46).
images tag="local":
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "${PRANATA_SKIP_IMAGES:-}" = "1" ]; then
        echo "images: PRANATA_SKIP_IMAGES=1, reusing the images already in podman"
        exit 0
    fi
    version="$(jq -er '."."' .release-please-manifest.json)"
    # On the command line, not as LABEL lines: buildah reuses a cached LABEL
    # layer whatever the build args say, which would keep an old revision.
    labels=(
        --label "org.opencontainers.image.version=$version"
        --label "org.opencontainers.image.revision=$(git rev-parse HEAD)"
        --label "org.opencontainers.image.source=$PRANATA_IMAGE_SOURCE"
    )
    podman build --platform linux/amd64 "${labels[@]}" -f apps/api/Containerfile -t pranata-api:{{ tag }} .
    podman build --platform linux/amd64 "${labels[@]}" -f apps/web/Containerfile -t pranata-web:{{ tag }} .

# Verify both images run as 65532:65532, expose their port and carry the OCI labels,
# with the manifest's version, this commit's revision and PRANATA_IMAGE_SOURCE.
check-images tag="local":
    tools/ci/check-images.sh {{ tag }}

# CI: write the local images to images.tar.gz for the jobs that need them.
images-save tag="local":
    podman save --multi-image-archive localhost/pranata-api:{{ tag }} localhost/pranata-web:{{ tag }} | gzip -1 > images.tar.gz

# Release: publish the images CI tested for GITHUB_SHA to ghcr.io (D-46). Needs GH_TOKEN,
# GITHUB_SHA, GHCR_USER, GHCR_TOKEN; PRANATA_PUBLISH_DRY_RUN=1 stops before any login or push.
publish-images version:
    tools/ci/publish-images.sh {{ version }}

# Offline test of publish-images.sh with a gh shim and stand-in images in an isolated podman store.
test-publish-images:
    tools/ci/publish-images.test.sh

# Offline tests of the CI helper scripts that need no podman (scratch git repositories, shims).
test-ci-scripts:
    tools/ci/previous-release.test.sh
    tools/ci/check-split-version.test.sh
    tools/ci/stack-swap.test.sh
    tools/ci/publish-images-guard.test.sh
    tools/ci/check-workflows.test.sh

# Fail when release v<pranata_split_migrate_since> was cut without the split migrate step.
check-split-version:
    tools/ci/check-split-version.sh

# CI: load the images written by images-save.
images-load:
    podman load --input images.tar.gz

# CI: prepare the runner for rootless Podman pods with enforced cgroup limits.
podman-rootless:
    tools/ci/setup-rootless-podman.sh

# CI: install QEMU and make /dev/kvm writable, for infra-vm-test.
kvm:
    tools/ci/setup-kvm.sh

# CI: install the toolchain pinned by rust-toolchain.toml.
setup-rust:
    rustup toolchain install

# CI: install sqlx-cli at $SQLX_CLI_VERSION (the setup action sets it).
setup-sqlx-cli:
    cargo install sqlx-cli --version "${SQLX_CLI_VERSION:?set SQLX_CLI_VERSION}" --locked --no-default-features --features rustls,postgres

# No --with-deps: the CI runner image already carries Chrome's libraries, and the
# apt mirrors failed the job twice.
# Install the Chromium that Playwright drives.
playwright-install:
    cd apps/web && bunx playwright install chromium

# Scan the api and web images for HIGH and CRITICAL vulnerabilities that have a
# fix available (D-48), with Trivy from its official image. Fails on any finding.
# The images are exported to target/trivy and the vulnerability database is
# cached in target/trivy/cache. An exception needs a per-CVE entry with a
# justification in .trivyignore, and only when no fix exists.
scan-images tag="local":
    #!/usr/bin/env bash
    set -euo pipefail
    root="{{ justfile_directory() }}"
    dir="$root/target/trivy"
    mkdir -p "$dir/cache" "$dir/images"
    status=0
    for name in api web; do
        rm -f "$dir/images/$name.tar"
        podman save --format docker-archive -o "$dir/images/$name.tar" "localhost/pranata-$name:{{ tag }}"
        echo "scan-images: pranata-$name:{{ tag }}"
        podman run --rm \
            -v "$dir/cache:/root/.cache:z" \
            -v "$dir/images:/images:ro,z" \
            -v "$root/.trivyignore:/work/.trivyignore:ro,z" \
            -w /work \
            docker.io/aquasec/trivy:0.77.0 image --input "/images/$name.tar" \
            --severity HIGH,CRITICAL --ignore-unfixed --exit-code 1 --no-progress \
            --ignorefile /work/.trivyignore || status=1
    done
    exit "$status"

# Run end-to-end tests against the production images in a resource-limited pod.
e2e: images
    #!/usr/bin/env bash
    set -euo pipefail
    root="{{ justfile_directory() }}"
    trap 'status=$?; if [ "$status" -ne 0 ]; then "$root/infra/dev/stack.sh" logs "$root/target/e2e/logs" || true; "$root/infra/dev/stack.sh" logs "$root/target/e2e/logs" --no-init || true; fi; "$root/infra/dev/stack.sh" down --no-init; "$root/infra/dev/stack.sh" down' EXIT
    "$root/infra/dev/stack.sh" up
    "$root/load/seed.sh"
    cd "$root/apps/web"
    bunx playwright install chromium
    bunx playwright test

# Runs the cheap guards first (check-split-version, the previous-release lookup),
# then builds the images, starts the pod with them, which migrates it, seeds it and
# locks its Baseline (load/lock.sh), swaps its api and web for N-1's released
# images (ghcr.io), then runs the compat spec on them.
# Run the previous release (N-1) on this change's schema (D-50).
compat:
    #!/usr/bin/env bash
    set -euo pipefail
    root="{{ justfile_directory() }}"
    "$root/tools/ci/check-split-version.sh"
    previous="$("$root/tools/ci/previous-release.sh")"
    echo "compat: previous release is $previous"
    "{{ just_executable() }}" --justfile "$root/justfile" images
    trap 'status=$?; if [ "$status" -ne 0 ]; then "$root/infra/dev/stack.sh" logs "$root/target/e2e/logs" || true; fi; "$root/infra/dev/stack.sh" down' EXIT
    "$root/infra/dev/stack.sh" up
    "$root/load/seed.sh"
    "$root/load/lock.sh"
    "$root/infra/dev/stack.sh" swap "$previous"
    cd "$root/apps/web"
    bunx playwright install chromium
    PRANATA_COMPAT_VERSION="$previous" bunx playwright test --project compat

# Run Lighthouse CI and the bundle size limit, then time search, the recap and the prints with 6,000 residents (D-75, D-87).
perf: images
    #!/usr/bin/env bash
    set -euo pipefail
    root="{{ justfile_directory() }}"
    trap 'status=$?; [ "$status" -eq 0 ] || "$root/infra/dev/stack.sh" logs "$root/target/e2e/logs" || true; "$root/infra/dev/stack.sh" down' EXIT
    "$root/infra/dev/stack.sh" up
    "$root/load/seed.sh"
    rm -rf "$root/target/lighthouse"
    cd "$root/apps/web"
    bunx playwright install chromium
    bun run build
    bun run size
    bunx lhci autorun --config=lighthouserc.cjs
    for report in "$root"/target/lighthouse/*.report.json; do
        jq -r '"lighthouse: performance \(.categories.performance.score) accessibility \(.categories.accessibility.score) lcp \(.audits["largest-contentful-paint"].displayValue) tbt \(.audits["total-blocking-time"].displayValue)"' "$report"
    done
    "$root/load/residents.sh"

# Run the k6 load test (300 visitors) against the images, with k6 from its official image.
load: images
    #!/usr/bin/env bash
    set -euo pipefail
    root="{{ justfile_directory() }}"
    trap 'status=$?; [ "$status" -eq 0 ] || "$root/infra/dev/stack.sh" logs "$root/target/e2e/logs" || true; "$root/infra/dev/stack.sh" down' EXIT
    "$root/infra/dev/stack.sh" up
    "$root/load/seed.sh"
    # The population page exists only once the Baseline is locked.
    "$root/load/lock.sh"
    mkdir -p "$root/target/load"
    podman run --rm --network=host --user 0:0 \
        -v "{{ justfile_directory() }}/load:/load:ro,z" \
        -v "{{ justfile_directory() }}/target/e2e:/seed:ro,z" \
        -v "{{ justfile_directory() }}/target/load:/out:z" \
        -e BASE_URL="https://localhost:${PRANATA_E2E_PORT:-8443}" \
        docker.io/grafana/k6:2.4.0 run --summary-export=/out/summary.json /load/public.js

# PRANATA_SEED_USERNAME and PRANATA_SEED_PASSWORD come from the environment, never argv;
# PRANATA_SEED_ACCESS_LINK (the first Administrator's link), when set, is redeemed with that
# password first. Exits 3, writing nothing, when the Installation already has a Village.
# Fill an empty Installation through its admin API (only `demo`, D-56): just seed demo https://...
seed kind origin:
    #!/usr/bin/env bash
    set -euo pipefail
    kind={{ quote(kind) }}
    if [ "$kind" != "demo" ]; then
        echo "seed: unknown kind $kind; only demo exists" >&2
        exit 1
    fi
    exec bun apps/web/seed/demo/run.ts --origin {{ quote(origin) }}

# Run the demo seed on a fresh --no-init pod, check the site it fills, and check that a second run refuses it (exit 3).
seed-check: images
    #!/usr/bin/env bash
    set -euo pipefail
    root="{{ justfile_directory() }}"
    trap 'status=$?; if [ "$status" -ne 0 ]; then "$root/infra/dev/stack.sh" logs "$root/target/e2e/logs" --no-init || true; fi; "$root/infra/dev/stack.sh" down --no-init' EXIT
    # The demo seed fills an Installation that may hold invented residents.
    export PRANATA_RESIDENT_DATA=demo
    "$root/infra/dev/stack.sh" up --no-init
    origin="https://localhost:${PRANATA_E2E_NOINIT_PORT:-8444}"
    # The --no-init pod's first Administrator (apps/web/e2e/stack.ts): test values, not secrets.
    export PRANATA_SEED_USERNAME=siap PRANATA_SEED_PASSWORD=siap-password-123 PRANATA_SEED_INSECURE_TLS=1
    PRANATA_SEED_ACCESS_LINK="$(cat "$root/target/e2e/access-link-setup.txt")"
    export PRANATA_SEED_ACCESS_LINK
    "{{ just_executable() }}" --justfile "$root/justfile" seed demo "$origin"
    (cd "$root/apps/web" && bunx playwright install chromium && bunx playwright test --project demo-seed)
    status=0
    "{{ just_executable() }}" --justfile "$root/justfile" seed demo "$origin" || status=$?
    if [ "$status" -ne 3 ]; then
        echo "seed-check: the second run exited $status, not 3" >&2
        exit 1
    fi
    echo "seed-check: the second run refused the filled Installation"
