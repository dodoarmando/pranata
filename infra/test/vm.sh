#!/usr/bin/env bash
# Provisions a disposable Debian 13 virtual machine with infra/provision.yml,
# over ssh as an operator does with a VPS, and reboots it. run.sh checks the
# role in more depth, but in a container, which never really boots and can open
# no encrypted volume.
#
#   infra/test/vm.sh plain      an ordinary Installation; it must come back by
#                               itself after a reboot
#   infra/test/vm.sh encrypted  an Installation with its home on an encrypted
#                               volume, which an interrupted run has begun; it
#                               must stay locked after a reboot, until somebody
#                               gives it the passphrase (D-64)
#
# Needs Linux with KVM, QEMU, cloud-localds, ssh, flock and just, and the images
# localhost/pranata-{api,web}:$PRANATA_INFRA_TEST_TAG (default local;
# `just images [tag]`). It installs nothing: tools/ci/setup-kvm.sh does that on
# a CI runner.
#
# In the host's image store it pulls the role's Postgres and Caddy images when
# they are missing; these stay. It tags the local builds with the version of
# apps/api/Cargo.toml and takes its own tags off at the end.
#
# Debian's cloud image stays in target/infra-vm and is downloaded again only
# when Debian has published another one. Everything else goes to
# target/infra-vm/<kind>, which each run empties first; the machine and its disk
# are gone when the script ends.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export PATH="$root/target/infra/bin:$PATH"
export ANSIBLE_CONFIG="$root/infra/ansible.cfg"
# As in run.sh: a task that reads a fact as a top-level variable fails here.
export ANSIBLE_INJECT_FACT_VARS=False
cd "$root"
# shellcheck source=infra/default-of.sh
. infra/default-of.sh
# shellcheck source=infra/test/images.sh
. infra/test/images.sh

kind="${1:-}"
case "$kind" in
    plain | encrypted) ;;
    *)
        echo "usage: $0 plain|encrypted" >&2
        exit 2
        ;;
esac

# There is no fallback to emulation: it is so slow that units time out.
if [ ! -w /dev/kvm ]; then
    echo "infra-vm: needs Linux with KVM (/dev/kvm)" >&2
    exit 3
fi
for program in qemu-system-x86_64 qemu-img cloud-localds ssh flock just; do
    if ! command -v "$program" >/dev/null; then
        echo "infra-vm: needs $program, which is not installed" >&2
        exit 3
    fi
done

work="$root/target/infra-vm/$kind"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' apps/api/Cargo.toml | head -n 1)"
tag="${PRANATA_INFRA_TEST_TAG:-local}"
tagged=()
# The pid of this run's own machine, once QEMU has started it.
machine=""

section() { echo "infra-vm: $1"; }
# fail <message>: the exit trap adds the console log and what systemd says.
fail() {
    echo "infra-vm: $1" >&2
    exit 1
}

# ssh hands the shell of the machine one string; quoted, the words arrive there
# as they are given here.
# shellcheck disable=SC2029
on_vm() { ssh "${ssh_options[@]}" deploy@127.0.0.1 "${*@Q}"; }
# Runs a shell snippet as the Pranata user, within reach of its systemd manager.
as_pranata() { on_vm sudo -u pranata -H sh -c "cd; export XDG_RUNTIME_DIR=/run/user/\$(id -u); $1"; }
play() { ansible-playbook -i "$work/inventory.yml" "$@"; }

# poll <seconds> <command...>: asks every 5 s until the command succeeds, and
# fails when the time is up. QEMU accepts connections for a machine that hangs,
# so each question can take its own limit of 10 s on top, and 180 s become 9
# minutes. Asking every second would make them 33: the CI job would end before
# this script can say what is wrong.
poll() {
    for _ in $(seq 1 "$(($1 / 5))"); do
        if "${@:2}"; then
            return 0
        fi
        sleep 5
    done
    return 1
}

boot_id() { on_vm cat /proc/sys/kernel/random/boot_id; }
# is_another_boot <boot id>: ssh answers, and not from that boot.
is_another_boot() {
    local id
    id="$(boot_id 2>/dev/null)" && [ "$id" != "$1" ]
}
# wait_for_boot <boot id>: the one before; empty when there was none.
wait_for_boot() { poll 180 is_another_boot "$1" || fail "ssh did not answer from a new boot within 180 s"; }
reboot_vm() {
    local before
    before="$(boot_id)"
    # The machine can go down before ssh hears that the command worked.
    on_vm sudo systemctl reboot || true
    wait_for_boot "$before"
    # ssh answers while other units still start. Before the boot has ended, a
    # unit that does not run or has not failed proves nothing.
    on_vm systemctl is-system-running --wait >/dev/null || true
}

# from_site <path> [curl options...]: a request through the forwarded port.
from_site() {
    curl -sk --max-time 10 --connect-to "localhost:443:127.0.0.1:$https_port" "${@:2}" "https://localhost$1"
}
# The api answers, and so does the home page, which Caddy gets from the web
# server. Before there is a Village, that page is a 503 with the text below. Any
# other 5xx is an error, or Caddy's own answer for a web server that is away.
site_answers() {
    local home
    from_site /api/healthz --fail -o /dev/null || return 1
    home="$(from_site / -w '%{http_code}')" || return 1
    case "$home" in
        *200 | *"Situs desa belum disiapkan"*503) return 0 ;;
        *) return 1 ;;
    esac
}
# wait_for_site <seconds>
wait_for_site() { poll "$1" site_answers || fail "the site did not answer within $1 s"; }

# vm_sql <database> <statement>: the SQL goes in on stdin, so it needs no
# quoting. A statement that fails makes this fail.
vm_sql() {
    printf '%s\n' "$2" |
        as_pranata "podman exec -i pranata-postgres psql -U postgres -d $1 -tA -v ON_ERROR_STOP=1"
}

# Where the home is mounted from; prints nothing when it is not a mount, for
# which findmnt exits 1. An ssh that fails makes this fail.
home_source() {
    local status=0
    on_vm findmnt --noheadings --output SOURCE --mountpoint /home/pranata || status=$?
    [ "$status" -le 1 ]
}

# readable <text>...: which of the texts can be read without the passphrase by
# whoever gets a copy of the machine's disk, each with what stands before it, to
# tell where it comes from. It looks everywhere on the disk, so in deleted files
# too, and in the journal, which compresses what is long. The image of the disk
# is not compressed. Fails when it finds none, so one text has to be a control.
# The texts are letters, digits, spaces, "-" and "_".
readable() {
    local texts
    texts="$(IFS='|' && echo "$*")"
    on_vm sync
    {
        cat "$work/disk.qcow2" && on_vm sudo journalctl --no-pager --all --output=export
    } | LC_ALL=C grep -aoE "[[:print:]]{0,60}($texts)" | sort -u
}

# Fails when something that opens the data can be read without the passphrase.
# `control` is a text that can be, so finding nothing at all proves nothing.
expect_nothing_readable() {
    local found
    found="$(readable "$control" "$marker" "$passphrase" "$secret" "$access_link")" ||
        fail "the control is not on the machine's disk, so this check proves nothing"
    [ "$found" = "$control" ] || fail "readable without the passphrase: $found"
}

# population_status [curl options...]: what the API says about resident data:
# the body and, after a space, the status.
population_status() { from_site /api/admin/population/status -w ' %{http_code}' "$@"; }

# The first Administrator sets a password with the Access Link and signs in;
# the session cookie goes to $work/cookies.
sign_in() {
    local password="infra-vm admin/password+$secret"
    local json='Content-Type: application/json'
    # The bodies go in on stdin: a command line can be read by other processes.
    printf '{"token":"%s","password":"%s"}' "$access_link" "$password" |
        from_site /api/auth/access-links/redeem --fail -o /dev/null -H "$json" --data @- ||
        fail "the Access Link did not set a password"
    printf '{"username":"infra-vm","password":"%s"}' "$password" |
        from_site /api/auth/login --fail -o /dev/null -c "$work/cookies" -H "$json" --data @- ||
        fail "the first Administrator could not sign in"
}

# just_unlock <log>: as the operator does it.
just_unlock() {
    PRANATA_INVENTORY="$work/inventory.yml" just unlock pranata-vm >"$work/$1" 2>&1 ||
        { tail -n 40 "$work/$1" >&2; fail "just unlock failed"; }
}

# Not by the pid alone: when a machine has died, another process can have it.
machine_is_up() {
    [ -n "$machine" ] && grep -qaF "$work/disk.qcow2" "/proc/$machine/cmdline" 2>/dev/null
}

# What a reader of a CI log needs to know about a failure. CI uploads the logs
# in $work, the whole journal among them.
diagnose() {
    echo "--- console of the machine (last 40 lines)"
    tail -n 40 "$work/console.log"
    if ! machine_is_up || ! on_vm true; then
        echo "--- the machine is gone or does not answer over ssh"
        return
    fi
    on_vm sudo journalctl --no-pager >"$work/journal.log"
    echo "--- failed units of the machine"
    on_vm sudo systemctl status --failed --no-pager
    echo "--- units of the pranata user"
    as_pranata "systemctl --user list-units --all --no-legend --no-pager 'pranata*'"
    # Podman reports every health check, which would hide everything else.
    echo "--- journal of the pranata user, without Podman's events (last 40 lines; all of it: $work/journal.log)"
    as_pranata "journalctl --user --no-pager | grep -v ' podman\[' | tail -n 40"
}

cleanup() {
    local status=$? ref
    set +e
    # A Ctrl-C from here on would leave the machine running.
    trap '' INT TERM
    # A signal can come while QEMU starts, before `machine` is set. The file is
    # this run's own: the lock was free, and the directory was emptied.
    [ -n "$machine" ] || machine="$(cat "$work/qemu.pid" 2>/dev/null)"
    if [ "$status" -ne 0 ] && [ -f "$work/console.log" ]; then
        diagnose >&2
    fi
    if machine_is_up; then
        kill "$machine"
        # It holds the lock until it is gone, which would stop the next run.
        for _ in $(seq 1 10); do
            machine_is_up || break
            sleep 1
        done
    fi
    rm -f "$work/disk.qcow2"
    for ref in "${tagged[@]}"; do
        podman untag "$ref" "$ref" >/dev/null 2>&1
    done
}

# One run of a kind at a time: a second one would empty the directory the first
# one works in. QEMU inherits the lock, so a machine that outlives its run
# (kill -9) holds it as well.
mkdir -p "$root/target/infra-vm"
exec 9>"$work.lock"
if ! flock --nonblock 9; then
    echo "infra-vm: another run of $kind is going on, or left its machine up (its pid is in $work/qemu.pid)" >&2
    exit 3
fi
rm -rf "$work"
mkdir "$work"
trap cleanup EXIT

section "the images"
tag_local_images "$tag"
postgres_image="$(default_of pranata_postgres_image)"
caddy_image="$(default_of pranata_caddy_image)"
for ref in "$postgres_image" "$caddy_image"; do
    podman image exists "$ref" || podman pull --quiet "$ref" >/dev/null
done
# Postgres and Caddy too: a unit that has to pull its image first can run into
# its start timeout, and a real server has its images before the units start.
save_images "$work/images.tar" "$version" "$postgres_image" "$caddy_image"

section "Debian's cloud image"
image="debian-13-genericcloud-amd64.qcow2"
published="https://cloud.debian.org/images/cloud/trixie/latest"
base="$root/target/infra-vm/$image"
curl -fsSL --retry 3 -o "$work/SHA512SUMS" "$published/SHA512SUMS"
image_sum="$(awk -v image="$image" '$2 == image { print $1 }' "$work/SHA512SUMS")"
[ -n "$image_sum" ] || fail "$published/SHA512SUMS does not list $image"
# is_current <file>: the file is the image Debian publishes now.
is_current() { [ -f "$1" ] && [ "$(sha512sum <"$1")" = "$image_sum  -" ]; }
if is_current "$base"; then
    echo "  the copy from an earlier run is current"
else
    echo "  downloading $published/$image"
    # Moved into place when it is complete, because a run of the other kind can
    # look for it at the same time.
    curl -fsSL --retry 3 -o "$work/$image" "$published/$image"
    is_current "$work/$image" || fail "the downloaded $image does not match SHA512SUMS"
    mv "$work/$image" "$base"
fi

section "boot a machine from it"
qemu-img create -q -f qcow2 -b "$base" -F qcow2 "$work/disk.qcow2" 24G
ssh-keygen -q -t ed25519 -N '' -C infra-vm -f "$work/ssh_key"
cat >"$work/user-data.yml" <<YAML
#cloud-config
users:
  - name: deploy
    shell: /bin/bash
    sudo: ALL=(ALL) NOPASSWD:ALL
    ssh_authorized_keys:
      - $(cat "$work/ssh_key.pub")
YAML
cloud-localds "$work/seed.img" "$work/user-data.yml"
# Two free ports of this host, so that both kinds can run at the same time.
ports="$(python3 -I -c '
import socket

listeners = [socket.create_server(("127.0.0.1", 0)) for _ in range(2)]
print(*(listener.getsockname()[1] for listener in listeners))
')"
read -r ssh_port https_port <<<"$ports"
# The keepalive ends a connection the machine did not close as it went down.
ssh_options=(-i "$work/ssh_key" -p "$ssh_port" -o IdentitiesOnly=yes -o BatchMode=yes
    -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR
    -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=4)
qemu-system-x86_64 -machine accel=kvm -cpu host -smp 2 -m 2048 -display none \
    -serial "file:$work/console.log" -pidfile "$work/qemu.pid" -daemonize \
    -drive "file=$work/disk.qcow2,if=virtio" -drive "file=$work/seed.img,if=virtio,format=raw" \
    -netdev "user,id=net0,hostfwd=tcp:127.0.0.1:$ssh_port-:22,hostfwd=tcp:127.0.0.1:$https_port-:443" \
    -device virtio-net-pci,netdev=net0
machine="$(cat "$work/qemu.pid")"
wait_for_boot ""
on_vm sudo cloud-init status --wait --long >"$work/cloud-init.log" 2>&1 ||
    { cat "$work/cloud-init.log" >&2; fail "cloud-init did not succeed"; }

# A part of every secret below, so that one search finds each of them.
secret="$(openssl rand -hex 16)"
cat >"$work/inventory.yml" <<YAML
all:
  hosts:
    pranata-vm:
      ansible_host: 127.0.0.1
      ansible_port: $ssh_port
      ansible_user: deploy
      ansible_ssh_private_key_file: "$work/ssh_key"
      ansible_ssh_host_key_checking: false
      ansible_ssh_common_args: -o IdentitiesOnly=yes -o UserKnownHostsFile=/dev/null
      ansible_python_interpreter: /usr/bin/python3
      # sshd listens on 22 in the machine; $ssh_port is only this host's forward.
      pranata_ssh_port: 22
      pranata_domain: localhost
      pranata_version: "$version"
      pranata_tls: internal
      pranata_image_registry: localhost
      pranata_pull_images: false
      pranata_images_archive: "$work/images.tar"
      pranata_admin_username: infra-vm
      pranata_admin_name: Infra VM
      pranata_db_owner_password: "test owner/password+$secret"
      pranata_db_app_password: "test app/password+$secret"
      pranata_db_superuser_password: "test superuser/password+$secret"
      # The local images have the split migrate command whatever their version says.
      pranata_split_migrate_since: "$version"
      pranata_purge_token: infra-vm-purge-token-$secret
      pranata_restic_password: "infra-vm restic/password+$secret"
      # A directory on the server, so the backup needs no S3 server.
      pranata_restic_repository: /home/pranata/restic-repository
      # Not used by that repository, but handled as a bucket's key.
      pranata_restic_env:
        AWS_SECRET_ACCESS_KEY: infra-vm-bucket-key-$secret
YAML

if [ "$kind" = encrypted ]; then
    # Random words with spaces between them, as an operator would choose.
    passphrase="$(openssl rand -hex 16 | fold -w 4 | paste -sd ' ')"
    cat >>"$work/inventory.yml" <<YAML
      pranata_encrypted_home: true
      pranata_encrypted_home_size: 8
      pranata_encrypted_home_passphrase: "$passphrase"
      pranata_resident_data: demo
YAML

    section "a run that stops before it formats the volume can be repeated"
    # In place of cryptsetup, so that the role itself has made the volume's file.
    # It reads the passphrase first: Ansible sees a broken pipe (32) otherwise.
    on_vm sudo tee /usr/local/sbin/cryptsetup >/dev/null <<'SH'
#!/bin/sh
cat >/dev/null
echo "vm.sh lets the run stop here" >&2
exit 1
SH
    on_vm sudo chmod 0755 /usr/local/sbin/cryptsetup
    if play infra/provision.yml >"$work/provision-interrupted.log" 2>&1; then fail "provisioning succeeded without cryptsetup"; fi
    grep -qF "vm.sh lets the run stop here" "$work/provision-interrupted.log" ||
        { tail -n 40 "$work/provision-interrupted.log" >&2; fail "provisioning stopped before it formatted the volume"; }
    content="$(on_vm sudo wipefs --noheadings --output TYPE /var/lib/pranata/home.luks)" ||
        fail "the interrupted run left no file for the volume"
    [ -z "$content" ] || fail "the interrupted run left $content in the volume's file"
    mounted="$(home_source)"
    [ -z "$mounted" ] || fail "the interrupted run mounted the home from $mounted"
    on_vm sudo rm /usr/local/sbin/cryptsetup
fi

section "provision over ssh, firewall and ssh steps included"
play infra/provision.yml >"$work/provision.log" 2>&1 ||
    { tail -n 40 "$work/provision.log" >&2; fail "provisioning failed"; }
wait_for_site 60

section "the switch of resident data reaches the API (D-65)"
# The first Administrator's, which is as good as a password until it is used.
access_link="$(sed -n 's/.*\/akses#\([A-Za-z0-9_-]*\).*/\1/p' "$work/provision.log" | head -n 1)"
[ -n "$access_link" ] || fail "provisioning printed no Access Link"
# Whoever is not signed in learns nothing of the switch.
answer="$(population_status)"
[[ "$answer" == *'"code":"unauthenticated"'*' 401' ]] ||
    fail "population status without a sign-in answered $answer"
sign_in
answer="$(population_status -b "$work/cookies")"
if [ "$kind" = encrypted ]; then
    [[ "$answer" == *'"mode":"demo"'*' 200' ]] || fail "population status with demo answered $answer"
else
    [[ "$answer" == *'"code":"resident_data_disabled"'*' 403' ]] ||
        fail "population status with the switch off answered $answer"
fi

if [ "$kind" = plain ]; then
    section "an Installation comes back by itself after a reboot"
    reboot_vm
    wait_for_site 180
    failed="$(on_vm systemctl --failed --no-legend)"
    [ -z "$failed" ] || fail "units failed after the reboot: $failed"
    # The containers and timers are units of the pranata user.
    failed="$(as_pranata "systemctl --user --failed --no-legend")"
    [ -z "$failed" ] || fail "units of the pranata user failed after the reboot: $failed"
    ruleset="$(on_vm sudo nft list ruleset)"
    grep -q 'policy drop' <<<"$ruleset" || fail "the firewall is off after the reboot"
fi

if [ "$kind" = encrypted ]; then
    section "the home is on the encrypted volume (D-64)"
    [ "$(home_source)" = /dev/mapper/pranata-home ] || fail "the home is not on the encrypted volume"
    # As Debian mounts /: a damaged file system gets no more writes.
    options="$(on_vm findmnt --fstab --noheadings --output OPTIONS --mountpoint /home/pranata)"
    [[ ",$options," == *,errors=remount-ro,* && ",$options," == *,noauto,* ]] ||
        fail "fstab mounts the home with $options"
    mode="$(as_pranata "grep '^PRANATA_RESIDENT_DATA=' .config/pranata/api.env" || true)"
    [ "$mode" = PRANATA_RESIDENT_DATA=demo ] || fail "api.env says '$mode' about resident data, want demo"
    # The CLI makes the Village, as in run.sh; the marker needs its row.
    as_pranata "podman run --rm --network pranata-db --env-file /home/pranata/.config/pranata/migrate.env localhost/pranata-api:$version village init --code 14.05.03.2002"
    marker="infra-vm-marker-$(openssl rand -hex 8)"
    vm_sql pranata "UPDATE village SET overview = '{\"type\":\"doc\",\"content\":[{\"type\":\"paragraph\",\"content\":[{\"type\":\"text\",\"text\":\"$marker\"}]}]}'" >/dev/null
    vm_sql pranata CHECKPOINT >/dev/null
    on_vm sync
    # On stdin, because sudo writes its command lines to the journal, which is not
    # on the volume.
    database=/home/pranata/.local/share/containers/storage/volumes/pranata-pgdata
    printf '%s\n' "$marker" | on_vm sudo grep -rqF -f - "$database" ||
        fail "the marker is not in the database's files, so the next check proves nothing"

    section "provisioning again leaves an open volume as it is"
    play infra/provision.yml --tags encrypted_home >"$work/provision-again.log" 2>&1 ||
        { tail -n 40 "$work/provision-again.log" >&2; fail "provisioning an open server failed"; }
    grep -Eq '^pranata-vm +: ok=[1-9][0-9]* +changed=0 ' "$work/provision-again.log" ||
        { grep -B 1 '^changed:' "$work/provision-again.log" >&2; fail "provisioning again changed the volume or its mount"; }

    section "nothing that opens the data can be read on the disk outside the volume"
    control="infra-vm-control-$(openssl rand -hex 8)"
    printf '\n%s\n' "$control" | on_vm sudo tee /root/control >/dev/null
    expect_nothing_readable
    # A file that is deleted at once can be written over, and then the search
    # misses it. But sudo logs the path of every module Ansible copies to the
    # server, and what Ansible installs lies next to it: all in RAM, except for
    # the image archive, which is large and holds no secret.
    sudo_log="$(on_vm sudo journalctl --no-pager --output=cat --identifier=sudo)" ||
        fail "could not read what sudo logged"
    modules="$(grep -oE '/[^ ]+/AnsiballZ_[a-z_]+\.py' <<<"$sudo_log" || true)"
    if [ "$(ansible-config dump 2>/dev/null | sed -n 's/^ANSIBLE_PIPELINING(.*) = //p')" = True ]; then
        echo "  not checked: where Ansible's temporary files were, since with pipelining sudo logs no paths"
    else
        grep -q '^/dev/shm/' <<<"$modules" ||
            fail "sudo logged no module in /dev/shm, so the next check proves nothing"
        on_disk="$({ grep -vE '^/dev/shm/|^/var/tmp/[^/]+/AnsiballZ_(stat|copy)\.py$' <<<"$modules" || true; } |
            sed -E 's|/[^/]+/[^/]+$||' | sort -u)"
        [ -z "$on_disk" ] || fail "Ansible put temporary files on the disk, in $on_disk"
        echo "  $(wc -l <<<"$modules") modules ran from files, all in RAM but the image archive's"
    fi

    section "after a reboot ssh answers and nothing of Pranata runs"
    reboot_vm
    mounted="$(home_source)"
    [ -z "$mounted" ] || fail "the home is mounted without a passphrase"
    listeners="$(on_vm ss --listening --tcp --udp --numeric --no-header 'sport = :80 or sport = :443')"
    [ -z "$listeners" ] || fail "the site answers on a locked server: $listeners"
    state="$(on_vm systemctl is-active "user@$(on_vm id -u pranata).service" || true)"
    [ "$state" = inactive ] || fail "the pranata user's services started"
    # What is written there now would lie on the unencrypted disk.
    written=0
    on_vm sudo touch /home/pranata/written-while-locked || written=$?
    [ "$written" = 1 ] || fail "root can write below the locked home (touch ended with $written)"
    failed="$(on_vm systemctl --failed --no-legend)"
    [ -z "$failed" ] || fail "units failed on a locked server: $failed"

    section "provisioning opens a locked server and leaves its data alone"
    # All of it, as pranata-unlock and the guide tell an operator to.
    play infra/provision.yml >"$work/provision-locked.log" 2>&1 ||
        { tail -n 40 "$work/provision-locked.log" >&2; fail "provisioning a locked server failed"; }
    [ "$(home_source)" = /dev/mapper/pranata-home ] || fail "provisioning did not open the encrypted home"
    printf '%s\n' "$marker" | on_vm sudo grep -rqF -f - "$database" ||
        fail "the data did not survive provisioning a locked server"
    wait_for_site 180
    failed="$(as_pranata "systemctl --user --failed --no-legend")"
    [ -z "$failed" ] || fail "units of the pranata user failed after provisioning a locked server: $failed"

    section "a locked server refuses a deploy and says why"
    # Locked again by a reboot: stopping the user's manager instead would leave
    # Podman's pause.pid behind, and Podman would then refuse to start.
    reboot_vm
    if play infra/deploy.yml -e pranata_version="$version" >"$work/locked-deploy.log" 2>&1; then fail "a deploy to a locked server succeeded"; fi
    grep -q 'pranata-vm is locked: run just unlock pranata-vm first' "$work/locked-deploy.log" ||
        { tail -n 40 "$work/locked-deploy.log" >&2; fail "the deploy did not say that the server is locked"; }

    section "a wrong passphrase opens nothing"
    status=0
    printf 'bukan kata sandi yang benar' | on_vm sudo pranata-unlock || status=$?
    [ "$status" = 2 ] || fail "a wrong passphrase ended with $status, want 2"
    mounted="$(home_source)"
    [ -z "$mounted" ] || fail "a wrong passphrase mounted the home from $mounted"

    section "just unlock brings the site back with its data"
    just_unlock unlock.log
    grep -q 'Unlocked pranata-vm' "$work/unlock.log" || fail "just unlock did not say that it opened the server"
    wait_for_site 180
    overview="$(vm_sql pranata 'SELECT overview FROM village')"
    grep -qF "$marker" <<<"$overview" || fail "the data did not survive the reboot"
    # All that an ordinary Installation starts by itself, the timers too.
    failed="$(as_pranata "systemctl --user --failed --no-legend")"
    [ -z "$failed" ] || fail "units of the pranata user failed after the unlock: $failed"
    timers="$(as_pranata "systemctl --user list-units --type=timer --state=active --plain --no-legend 'pranata-*'" | cut -d ' ' -f 1 | sort | paste -sd ' ')"
    [ "$timers" = "pranata-backup.timer pranata-disk-check.timer pranata-restore-check.timer" ] ||
        fail "of the timers, only these run after the unlock: $timers"
    just_unlock unlock-again.log
    grep -q 'pranata-vm was open already' "$work/unlock-again.log" || fail "just unlock did not say that the server was open"
    grep -Eq '^pranata-vm +: ok=[1-9][0-9]* +changed=0 ' "$work/unlock-again.log" || fail "just unlock changed an open server"

    section "a typed passphrase opens a volume that was enlarged while locked"
    reboot_vm
    on_vm sudo fallocate --length 10GiB /var/lib/pranata/home.luks
    typed="$work/typed.log"
    # After the prompt, as a person types; before it the terminal shows all it gets.
    # shellcheck disable=SC2094
    {
        poll 60 grep -qs 'Passphrase of the encrypted home: ' "$typed" || true
        printf '%s\n' "$passphrase"
    } | ssh -tt "${ssh_options[@]}" deploy@127.0.0.1 sudo pranata-unlock >"$typed" 2>&1 ||
        { cat "$typed" >&2; fail "the typed passphrase did not open the volume"; }
    if grep -qF "$passphrase" "$typed"; then fail "the terminal showed the typed passphrase"; fi
    wait_for_site 180
    on_vm sudo resize2fs /dev/mapper/pranata-home >"$work/resize.log" 2>&1 ||
        { cat "$work/resize.log" >&2; fail "resize2fs could not enlarge the home"; }
    size="$(on_vm df --block-size=1G --output=size /home/pranata | tail -n 1 | tr -d ' ')"
    [ "$size" -ge 9 ] || fail "the home did not grow: it has $size GiB"

    section "unlocking left nothing that opens the data on the disk outside the volume"
    expect_nothing_readable
fi

echo "infra-vm: ok"
