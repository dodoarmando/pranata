#!/usr/bin/env bash
# Provisions a disposable Debian 13 + systemd container with infra/provision.yml
# (tls internal), then asserts the Installation works and that a failing deploy
# rolls back. The firewall and ssh steps run last, over a real ssh connection as
# a sudo user, since the ssh step refuses to lock out root. Its containers are
# named pranata-infra-test*, and it removes them at the end.
#
# In the host's image store it builds localhost/pranata-infra-test:latest and
# pulls the Garage image and that image's base; these stay. It tags the local
# builds with the version of apps/api/Cargo.toml, and release 0.5.0 as
# localhost/pranata-{api,web}:0.5.0, and takes its own tags off at the end. A
# 0.5.0 image it pulled from ghcr.io is removed; one that was already there
# stays. Files go to target/infra-test.
#
# A second, smaller container then takes an Installation from before the
# migrate split to this version and back.
#
# Needs the images localhost/pranata-{api,web}:$PRANATA_INFRA_TEST_TAG (default local; `just images [tag]`),
# and those of release 0.5.0, which it pulls from ghcr.io when they are missing.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export PATH="$root/target/infra/bin:$PATH"
export ANSIBLE_CONFIG="$root/infra/ansible.cfg"
# No facts as top-level variables, as from ansible-core 2.24 on: a task that
# reads one fails here.
export ANSIBLE_INJECT_FACT_VARS=False
cd "$root"
# shellcheck source=infra/default-of.sh
. infra/default-of.sh

name="pranata-infra-test"
s3_name="$name-s3"
presplit_name="$name-presplit"
containers=("$s3_name" "$name" "$presplit_name")
# The last release before the split (pranata_split_migrate_since is 0.6.0).
presplit="0.5.0"
s3_image="docker.io/dxflrs/garage:v2.5.0@sha256:23b16d34e0348d9aca9b960a7429a7e6d494974b5288bfb8f6c3ab856895f71e"
image="localhost/$name:latest"
label="pranata.infra-test.owner=run.sh"
work="$root/target/infra-test"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' apps/api/Cargo.toml | head -n 1)"
tag="${PRANATA_INFRA_TEST_TAG:-local}"
tagged=()
pulled=()

cleanup() {
    local status=$?
    if [ $status -ne 0 ]; then
        echo "--- journal of the test container (last 25 lines)" >&2
        podman exec "$name" journalctl --no-pager -n 25 -o cat >&2 2>/dev/null || true
        podman exec "$name" su -s /bin/sh pranata -c 'XDG_RUNTIME_DIR=/run/user/$(id -u) journalctl --user --no-pager -n 40 -o cat' >&2 2>/dev/null || true
    fi
    # The S3 server shares the test container's network, so it goes first.
    for container in "${containers[@]}"; do
        if [ -n "$(podman ps -a --quiet --filter "name=^$container\$" --filter "label=$label")" ]; then
            podman rm -f -v "$container" >/dev/null 2>&1 || true
        fi
    done
    for ref in "${tagged[@]}"; do
        podman untag "$ref" "$ref" >/dev/null 2>&1 || true
    done
    for ref in "${pulled[@]}"; do
        podman rmi "$ref" >/dev/null 2>&1 || true
    done
}
trap cleanup EXIT

for container in "${containers[@]}"; do
    if [ -n "$(podman ps -a --quiet --filter "name=^$container\$")" ] &&
        [ -z "$(podman ps -a --quiet --filter "name=^$container\$" --filter "label=$label")" ]; then
        echo "infra-test: a container named $container exists without the label $label; it is not ours, remove it yourself" >&2
        exit 3
    fi
done
# One at a time, in this order: podman refuses to remove a container together
# with one that shares its network.
for container in "${containers[@]}"; do
    podman rm -f -v "$container" >/dev/null 2>&1 || true
done

mkdir -p "$work"
podman build --quiet -f infra/test/Containerfile -t "$image" infra/test >/dev/null

# The units pull pranata-{api,web}:<version>; give the local builds that tag
# for the duration of the test and ship them to the container as an archive.
for app in api web; do
    ref="localhost/pranata-$app:$version"
    if ! podman image exists "$ref"; then
        podman tag "localhost/pranata-$app:$tag" "$ref"
        tagged+=("$ref")
    fi
done
rm -f "$work/images.tar"
podman save --multi-image-archive -o "$work/images.tar" \
    "localhost/pranata-api:$version" "localhost/pranata-web:$version"

# The release before the split, fetched now so a missing one stops the run early.
for app in api web; do
    ref="localhost/pranata-$app:$presplit"
    if ! podman image exists "$ref"; then
        released="ghcr.io/dodoarmando/pranata-$app:$presplit"
        if ! podman image exists "$released"; then
            podman pull --quiet "$released" >/dev/null
            pulled+=("$released")
        fi
        podman tag "$released" "$ref"
        tagged+=("$ref")
    fi
done
rm -f "$work/presplit-images.tar"
podman save --multi-image-archive -o "$work/presplit-images.tar" \
    "localhost/pranata-api:$presplit" "localhost/pranata-web:$presplit" \
    "localhost/pranata-api:$version" "localhost/pranata-web:$version"

# start_container <name> [podman run options...]: a Debian 13 host, booted.
# NET_ADMIN lets the role load its nftables rules into the container's own
# network namespace (--privileged grants it too; this states the need).
start_container() {
    local state=""
    podman run -d --name "$1" --label "$label" --privileged --cap-add=NET_ADMIN --systemd=always \
        "${@:2}" "$image" >/dev/null
    for _ in $(seq 1 60); do
        state="$(podman exec "$1" systemctl is-system-running 2>/dev/null || true)"
        case "$state" in running | degraded) break ;; esac
        sleep 1
    done
    echo "infra-test: systemd in $1 is $state"
}
# 443 and 22 are published to this host so a request can come from outside the
# test container, as a client's does; 8098 serves peer-echo.py (see below).
start_container "$name" -p 127.0.0.1::443 -p 127.0.0.1::22 -p 127.0.0.1::8098

# An S3-compatible server for the backups: Garage, in the test container's
# network namespace so the repository is s3:http://127.0.0.1:3900/... (D-51).
s3_key_id="GK$(openssl rand -hex 12)"
s3_secret="$(openssl rand -hex 32)"
restic_password="infra-test restic/password+1"
superuser_password="test superuser/password+1"
cat >"$work/garage.toml" <<TOML
metadata_dir = "/tmp/garage/meta"
data_dir = "/tmp/garage/data"
db_engine = "sqlite"
replication_factor = 1
rpc_bind_addr = "127.0.0.1:3901"
rpc_secret = "$(openssl rand -hex 32)"

[s3_api]
s3_region = "garage"
api_bind_addr = "127.0.0.1:3900"
TOML
podman run -d --name "$s3_name" --label "$label" --network "container:$name" --tmpfs /tmp/garage \
    -v "$work/garage.toml:/etc/garage.toml:ro,z" "$s3_image" >/dev/null
garage() { podman exec "$s3_name" /garage "$@"; }
for _ in $(seq 1 30); do
    garage status >/dev/null 2>&1 && break
    sleep 1
done
node_id="$(garage node id -q | cut -d@ -f1)"
garage layout assign -z dc1 -c 1G "$node_id" >/dev/null
garage layout apply --version 1 >/dev/null
garage bucket create pranata-backups >/dev/null
garage key import --yes -n infra-test "$s3_key_id" "$s3_secret" >/dev/null
garage bucket allow --read --write --owner pranata-backups --key "$s3_key_id" >/dev/null
echo "infra-test: garage $(podman exec "$s3_name" /garage --version | head -n 1) serves pranata-backups"

# Stand-in for Healthchecks.io: logs the path of every ping it gets.
podman cp infra/test/ping-server.py "$name:/tmp/ping-server.py"
podman exec -d "$name" python3 /tmp/ping-server.py /tmp/pings.log
podman cp infra/test/peer-echo.py "$name:/tmp/peer-echo.py"
podman exec -d "$name" python3 /tmp/peer-echo.py

cat >"$work/inventory.yml" <<YAML
all:
  hosts:
    $name:
      ansible_connection: containers.podman.podman
      ansible_python_interpreter: /usr/bin/python3
      pranata_domain: localhost
      pranata_version: "$version"
      pranata_tls: internal
      pranata_image_registry: localhost
      # The nested user and its subordinate ids must all fit in the 65537 ids of a rootless container.
      pranata_user_uid: 65536
      pranata_pull_images: false
      pranata_images_archive: "$work/images.tar"
      pranata_admin_username: infra-test
      pranata_admin_name: Infra Test
      pranata_db_owner_password: "test owner/password+1"
      pranata_db_app_password: "test app/password+1"
      pranata_db_superuser_password: "$superuser_password"
      # The local images have the split migrate command whatever their version says.
      pranata_split_migrate_since: "$version"
      # Extra tags of the local images, which report their build's version.
      pranata_reported_versions:
        "$version-local2": "$version"
        "$version-missing": "$version"
      pranata_purge_token: infra-test-purge-token
      pranata_restic_password: "$restic_password"
      pranata_restic_repository: s3:http://127.0.0.1:3900/pranata-backups
      pranata_restic_env:
        AWS_ACCESS_KEY_ID: "$s3_key_id"
        AWS_SECRET_ACCESS_KEY: "$s3_secret"
        AWS_DEFAULT_REGION: garage
      pranata_monitor_ping_urls:
        backup: http://127.0.0.1:8099/backup
        restore: http://127.0.0.1:8099/restore
        disk: http://127.0.0.1:8099/disk
YAML

play() { ansible-playbook -i "$work/inventory.yml" "$@"; }
in_container() { podman exec "$name" "$@"; }
# Runs a shell snippet as the Pranata user with its systemd user manager's bus.
as_pranata() { in_container su -s /bin/sh pranata -c "export XDG_RUNTIME_DIR=/run/user/65536; $1"; }
# Signs in to Postgres as the superuser with password $1, over the database
# network from a throwaway container, as the api would reach it. The password
# goes in on stdin and on into the environment, never on a command line. The
# image's pg_hba.conf trusts local connections, so only this proves a password.
postgres_image="$(default_of pranata_postgres_image)"
superuser_sign_in() {
    printf '%s\n' "$1" | podman exec -i "$name" su -s /bin/sh pranata -c \
        "export XDG_RUNTIME_DIR=/run/user/65536; IFS= read -r PGPASSWORD; export PGPASSWORD
        exec podman run --rm --network pranata-db --env PGPASSWORD $postgres_image \
            psql -h postgres -U postgres -d pranata -tAc 'SELECT 1'"
}
# expect_sign_in <password> <works|refused> <what>
expect_sign_in() {
    local out
    if out="$(superuser_sign_in "$1" 2>&1)"; then
        if [ "$2" != works ]; then
            echo "infra-test: $3: the sign-in worked, want it refused (got: $out)" >&2
        elif [ "$out" != "1" ]; then
            echo "infra-test: $3: the sign-in worked but did not answer 1 (got: $out)" >&2
        else
            return 0
        fi
        return 1
    fi
    if [ "$2" = refused ] && echo "$out" | grep -q 'password authentication failed'; then
        return 0
    fi
    echo "infra-test: $3: the sign-in failed (got: $out)" >&2
    return 1
}

echo "infra-test: provision"
play infra/provision.yml --skip-tags firewall,ssh | tee "$work/provision.log"
if ! grep -q 'Access Link for infra-test' "$work/provision.log"; then
    echo "infra-test: the first run did not print the Access Link" >&2
    exit 1
fi

echo "infra-test: least-privilege database access (D-10)"
db_failed=""
db_fail() { echo "infra-test: $1" >&2; db_failed=1; }
# web is not on the database network
members="$(as_pranata 'podman network inspect pranata-db pranata' | python3 -I -c '
import json, sys
for network in json.load(sys.stdin):
    names = sorted(c["name"] for c in (network.get("containers") or {}).values())
    print(network["name"] + ": " + " ".join(names))
' || true)"
echo "$members" | sed 's/^/  /'
db_members="$(echo "$members" | sed -n 's/^pranata-db: //p')"
app_members="$(echo "$members" | sed -n 's/^pranata: //p')"
case " $db_members " in *" pranata-postgres "*) ;; *) db_fail "postgres is not on the database network" ;; esac
case " $db_members " in *" pranata-api "*) ;; *) db_fail "the api is not on the database network" ;; esac
case " $db_members " in *" pranata-web "*) db_fail "web is on the database network" ;; esac
case " $app_members " in *" pranata-postgres "*) db_fail "postgres is on the network the web server uses" ;; esac
case " $app_members " in *" pranata-web "*) ;; *) db_fail "web is not on the app network" ;; esac
[ "$(as_pranata 'podman network inspect --format "{{.Internal}}" pranata-db' 2>/dev/null)" = "true" ] ||
    db_fail "the database network is not internal"
# no unit or env file holds the superuser password
if in_container grep -rqF "$superuser_password" /home/pranata/.config; then
    db_fail "the superuser password is in a file under ~pranata/.config"
fi
# the superuser password from the secret signs in over the database network, a wrong one does not
expect_sign_in "$superuser_password" works "the superuser password from the secret" ||
    db_fail "the superuser password from the secret does not sign in over the database network"
expect_sign_in "not the superuser password" refused "a wrong superuser password" ||
    db_fail "a wrong superuser password is not refused over the database network"
# api env has no owner url
if in_container grep -q PRANATA_MIGRATION_DATABASE_URL /home/pranata/.config/pranata/api.env; then
    db_fail "api.env holds the owner role's URL"
fi
[ "$(in_container stat -c %a:%U /home/pranata/.config/pranata/migrate.env 2>/dev/null)" = "600:pranata" ] ||
    db_fail "migrate.env is missing or not 0600 pranata"
# migrate unit has a 30 minute start timeout
timeout="$(as_pranata 'systemctl --user show pranata-migrate -p TimeoutStartUSec' 2>/dev/null || true)"
echo "  $timeout"
[ "$timeout" = "TimeoutStartUSec=30min" ] || db_fail "the migrate unit's start timeout is '$timeout', want 30min"
[ -z "$db_failed" ] || exit 1

# The Setup Wizard creates the Village, so provisioning leaves none behind.
answer="$(in_container curl -sk -w '\n%{http_code}' https://localhost/api/public/village)"
status="$(echo "$answer" | tail -n 1)"
if [ "$status" != "404" ] || ! echo "$answer" | grep -q village_not_initialized; then
    echo "infra-test: provisioning left a Village behind (GET /api/public/village answered $status)" >&2
    exit 1
fi
echo "infra-test: no Village after provisioning (404 village_not_initialized)"
# The CLI stays for operators and tests; the backup steps below need a village row.
as_pranata "podman run --rm --network pranata-db --env-file /home/pranata/.config/pranata/migrate.env localhost/pranata-api:$version village init --code 14.05.03.2002"

echo "infra-test: provision again (nothing to bootstrap)"
play infra/provision.yml --skip-tags firewall,ssh | tee "$work/provision-2.log"
if grep -q 'Access Link for' "$work/provision-2.log"; then
    echo "infra-test: the second run created another Administrator" >&2
    exit 1
fi

grep -A1 'TASK \[pranata : Initialise the restic repository\]' "$work/provision-2.log" | grep -q 'skipping' ||
    { echo "infra-test: the second run initialised the restic repository again" >&2; exit 1; }

echo "infra-test: a changed superuser password replaces the secret in use"
rotated_password="test superuser/rotated+2"
# A replaced secret is removed and created again, so its UpdatedAt is new.
secret_updated_at() { as_pranata "podman secret inspect --format '{{.UpdatedAt}}' pranata-db-superuser"; }
secret_before="$(secret_updated_at)"
play infra/provision.yml --skip-tags firewall,ssh \
    -e "{\"pranata_db_superuser_password\": \"$rotated_password\"}" | tee "$work/provision-rotate.log"
secret_after="$(secret_updated_at)"
[ -n "$secret_before" ] && [ -n "$secret_after" ] && [ "$secret_after" != "$secret_before" ] ||
    { echo "infra-test: the Podman secret was not replaced (UpdatedAt '$secret_before', then '$secret_after')" >&2; exit 1; }
echo "  the secret's UpdatedAt moved from $secret_before to $secret_after"
expect_sign_in "$rotated_password" works "the new superuser password" || exit 1
expect_sign_in "$superuser_password" refused "the old superuser password" || exit 1
if in_container grep -rqF "$rotated_password" /home/pranata/.config; then
    echo "infra-test: the new superuser password is in a file under ~pranata/.config" >&2
    exit 1
fi
echo "  the new password signs in over the database network, the old one is refused"

echo "infra-test: assertions"
health="$(in_container curl -fsk https://localhost/api/healthz)"
echo "  healthz: $health"
case "$health" in *"\"version\":\"$version\""*) ;; *)
    echo "infra-test: healthz does not report $version" >&2
    exit 1
    ;;
esac

ready="$(in_container curl -fsk https://localhost/api/readyz)"
echo "  readyz: $ready"
case "$ready" in *'"status":"ok"'*) ;; *)
    echo "infra-test: readyz is not ok" >&2
    exit 1
    ;;
esac

# D-36: Caddy sends the security headers on web pages and the API sends them on
# /api; each must arrive exactly once.
for path in / /api/healthz; do
    headers="$(in_container curl -sk -o /dev/null -D - "https://localhost$path")"
    for expected in 'strict-transport-security: max-age=31536000' 'x-content-type-options: nosniff' 'referrer-policy: strict-origin-when-cross-origin'; do
        count="$(echo "$headers" | tr -d '\r' | grep -ci "^$expected$" || true)"
        [ "$count" = "1" ] ||
            { echo "infra-test: $path has $count copies of '$expected', want 1" >&2; echo "$headers" >&2; exit 1; }
    done
done
echo "  security headers once on / and /api/healthz"
if in_container curl -sk -o /dev/null -D - https://localhost/ | grep -i '^x-robots-tag:' >&2; then
    echo "infra-test: search engines are told to leave the site out by default" >&2
    exit 1
fi

purge="$(in_container curl -sk -o /dev/null -w '%{http_code}' -X POST https://localhost/_internal/cache/purge)"
echo "  /_internal/cache/purge: $purge"
[ "$purge" = "404" ] || { echo "infra-test: the purge hook is reachable through Caddy" >&2; exit 1; }

in_container sh -c 'echo probe > /home/pranata/media/public/probe.txt'
headers="$(in_container curl -skI https://localhost/media/probe.txt)"
echo "$headers" | sed 's/^/  /'
echo "$headers" | grep -qi '^cache-control: public, max-age=31536000, immutable' ||
    { echo "infra-test: /media/ lacks the immutable Cache-Control" >&2; exit 1; }

echo "infra-test: caddy hides its server header"
for path in / /api/healthz /media/probe.txt; do
    headers="$(in_container curl -sk -o /dev/null -D - "https://localhost$path")"
    if echo "$headers" | tr -d '\r' | grep -i '^server:' >&2; then
        echo "infra-test: $path names the server software" >&2
        exit 1
    fi
done
echo "  no Server header on /, /api/healthz and /media/"

echo "infra-test: port 80 redirects to https and names no server"
headers="$(in_container curl -s -o /dev/null -D - 'http://localhost/berita?q=a%20b&page=2' | tr -d '\r')"
echo "$headers" | sed 's/^/  /'
echo "$headers" | head -n 1 | grep -qx 'HTTP/1.1 308 Permanent Redirect' ||
    { echo "infra-test: port 80 does not answer with a permanent redirect" >&2; exit 1; }
echo "$headers" | grep -qixF 'location: https://localhost/berita?q=a%20b&page=2' ||
    { echo "infra-test: port 80 does not redirect to the same host, path and query over https" >&2; exit 1; }
if echo "$headers" | grep -qi '^server:'; then
    echo "infra-test: port 80 names the server software" >&2
    exit 1
fi

echo "infra-test: caddy unit is read-only"
caddy_state="$(as_pranata "podman inspect --format '{{.HostConfig.ReadonlyRootfs}} {{len .EffectiveCaps}}' pranata-caddy")"
caddy_security="$(as_pranata "podman inspect --format '{{json .HostConfig.SecurityOpt}}' pranata-caddy")"
echo "  read-only root, effective capabilities: $caddy_state; security options: $caddy_security"
[ "$caddy_state" = "true 0" ] ||
    { echo "infra-test: caddy runs with '$caddy_state' (read-only root, capabilities), want 'true 0'" >&2; exit 1; }
case "$caddy_security" in *'"no-new-privileges'*) ;; *)
    echo "infra-test: caddy's security options $caddy_security lack no-new-privileges" >&2
    exit 1
    ;;
esac

echo "infra-test: the api logs the address a request came from (D-34)"
# A failed sign-in from this host, through the published 443. peer-echo.py,
# behind the same kind of forward, tells which address such a request reaches
# the test container from; Caddy must hand that address to the api, not the
# address of a forwarder of its own.
https_port="$(podman port "$name" 443/tcp | head -n 1 | sed 's/.*://')"
peer="$(curl -fsS --max-time 5 "http://127.0.0.1:$(podman port "$name" 8098/tcp | head -n 1 | sed 's/.*://')/")"
# failed_sign_in <request id> [curl args...]: a wrong-password sign-in through the published 443.
failed_sign_in() {
    local status
    status="$(curl -sk -o /dev/null -w '%{http_code}' --max-time 10 \
        --connect-to "localhost:443:127.0.0.1:$https_port" \
        -H "X-Request-Id: $1" -H 'Content-Type: application/json' "${@:2}" \
        --data '{"username":"infra-test","password":"not the password"}' \
        https://localhost/api/auth/login)"
    [ "$status" = "401" ] || { echo "infra-test: the wrong-password sign-in answered $status, want 401" >&2; return 1; }
}
# logged_client_ip <request id>: the client_ip the api logged for the request,
# the address its per-address sign-in limit counts the request against.
logged_client_ip() {
    local logged=""
    for _ in $(seq 1 10); do
        logged="$(as_pranata 'podman logs pranata-api 2>&1' | python3 -I -c '
import json, sys
request_id = sys.argv[1]
for line in sys.stdin:
    try:
        entry = json.loads(line)
    except ValueError:
        continue
    for span in [entry.get("span") or {}, *entry.get("spans", [])]:
        if span.get("request_id") == request_id and "client_ip" in span:
            print(span["client_ip"])
            sys.exit()
' "$1")"
        [ -n "$logged" ] && break
        sleep 1
    done
    echo "$logged"
}
request_id="infra-test-client-ip-$(openssl rand -hex 8)"
failed_sign_in "$request_id" || exit 1
logged="$(logged_client_ip "$request_id")"
echo "  the request came from $peer; the api logged client_ip $logged"
[ "$logged" = "$peer" ] ||
    { echo "infra-test: the api logged client_ip '$logged' for a request from $peer" >&2; exit 1; }

echo "infra-test: forged forwarded-for is replaced"
# Caddy trusts no proxy, so a header a client sends must not decide the address
# the per-address sign-in limit counts (D-34); the api uses what Caddy saw.
forged="203.0.113.9"
request_id="infra-test-forged-$(openssl rand -hex 8)"
failed_sign_in "$request_id" -H "X-Forwarded-For: $forged" || exit 1
logged="$(logged_client_ip "$request_id")"
echo "  the request said it came from $forged; the api counted it for $logged"
[ -n "$logged" ] ||
    { echo "infra-test: the api logged no client_ip for the forged sign-in" >&2; exit 1; }
[ "$logged" != "$forged" ] ||
    { echo "infra-test: a sign-in claiming X-Forwarded-For $forged was counted for $forged" >&2; exit 1; }
[ "$logged" = "$peer" ] ||
    { echo "infra-test: a sign-in claiming X-Forwarded-For $forged was counted for '$logged', want $peer" >&2; exit 1; }

echo "infra-test: backups, restore check and pings"
# Runs a command in a transient user unit that loads the env files the way the
# real units do (EnvironmentFile=), so the test never sources them with a shell.
with_env() {
    as_pranata "systemd-run --user --quiet --pipe --wait --collect \
        -p EnvironmentFile=/home/pranata/.config/pranata/backup.env \
        -p EnvironmentFile=/home/pranata/.config/pranata/monitor.env -- $1"
}
restic_as_pranata() { with_env "restic $1"; }
# The SQL goes in on stdin, so it needs no quoting through su and podman exec.
psql_live() { printf '%s\n' "$2" | podman exec -i "$name" su -s /bin/sh pranata -c "XDG_RUNTIME_DIR=/run/user/65536 podman exec -i pranata-postgres psql -U postgres -d $1 -tA"; }
scratch_exists() { psql_live postgres "SELECT count(*) FROM pg_database WHERE datname = 'pranata_restore_check'"; }
pings() { in_container cat /tmp/pings.log 2>/dev/null || true; }

pinned_restic="$(default_of pranata_restic_version)"
case "$(in_container restic version)" in "restic $pinned_restic "*) echo "  restic $pinned_restic is installed" ;; *)
    echo "infra-test: restic does not report the pinned version $pinned_restic" >&2
    exit 1
    ;;
esac
for timer in pranata-backup pranata-restore-check pranata-disk-check; do
    as_pranata "systemctl --user is-enabled $timer.timer" >/dev/null ||
        { echo "infra-test: $timer.timer is not enabled" >&2; exit 1; }
    as_pranata "systemctl --user show -p Persistent --value $timer.timer" | grep -qx yes ||
        { echo "infra-test: $timer.timer is not persistent" >&2; exit 1; }
done
[ "$(in_container stat -c %a:%U /home/pranata/.config/pranata/backup.env)" = "600:pranata" ] ||
    { echo "infra-test: backup.env is not 0600 pranata" >&2; exit 1; }
if in_container grep -rqF -e "$restic_password" -e "$s3_secret" /home/pranata/.config/systemd /usr/local/libexec/pranata; then
    echo "infra-test: a restic secret leaked into a unit or script" >&2
    exit 1
fi

# A private original, owned by the api's uid, which only the user namespace can read.
as_pranata 'podman unshare sh -c "mkdir -p /home/pranata/media/originals/ab /home/pranata/media/public/ab && echo original > /home/pranata/media/originals/ab/abcdef.jpg && echo variant > /home/pranata/media/public/ab/abcdef-480.webp && chown -R 65532:65532 /home/pranata/media/originals"'
psql_live pranata "UPDATE village SET overview = '{\"type\":\"doc\",\"content\":[{\"type\":\"paragraph\",\"content\":[{\"type\":\"text\",\"text\":\"before-backup\"}]}]}'" >/dev/null

as_pranata 'systemctl --user start pranata-backup.service'
snapshots="$(restic_as_pranata 'snapshots --json')"
echo "$snapshots" | python3 -I -c '
import json, sys
snapshots = json.load(sys.stdin)
assert len(snapshots) == 1, f"expected one snapshot, got {len(snapshots)}"
assert "pranata" in snapshots[0]["tags"], snapshots[0]["tags"]
' || { echo "infra-test: restic snapshots does not show one snapshot tagged pranata" >&2; exit 1; }
echo "  one snapshot tagged pranata"
# Capture the listing first: grep -q closing the pipe early would trip pipefail.
listing="$(restic_as_pranata 'ls latest')"
case "$listing" in *originals/ab/abcdef.jpg*) ;; *)
    echo "infra-test: the snapshot lacks the media originals" >&2
    exit 1
    ;;
esac
# A restore without the variants would leave every image broken.
case "$listing" in *public/ab/abcdef-480.webp*) ;; *)
    echo "infra-test: the snapshot lacks the public variants" >&2
    exit 1
    ;;
esac
pings | grep -qx 'GET /backup' || { echo "infra-test: the backup did not ping" >&2; exit 1; }

# Change the live row, then restore the backup into the scratch database by hand.
psql_live pranata "UPDATE village SET overview = '{\"type\":\"doc\",\"content\":[{\"type\":\"paragraph\",\"content\":[{\"type\":\"text\",\"text\":\"after-backup\"}]}]}'" >/dev/null
psql_live postgres 'CREATE DATABASE pranata_restore_check' >/dev/null
restic_as_pranata 'dump latest /home/pranata/.local/state/pranata/backup/pranata.dump' |
    podman exec -i "$name" su -s /bin/sh pranata -c 'XDG_RUNTIME_DIR=/run/user/65536 podman exec -i pranata-postgres pg_restore -U postgres -d pranata_restore_check --no-owner --no-privileges --exit-on-error'
restored="$(psql_live pranata_restore_check 'SELECT overview FROM village')"
case "$restored" in *before-backup*) echo "  the restored row has its old value: $restored" ;; *)
    echo "infra-test: the scratch database lacks the old row (got: $restored)" >&2
    exit 1
    ;;
esac
psql_live postgres 'DROP DATABASE pranata_restore_check' >/dev/null

# The real restore check cleans up after itself and leaves the live database alone.
as_pranata 'systemctl --user start pranata-restore-check.service'
[ "$(scratch_exists)" = "0" ] || { echo "infra-test: the scratch database survived the restore check" >&2; exit 1; }
live="$(psql_live pranata 'SELECT overview FROM village')"
case "$live" in *after-backup*) ;; *)
    echo "infra-test: the live database changed during the restore check (got: $live)" >&2
    exit 1
    ;;
esac
# Leave the Village as provisioned for the steps that follow.
psql_live pranata 'UPDATE village SET overview = NULL' >/dev/null
pings | grep -qx 'GET /restore' || { echo "infra-test: the restore check did not ping" >&2; exit 1; }

# A failing step still drops the scratch database and pings /fail.
if with_env 'env RESTIC_PASSWORD=wrong /usr/local/libexec/pranata/restore-check.sh'; then
    echo "infra-test: the restore check should fail with a wrong restic password" >&2
    exit 1
fi
[ "$(scratch_exists)" = "0" ] || { echo "infra-test: a failed restore check left the scratch database" >&2; exit 1; }
pings | grep -qx 'GET /restore/fail' || { echo "infra-test: the failed restore check did not ping /fail" >&2; exit 1; }
if with_env 'env RESTIC_PASSWORD=wrong /usr/local/libexec/pranata/backup.sh'; then
    echo "infra-test: the backup should fail with a wrong restic password" >&2
    exit 1
fi
pings | grep -qx 'GET /backup/fail' || { echo "infra-test: the failed backup did not ping /fail" >&2; exit 1; }

# The disk check pings, and pings /fail above its limit.
as_pranata 'systemctl --user start pranata-disk-check.service' || true
pings | grep -Eqx 'GET /disk(/fail)?' || { echo "infra-test: the disk check did not ping" >&2; exit 1; }
if with_env 'env PRANATA_DISK_LIMIT=-1 /usr/local/libexec/pranata/disk-check.sh'; then
    echo "infra-test: the disk check should fail above its limit" >&2
    exit 1
fi
pings | grep -qx 'GET /disk/fail' || { echo "infra-test: the failed disk check did not ping /fail" >&2; exit 1; }
[ "$(restic_as_pranata 'snapshots --json' | python3 -I -c 'import json, sys; print(len(json.load(sys.stdin)))')" = "1" ] ||
    { echo "infra-test: a failing run created a snapshot" >&2; exit 1; }

echo "infra-test: PostgreSQL logs no value a failed statement quotes (D-70)"
psql_live pranata "INSERT INTO categories (name) VALUES ('infra-test-duplicate')" >/dev/null
psql_live pranata "INSERT INTO categories (name) VALUES ('infra-test-duplicate')" >/dev/null 2>&1 || true
psql_live pranata "DELETE FROM categories WHERE name = 'infra-test-duplicate'" >/dev/null
postgres_log="$(as_pranata 'podman logs pranata-postgres 2>&1')"
grep -q 'duplicate key value violates unique constraint "categories_name_key"' <<<"$postgres_log" ||
    { echo "infra-test: the duplicate did not reach PostgreSQL's log, so this proves nothing" >&2; exit 1; }
if grep 'DETAIL:' <<<"$postgres_log" >&2; then
    echo "infra-test: PostgreSQL logs the detail of an error, which quotes the data" >&2
    exit 1
fi

echo "infra-test: backup retention keeps 7 daily, 4 weekly and 12 monthly"
# 120 daily snapshots of a tiny directory, one per day at 12:00 UTC, ending
# yesterday, next to the snapshot of today's backup above. They span five
# months, so the weekly rule keeps snapshots the daily rule does not. One more
# snapshot on the 15th of each of the months 5 to 14 back makes 15 months in
# all: only then 12 monthly differs from 6, 11 or 13, and the rule that keeps
# the oldest snapshot when a rule finds too few buckets does not fire for
# monthly. restic reads --time in the local zone, so the commands set TZ=UTC.
keep_daily="$(default_of pranata_backup_keep.daily)"
keep_weekly="$(default_of pranata_backup_keep.weekly)"
keep_monthly="$(default_of pranata_backup_keep.monthly)"
[ "$keep_daily:$keep_weekly:$keep_monthly" = "7:4:12" ] ||
    { echo "infra-test: the role defaults do not keep 7 daily, 4 weekly and 12 monthly ($keep_daily:$keep_weekly:$keep_monthly)" >&2; exit 1; }
as_pranata 'mkdir -p ~/retention-fixture && echo retention > ~/retention-fixture/file'
retention_days=120
stamps="$(for ago in $(seq "$retention_days" -1 1); do date -u -d "$ago days ago" +%Y-%m-%d; done)"
monthly_stamps="$(for back in $(seq 14 -1 5); do date -u -d "$(date -u +%Y-%m-15) - $back months" +%Y-%m-%d; done)"
snapshot_total=$((retention_days + 10 + 1))
retention_started=$SECONDS
# One systemd-run call for all of them: the loop runs inside the transient unit.
make_snapshots='for d in '$(echo $monthly_stamps $stamps)'; do restic backup --quiet --tag pranata --time "$d 12:00:00" /home/pranata/retention-fixture || exit 1; done'
with_env "env TZ=UTC sh -c '$make_snapshots'" >/dev/null ||
    { echo "infra-test: could not create the snapshots" >&2; exit 1; }
echo "  $((snapshot_total - 1)) snapshots created in $((SECONDS - retention_started)) s"
before="$(restic_as_pranata 'snapshots --json')"
[ "$(printf '%s' "$before" | python3 -I -c 'import json, sys; print(len(json.load(sys.stdin)))')" = "$snapshot_total" ] ||
    { echo "infra-test: the repository does not hold $snapshot_total snapshots before the forget" >&2; exit 1; }
want="$(printf '%s' "$before" | python3 -I infra/test/retention.py --daily "$keep_daily" --weekly "$keep_weekly" --monthly "$keep_monthly")"
with_env 'env TZ=UTC /usr/local/libexec/pranata/backup.sh --forget-only' >/dev/null ||
    { echo "infra-test: backup.sh --forget-only failed" >&2; exit 1; }
# The test can tell 12 monthly from 11: the same snapshots give another set.
eleven="$(printf '%s' "$before" | python3 -I infra/test/retention.py --daily "$keep_daily" --weekly "$keep_weekly" --monthly 11)"
[ "$eleven" != "$want" ] ||
    { echo "infra-test: 11 monthly keeps the same snapshots as 12, so the test cannot tell them apart" >&2; exit 1; }
got="$(restic_as_pranata 'snapshots --json' | python3 -I infra/test/retention.py --all)"
[ "$got" = "$want" ] || {
    echo "infra-test: the snapshots left after the forget are not the ones the policy keeps" >&2
    diff <(printf '%s\n' "$want") <(printf '%s\n' "$got") >&2 || true
    exit 1
}
echo "  $(printf '%s\n' "$got" | wc -l) of $snapshot_total snapshots kept, as the policy says"
# A snapshot kept by none of the three rules must be gone.
[ "$(printf '%s\n' "$got" | wc -l)" -lt "$snapshot_total" ] ||
    { echo "infra-test: the forget removed nothing" >&2; exit 1; }

echo "infra-test: backup repository refuses a wrong password"
# The wrong password is in a file, not in a command line, and the one in the
# env file is unset so the file is used. Only restic's own message counts.
as_pranata '(umask 077; echo wrong-password >~/wrong-password)'
opened=1
refusal="$(with_env 'env -u RESTIC_PASSWORD restic --password-file /home/pranata/wrong-password snapshots' 2>&1)" ||
    opened=0
# The file goes before the answer is judged, so a failure does not leave it.
as_pranata 'rm -f ~/wrong-password'
[ "$opened" = 0 ] || { echo "infra-test: restic opened the repository with a wrong password" >&2; exit 1; }
case "$refusal" in *"wrong password or no key found"*) ;; *)
    echo "infra-test: restic refused for another reason than the wrong password: $refusal" >&2
    exit 1
    ;;
esac

echo "infra-test: a failing deploy rolls back"
if play infra/deploy.yml -e pranata_version=9.9.9 | tee "$work/deploy.log"; then
    echo "infra-test: deploying a missing version should have failed" >&2
    exit 1
fi
grep -q "rolled back to $version" "$work/deploy.log" ||
    { echo "infra-test: the deploy did not report the rollback" >&2; exit 1; }
health="$(in_container curl -fsk https://localhost/api/healthz)"
case "$health" in *"\"version\":\"$version\""*) ;; *)
    echo "infra-test: after the rollback healthz does not report $version" >&2
    exit 1
    ;;
esac
echo "infra-test: the api health command reports healthy"
in_container su -s /bin/sh pranata -c 'XDG_RUNTIME_DIR=/run/user/65536 podman healthcheck run pranata-api'

# The tag the api and web containers run (two tags when they differ).
running_tags() {
    as_pranata "podman inspect --format '{{.ImageName}}' pranata-api pranata-web" | sed 's/.*://' | sort -u | paste -sd ' '
}
# expect_release <tag> <when>: both containers run <tag> and the api answers.
expect_release() {
    local tags
    tags="$(running_tags)"
    if [ "$tags" != "$1" ]; then
        echo "infra-test: $2: the containers run '$tags', want $1" >&2
        return 1
    fi
    in_container curl -fsk https://localhost/api/healthz >/dev/null ||
        { echo "infra-test: $2: /api/healthz does not answer" >&2; return 1; }
    echo "  $2: the containers run $1"
}
recorded() { in_container cat /home/pranata/.pranata-version 2>/dev/null || true; }
# tag_release <tag>: gives the running images a second tag on the Installation.
tag_release() {
    as_pranata "podman tag localhost/pranata-api:$version localhost/pranata-api:$1 && podman tag localhost/pranata-web:$version localhost/pranata-web:$1"
}
just_infra() { PRANATA_INVENTORY="$1" just "${@:2}"; }

echo "infra-test: rollback returns to the recorded version"
# Tags must still compare as versions (pranata_split_migrate_since); healthz
# reports $version for both, so the running tag tells the releases apart.
local2="$version-local2"
tag_release "$local2"
play infra/deploy.yml -e pranata_version="$local2" | tee "$work/deploy-local2.log"
expect_release "$local2" "after the deploy of $local2" || exit 1
just_infra "$work/inventory.yml" rollback "$name" | tee "$work/rollback-1.log"
expect_release "$version" "after the first rollback" || exit 1
[ "$(recorded)" = "$local2" ] ||
    { echo "infra-test: the first rollback recorded '$(recorded)', want $local2" >&2; exit 1; }
just_infra "$work/inventory.yml" rollback "$name" | tee "$work/rollback-2.log"
expect_release "$local2" "after the second rollback" || exit 1

# rollback_with_record <record to roll back with, empty for none> <log>:
# sets the record, runs `just rollback` and puts the record back before the
# result is judged, so a failed assertion leaves it as it was. Sets
# rollback_status and record_left, what the rollback left behind.
rollback_with_record() {
    # A copy, so the record that is written keeps the owner and mode it has on
    # a real host.
    in_container cp -p /home/pranata/.pranata-version /home/pranata/.pranata-version.kept
    if [ -z "$1" ]; then
        in_container rm /home/pranata/.pranata-version
    else
        in_container sh -c "echo '$1' > /home/pranata/.pranata-version"
    fi
    rollback_status=0
    just_infra "$work/inventory.yml" rollback "$name" | tee "$work/$2" || rollback_status=$?
    record_left="$(recorded)"
    in_container mv -f /home/pranata/.pranata-version.kept /home/pranata/.pranata-version
}

echo "infra-test: rollback refuses an Installation with no recorded version"
rollback_with_record "" rollback-none.log
[ "$rollback_status" -ne 0 ] || { echo "infra-test: a rollback without a recorded version should fail" >&2; exit 1; }
grep -q "no recorded previous version on $name; deploy a version with just deploy instead" "$work/rollback-none.log" ||
    { echo "infra-test: the rollback did not say that no version is recorded" >&2; exit 1; }
expect_release "$local2" "after the refused rollback" || exit 1

echo "infra-test: rollback refuses a record that names the running version"
rollback_with_record "$local2" rollback-same.log
[ "$rollback_status" -ne 0 ] || { echo "infra-test: a rollback to the running version should fail" >&2; exit 1; }
grep -q "the recorded version on $name is the one it runs; nothing to roll back to" "$work/rollback-same.log" ||
    { echo "infra-test: the rollback did not say that the record names the running version" >&2; exit 1; }
expect_release "$local2" "after the refused rollback to the running version" || exit 1

echo "infra-test: a failed rollback returns to the running release"
# A record that names a tag the Installation does not have: the move to it
# fails, the host returns to $local2 and the record stays as it was.
absent="$version-absent"
rollback_with_record "$absent" rollback-absent.log
[ "$rollback_status" -ne 0 ] || { echo "infra-test: a rollback to a missing tag should fail" >&2; exit 1; }
grep -qF "Rolling back to $absent failed its health check; returned to $local2." "$work/rollback-absent.log" ||
    { echo "infra-test: the rollback did not report that it returned to $local2" >&2; exit 1; }
expect_release "$local2" "after the failed rollback" || exit 1
[ "$record_left" = "$absent" ] ||
    { echo "infra-test: the failed rollback left the record at '$record_left', want $absent" >&2; exit 1; }

# A host that refuses connections at once. Each inventory is a directory whose
# files Ansible reads in name order, which sets the order of the deploy.
cat >"$work/unreachable.yml" <<YAML
all:
  hosts:
    unreachable:
      ansible_host: 127.0.0.2
      ansible_port: 1
YAML
rm -rf "$work/unreachable-last" "$work/unreachable-first"
mkdir -p "$work/unreachable-last" "$work/unreachable-first"
cp "$work/inventory.yml" "$work/unreachable-last/1-installation.yml"
cp "$work/unreachable.yml" "$work/unreachable-last/2-unreachable.yml"
cp "$work/unreachable.yml" "$work/unreachable-first/1-unreachable.yml"
cp "$work/inventory.yml" "$work/unreachable-first/2-installation.yml"

echo "infra-test: deploy all stops at an unreachable host"
if just_infra "$work/unreachable-last" deploy all "$version" | tee "$work/deploy-all-last.log"; then
    echo "infra-test: deploy all should fail at the unreachable host" >&2
    exit 1
fi
grep -q 'fatal: \[unreachable\]: UNREACHABLE' "$work/deploy-all-last.log" ||
    { echo "infra-test: deploy all did not name the unreachable host" >&2; exit 1; }
grep -q "\"Deployed $version to: $name\"" "$work/deploy-all-last.log" ||
    { echo "infra-test: deploy all did not report the host it finished" >&2; exit 1; }
expect_release "$version" "after deploy all" || exit 1

echo "infra-test: deploy all leaves later hosts alone"
if just_infra "$work/unreachable-first" deploy all "$local2" | tee "$work/deploy-all-first.log"; then
    echo "infra-test: deploy all should fail at the unreachable host" >&2
    exit 1
fi
grep -q 'fatal: \[unreachable\]: UNREACHABLE' "$work/deploy-all-first.log" ||
    { echo "infra-test: deploy all did not name the unreachable host" >&2; exit 1; }
if grep -q "\[$name\]" "$work/deploy-all-first.log"; then
    echo "infra-test: deploy all went on to $name after the unreachable host" >&2
    exit 1
fi
expect_release "$version" "after deploy all stopped before it" || exit 1

echo "infra-test: rollback failure is reported"
# A failed deploy that recovers keeps the record: it still names the release
# before the one the host runs again, the target of the next rollback.
before="$(recorded)"
[ -n "$before" ] && [ "$before" != "$version" ] ||
    { echo "infra-test: want a record other than $version before the failed deploy, got '$before'" >&2; exit 1; }
if play infra/deploy.yml -e pranata_version=9.9.9 | tee "$work/deploy-recovered.log"; then
    echo "infra-test: deploying a missing version should have failed" >&2
    exit 1
fi
grep -q "rolled back to $version" "$work/deploy-recovered.log" ||
    { echo "infra-test: the deploy did not report the rollback" >&2; exit 1; }
[ "$(recorded)" = "$before" ] ||
    { echo "infra-test: the recovered deploy left the record at '$(recorded)', want $before" >&2; exit 1; }
expect_release "$version" "after the recovered deploy" || exit 1
echo "  the record still names $before"
# The version to return to is gone: deploy a tag, then remove it from the
# Installation, so moving back to it after a failed deploy cannot start.
missing="$version-missing"
tag_release "$missing"
play infra/deploy.yml -e pranata_version="$missing" | tee "$work/deploy-missing.log"
expect_release "$missing" "after the deploy of $missing" || exit 1
as_pranata "podman untag localhost/pranata-api:$missing localhost/pranata-api:$missing && podman untag localhost/pranata-web:$missing localhost/pranata-web:$missing"
if play infra/deploy.yml -e pranata_version=9.9.9 | tee "$work/deploy-rollback-failed.log"; then
    echo "infra-test: deploying a missing version over a gone one should have failed" >&2
    exit 1
fi
grep -q "ROLLBACK FAILED on $name" "$work/deploy-rollback-failed.log" ||
    { echo "infra-test: the deploy did not report ROLLBACK FAILED on $name" >&2; exit 1; }
[ "$(recorded)" = "$missing" ] ||
    { echo "infra-test: .pranata-version holds '$(recorded)', want $missing" >&2; exit 1; }
echo "  ROLLBACK FAILED on $name; .pranata-version points at $missing"
play infra/deploy.yml -e pranata_version="$version" | tee "$work/deploy-recover.log"
expect_release "$version" "after deploying $version again" || exit 1

echo "infra-test: provision keeps the running release when the inventory names another"
play infra/provision.yml --skip-tags firewall,ssh -e pranata_version=9.9.9 | tee "$work/provision-3.log"
grep -q "WARNING: $name runs $version but the" "$work/provision-3.log" ||
    { echo "infra-test: no warning about the differing inventory version" >&2; exit 1; }
health="$(in_container curl -fsk https://localhost/api/healthz)"
case "$health" in *"\"version\":\"$version\""*) ;; *)
    echo "infra-test: provision moved the release away from $version" >&2
    exit 1
    ;;
esac

echo "infra-test: the ssh step refuses a root connection"
if play infra/provision.yml --tags ssh | tee "$work/ssh.log"; then
    echo "infra-test: the ssh step should refuse to lock out root" >&2
    exit 1
fi
grep -q "Ansible connects as root" "$work/ssh.log" ||
    { echo "infra-test: the ssh refusal message is missing" >&2; exit 1; }

# The firewall and ssh steps, as on a VPS: Ansible connects over ssh as a sudo
# user with a key (the ssh step refuses root, as the block above shows).
ssh_user="deploy"
ssh_port="$(podman port "$name" 22/tcp | head -n 1 | sed 's/.*://')"
rm -f "$work/ssh_key" "$work/ssh_key.pub"
ssh-keygen -q -t ed25519 -N '' -C infra-test -f "$work/ssh_key"
in_container useradd --create-home --user-group --shell /bin/bash "$ssh_user"
in_container sh -c "echo '$ssh_user ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/$ssh_user && chmod 0440 /etc/sudoers.d/$ssh_user"
in_container install -d -m 0700 -o "$ssh_user" -g "$ssh_user" "/home/$ssh_user/.ssh"
podman cp "$work/ssh_key.pub" "$name:/home/$ssh_user/.ssh/authorized_keys"
in_container chown "$ssh_user:$ssh_user" "/home/$ssh_user/.ssh/authorized_keys"
in_container chmod 0600 "/home/$ssh_user/.ssh/authorized_keys"
ssh_options=(-i "$work/ssh_key" -p "$ssh_port" -o IdentitiesOnly=yes -o BatchMode=yes
    -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10)
# Hosts named in a later inventory source take its values, so this file turns
# the connection into ssh and leaves the rest of the inventory as it is.
cat >"$work/ssh-connection.yml" <<YAML
all:
  hosts:
    $name:
      ansible_connection: ssh
      ansible_host: 127.0.0.1
      ansible_port: $ssh_port
      ansible_user: $ssh_user
      ansible_ssh_private_key_file: $work/ssh_key
      ansible_ssh_host_key_checking: false
      ansible_ssh_common_args: -o IdentitiesOnly=yes -o UserKnownHostsFile=/dev/null
      # sshd listens on 22 in the container; $ssh_port is only this host's forward.
      pranata_ssh_port: 22
YAML
echo "infra-test: provision over ssh as a sudo user"
# Every step, not only firewall and ssh: from here Ansible becomes the pranata
# user from another unprivileged user, as on a VPS. From root, above, that
# always works.
play -i "$work/ssh-connection.yml" infra/provision.yml -e pranata_search_indexing=false | tee "$work/provision-ssh.log"

echo "infra-test: pranata_search_indexing: false keeps the site out of search results"
headers="$(in_container curl -sk -o /dev/null -D - https://localhost/ | tr -d '\r')"
echo "$headers" | grep -qix 'x-robots-tag: noindex, nofollow' ||
    { echo "infra-test: / lacks the noindex header" >&2; echo "$headers" >&2; exit 1; }

echo "infra-test: the firewall and ssh steps take effect after a run that stopped early"
# Such a run leaves both files in place and neither loaded.
in_container sh -c 'drop_in=/etc/ssh/sshd_config.d/10-pranata.conf
    systemctl stop nftables
    mv "$drop_in" /root/drop-in && systemctl reload ssh && sleep 1 && mv /root/drop-in "$drop_in"'
[ -z "$(in_container nft list ruleset)" ] ||
    { echo "infra-test: the firewall should be off for this check" >&2; exit 1; }
play -i "$work/ssh-connection.yml" infra/provision.yml --tags firewall,ssh | tee "$work/firewall-ssh.log"

echo "infra-test: firewall allows only ssh, http and https"
ruleset="$(in_container nft -j list ruleset)"
echo "$ruleset" | python3 -I infra/test/ruleset.py ||
    { echo "infra-test: the firewall does not allow exactly ssh, http and https" >&2; echo "$ruleset" >&2; exit 1; }
# Only the ruleset can be checked here: rootless Podman's forwarder delivers a
# published port's connections from an address of the container itself, so
# they arrive on lo, which the rules accept. The site must still answer.
health="$(curl -fsk --max-time 10 --connect-to "localhost:443:127.0.0.1:$https_port" https://localhost/api/healthz)" ||
    { echo "infra-test: https does not answer once the firewall is loaded" >&2; exit 1; }
echo "  https answers once the firewall is loaded: $health"

echo "infra-test: ssh accepts the key and refuses passwords"
ssh "${ssh_options[@]}" "$ssh_user@127.0.0.1" true ||
    { echo "infra-test: ssh with the test key does not run true" >&2; exit 1; }
sshd_config="$(in_container sshd -T)"
for expected in 'passwordauthentication no' 'kbdinteractiveauthentication no' 'permitrootlogin no'; do
    echo "$sshd_config" | grep -qx "$expected" ||
        { echo "infra-test: sshd -T does not show '$expected'" >&2; exit 1; }
done
# Without the key the server offers nothing else to try.
if refused="$(ssh "${ssh_options[@]}" -o PubkeyAuthentication=no "$ssh_user@127.0.0.1" true 2>&1)"; then
    echo "infra-test: ssh without the key got in" >&2
    exit 1
fi
case "$refused" in *"Permission denied (publickey)"*) ;; *)
    echo "infra-test: ssh without the key was not refused for want of a key (got: $refused)" >&2
    exit 1
    ;;
esac
echo "  the key runs true; sshd allows no passwords and no root: $refused"

echo "infra-test: create-admin recovery"
if PRANATA_ADMIN_USERNAME='Bad Name' PRANATA_ADMIN_NAME='Nobody' play infra/create-admin.yml; then
    echo "infra-test: an invalid username should be refused" >&2
    exit 1
fi
PRANATA_ADMIN_USERNAME=second.admin PRANATA_ADMIN_NAME='Second Admin' play infra/create-admin.yml | tee "$work/create-admin.log"
grep -q 'Access Link for second.admin' "$work/create-admin.log" ||
    { echo "infra-test: create-admin printed no Access Link" >&2; exit 1; }
# An Installation from before the split, upgraded and rolled back through the
# role. $presplit is the newest release without the split, not always the one
# before this code, so the rollback can skip releases, which D-50 does not
# promise to work: only the configuration the role renders and the api's health
# are asserted. It has its own container, since provision keeps the release an
# Installation runs. The first one goes, to free its memory.
podman rm -f -v "$s3_name" >/dev/null
podman rm -f -v "$name" >/dev/null
name="$presplit_name"
start_container "$name"
# No S3 server and no pings: the backup repository is a directory on the host.
cat >"$work/presplit.yml" <<YAML
all:
  hosts:
    $name:
      ansible_connection: containers.podman.podman
      ansible_python_interpreter: /usr/bin/python3
      pranata_domain: localhost
      pranata_version: "$presplit"
      pranata_tls: internal
      pranata_image_registry: localhost
      pranata_user_uid: 65536
      pranata_pull_images: false
      pranata_images_archive: "$work/presplit-images.tar"
      pranata_admin_username: infra-test
      pranata_admin_name: Infra Test
      pranata_db_owner_password: "test owner/password+1"
      pranata_db_app_password: "test app/password+1"
      pranata_db_superuser_password: "$superuser_password"
      pranata_purge_token: infra-test-purge-token
      pranata_restic_password: "$restic_password"
      pranata_restic_repository: /home/pranata/restic-repository
YAML

# env_shape <split|presplit> <when>: the migrate unit, api.env and migrate.env
# have the form of a release on that side of the split (D-50).
env_shape() {
    local unit owner_urls read_by
    unit="$(in_container cat /home/pranata/.config/containers/systemd/pranata-migrate.container)"
    owner_urls="$(in_container grep -c '^PRANATA_MIGRATION_DATABASE_URL=' /home/pranata/.config/pranata/api.env || true)"
    case "$1" in
        split) read_by=migrate.env ;;
        presplit) read_by=api.env ;;
    esac
    grep -qx "EnvironmentFile=%h/.config/pranata/$read_by" <<<"$unit" ||
        { echo "infra-test: $2: the migrate unit does not read $read_by" >&2; return 1; }
    [ "$owner_urls" = "$([ "$1" = split ] && echo 0 || echo 1)" ] ||
        { echo "infra-test: $2: api.env holds the owner role's URL $owner_urls times" >&2; return 1; }
    [ "$(in_container cut -d= -f1 /home/pranata/.config/pranata/migrate.env)" = PRANATA_MIGRATION_DATABASE_URL ] ||
        { echo "infra-test: $2: migrate.env does not hold the owner role's URL alone" >&2; return 1; }
    [ "$(as_pranata 'systemctl --user show pranata-migrate -p Result --value')" = success ] ||
        { echo "infra-test: $2: the migrate unit did not succeed" >&2; return 1; }
    echo "  $2: the migrate unit reads $read_by; api.env holds the owner URL $owner_urls times"
}
# healthy_as <version> <when>: the api reports <version> and reaches its database.
healthy_as() {
    local health
    expect_release "$1" "$2" || return 1
    health="$(in_container curl -fsk https://localhost/api/healthz)"
    case "$health" in *"\"version\":\"$1\""*) ;; *)
        echo "infra-test: $2: healthz does not report $1 (got: $health)" >&2
        return 1
        ;;
    esac
    case "$(in_container curl -fsk https://localhost/api/readyz)" in *'"status":"ok"'*) ;; *)
        echo "infra-test: $2: readyz is not ok" >&2
        return 1
        ;;
    esac
}

echo "infra-test: provision $presplit, from before the split"
ansible-playbook -i "$work/presplit.yml" infra/provision.yml --skip-tags firewall,ssh | tee "$work/presplit-provision.log"
healthy_as "$presplit" "after provisioning $presplit" || exit 1
env_shape presplit "after provisioning $presplit" || exit 1

echo "infra-test: in-place upgrade of a pre-split Installation"
ansible-playbook -i "$work/presplit.yml" infra/deploy.yml -e pranata_version="$version" | tee "$work/presplit-deploy.log"
healthy_as "$version" "after the upgrade to $version" || exit 1
env_shape split "after the upgrade to $version" || exit 1

echo "infra-test: rollback below the split through the role"
just_infra "$work/presplit.yml" rollback "$name" | tee "$work/presplit-rollback.log"
healthy_as "$presplit" "after the rollback to $presplit" || exit 1
env_shape presplit "after the rollback to $presplit" || exit 1
echo "infra-test: ok"
