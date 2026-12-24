# R2-A Protected Server Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A village's server keeps everything Pranata stores on an encrypted volume that the operator opens after a reboot, only such a server can be switched on for resident data, and this release can already read what the next one will write.

**Architecture:** The Ansible role puts the `pranata` user's home, which holds the database, media, secrets, images and backup dumps, on a LUKS2 volume: a file on the only disk, or a second disk. At boot nothing opens it; `just unlock <host>` or `sudo pranata-unlock` does, and only then does the user's systemd manager start the containers. A new test boots a real Debian 13 virtual machine and reboots it, because the existing infra test runs in a rootless container that can open no encrypted volume. In the API, unknown Permission names and values marked sensitive become harmless to read, one release before anything writes them.

**Tech Stack:** Ansible (ansible-core 2.22), cryptsetup (LUKS2, argon2id), systemd, Podman 5.4 Quadlet, QEMU/KVM with the Debian 13 genericcloud image, Rust (axum, SQLx), TypeScript (Bun, TanStack), GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-25-pranata-r2-population-design.md`, decisions D-64, D-65, D-66, D-69, D-70, D-71 and D-93. Also read `CONTEXT.md` and `infra/README.md`.

## Global Constraints

- The R1 decisions and the constraints of earlier plans still hold: UI copy in Indonesian, everything else in English; atomic Conventional Commits with `git commit -s`; scopes `api`, `web`, `infra`, `ci`, `tools`, `adr`, `spec`, `plan`, `release`; clippy pedantic; SQLx macros with committed `.sqlx/`; CI steps are exactly `just <recipe>`.
- No database migration in this plan. Release N-1 runs on the same schema.
- The work stays on one branch; the maintainer decides how it is split into pull requests, and approves each before it is opened or merged.
- An Installation with `pranata_encrypted_home: false` (the default) and `pranata_resident_data: off` (the default) behaves exactly as before.
- The target stays a VPS with Debian 13 on amd64, 2 GB RAM and 1–2 vCPU.
- A passphrase travels on stdin only: never on a command line, in a file on the VPS, in an env file or in Ansible output.
- The role formats a place only when `wipefs` finds nothing on it, and never mounts over a home that holds data.
- Paths and names used by several tasks: volume file `/var/lib/pranata/home.luks`, mapper name `pranata-home` (`/dev/mapper/pranata-home`), unlock script `/usr/local/sbin/pranata-unlock`.

## Review Focus

1. **`pranata_resident_data: off` without quotes.** YAML reads it as `false`; an operator expects "off", not an error. Task 8.
2. **A provision run that stopped after creating the volume's file and before formatting it.** The next run finishes the job instead of refusing the file. Task 6.
3. **`just deploy`, `just rollback` or `just create-admin` while the server is locked.** Each says that the server is locked and changes nothing; today they would say it was never provisioned. Task 7.
4. **A passphrase typed on a phone's SSH app.** The line's end is not part of it, and spaces inside it are. Task 7.
5. **The disk alarm on an encrypted server.** The volume's file is most of the disk from the first day; the alarm must not ring for it, and must ring when the volume itself fills up. Task 6.

---

## File structure

```
tools/trace/trace.ts                              judge one release (Task 1)
apps/api/src/access/{grants,mod,roles,users}.rs   unknown Permission names (Task 2)
apps/api/src/audit.rs                             ShownChange, hidden values (Task 3)
apps/web/src/lib/audit-labels.ts                  changeValue (Task 3)
apps/api/tests/{common/mod.rs,logging.rs}         log capture shared; error logging (Task 4)
infra/
  test/images.sh                                  image tagging and saving, shared by both tests (Task 5)
  test/vm.sh                                      the virtual machine test (Tasks 5, 6, 7)
  unlock.yml                                      `just unlock` (Task 7)
  roles/pranata/tasks/
    encrypted_home_checks.yml                     refusals, reads only (Task 6)
    encrypted_home.yml                            create, format, open, mount (Task 6)
    encrypted_home_user.yml                       ownership and the user manager's condition (Task 6)
    home_open.yml                                 refuse a locked server (Task 7)
    resident_data.yml                             the switch's refusals (Task 8)
  roles/pranata/templates/pranata-unlock.sh.j2    (Task 7)
tools/ci/setup-kvm.sh                             (Task 5)
docs/adr/0011-encrypted-home-unlocked-by-hand.md  (Task 9)
```

---

### Task 1: Strict traceability for one release

**Decisions:** D-93

**Files:**
- Modify: `tools/trace/trace.ts`, `justfile` (`check-trace-strict`), `docs/release.md` (item 1 of the R1 checklist)
- Test: `tools/trace/trace.test.ts`

**Interfaces:**
- Produces: `check(specs: string[], plans: string[], strict: boolean, judged: string[] = specs): TraceResult`; `missing` counts only decisions defined in `judged`, `unknown` still looks at all `specs`. `specsOf(release: string, names: string[], texts: string[]): string[]` returns the texts whose file name contains `-<release in lower case>-`. `report(result: TraceResult, strict: boolean, release?: string): string` starts with `trace (strict, R1)` when a release is given.
- Produces: `just check-trace-strict [release]`.

- [ ] **Step 1: Write the failing tests** at the end of `tools/trace/trace.test.ts`, with `specsOf` and `report` added to the import:

```ts
describe("strict for one release", () => {
	const r1 = "**D-01 First.** text\n";
	const r2 = "**D-61 Later.** text\n";
	const plan = [
		"### Task 1: Foo",
		"**Decisions:** D-01",
		"| R2-A Server | Volume | D-61 |",
	].join("\n");

	test("a later release's roadmap does not fail the release it judges", () => {
		const result = check([r1, r2], [plan], true, [r1]);
		expect(result.missing).toEqual([]);
		expect(result.unknown).toEqual([]);
		expect(report(result, true, "R1")).toBe("trace (strict, R1): ok");
	});

	test("without a release it judges every spec", () => {
		expect(check([r1, r2], [plan], true).missing).toEqual(["D-61"]);
	});

	test("finds a release's specs by their file name", () => {
		const names = [
			"specs/2026-11-24-pranata-r1-cms-design.md",
			"specs/2026-12-24-anyaman-redesign-design.md",
			"specs/2026-12-25-pranata-r2-population-design.md",
		];
		expect(specsOf("R1", names, ["a", "b", "c"])).toEqual(["a"]);
		expect(specsOf("R9", names, ["a", "b", "c"])).toEqual([]);
	});
});
```

- [ ] **Step 2: Run** `bun test tools/trace` → FAIL, `specsOf` is not exported.
- [ ] **Step 3: Implement** the three signatures. The command line reads `--strict [release]`. A release that no spec's name carries ends with exit 1 and `trace: no spec for release R9`. In the `justfile`, `check-trace-strict release="":` runs `bun tools/trace/trace.ts --strict {{ release }}`.
- [ ] **Step 4: Run** `bun test tools/trace` → PASS. `bun tools/trace/trace.ts --strict R1` → `trace (strict, R1): ok`. `bun tools/trace/trace.ts --strict R2` → fails and names only decisions of plans that are not written yet. `bun tools/trace/trace.ts --strict R9` → exit 1.
- [ ] **Step 5: Change item 1** of the R1 checklist in `docs/release.md` to `` `just check-trace-strict R1` prints `trace (strict, R1): ok` ``, with one sentence that the argument keeps later releases' open plans out of R1's gate.
- [ ] **Step 6: Commit** `feat(tools): judge strict traceability for one release`.

### Task 2: Permission names from a newer release

**Decisions:** D-71

**Files:**
- Modify: `apps/api/src/access/grants.rs`, `apps/api/src/access/mod.rs`, `apps/api/src/access/roles.rs`, `apps/api/src/access/users.rs`, `apps/api/src/auth/session.rs`, `apps/api/src/http/session_cookie.rs`, `.sqlx/`
- Test: `apps/api/tests/access.rs`, `apps/api/tests/roles.rs`, `apps/api/tests/users.rs`, unit tests in `access/mod.rs`

**Interfaces:**
- Produces:

```rust
pub struct Grants {
    pub role: RoleRef,
    /// In catalogue order: all of them for the Administrator Role.
    pub permissions: Vec<Permission>,
    /// The Role also holds names this release does not know: a newer release
    /// granted them, and this one runs after a rollback (D-71).
    pub has_unknown: bool,
}
impl Grants {
    pub(crate) fn from_row(id: RoleId, name: String, is_administrator: bool, stored: &[String]) -> Self;
}
pub async fn load_for_user(conn: &mut PgConnection, user: UserId) -> anyhow::Result<Grants>;
pub fn can_manage(actor: &CurrentUser, target: &Grants) -> Result<(), ApiError>;
pub fn can_change_role(actor: &CurrentUser, target: &Grants) -> Result<(), ApiError>;
pub fn can_manage_user(actor: &CurrentUser, target: &Grants) -> Result<(), ApiError>;
```

- [ ] **Step 1: Write the failing integration tests.** All three need a Role as a newer release would leave it. Put this helper in `apps/api/tests/common/mod.rs`:

```rust
/// Give a Role a Permission this release does not know, as a rollback from a
/// newer release leaves it (D-71).
#[allow(dead_code)]
pub async fn grant_unknown(pool: &PgPool, role: RoleId) {
    sqlx::query("ALTER TABLE role_permissions DROP CONSTRAINT IF EXISTS role_permissions_permission_check")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO role_permissions (role_id, permission) VALUES ($1, 'resident.write')")
        .bind(role.0)
        .execute(pool)
        .await
        .unwrap();
}
```

In `tests/access.rs`:

```rust
#[sqlx::test]
async fn a_role_with_an_unknown_permission_still_signs_in(pool: PgPool) {
    let h = Harness::new(pool);
    let role = h.role("Petugas", &["content.write"]).await;
    h.user("budi", role).await;
    common::grant_unknown(&h.pool, role).await;

    let (cookie, _) = h.login("budi").await;
    let me = h.me(&cookie).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["user"]["permissions"], json!(["content.write"]));
}
```

In `tests/roles.rs`:

```rust
#[sqlx::test]
async fn an_edit_keeps_permissions_this_release_does_not_know(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.signed_in("admin", h.admin_role).await;
    let managers = h.role("Pengelola", &["role.manage", "content.write"]).await;
    let manager = h.signed_in("manajer", managers).await;
    let clerks = h.role("Petugas", &["content.write"]).await;
    common::grant_unknown(&h.pool, clerks).await;

    let refused = h.update(&manager, clerks, "Petugas", &[]).await;
    assert_problem(&refused, StatusCode::FORBIDDEN, "stronger_role");

    let renamed = h.update(&admin, clerks, "Petugas Desa", &["content.publish"]).await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["permissions"], json!(["content.publish"]));
    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT permission FROM role_permissions WHERE role_id = $1 ORDER BY permission",
    )
    .bind(clerks.0)
    .fetch_all(&h.pool)
    .await
    .unwrap();
    assert_eq!(stored, ["content.publish", "resident.write"]);
}
```

In `tests/users.rs`:

```rust
#[sqlx::test]
async fn non_admin_cannot_take_over_a_user_with_an_unknown_permission(pool: PgPool) {
    let h = Harness::new(pool).await;
    let managers = h.role("Pengelola", &["user.manage", "content.write"]).await;
    h.user("manajer", managers).await;
    let clerks = h.role("Petugas", &["content.write"]).await;
    let budi = h.user("budi", clerks).await;
    common::grant_unknown(&h.pool, clerks).await;
    let session = h.login("manajer").await;

    let link = h.post(&session, budi, "access-links").await;
    assert_problem(&link, StatusCode::FORBIDDEN, "stronger_user");
    let created = h.create_user(&session, "siti", clerks).await;
    assert_problem(&created, StatusCode::FORBIDDEN, "permission_not_held");
}
```

- [ ] **Step 2: Write the failing unit test** in `access/mod.rs`, and move its existing tests to the new signatures:

```rust
#[test]
fn unknown_permissions_are_out_of_reach_for_others() {
    let target = Grants { role: role(false), permissions: Vec::new(), has_unknown: true };
    let manager = actor(false, &Permission::ALL);
    assert_eq!(code(&can_manage(&manager, &target)), Some("permission_not_held"));
    assert_eq!(code(&can_change_role(&manager, &target)), Some("stronger_role"));
    assert_eq!(code(&can_manage_user(&manager, &target)), Some("stronger_user"));
    assert_eq!(code(&can_manage(&actor(true, &Permission::ALL), &target)), None);
}
```

- [ ] **Step 3: Run** `cargo test --test access --test roles --test users` → the new tests FAIL (500 instead of 200; the types do not compile yet).
- [ ] **Step 4: Implement.** `from_row` keeps the names that parse and sets `has_unknown` when one does not; the Administrator Role has none. `shortfall` answers `Permission` for a target with `has_unknown` unless the actor is an Administrator. `roles::update` deletes only the names it knows: `DELETE FROM role_permissions WHERE role_id = $1 AND permission = ANY($2)` with the catalogue as `$2`. Update the callers named under Files, then run `cargo sqlx prepare --workspace -- --all-targets`.
- [ ] **Step 5: Run** `cargo test --test access --test roles --test users --lib` and `cargo clippy --workspace --all-targets --locked -- -D warnings` → PASS.
- [ ] **Step 6: Commit** `feat(api): keep a Role working when it holds a newer Permission`.

### Task 3: Hidden values in the Audit Log

**Decisions:** D-69, D-71

**Files:**
- Modify: `apps/api/src/audit.rs`, `apps/api/openapi.json` and `apps/web/src/api/generated/` (through `just gen`), `apps/web/src/admin-routes/admin/sistem/log-audit.tsx`, `apps/web/src/lib/audit-labels.ts`
- Test: `apps/api/tests/audit_log.rs`, `apps/web/src/lib/audit-labels.test.ts`

**Interfaces:**
- Produces: the stored form R2-B will write, `{"field": …, "before": …, "after": …, "sensitive": true}`; entries without `sensitive` are read as `false`.
- Produces: `AuditRow.changes: Vec<ShownChange>`, used by the list, the CSV and the dashboard:

```rust
/// One changed field as a reader of the log sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ShownChange {
    pub field: String,
    pub before: Value,
    pub after: Value,
    /// Personal data this reader may not see; `before` and `after` are then `null`.
    pub hidden: bool,
}
```

- In R2-A a sensitive value is hidden from everyone, the Administrator included. R2-B shows it to Users with `resident.read`.

- [ ] **Step 1: Write the failing API test:**

```rust
#[sqlx::test]
async fn sensitive_values_are_hidden_in_the_list_and_the_export(pool: PgPool) {
    let h = Harness::new(pool).await;
    let session = h.reader().await;
    sqlx::query(
        "INSERT INTO audit_entries (action, object_type, object_id, summary, changes)
         VALUES ('update', 'user', 'x', 'Updated a record', $1)",
    )
    .bind(json!([
        {"field": "name", "before": "Sutrisno", "after": "Sutrisna", "sensitive": true},
        {"field": "note", "before": null, "after": "baru"},
    ]))
    .execute(&h.pool)
    .await
    .unwrap();

    let list = h.get("/api/admin/audit", &session).await;
    assert_eq!(
        list.json()["entries"][0]["changes"],
        json!([
            {"field": "name", "before": null, "after": null, "hidden": true},
            {"field": "note", "before": null, "after": "baru", "hidden": false},
        ])
    );
    let export = h.get("/api/admin/audit.csv", &session).await;
    assert_eq!(export.status, StatusCode::OK);
    for text in [&list.text, &export.text] {
        assert!(!text.contains("Sutrisn"), "{text}");
    }
}
```

- [ ] **Step 2: Run** `cargo test --test audit_log` → FAIL: the values are shown.
- [ ] **Step 3: Implement** in `audit.rs`: read the column into a private `StoredChange` with `#[serde(default)] sensitive: bool`, and map it to `ShownChange` in `RawRow::into_row`. `FieldChange`, which writers use, does not change.
- [ ] **Step 4: Run** `cargo test --test audit_log --test dashboard` → PASS, then `just gen` and commit the regenerated contract with this task.
- [ ] **Step 5: Write the failing web test** in `audit-labels.test.ts`:

```ts
describe("changeValue", () => {
	it("says that a value is hidden", () => {
		const change = { field: "name", before: null, after: null, hidden: true };
		expect(changeValue(change, "before")).toBe("disembunyikan");
		expect(changeValue(change, "after")).toBe("disembunyikan");
	});

	it("shows text as it is, a dash for nothing and the rest as JSON", () => {
		const change = { field: "x", before: null, after: ["a"], hidden: false };
		expect(changeValue(change, "before")).toBe("—");
		expect(changeValue(change, "after")).toBe('["a"]');
		expect(changeValue({ ...change, after: "teks" }, "after")).toBe("teks");
	});
});
```

- [ ] **Step 6: Implement** `export function changeValue(change: ShownChange, side: "before" | "after"): string` in `audit-labels.ts` in place of `show` in `log-audit.tsx`. A hidden value is not struck through.
- [ ] **Step 7: Run** `just check-web` → PASS.
- [ ] **Step 8: Commit** `feat(api): hide values the Audit Log marks as sensitive` and `feat(web): say when a value of the Audit Log is hidden`.

### Task 4: Errors logged without the data they quote

**Decisions:** D-70

PostgreSQL's log ends a duplicate key error with `DETAIL: Key (nik)=(…) already exists.` The container logs lie in the journal, outside the encrypted home. The API is mostly safe: `anyhow` prints only messages. A `sqlx::Error` printed with `?` does quote the detail, and one line does that today.

**Files:**
- Modify: `apps/api/src/http/health.rs` (the readiness probe's `error = ?error` becomes `%error`), `apps/api/tests/auth.rs`, `apps/api/tests/common/mod.rs`, `infra/roles/pranata/templates/pranata-postgres.container`, `infra/test/run.sh`
- Create: `apps/api/tests/logging.rs`

**Interfaces:**
- Produces: `common::capture_logs() -> LogBuffer` with `LogBuffer::text(&self) -> String`, moved from `tests/auth.rs`. R2-B's test of a duplicate NIK uses it.

- [ ] **Step 1: Move** `LogBuffer` and `capture_logs` to `tests/common/mod.rs`, add `text`, and run `cargo test --test auth` → PASS.
- [ ] **Step 2: Write `tests/logging.rs`.** It passes from the start and pins the behaviour:

```rust
#[sqlx::test]
async fn an_internal_error_is_logged_without_the_value_it_quotes(pool: PgPool) {
    let logs = common::capture_logs();
    let insert = "INSERT INTO categories (name) VALUES ('rahasia-9999991203800001')";
    sqlx::query(insert).execute(&pool).await.unwrap();
    let error = sqlx::query(insert).execute(&pool).await.unwrap_err();
    assert!(format!("{error:?}").contains("rahasia-9999991203800001"), "the detail quotes the value");

    let _ = ApiError::from(error).into_response();
    let output = logs.text();
    assert!(output.contains("duplicate key value"), "{output}");
    assert!(!output.contains("rahasia-9999991203800001"), "{output}");
}
```

- [ ] **Step 3: Change** `health.rs`, then run `cargo test --test logging --test health` → PASS.
- [ ] **Step 4: Write the failing infra check** in `infra/test/run.sh`, after the restore check has run (`psql_live` exists by then):

```bash
echo "infra-test: PostgreSQL logs no value a failed statement quotes (D-70)"
psql_live pranata "INSERT INTO categories (name) VALUES ('infra-test-duplicate')" >/dev/null
psql_live pranata "INSERT INTO categories (name) VALUES ('infra-test-duplicate')" >/dev/null 2>&1 || true
psql_live pranata "DELETE FROM categories WHERE name = 'infra-test-duplicate'" >/dev/null
postgres_log="$(as_pranata 'podman logs pranata-postgres 2>&1')"
echo "$postgres_log" | grep -q 'duplicate key value violates unique constraint "categories_name_key"' ||
    { echo "infra-test: the duplicate did not reach PostgreSQL's log, so this proves nothing" >&2; exit 1; }
if echo "$postgres_log" | grep 'DETAIL:' >&2; then
    echo "infra-test: PostgreSQL logs the detail of an error, which quotes the data" >&2
    exit 1
fi
```

- [ ] **Step 5: Implement** with `Exec=postgres -c log_error_verbosity=terse` in the Postgres unit, and a comment that says why. The API sends values as parameters, so the `STATEMENT:` line holds none.
- [ ] **Step 6: Run** `just check-infra` and, where Podman is available, `just infra-test` → PASS.
- [ ] **Step 7: Commit** `fix(api): log a database error without its detail` and `fix(infra): keep quoted data out of PostgreSQL's log`.

### Task 5: A virtual machine that really reboots

**Decisions:** D-64

The existing infra test runs in a rootless container: it has no device mapper and no real boot. This task adds the machine and proves first that an ordinary Installation survives a reboot, which nothing tests today.

**Files:**
- Create: `infra/test/images.sh`, `infra/test/vm.sh`, `tools/ci/setup-kvm.sh`
- Modify: `infra/test/run.sh` (uses `images.sh`), `justfile` (`infra-vm-test`, `kvm`), `.github/workflows/ci.yml` (job `infra-vm`), `README.md` (one sentence: `just infra-vm-test plain` and `encrypted` need Linux with KVM and QEMU)

**Interfaces:**
- Produces, in `images.sh`: `tag_local_images <tag>` (tags `localhost/pranata-{api,web}:<tag>` with the version of `apps/api/Cargo.toml` and appends what it tagged to the array `tagged`) and `save_images <archive> <version...>`, both moved out of `run.sh`.
- Produces, in `vm.sh`, for Tasks 6 and 7. It takes the kind of server as its argument, `plain` here; Task 6 adds `encrypted`. Shared variables: `work` (`target/infra-vm/<kind>`), `version`, `ssh_options` (array), `ssh_port`, `https_port`.

```bash
section <title>        # prints "infra-vm: <title>"
fail <message>         # prints it with the last 40 lines of the console log, exits 1
on_vm <command...>     # runs it on the machine over ssh as the sudo user "deploy"
play <playbook> [...]  # ansible-playbook with "$work/inventory.yml"
reboot_vm              # reboots; returns once ssh answers with a new boot id (limit 180 s)
site_answers           # status 0 when https healthz answers through the forwarded port
wait_for_site <s>      # polls site_answers, fails after <s> seconds
vm_sql <database> <statement>   # psql as postgres in the container, SQL on stdin
```

- [ ] **Step 1: Move** the image tagging and saving of `run.sh` into `images.sh`. Run `bash -n infra/test/run.sh infra/test/images.sh` and `just infra-test` where Podman is available → PASS, unchanged.
- [ ] **Step 2: Write `vm.sh <plain|encrypted>`.**
  - Without a writable `/dev/kvm` it stops at once with exit 3 and `infra-vm: needs Linux with KVM (/dev/kvm)`. There is no fallback to emulation, which would take over an hour.
  - The base image, kept in `target/infra-vm` for both kinds, is `https://cloud.debian.org/images/cloud/trixie/latest/debian-13-genericcloud-amd64.qcow2`, checked against `SHA512SUMS` in the same directory and downloaded again only when its sum differs.
  - The machine's disk is a 24 GiB qcow2 overlay on it. The cloud-init seed (`cloud-localds`) creates the user `deploy` with a key made for the run and `ALL=(ALL) NOPASSWD:ALL`.
  - The machine starts with these options, and its pid goes to a file that the exit trap kills:

```bash
qemu-system-x86_64 -machine accel=kvm -cpu host -smp 2 -m 2048 -display none \
    -serial "file:$work/console.log" -pidfile "$work/qemu.pid" -daemonize \
    -drive "file=$work/disk.qcow2,if=virtio" -drive "file=$work/seed.img,if=virtio,format=raw" \
    -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:$ssh_port-:22,hostfwd=tcp:127.0.0.1:$https_port-:443" \
    -device virtio-net-pci,netdev=net0
```

  - `cloud-init status --wait` must succeed before the first play. `infra/test/dockerhub-mirror.conf` is copied to `/etc/containers/registries.conf.d/` first, as the container test does.
  - The inventory names the host `pranata-vm`, connects over ssh as `deploy`, and sets `pranata_tls: internal`, `pranata_domain: localhost`, `pranata_ssh_port: 22`, `pranata_image_registry: localhost`, `pranata_pull_images: false`, `pranata_images_archive`, and `pranata_restic_repository: /home/pranata/restic-repository`, a local restic repository that needs no S3 server. Postgres and Caddy are pulled with `podman pull` as the `pranata` user, as in the container test.
- [ ] **Step 3: Write the first assertions:**

```bash
section "provision over ssh, firewall and ssh steps included"
play infra/provision.yml >"$work/provision.log" 2>&1 || { tail -n 40 "$work/provision.log" >&2; fail "provisioning failed"; }
wait_for_site 60

section "an Installation comes back by itself after a reboot"
reboot_vm
wait_for_site 180
[ -z "$(on_vm systemctl --failed --no-legend)" ] || fail "units failed after the reboot: $(on_vm systemctl --failed --no-legend)"
on_vm sudo nft list ruleset | grep -q 'policy drop' || fail "the firewall is off after the reboot"
```

- [ ] **Step 4: Add the recipes and the CI job.** `just kvm` runs `tools/ci/setup-kvm.sh`: it installs `qemu-system-x86 qemu-utils cloud-image-utils` and makes `/dev/kvm` writable for the runner. `infra-vm-test kind: infra-tools images` runs `infra/test/vm.sh {{ kind }}`. The job `infra-vm` copies `infra-test` with a matrix `server: [plain]`, so that both kinds can run at the same time once Task 6 adds the other. It adds `- run: just kvm` after `just podman-rootless`, runs `just infra-vm-test ${{ matrix.server }}`, uploads the logs under `target/infra-vm` when it fails, and has `timeout-minutes: 40`.
- [ ] **Step 5: Run** `just lint` → PASS (it checks the workflow). On a machine with KVM, run `just infra-vm-test plain` → it ends with `infra-vm: ok`.
- [ ] **Step 6: Prove it on GitHub.** CI runs on pull requests only. Ask the maintainer whether to open a draft pull request, push, and wait for the job. If the runner offers no `/dev/kvm`, stop and report it: Tasks 6 and 7 cannot be proven without it.
- [ ] **Step 7: Commit** `test(infra): share the image archive between tests`, `test(infra): provision and reboot a virtual machine`, `ci: run the virtual machine test`.

### Task 6: The home on an encrypted volume

**Decisions:** D-64

**Files:**
- Create: `infra/roles/pranata/tasks/encrypted_home_checks.yml`, `encrypted_home.yml`, `encrypted_home_user.yml`
- Modify: `infra/roles/pranata/defaults/main.yml`, `tasks/main.yml`, `tasks/podman.yml`, `templates/disk-check.sh.j2`, `infra/check.sh`, `infra/test/vm.sh`, `infra/inventory.example.yml`

**Interfaces:**
- Produces, in `defaults/main.yml`:

```yaml
# Keeps the pranata user's home, and with it the database, media, secrets and
# backup dumps, on an encrypted volume (D-64). Choose before the first
# provision: the role never hides or converts a home that holds data.
pranata_encrypted_home: false
# Opens the volume; at least 20 characters. You may have to type it on a phone
# after a reboot, so prefer a few random words. Secret.
pranata_encrypted_home_passphrase: ""
# An empty second disk for the volume, such as /dev/vdb. Empty: a file on /.
pranata_encrypted_home_device: ""
# Size of that file in GiB. Empty: three quarters of the disk.
pranata_encrypted_home_size: ""
pranata_encrypted_home_file: /var/lib/pranata/home.luks
pranata_encrypted_home_place: "{{ pranata_encrypted_home_device or pranata_encrypted_home_file }}"
pranata_encrypted_home_mapper: pranata-home
```

- `encrypted_home.yml` runs from `main.yml` between the firewall and Podman steps, tagged `encrypted_home`, when `pranata_encrypted_home | bool`. It also opens a locked volume, so provisioning a locked server unlocks it. `encrypted_home_user.yml` is imported by `podman.yml` right after the user exists, under the same condition.

- [ ] **Step 1: Write the failing static checks** in `infra/check.sh`, in the style of its DNS check: a small playbook runs `encrypted_home_checks.yml` on localhost with stand-ins for `findmnt`, `swapon` and `wipefs` first on `PATH`, and each refusal must carry its message.

| Case | Expected |
|---|---|
| empty home, no swap, no volume yet | accepted |
| home holds a file, volume not mounted | `already holds data` |
| home mounted from `/dev/mapper/pranata-home`, holds files | accepted |
| swap on `/swapfile` | `swaps to /swapfile` |
| swap on `/dev/zram0` | accepted |
| device whose `wipefs` says `ext4` | `holds ext4` |
| device whose `wipefs` says `crypto_LUKS` twice, as LUKS2 does | accepted |
| passphrase of 19 characters; one with a line break; one with a space at its end | `pranata_encrypted_home_passphrase` |

  And for the disk check, the rendered script with a stand-in `df` (34 GiB used and 6 GiB free on `/`) and a 30 GiB sparse file as the volume: it reports 40 % and succeeds; with the home at 85 % it fails and names the home.

- [ ] **Step 2: Run** `just check-infra` → FAIL, the task files do not exist.
- [ ] **Step 3: Write `encrypted_home_checks.yml`.** It only reads: the passphrase's rules; `findmnt --noheadings --output SOURCE --mountpoint {{ pranata_home }}`; when that is not the mapper, the first entry of the home (`find … -mindepth 1 -maxdepth 1 -print -quit`); `swapon --show=NAME --noheadings --raw`; `wipefs --noheadings --output TYPE {{ pranata_encrypted_home_place }}` when the place exists. The message for a home with data names the guide's section "Encrypt an Installation that already runs".
- [ ] **Step 4: Write `encrypted_home.yml`,** in this order, with the passphrase on stdin and `stdin_add_newline: false` wherever it is needed:
  1. the checks; the package `cryptsetup-bin`; `/var/lib/pranata` with mode `0711`, so that the disk check can see the file's size;
  2. without a device and without the file: `fallocate --length <n>GiB` and mode `0600`, where `<n>` is the size or three quarters of `/`'s `size_total` in whole GiB;
  3. when `wipefs` found nothing: `cryptsetup luksFormat --batch-mode --type luks2 --pbkdf argon2id --pbkdf-memory 262144 --key-file - <place>`. 256 MiB, because the default may ask for more memory than a 2 GB server has free while it runs;
  4. `cryptsetup open --test-passphrase --key-file - <place>`; exit 2 fails with `The passphrase in the inventory does not open the encrypted home on <host>`;
  5. `cryptsetup open --type luks2 --key-file - <place> pranata-home` unless `/dev/mapper/pranata-home` exists;
  6. `mkfs.ext4 -q -L pranata-home /dev/mapper/pranata-home` when `blkid` finds no file system on it;
  7. `ansible.posix.mount` on `{{ pranata_home }}`, `state: mounted`, `opts: noauto,nofail`. `noauto`: a boot must neither ask for a passphrase nor wait for one.
- [ ] **Step 5: Write `encrypted_home_user.yml`:** the home belongs to the `pranata` user with mode `0700`, and a drop-in `/etc/systemd/system/user@<uid>.service.d/pranata-home.conf` keeps the user's services from starting on an empty mount point:

```ini
# Managed by Ansible. The user's services live in the encrypted home, so they
# wait until it is mounted; pranata-unlock starts them (D-64).
[Unit]
ConditionPathIsMountPoint={{ pranata_home }}
After={{ pranata_home_mount_unit }}
```

  `pranata_home_mount_unit` comes from `systemd-escape --path --suffix=mount {{ pranata_home }}`. Do not use `RequiresMountsFor=`: at boot it would pull in the mount and wait 90 seconds for a device that is not there.
- [ ] **Step 6: Change `disk-check.sh.j2`.** For `/`, the percentage is `(used − volume file) / (used − volume file + available)`; without the file that is what `df` reports. When the home is a mount of its own, it is checked too, against the same limit.
- [ ] **Step 7: Run** `just check-infra` → PASS.
- [ ] **Step 8: Add the kind `encrypted` to `vm.sh`,** and to the matrix of the CI job. `plain` keeps the reboot of Task 5. The inventory of `encrypted` sets `pranata_encrypted_home: true`, `pranata_encrypted_home_size: 8` and `passphrase`, a variable of random words with spaces. Before the first play the machine gets a zero-filled `home.luks`, as an interrupted run leaves it. After the provisioning:

```bash
section "the home is on the encrypted volume (D-64)"
[ "$(on_vm findmnt --noheadings --output SOURCE --mountpoint /home/pranata)" = /dev/mapper/pranata-home ] ||
    fail "the home is not on the encrypted volume"
marker="infra-vm-marker-$(openssl rand -hex 8)"
vm_sql pranata "UPDATE village SET overview = '{\"type\":\"doc\",\"content\":[{\"type\":\"paragraph\",\"content\":[{\"type\":\"text\",\"text\":\"$marker\"}]}]}'"
vm_sql pranata CHECKPOINT
on_vm sync
on_vm sudo grep -rqF "$marker" /home/pranata/.local/share/containers/storage/volumes/pranata-pgdata ||
    fail "the marker is not in the database's files, so the next check proves nothing"
if on_vm sudo grep -qaF "$marker" /var/lib/pranata/home.luks; then fail "the marker is readable in the volume's file"; fi

section "after a reboot ssh answers and nothing of Pranata runs"
reboot_vm
if on_vm findmnt --mountpoint /home/pranata >/dev/null; then fail "the home is mounted without a passphrase"; fi
if site_answers; then fail "the site answers on a locked server"; fi
[ "$(on_vm systemctl is-active "user@$(on_vm id -u pranata).service")" = inactive ] || fail "the pranata user's services started"
[ -z "$(on_vm systemctl --failed --no-legend)" ] || fail "units failed on a locked server"
```

  The Village comes from `village init`, as in the container test.
- [ ] **Step 9: Run** the job `infra-vm` (or `just infra-vm-test encrypted` on a machine with KVM) → both kinds end with `infra-vm: ok`.
- [ ] **Step 10: Commit** `feat(infra): keep the home on an encrypted volume` and `fix(infra): leave the volume's own file out of the disk alarm`.

### Task 7: Unlocking after a reboot

**Decisions:** D-64

**Files:**
- Create: `infra/roles/pranata/templates/pranata-unlock.sh.j2`, `infra/roles/pranata/tasks/home_open.yml`, `infra/unlock.yml`
- Modify: `infra/roles/pranata/tasks/encrypted_home.yml` (installs the script), `infra/roles/pranata/tasks/release_checks.yml` (imports `home_open.yml` first), `justfile` (`unlock`), `infra/check.sh` (lint and syntax lists), `infra/test/vm.sh`

**Interfaces:**
- Consumes: the variables of Task 6; `current_release.yml` and `wait_healthy.yml`.
- Produces: `just unlock <host>`; `sudo pranata-unlock` on the server, exit 0 open (or already open), 2 wrong passphrase, 1 anything else.

- [ ] **Step 1: Write the failing assertions** at the end of the kind `encrypted` in `vm.sh`, which Task 6 leaves with a locked server:

```bash
section "a locked server refuses a deploy and says why"
if play infra/deploy.yml -e pranata_version="$version" >"$work/locked-deploy.log" 2>&1; then fail "a deploy to a locked server succeeded"; fi
grep -q 'pranata-vm is locked' "$work/locked-deploy.log" || fail "the deploy did not say that the server is locked"

section "a wrong passphrase opens nothing"
status=0
printf 'bukan kata sandi yang benar' | on_vm sudo pranata-unlock || status=$?
[ "$status" = 2 ] || fail "a wrong passphrase ended with $status, want 2"

section "just unlock brings the site back with its data"
PRANATA_INVENTORY="$work/inventory.yml" just unlock pranata-vm
wait_for_site 180
vm_sql pranata 'SELECT overview FROM village' | grep -qF "$marker" || fail "the data did not survive the reboot"
PRANATA_INVENTORY="$work/inventory.yml" just unlock pranata-vm || fail "unlocking an open server should be harmless"

section "a typed passphrase opens a volume that was enlarged while locked"
reboot_vm
on_vm sudo fallocate --length 10GiB /var/lib/pranata/home.luks
printf '%s\n' "$passphrase" | ssh -tt "${ssh_options[@]}" deploy@127.0.0.1 sudo pranata-unlock || fail "the typed passphrase did not open the volume"
wait_for_site 180
on_vm sudo resize2fs /dev/mapper/pranata-home
[ "$(on_vm df --block-size=1G --output=size /home/pranata | tail -n 1)" -ge 9 ] || fail "the home did not grow"
```

- [ ] **Step 2: Write the script,** installed as `/usr/local/sbin/pranata-unlock` with mode `0755`:

```bash
#!/usr/bin/env bash
# Managed by Ansible. Opens the encrypted home and starts Pranata after a
# reboot (D-64). The passphrase comes on stdin, or is asked for on a terminal.
# Exit 0: open, also when it already was; 2: the passphrase does not open it.
set -euo pipefail

place="{{ pranata_encrypted_home_place }}"
mapper="{{ pranata_encrypted_home_mapper }}"
home="{{ pranata_home }}"

[ "$(id -u)" = 0 ] || { echo "pranata-unlock: run it with sudo" >&2; exit 1; }

if [ ! -e "/dev/mapper/$mapper" ]; then
    if [ -t 0 ]; then
        IFS= read -r -s -p "Passphrase of the encrypted home: " passphrase
        echo
    else
        IFS= read -r passphrase || true
    fi
    # Without the line's end, which cryptsetup would take as part of it.
    status=0
    printf %s "$passphrase" | cryptsetup open --type luks2 --key-file - "$place" "$mapper" || status=$?
    unset passphrase
    if [ "$status" -ne 0 ]; then
        [ "$status" -ne 2 ] || { echo "pranata-unlock: that passphrase does not open the encrypted home" >&2; exit 2; }
        echo "pranata-unlock: could not open $place" >&2
        exit 1
    fi
fi
mountpoint --quiet "$home" || mount "$home"
systemctl start "user@$(id -u "{{ pranata_user }}").service"
echo "pranata-unlock: the encrypted home is open and Pranata is starting"
```

- [ ] **Step 3: Write `unlock.yml`,** which stops with a message when `pranata_encrypted_home` is false, runs the script with the passphrase on stdin and `no_log: true`, reports exit 2 as `The passphrase in the inventory does not open the encrypted home on <host>`, and then waits with `current_release.yml` and `wait_healthy.yml`. The recipe `unlock host:` looks like `rollback`.
- [ ] **Step 4: Write `home_open.yml`** for `release_checks.yml`, so that deploy, rollback and create-admin share it. With `pranata_encrypted_home` true and the home not mounted from the mapper it fails: when the volume's place exists, `<host> is locked: run just unlock <host> first`; when it does not, `<host> was provisioned without an encrypted home`, with the guide's section. Nothing on the server has changed by then.
- [ ] **Step 5: Run** `just check-infra`, then the job `infra-vm` → `infra-vm: ok`.
- [ ] **Step 6: Commit** `feat(infra): unlock an Installation after a reboot`.

### Task 8: The resident data switch

**Decisions:** D-65, D-66

**Files:**
- Create: `infra/roles/pranata/tasks/resident_data.yml`
- Modify: `infra/roles/pranata/defaults/main.yml`, `tasks/main.yml` (before anything changes, tagged `always`), `tasks/release_checks.yml`, `templates/api.env.j2`, `infra/check.sh`, `infra/inventory.example.yml`, `infra/test/vm.sh`

**Interfaces:**
- Produces: `PRANATA_RESIDENT_DATA=off|demo|real` in `api.env`. This release's API does not read it; R2-B does. An older release ignores it. The refusal of `real` on a database that held demo residents (D-65) needs R2-B's tables and comes with them.
- Produces, in `defaults/main.yml`:

```yaml
# Whose residents this Installation may hold (D-65): "off" none, "demo"
# invented ones on staging, "real" a village's own.
pranata_resident_data: "off"
# The value above as the API gets it, empty when it is none of the three. YAML
# reads an unquoted off as false, which means the same here.
pranata_resident_mode: "{{ {'off': 'off', 'false': 'off', 'demo': 'demo', 'real': 'real'}.get(pranata_resident_data | string | lower, '') }}"
# Country codes of the VPS and of the backup bucket. "real" needs ID for both:
# a village's data stays in Indonesia (PP 71/2019 art. 20).
pranata_server_country: ""
pranata_backup_country: ""
```

- [ ] **Step 1: Write the failing static checks** in `infra/check.sh`: run `resident_data.yml` on localhost with extra variables written as an inventory's YAML, not JSON, so that the unquoted `off` is read the way Ansible reads it.

| `pranata_resident_data` | encrypted home | server, backup country | Expected |
|---|---|---|---|
| `off`, `"off"`, `false`, unset | false | empty | accepted; `api.env` has `PRANATA_RESIDENT_DATA=off` |
| `demo` | true | empty | accepted; `=demo` |
| `demo` | false | empty | `needs pranata_encrypted_home: true` |
| `real` | true | `ID`, `id` | accepted; `=real` |
| `real` | true | `ID`, `SG` | `must be in Indonesia` |
| `real` | false | `ID`, `ID` | `needs pranata_encrypted_home: true` |
| `nyala` | true | `ID`, `ID` | `use off, demo or real` |

- [ ] **Step 2: Run** `just check-infra` → FAIL.
- [ ] **Step 3: Implement** the three assertions in that order, and the line in `api.env.j2`. `release_checks.yml` imports `resident_data.yml` too: a deploy renders `api.env`, so it must not write `real` for an inventory that provisioning would refuse. Together with `home_open.yml`, a value other than `off` reaches the API only from an open encrypted home.
- [ ] **Step 4: Set** `pranata_resident_data: demo` for the kind `encrypted` in `vm.sh` and assert that `api.env` on the machine holds `PRANATA_RESIDENT_DATA=demo`.
- [ ] **Step 5: Run** `just check-infra` and the job `infra-vm` → PASS.
- [ ] **Step 6: Commit** `feat(infra): allow resident data only on a protected server`.

### Task 9: The guide, the decision record and the exit

**Decisions:** D-64, D-65, D-66

**Files:**
- Create: `docs/adr/0011-encrypted-home-unlocked-by-hand.md`
- Modify: `docs/adr/0005-defer-encryption-at-rest.md`, `docs/superpowers/specs/2026-11-24-pranata-r1-cms-design.md` (D-35, D-53), `infra/README.md`, `docs/release.md`

- [ ] **Step 1: Write ADR 0011** in the form of the others. Decision: the `pranata` user's home on a LUKS2 volume, opened by hand after a boot, required for resident data. Considered: network unlocking with Clevis and Tang (a second server that must always run; can be added to the same volume later, in its own key slot); encrypting only NIK and family card numbers in the database (names, birth dates and addresses stay readable); staying unencrypted. Consequences: the site stays down after an unplanned reboot until someone types the passphrase; losing the passphrase loses the server, and the backups, which have their own password, are the way back; the journal is outside the volume, so logs may hold no personal data. ADR 0005 gets a first line `Superseded by ADR 0011.`
- [ ] **Step 2: Amend the R1 spec in place,** as earlier amendments did: D-53 says that R2 chose the encrypted home (ADR 0011); D-35 says that values marked sensitive are hidden from readers of the log.
- [ ] **Step 3: Change the install guide:**
  - *What to buy or prepare:* for an Installation with residents, the VPS and the backup bucket must be in Indonesia, and the disk should be 60 GB or more.
  - *Fill in the inventory:* the new variables, in the table and in the example.
  - New section *An encrypted server*: when to choose it, how to make a passphrase of six random words, that it is kept in two places (the inventory's vault and paper in the village's safe), and what happens at a reboot.
  - *Provision:* the monthly reboot becomes `sudo reboot`, then `just unlock <host>`. Without the computer that holds the inventory: connect with any SSH app, run `sudo pranata-unlock` and type the passphrase.
  - New section *Encrypt an Installation that already runs*: back up, rebuild the VPS, provision with the new variables, then follow the disaster restore.
  - New section *Enlarge the encrypted home*: the three commands Task 7 tests, in that order, while the server is locked.
  - *A staging or demo Installation:* `pranata_encrypted_home: true` and `pranata_resident_data: demo`; it may be in any country.
  - New section *Before the first real resident*, a checklist: both countries are `ID`; the home is encrypted; the passphrase is in two places and someone other than the operator has used it once; a restore was rehearsed; the village has named who answers for personal data (UU 27/2022 art. 53) and knows how the office checks who asks for their own data; `pranata_resident_data: real`.
  - *What an alert means:* for "Site down", the first question is whether the server rebooted and is locked. *Troubleshooting:* one row for each new refusal. *Security notes:* the disk's paragraph, and that a stolen running server is not protected.
- [ ] **Step 4: Add "R2-A checklist" to `docs/release.md`:** both `infra-vm` jobs are required checks on `main`; staging was rebuilt on an encrypted home with `demo` and restored from its backup; a reboot and `just unlock staging` are timed; the server was also unlocked once from a phone; Sidomukti's production server is provisioned with an encrypted home from the start.
- [ ] **Step 5: Run** `just check-trace`, `just check-village-data` and `just check-infra` → PASS. Follow the guide's commands once against `vm.sh`'s machine or staging, and correct what does not match.
- [ ] **Step 6: Commit** `docs(adr): record the encrypted home`, `docs(infra): explain an encrypted server`, `docs(release): add the R2-A checklist`.

---

## Calls made in this plan

The spec leaves these open. Correct them before execution if they are wrong.

- **A virtual machine in CI instead of a trick in the container.** Only a real boot shows whether the site stays down, ssh comes up and nothing waits for a passphrase. It costs two more CI jobs, which run at the same time.
- **The unlock script is one file for both ways:** `just unlock` pipes the passphrase into the same script a person runs by hand.
- **Provisioning a locked server unlocks it.** The operator has the passphrase in the inventory anyway, and refusing would only add a step.
- **A second disk is used only when the inventory names it.** Finding and formatting a disk by itself is too dangerous.
- **The volume's file is allocated in full at once,** so that the volume can never outgrow the disk. That is why the disk alarm changes.
- **An unknown Permission counts as one the actor lacks.** Otherwise a User manager could take over an account during a rollback and gain resident data after the next deploy.
- **Sensitive values are hidden from everyone in R2-A,** because the Permission that would show them does not exist yet.
