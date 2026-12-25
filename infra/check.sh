#!/usr/bin/env bash
# Static checks for the infra files: ansible-lint, playbook syntax, the Caddyfile
# routes against the dev Caddyfile, and a Quadlet dry-run of the rendered units.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$root/target/infra/bin:$PATH"
export ANSIBLE_CONFIG="$root/infra/ansible.cfg"
cd "$root"
# shellcheck source=infra/default-of.sh
. infra/default-of.sh

echo "check-infra: ansible-lint"
ansible-lint --offline -c infra/.ansible-lint infra/provision.yml infra/deploy.yml infra/rollback.yml infra/create-admin.yml infra/unlock.yml infra/roles

echo "check-infra: syntax"
for playbook in provision deploy rollback create-admin unlock; do
    ansible-playbook --syntax-check -i localhost, "infra/$playbook.yml"
done

# A loop's results by position break silently when an item is added or moved;
# ask for an item by name instead (see the restart step in podman.yml).
echo "check-infra: no loop results by position"
if grep -rn 'results\[' infra/roles infra/*.yml >&2; then
    echo "check-infra: the lines above read a loop's results by position; select them by item instead" >&2
    exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Both scripts read the role defaults through default_of; a key that is not
# there must end them, not give an empty value.
echo "check-infra: default_of"
[ "$(default_of pranata_backup_keep.daily)" = 7 ] ||
    { echo "check-infra: default_of does not read a key of a mapping" >&2; exit 1; }
for key in pranata_no_such_key pranata_backup_keep.yearly; do
    if value="$(default_of "$key" 2>"$work/default-of.log")"; then
        echo "check-infra: default_of $key gave '$value', want an error" >&2
        exit 1
    fi
    grep -qF "default_of: no $key in " "$work/default-of.log" ||
        { cat "$work/default-of.log" >&2; echo "check-infra: default_of $key failed without naming the key" >&2; exit 1; }
done

# Let's Encrypt rate-limits failed validations, so provisioning must stop before
# Caddy starts when the domain does not point at the server (D-49).
# example.invalid never resolves (RFC 6761) and localhost resolves from
# /etc/hosts, so none of this needs the network.
echo "check-infra: the DNS check"
cat >"$work/dns-check.yml" <<'YAML'
- name: Run the DNS check of the role
  hosts: localhost
  connection: local
  gather_facts: false
  tasks:
    - name: Check the domain points at this server
      ansible.builtin.include_role:
        name: pranata
        tasks_from: dns_check
YAML
# dns_check <domain> <public ip>: runs the check, its output in $work/dns-check.log
dns_check() {
    ansible-playbook -i localhost, "$work/dns-check.yml" \
        -e "{\"pranata_tls\":\"acme\",\"pranata_domain\":\"$1\",\"pranata_public_ip\":\"$2\"}" >"$work/dns-check.log" 2>&1
}
# expect_dns_refusal <domain> <public ip> <what it resolves to>
expect_dns_refusal() {
    if dns_check "$1" "$2"; then
        cat "$work/dns-check.log" >&2
        echo "check-infra: the DNS check passed $1 for $2; it must fail" >&2
        exit 1
    fi
    for expected in "$1 resolves to $3" "but this server's public address is $2." "Let's Encrypt rate-limits failed attempts"; do
        grep -qF "$expected" "$work/dns-check.log" ||
            { cat "$work/dns-check.log" >&2; echo "check-infra: the DNS check failed without saying: $expected" >&2; exit 1; }
    done
}
expect_dns_refusal example.invalid 192.0.2.10 "no address"
expect_dns_refusal localhost 192.0.2.10 "127.0.0.1"
dns_check localhost 127.0.0.1 ||
    { cat "$work/dns-check.log" >&2; echo "check-infra: the DNS check refused localhost for 127.0.0.1" >&2; exit 1; }
echo "  refuses example.invalid and localhost for 192.0.2.10, accepts localhost for 127.0.0.1"

# IPv6 has many spellings of one address. A stand-in getent gives the answer,
# since what glibc returns for an IPv6 name depends on the machine's network.
mkdir -p "$work/bin"
cat >"$work/bin/getent" <<'SH'
#!/bin/sh
[ "$1" = ahostsv6 ] || exit 2
echo "2001:db8::1     STREAM $2"
SH
chmod +x "$work/bin/getent"
for address in 2001:db8::1 2001:DB8::1 2001:db8:0:0:0:0:0:1; do
    PATH="$work/bin:$PATH" dns_check village.example "$address" ||
        { cat "$work/dns-check.log" >&2; echo "check-infra: the DNS check refused $address for 2001:db8::1" >&2; exit 1; }
done
PATH="$work/bin:$PATH" expect_dns_refusal village.example 2001:db8::2 2001:db8::1
if PATH="$work/bin:$PATH" dns_check village.example 2001:db8::zz; then
    echo "check-infra: the DNS check passed a public address that is not an address" >&2
    exit 1
fi
grep -qF "pranata_public_ip is 2001:db8::zz, which is not an IP address" "$work/dns-check.log" ||
    { cat "$work/dns-check.log" >&2; echo "check-infra: the DNS check did not say that the public address is not one" >&2; exit 1; }
echo "  compares IPv6 addresses however they are written, and names a public address that is none"

# A home with data must not be hidden or written over, a disk in use not be
# formatted, and memory not be written to an unencrypted disk (D-64). Every host
# below is one case. A stand-in for each program answers for its server and
# writes down the call, so this needs neither root nor a disk. The tasks are the
# role's own, except the few that would need root.
echo "check-infra: the encrypted home"
servers="$work/servers"
mkdir -p "$servers/bin" "$servers/calls" "$servers/empty" "$servers/full"
touch "$servers/full/.profile" "$servers/place"
ln -s full "$servers/link"
cat >"$servers/bin/stand-in" <<'SH'
#!/bin/sh
# say <exit status when there is nothing to say> [line]...
say() {
    nothing="$1"
    shift
    [ $# -gt 0 ] || return "$nothing"
    printf '%s\n' "$@"
}
called() { grep -q -- "$1" "$STAND_IN_CALLS" 2>/dev/null; }
call="${0##*/} $*"
case "$call" in
    "findmnt --fstab --types swap "*) say 1 $STAND_IN_FSTAB_SWAP ;;
    "findmnt --fstab "*) say 1 $STAND_IN_FSTAB ;;
    "findmnt "*) say 1 $STAND_IN_MOUNTED ;;
    "swapon "*) say 0 $STAND_IN_SWAP ;;
    # A disk can fail at either end.
    "$STAND_IN_UNREADABLE "*) echo "$call: Input/output error" >&2; false ;;
    # The role asks twice, and the second answer can differ.
    "wipefs "*) if called "^wipefs "; then say 0 $STAND_IN_SIGNATURES_LATER; else say 0 $STAND_IN_SIGNATURES; fi ;;
    "dmsetup "*) say 1 $STAND_IN_OPEN ;;
    "blkid "*" UUID "*) say 2 $STAND_IN_UUID ;;
    "blkid "*" LABEL "*) if called "--label pranata-home-new"; then echo pranata-home-new; else say 2 $STAND_IN_LABEL; fi ;;
    "fallocate "*) for path; do :; done; : >"$path" ;;
    # 1 and 2: it repaired something. 4 and more: it could not.
    "e2fsck "*) (exit "${STAND_IN_FSCK:-0}") ;;
    # It reads the passphrase, or whoever writes it would fail.
    "cryptsetup "*"--key-file - "*) cat >/dev/null; [ -z "$STAND_IN_OTHER_KEY" ] || (exit 2) ;;
esac
status=$?
echo "$call" >>"$STAND_IN_CALLS"
exit "$status"
SH
chmod +x "$servers/bin/stand-in"
for program in findmnt swapon head tail wipefs dmsetup blkid fallocate cryptsetup mkfs.ext4 e2fsck install-pranata-unlock; do
    ln -s stand-in "$servers/bin/$program"
done
cat >"$servers/inventory.yml" <<YAML
all:
  vars:
    ansible_connection: local
    pranata_home: $servers/empty
    pranata_encrypted_home_file: "$servers/{{ inventory_hostname }}.luks"
    pranata_encrypted_home_size: 8
    # 20 characters, the fewest it may have.
    pranata_encrypted_home_passphrase: enam kata acak desa.
    luks: crypto_LUKS crypto_LUKS
  hosts:
    no-home-yet: { pranata_home: $servers/absent }
    empty-home: {}
    swap-in-memory: { swap: /dev/zram0 }
    swap-in-memory-in-fstab: { swap: /dev/zram0, fstab_swap: /dev/zram0 }
    # Switched off with swapoff, and back at the next reboot.
    swap-in-fstab: { fstab_swap: UUID=5555-aaaa }
    swap-in-both: { swap: /swapfile, fstab_swap: /swapfile }
    # As a run leaves it that stops before it formats the volume, or after.
    blank-file: { pranata_encrypted_home_file: $servers/place }
    unfinished-volume: { pranata_encrypted_home_file: $servers/place, signatures: "{{ luks }}", label: pranata-home-new }
    open-volume:
      pranata_home: $servers/full
      mounted: /dev/mapper/pranata-home
      fstab: /dev/mapper/pranata-home
      pranata_encrypted_home_file: $servers/place
      signatures: "{{ luks }}"
      label: pranata-home
      uuid: 11111111-2222-3333-4444-555555555555
      open: CRYPT-LUKS2-11111111222233334444555555555555-pranata-home
    locked-volume:
      fstab: /dev/mapper/pranata-home
      pranata_encrypted_home_file: $servers/place
      signatures: "{{ luks }}"
      label: pranata-home
    luks-disk:
      pranata_encrypted_home_device: $servers/place
      signatures: "{{ luks }}"
      label: pranata-home
      uuid: 11111111-2222-3333-4444-555555555555
    # wipefs finds nothing when it cannot read. The volume of a village is on both.
    locked-volume-found-once:
      fstab: /dev/mapper/pranata-home
      pranata_encrypted_home_file: $servers/place
      signatures: "{{ luks }}"
      signatures_later: ""
      label: pranata-home
    luks-disk-found-once:
      pranata_encrypted_home_device: $servers/place
      signatures: "{{ luks }}"
      signatures_later: ""
      label: pranata-home
      uuid: 11111111-2222-3333-4444-555555555555
    unreadable-start: { pranata_encrypted_home_device: $servers/place, unreadable: head }
    unreadable-end: { pranata_encrypted_home_device: $servers/place, unreadable: tail }
    home-with-data: { pranata_home: $servers/full }
    home-behind-a-link: { pranata_home: $servers/link }
    home-on-another-disk: { mounted: /dev/vdb1 }
    home-on-another-disk-with-data: { pranata_home: $servers/full, mounted: /dev/vdb1 }
    # Locked, with a file system that was repaired, and with one that was not.
    repaired-volume:
      fstab: /dev/mapper/pranata-home
      pranata_encrypted_home_file: $servers/place
      signatures: "{{ luks }}"
      label: pranata-home
      fsck: 1
    damaged-volume:
      fstab: /dev/mapper/pranata-home
      pranata_encrypted_home_file: $servers/place
      signatures: "{{ luks }}"
      label: pranata-home
      fsck: 4
    # A new disk was added to the inventory of a server that runs.
    another-volume-is-open:
      pranata_home: $servers/full
      mounted: /dev/mapper/pranata-home
      pranata_encrypted_home_device: $servers/place
      signatures: "{{ luks }}"
      uuid: 99999999-2222-3333-4444-555555555555
      open: CRYPT-LUKS2-11111111222233334444555555555555-pranata-home
    blank-disk-while-open:
      pranata_encrypted_home_device: $servers/place
      open: CRYPT-LUKS2-11111111222233334444555555555555-pranata-home
    # LVM names the volume "home" of a group "pranata" as cryptsetup would.
    home-on-lvm:
      pranata_home: $servers/full
      mounted: /dev/mapper/pranata-home
      open: LVM-kGmTZcRjyBzN4H1vWq8sXoUe2LdPfA7i
    # Somebody else's disk, named while the server is locked.
    another-luks-disk:
      fstab: /dev/mapper/pranata-home
      pranata_encrypted_home_device: $servers/place
      signatures: "{{ luks }}"
      label: pranata-home
      other_key: true
    volume-gone: { fstab: /dev/mapper/pranata-home }
    volume-blank: { fstab: /dev/mapper/pranata-home, pranata_encrypted_home_file: $servers/place }
    swap-file: { swap: /dev/zram0 /swapfile }
    ext4-disk: { pranata_encrypted_home_device: $servers/place, signatures: ext4 }
    no-such-disk: { pranata_encrypted_home_device: $servers/absent }
    passphrase-of-19: { pranata_encrypted_home_passphrase: kata sandi terlalu. }
    # Without quotes YAML reads this as an octal number and gives the role
    # 96374504495306324343, which nobody has on paper.
    passphrase-of-digits: { pranata_encrypted_home_passphrase: 012345670123456701234567 }
    passphrase-of-two-lines: { pranata_encrypted_home_passphrase: "enam kata acak\nmilik satu desa" }
    passphrase-with-a-last-space: { pranata_encrypted_home_passphrase: "enam kata acak milik satu desa " }
    passphrase-of-the-example: { pranata_encrypted_home_passphrase: CHANGE-ME-with-ansible-vault }
YAML
python3 -I - >"$servers/tasks.yml" <<'PY'
import json

import yaml

# The checks run on their own below; the others need root. When pranata-unlock is
# installed, and for which place, matters, so a stand-in writes that down.
skipped = {"ansible.builtin.import_tasks", "ansible.builtin.apt", "ansible.builtin.file", "ansible.posix.mount"}
with open("infra/roles/pranata/tasks/encrypted_home.yml", encoding="utf-8") as file:
    tasks = [task for task in yaml.safe_load(file) if not skipped & task.keys()]
for task in tasks:
    if task.pop("ansible.builtin.template", None):
        task["ansible.builtin.command"] = {"argv": ["install-pranata-unlock", "{{ pranata_unlock_place }}"]}
print(json.dumps(tasks))
PY
cat >"$servers/play.yml" <<YAML
- name: Set up the encrypted home
  hosts: all
  gather_facts: false
  environment:
    PATH: "$servers/bin:{{ lookup('env', 'PATH') }}"
    STAND_IN_CALLS: "$servers/calls/{{ inventory_hostname }}"
    STAND_IN_MOUNTED: "{{ mounted | default('') }}"
    STAND_IN_FSTAB: "{{ fstab | default('') }}"
    STAND_IN_SWAP: "{{ swap | default('') }}"
    STAND_IN_FSTAB_SWAP: "{{ fstab_swap | default('') }}"
    STAND_IN_FSCK: "{{ fsck | default(0) }}"
    STAND_IN_UNREADABLE: "{{ unreadable | default('nothing') }}"
    STAND_IN_SIGNATURES: "{{ signatures | default('') }}"
    STAND_IN_SIGNATURES_LATER: "{{ signatures_later | default(signatures | default('')) }}"
    STAND_IN_LABEL: "{{ label | default('') }}"
    STAND_IN_OPEN: "{{ open | default('') }}"
    STAND_IN_UUID: "{{ uuid | default('') }}"
    STAND_IN_OTHER_KEY: "{{ other_key | default('') }}"
  tasks:
    - name: Check that this server can have an encrypted home
      ansible.builtin.include_role:
        name: pranata
        tasks_from: encrypted_home_checks
        public: true
    # It would read the whole volume, on a server that runs.
    - name: Check that the volume was not hashed
      ansible.builtin.assert:
        that: pranata_volume_place.stat.checksum is not defined
        quiet: true
    - name: Format and open the volume
      ansible.builtin.include_tasks: tasks.yml
YAML
ansible-playbook -i "$servers/inventory.yml" "$servers/play.yml" >"$work/encrypted-home.log" 2>&1 || true
# encrypted_home_failed <what is wrong>
encrypted_home_failed() {
    cat "$work/encrypted-home.log" >&2
    echo "check-infra: the encrypted home: $1" >&2
    exit 1
}
# steps <server>: what was done to it, without the calls that only read.
steps() {
    sed -nE 's/^(fallocate|mkfs\.ext4|e2fsck) .*/\1/p; s/^cryptsetup ([a-zA-Z]+) .*/\1/p; s/^install-pranata-unlock .*/install/p' \
        "$servers/calls/$1" 2>/dev/null | paste -sd ' '
}
# expect_steps <steps> <server>...: each of them ends well after exactly these
# steps. The first "open" only tries the passphrase.
expect_steps() {
    local server
    for server in "${@:2}"; do
        grep -Eq "^$server +: ok=[1-9][0-9]* +changed=[0-9]+ +unreachable=0 +failed=0 " "$work/encrypted-home.log" ||
            encrypted_home_failed "the role refuses $server"
        [ "$(steps "$server")" = "$1" ] || encrypted_home_failed "the role did '$(steps "$server")' to $server, want '$1'"
    done
}
expect_steps "fallocate luksFormat open open install mkfs.ext4 config e2fsck" no-home-yet empty-home swap-in-memory swap-in-memory-in-fstab
expect_steps "luksFormat open open install mkfs.ext4 config e2fsck" blank-file
expect_steps "open open install mkfs.ext4 config e2fsck" unfinished-volume
expect_steps "open open install e2fsck" locked-volume locked-volume-found-once luks-disk luks-disk-found-once repaired-volume
# It must not check a home that is mounted.
expect_steps "open install" open-volume
# The home of a damaged file system is not mounted, and the role says what to do.
if ! grep -F "fatal: [damaged-volume]: FAILED!" "$work/encrypted-home.log" | grep -qF "sudo e2fsck -f /dev/mapper/pranata-home" ||
    [ "$(steps damaged-volume)" != "open open install e2fsck" ]; then
    encrypted_home_failed "the role did '$(steps damaged-volume)' to a volume whose file system is damaged"
fi
# A disk can have another name after a reboot, and another disk its old one.
for installed in "luks-disk /dev/disk/by-uuid/11111111-2222-3333-4444-555555555555" "locked-volume $servers/place"; do
    grep -qxF "install-pranata-unlock ${installed#* }" "$servers/calls/${installed%% *}" ||
        encrypted_home_failed "pranata-unlock on ${installed%% *} does not look for the volume at ${installed#* }"
done
# pranata-unlock would look for the home on that disk after the next reboot.
if ! grep -F "fatal: [another-luks-disk]: FAILED!" "$work/encrypted-home.log" | grep -qF "does not open the encrypted home on another-luks-disk" ||
    [ "$(steps another-luks-disk)" != open ]; then
    encrypted_home_failed "the role did '$(steps another-luks-disk)' to a server whose inventory names another disk"
fi
# expect_home_refusal <server> <message>: the role says so and has changed nothing.
expect_home_refusal() {
    local refusal
    refusal="$(grep -F "fatal: [$1]: FAILED!" "$work/encrypted-home.log")" || encrypted_home_failed "the role accepts $1"
    grep -qF "$2" <<<"$refusal" || encrypted_home_failed "the refusal of $1 does not say: $2"
    [ -z "$(steps "$1")" ] || encrypted_home_failed "the role did '$(steps "$1")' to $1 before it refused it"
    grep -Eq "^$1 +: ok=[0-9]+ +changed=0 +unreachable=0 +failed=1 " "$work/encrypted-home.log" ||
        encrypted_home_failed "a check changed something on $1"
}
expect_home_refusal unreadable-start "cannot be read"
expect_home_refusal unreadable-end "cannot be read"
expect_home_refusal home-with-data "already holds data"
expect_home_refusal home-behind-a-link "already holds data"
expect_home_refusal home-on-another-disk "is mounted from /dev/vdb1"
# Unmounting it and naming it for the volume would lose what is on it.
expect_home_refusal home-on-another-disk-with-data "already holds data"
expect_home_refusal another-volume-is-open "is not the volume on $servers/place"
expect_home_refusal blank-disk-while-open "is not the volume on $servers/place"
expect_home_refusal home-on-lvm "is not the volume on $servers/home-on-lvm.luks"
expect_home_refusal volume-gone "$servers/volume-gone.luks does not exist"
expect_home_refusal volume-blank "$servers/place holds no volume"
expect_home_refusal swap-file "swaps to a disk (in use now: /swapfile)"
expect_home_refusal swap-in-fstab "swaps to a disk (in /etc/fstab: UUID=5555-aaaa)"
expect_home_refusal swap-in-both "swaps to a disk (in use now: /swapfile; in /etc/fstab: /swapfile)"
expect_home_refusal ext4-disk "holds ext4"
expect_home_refusal no-such-disk "pranata_encrypted_home_device"
for server in passphrase-of-19 passphrase-of-digits passphrase-of-two-lines passphrase-with-a-last-space; do
    expect_home_refusal "$server" pranata_encrypted_home_passphrase
done
expect_home_refusal passphrase-of-the-example "is still the placeholder"
if grep -n 'enam kata acak\|kata sandi terlalu' "$work/encrypted-home.log" "$servers/calls/"* >&2; then
    encrypted_home_failed "the lines above show a passphrase"
fi
# The tasks left out above need root, so they are read instead. A missing dmsetup
# would count as "nothing is open", and / is mounted with errors=remount-ro too.
python3 -I - <<'PY'
import sys

import yaml

with open("infra/roles/pranata/tasks/encrypted_home.yml", encoding="utf-8") as file:
    tasks = {task["name"]: task for task in yaml.safe_load(file)}
names = tasks["Install cryptsetup"]["ansible.builtin.apt"]["name"]
if "dmsetup" not in names:
    sys.exit("check-infra: the encrypted home: dmsetup is not installed with cryptsetup-bin")
opts = tasks["Mount the home"]["ansible.posix.mount"]["opts"]
if opts != "nofail,errors=remount-ro":
    sys.exit(f"check-infra: the encrypted home: it is mounted with {opts}, not nofail,errors=remount-ro")
PY
echo "  sets up a new server, finishes an interrupted run, opens a volume without formatting it; says what stands in the way"
# The parts after it write to the home, so no choice of tags may leave it out:
# neither --tags of one of them, nor --skip-tags, which leaves out a task as soon
# as one of its tags is named. With --tags encrypted_home nothing else runs.
# tasks_with <option> <tags>: what a run would do.
tasks_with() { ansible-playbook -i localhost, --list-tasks "$1" "$2" infra/provision.yml 2>"$work/list-tasks.log"; }
for chosen in "--tags monitoring" "--skip-tags backup,monitoring,podman,app"; do
    listing="$(tasks_with "${chosen% *}" "${chosen#* }")" || { cat "$work/list-tasks.log" >&2; exit 1; }
    grep -q '^ *pranata : Mount the home	' <<<"$listing" ||
        { echo "check-infra: with $chosen a run does not open the encrypted home" >&2; exit 1; }
done
listing="$(tasks_with --tags encrypted_home)" || { cat "$work/list-tasks.log" >&2; exit 1; }
if ! grep -q '^ *pranata : Mount the home	' <<<"$listing" || grep -q '^ *pranata : Create the Pranata user	' <<<"$listing"; then
    echo "check-infra: with --tags encrypted_home a run has to open the home and stop there" >&2
    exit 1
fi
echo "  is open before any part that writes to the home, whatever the tags"

# A deploy renders the env files from these, so it must stop before that with the
# role's own message, not render an empty value or a traceback (D-50). Neither
# facts nor root, which what runs until then can do without: both need sudo.
echo "check-infra: a deploy names the variable that is missing"
# expect_missing <variable> <extra ansible-playbook args...>
expect_missing() {
    if ANSIBLE_GATHERING=explicit ansible-playbook -i localhost, -c local infra/deploy.yml -e pranata_version=1.0.0 \
        -e pranata_db_owner_password=owner -e pranata_db_app_password=app -e pranata_purge_token=token \
        -e ansible_become=false "${@:2}" >"$work/deploy-missing.log" 2>&1; then
        cat "$work/deploy-missing.log" >&2
        echo "check-infra: a deploy without $1 passed its checks" >&2
        exit 1
    fi
    grep -qF "Set $1 in your inventory" "$work/deploy-missing.log" ||
        { cat "$work/deploy-missing.log" >&2; echo "check-infra: a deploy without $1 did not ask for it" >&2; exit 1; }
}
expect_missing pranata_domain
# A value that refers to a variable nobody defines, as with a forgotten vault file.
expect_missing pranata_domain -e 'pranata_domain={{ vault_pranata_domain }}'
expect_missing pranata_purge_token -e pranata_domain=localhost -e 'pranata_purge_token={{ vault_pranata_purge_token }}'
echo "  asks for an unset and for an undefined variable"

# A failed switch must say that it failed, also when the record that
# `just rollback` reads cannot be put back. The switch runs as it is, next to a
# release.yml that only fails for the target; no containers are involved.
echo "check-infra: a failed switch with a record that cannot be restored"
rescue_dir="$work/rescue"
mkdir -p "$rescue_dir/home"
# Without owner and group: the test's user has no right to give files away.
sed '/^ *\(owner\|group\): /d' infra/roles/pranata/tasks/switch_release.yml >"$rescue_dir/switch_release.yml"
cat >"$rescue_dir/release.yml" <<'YAML'
- name: Make the record impossible to restore
  ansible.builtin.file:
    path: "{{ pranata_home }}"
    state: directory
    mode: "0500"
  when: pranata_release == pranata_target and lock_record | bool
- name: Fail the move to the target
  ansible.builtin.fail:
    msg: the target never gets healthy
  when: pranata_release == pranata_target
YAML
cat >"$rescue_dir/switch.yml" <<'YAML'
- name: Switch to a release that fails
  hosts: localhost
  connection: local
  gather_facts: false
  vars:
    pranata_running_release: 1.0.0
    pranata_target: 2.0.0
    pranata_switch_failed: the switch to 2.0.0 failed
  tasks:
    - name: Switch
      ansible.builtin.include_tasks: switch_release.yml
YAML
# switch_fails <lock the record: true|false> <record before, empty for none>
switch_fails() {
    chmod u+w "$rescue_dir/home"
    rm -f "$rescue_dir/home/.pranata-version"
    [ -z "$2" ] || echo "$2" >"$rescue_dir/home/.pranata-version"
    if ansible-playbook -i localhost, "$rescue_dir/switch.yml" -e "pranata_home=$rescue_dir/home" \
        -e "lock_record=$1" >"$work/switch.log" 2>&1; then
        cat "$work/switch.log" >&2
        echo "check-infra: a switch to a failing release succeeded" >&2
        exit 1
    fi
    chmod u+w "$rescue_dir/home"
    grep -qF "the switch to 2.0.0 failed" "$work/switch.log" ||
        { cat "$work/switch.log" >&2; echo "check-infra: the failed switch was not reported" >&2; exit 1; }
}
switch_fails false 0.9.0
[ "$(cat "$rescue_dir/home/.pranata-version")" = 0.9.0 ] ||
    { echo "check-infra: the failed switch did not put the record back" >&2; exit 1; }
if grep -qF "could not restore" "$work/switch.log"; then
    echo "check-infra: the failed switch says the record was not restored, yet it was" >&2
    exit 1
fi
for before in 0.9.0 ""; do
    switch_fails true "$before"
    grep -qF "could not restore .pranata-version after a failed switch" "$work/switch.log" ||
        { cat "$work/switch.log" >&2; echo "check-infra: the record could not be restored and the switch did not say so" >&2; exit 1; }
done
echo "  reports the failed switch, and says when the record could not be restored"

# Only in a container may the role go on when it cannot set the port sysctl. On
# a VPS that would leave Caddy unable to bind 80 and 443. The task runs as
# base.yml has it, against stand-in facts.
echo "check-infra: pranata_in_container"
python3 -I - >"$work/in-container.json" <<'PY'
import json

import yaml

with open("infra/roles/pranata/tasks/base.yml", encoding="utf-8") as tasks:
    [task] = [t for t in yaml.safe_load(tasks) if t["name"] == "Learn whether this host is a container"]
cases = [
    ("the test container", {"virtualization_role": "guest", "virtualization_type": "podman"}, True),
    ("a container", {"virtualization_role": "guest", "virtualization_type": "container"}, True),
    ("a VPS", {"virtualization_role": "guest", "virtualization_type": "kvm"}, False),
    ("a server that runs containers", {"virtualization_role": "host", "virtualization_type": "podman"}, False),
    ("no facts", {}, False),
]
steps = []
for name, facts, expected in cases:
    steps.append(task | {"vars": {"ansible_facts": facts}})
    steps.append(
        {
            "name": f"Check {name}",
            "ansible.builtin.assert": {
                "that": f"pranata_in_container | bool == {expected}",
                "fail_msg": f"pranata_in_container is not {expected} for {name}",
            },
        }
    )
print(json.dumps([{"hosts": "localhost", "connection": "local", "gather_facts": False, "tasks": steps}]))
PY
ansible-playbook -i localhost, "$work/in-container.json" >"$work/in-container.log" 2>&1 ||
    { cat "$work/in-container.log" >&2; echo "check-infra: pranata_in_container is wrong" >&2; exit 1; }
echo "  true in a container; false on a VPS, on a container host and without facts"

# ansible-core 2.24 stops putting facts in top-level variables (getent_passwd
# and the like), so the role must read what a task registers. ssh.yml needs a
# server; test/run.sh runs it with the same setting.
echo "check-infra: no injected facts"
cat >"$work/user-env.yml" <<'YAML'
- name: Run the user lookup of the role
  hosts: localhost
  connection: local
  gather_facts: false
  vars:
    pranata_user: root
  tasks:
    - name: Look up the user
      ansible.builtin.include_role:
        name: pranata
        tasks_from: user_env
        public: true
    - name: Check what it found
      ansible.builtin.assert:
        that: pranata_user_env.XDG_RUNTIME_DIR == '/run/user/0'
YAML
ANSIBLE_INJECT_FACT_VARS=False ansible-playbook -i localhost, "$work/user-env.yml" >"$work/user-env.log" 2>&1 ||
    { cat "$work/user-env.log" >&2; echo "check-infra: user_env.yml reads an injected fact" >&2; exit 1; }
echo "  user_env.yml works without them"

# The infra test reads the loaded firewall with this checker, so it must accept
# the rules that open no port however nft prints them, and give a verdict, not
# a crash, on the ones it cannot judge.
echo "check-infra: the ruleset checker"
# sample <policy> <expressions>: the role's rules, with that policy, plus one more rule
sample() {
    python3 -I -c '
import json, sys

chain = {"family": "inet", "table": "filter", "name": "input", "hook": "input", "policy": sys.argv[1]}


def rule(expr):
    return {"rule": {"family": "inet", "table": "filter", "chain": "input", "expr": expr}}


ports = {"left": {"payload": {"protocol": "tcp", "field": "dport"}}, "op": "==", "right": {"set": [22, 80, 443]}}
extra = json.loads(sys.argv[2])
print(json.dumps({"nftables": [{"chain": chain}, rule([{"match": ports}, {"accept": None}]), rule(extra)]}))
' "$@"
}
# ruleset <left> <op> <right>: the role's rules plus one accept rule with that match
ruleset() {
    sample drop "[{\"match\":{\"left\":$1,\"op\":\"$2\",\"right\":$3}},{\"accept\":null}]"
}
# expect_verdict <harmless|refused> <left> <op> <right>
expect_verdict() {
    local want="$1" got=harmless
    ruleset "${@:2}" | python3 -I infra/test/ruleset.py >"$work/ruleset.log" 2>&1 || got=refused
    if [ "$got" = refused ] && ! grep -q '^AssertionError: an accept rule that is not for a port' "$work/ruleset.log"; then
        got="no verdict"
    fi
    [ "$got" = "$want" ] ||
        { cat "$work/ruleset.log" >&2; echo "check-infra: the ruleset checker says $got for '${*:2}', want $want" >&2; exit 1; }
}
iif='{"meta":{"key":"iif"}}'
state='{"ct":{"key":"state"}}'
proto='{"meta":{"key":"l4proto"}}'
expect_verdict harmless "$iif" == '"lo"'
expect_verdict harmless "$state" in '["established","related"]'
expect_verdict harmless "$proto" == '"icmp"'
expect_verdict harmless "$iif" == '{"set":["lo"]}'
expect_verdict harmless "$state" in '{"set":["established","related"]}'
expect_verdict harmless "$proto" == '{"set":["icmp","ipv6-icmp"]}'
expect_verdict refused "$iif" == '{"set":["lo","eth0"]}'
expect_verdict refused "$state" in '{"set":["established","new"]}'
expect_verdict refused "$proto" == '{"set":["icmp","udp"]}'
expect_verdict refused "$proto" '!=' '{"set":["icmp"]}'
expect_verdict refused "$proto" == '{"set":[]}'
expect_verdict refused "$state" in '{"set":[{"elem":{"val":"established"}}]}'
expect_verdict refused "$state" in '{"range":["established","related"]}'
expect_verdict refused "$proto" == '{"map":{"key":"icmp"}}'
expect_verdict refused "$iif" == '"@interfaces"'
echo "  accepts sets of harmless members, refuses what it cannot judge"
# What the checker is there to catch, each refused for its own reason.
# expect_refusal <message> <policy> <expressions of one more rule>
expect_refusal() {
    if sample "$2" "$3" | python3 -I infra/test/ruleset.py >"$work/ruleset.log" 2>&1; then
        echo "check-infra: the ruleset checker passed policy $2 with the rule $3" >&2
        exit 1
    fi
    grep -qF "AssertionError: $1" "$work/ruleset.log" ||
        { cat "$work/ruleset.log" >&2; echo "check-infra: the ruleset checker refused '$3' (policy $2) without saying: $1" >&2; exit 1; }
}
port_8080='{"match":{"left":{"payload":{"protocol":"tcp","field":"dport"}},"op":"==","right":8080}}'
loopback="{\"match\":{\"left\":$iif,\"op\":\"==\",\"right\":\"lo\"}}"
expect_refusal "accepted tcp ports [22, 80, 443, 8080]" drop "[$port_8080,{\"accept\":null}]"
expect_refusal "an accept rule that is not for a port" drop '[{"accept":null}]'
expect_refusal "a rule leaves the input chain" drop '[{"jump":{"target":"other"}}]'
expect_refusal "want one input chain with policy drop" accept "[$loopback,{\"accept\":null}]"
echo "  refuses an extra port, an accept without a match, a jump and policy accept"

# The expectation the infra test compares restic's forget with. A count of 0
# switches its rule off, as restic 0.20 does: no monthly snapshot is kept, and
# the rule does not keep the oldest snapshot either.
echo "check-infra: the retention expectation"
snapshots='['
for day in 2026-01-15 2026-02-15 2026-03-15 2026-04-01 2026-04-02 2026-04-03; do
    snapshots+="{\"time\":\"${day}T12:00:00.000000001Z\"},"
done
snapshots="${snapshots%,}]"
# expect_kept <daily> <weekly> <monthly> <days kept, oldest first>
expect_kept() {
    local got
    got="$(printf '%s' "$snapshots" | python3 -I infra/test/retention.py --daily "$1" --weekly "$2" --monthly "$3" |
        cut -c1-10 | paste -sd ' ')"
    [ "$got" = "$4" ] ||
        { echo "check-infra: retention.py keeps '$got' for $1 daily, $2 weekly, $3 monthly, want '$4'" >&2; exit 1; }
}
expect_kept 2 1 0 "2026-04-02 2026-04-03"
# Alone, so no other rule can hide a snapshot the monthly one keeps. (restic
# refuses a policy of zeros and removes nothing.)
expect_kept 0 0 0 ""
expect_kept 2 1 2 "2026-03-15 2026-04-02 2026-04-03"
# More months asked than there are: the oldest snapshot is kept as well.
expect_kept 2 1 5 "2026-01-15 2026-02-15 2026-03-15 2026-04-02 2026-04-03"
echo "  0 monthly keeps no monthly snapshot"

vars='{"pranata_domain":"localhost","pranata_version":"0.0.0","pranata_release":"0.0.0","pranata_tls":"internal","pranata_db_owner_password":"owner","pranata_db_app_password":"app","pranata_purge_token":"token","pranata_media_dir":"/home/pranata/media"}'
# render <template> <dest> [extra vars as JSON]
render() {
    local extra="${3:-}"
    [ -n "$extra" ] || extra='{}'
    ansible localhost -c local -i localhost, -m ansible.builtin.template \
        -a "src=$root/infra/roles/pranata/templates/$1 dest=$2" \
        -e "@$root/infra/roles/pranata/defaults/main.yml" -e "$vars" -e "$extra" >"$work/render.log" || { cat "$work/render.log" >&2; exit 1; }
}

# A rollback must find the env files the previous release needs (D-50): a
# release before the split still migrates in `serve`, so its api.env keeps the
# owner role's URL; from the split on, only migrate.env has it.
echo "check-infra: api.env per release"
split="$(default_of pranata_split_migrate_since)"
render api.env.j2 "$work/api-0.5.0.env" '{"pranata_release":"0.5.0"}'
render api.env.j2 "$work/api-$split.env" "{\"pranata_release\":\"$split\"}"
grep -q '^PRANATA_MIGRATION_DATABASE_URL=' "$work/api-0.5.0.env" ||
    { echo "check-infra: api.env for 0.5.0 lacks PRANATA_MIGRATION_DATABASE_URL; rolling back to it would break" >&2; exit 1; }
if grep -q 'PRANATA_MIGRATION_DATABASE_URL' "$work/api-$split.env"; then
    echo "check-infra: api.env for $split still holds PRANATA_MIGRATION_DATABASE_URL" >&2
    exit 1
fi
# The migrate unit of a release before the split runs its `migrate`, which
# still reads the whole server configuration.
render pranata-migrate.container "$work/migrate-0.5.0.container" '{"pranata_release":"0.5.0"}'
render pranata-migrate.container "$work/migrate-$split.container" "{\"pranata_release\":\"$split\"}"
grep -qx 'EnvironmentFile=%h/.config/pranata/api.env' "$work/migrate-0.5.0.container" ||
    { echo "check-infra: the migrate unit for 0.5.0 must read api.env" >&2; exit 1; }
grep -qx 'EnvironmentFile=%h/.config/pranata/migrate.env' "$work/migrate-$split.container" ||
    { echo "check-infra: the migrate unit for $split must read migrate.env" >&2; exit 1; }
render migrate.env.j2 "$work/migrate.env"
[ "$(cut -d= -f1 "$work/migrate.env")" = "PRANATA_MIGRATION_DATABASE_URL" ] ||
    { echo "check-infra: migrate.env must hold PRANATA_MIGRATION_DATABASE_URL and nothing else" >&2; exit 1; }
echo "  0.5.0 keeps the owner URL in api.env; $split has it only in migrate.env"

# Only a server with an encrypted home may hold residents, and real ones only
# in Indonesia (D-65, D-66). Each case is written as an inventory's YAML, not
# JSON: YAML reads an unquoted off as false.
echo "check-infra: the resident data switch"
resident="$work/resident"
mkdir -p "$resident"
cat >"$resident/play.yml" <<'YAML'
- name: Run the resident data checks of the role
  hosts: localhost
  connection: local
  gather_facts: false
  tasks:
    - name: Check the resident data switch
      ansible.builtin.include_role:
        name: pranata
        tasks_from: resident_data
YAML
# resident_data <value, - for unset> <encrypted home> <server country> <backup country>
# [more YAML]: runs the checks, with those variables in $resident/vars.yml
resident_data() {
    {
        [ "$1" = - ] || echo "pranata_resident_data: $1"
        echo "pranata_encrypted_home: $2"
        echo "pranata_server_country: '$3'"
        echo "pranata_backup_country: '$4'"
        [ -z "${5:-}" ] || echo "$5"
    } >"$resident/vars.yml"
    ansible-playbook -i localhost, "$resident/play.yml" -e "@$resident/vars.yml" >"$resident/checks.log" 2>&1
}
# resident_failed <what is wrong>
resident_failed() {
    cat "$resident/checks.log" "$resident/vars.yml" >&2
    echo "check-infra: the resident data switch $1" >&2
    exit 1
}
# expect_resident_mode <mode> <resident_data's arguments>
expect_resident_mode() {
    resident_data "${@:2}" || resident_failed "refuses '${*:2}'"
    render api.env.j2 "$resident/api.env" "@$resident/vars.yml"
    grep -qx "PRANATA_RESIDENT_DATA=$1" "$resident/api.env" ||
        resident_failed "does not put $1 into api.env for '${*:2}'"
}
# expect_resident_refusal <message> <resident_data's arguments>
expect_resident_refusal() {
    if resident_data "${@:2}"; then resident_failed "accepts '${*:2}'"; fi
    grep -F "fatal: [localhost]: FAILED!" "$resident/checks.log" | grep -qF "$1" ||
        resident_failed "does not say about '${*:2}': $1"
}
expect_resident_mode off off false "" ""
expect_resident_mode off '"off"' false "" ""
expect_resident_mode off false false "" ""
expect_resident_mode off - false "" ""
expect_resident_mode demo demo true "" ""
expect_resident_refusal "needs pranata_encrypted_home: true" demo false "" ""
expect_resident_mode real real true ID id
expect_resident_refusal "must be in Indonesia" real true ID SG
expect_resident_refusal "must be in Indonesia" real true SG ID
expect_resident_refusal "must be in Indonesia" real true "" ""
expect_resident_refusal "needs pranata_encrypted_home: true" real false ID ID
expect_resident_refusal "use off, demo or real" nyala true ID ID
# The derived value, set by hand, is checked too.
expect_resident_refusal "use off, demo or real" off true ID ID "pranata_resident_mode: Real"
# With more than one thing wrong, the value is named first, then the home.
expect_resident_refusal "use off, demo or real" nyala false SG SG
expect_resident_refusal "needs pranata_encrypted_home: true" real false SG SG
echo "  takes off, demo and real, only an encrypted home for residents, and only Indonesia for real ones"

# The file of an encrypted home takes most of / from the first day on. The
# alarm must not ring for it, and must ring when the home inside fills up (D-64).
echo "check-infra: the disk check"
disks="$work/disks"
mkdir -p "$disks/bin"
render disk-check.sh.j2 "$disks/disk-check.sh" "{\"pranata_encrypted_home_file\":\"$disks/home.luks\"}"
cat >"$disks/bin/df" <<'SH'
#!/bin/sh
# df --output=target,used,avail <path>, in GiB: 34 used and 6 free on /. The
# home is a mount of its own when HOME_DISK says "<used> <available>".
for path; do :; done
set -- / 34 6
[ "$path" = / ] || [ -z "$HOME_DISK" ] || set -- "$path" $HOME_DISK
echo "Mounted on Used Avail"
echo "$1 $(($2 << 30)) $(($3 << 30))"
SH
chmod +x "$disks/bin/df"
# Which file system a path lies on: the same for all, unless VOLUME_DEVICE says
# that the volume's file is on another one than /.
cat >"$disks/bin/stat" <<'SH'
#!/bin/sh
case "$*" in
    "--format=%d /") echo 1 ;;
    "--format=%d "*) echo "${VOLUME_DEVICE:-1}" ;;
    *) exec /usr/bin/stat "$@" ;;
esac
SH
chmod +x "$disks/bin/stat"
# expect_disk_check <exit status> <home disk, empty for none> <output line>...
expect_disk_check() {
    local status=0
    HOME_DISK="$2" PATH="$disks/bin:$PATH" bash "$disks/disk-check.sh" >"$disks/log" 2>&1 || status=$?
    [ "$status $(cat "$disks/log")" = "$1 $(printf 'pranata-disk-check: %s\n' "${@:3}")" ] ||
        { cat "$disks/log" >&2; echo "check-infra: the disk check ended with $status; want $1 and: ${*:3}" >&2; exit 1; }
}
expect_disk_check 1 "" "/ is 85 % full (limit 80 %)"
truncate -s 30G "$disks/home.luks"
expect_disk_check 0 "3 27" "/ is 40 % full" "/home/pranata is 10 % full"
expect_disk_check 1 "17 3" "/ is 40 % full" "/home/pranata is 85 % full (limit 80 %)"
# With /var on a partition of its own, the file takes nothing from /.
VOLUME_DEVICE=2 expect_disk_check 1 "3 27" "/ is 85 % full (limit 80 %)" "/home/pranata is 10 % full"
echo "  leaves the volume's file out where it lies on /, and names the home when that is full"

# A restic that was interrupted, by a power cut or a restore that was cut off,
# leaves its lock in the repository, and every later forget would fail on it.
echo "check-infra: the backup"
backing="$work/backing"
mkdir -p "$backing/bin" "$backing/home"
render backup.sh.j2 "$backing/backup.sh"
cat >"$backing/bin/stand-in" <<'SH'
#!/bin/sh
echo "${0##*/} $*" >>"$CALLS"
case "${0##*/} $*" in
    "podman exec "*) echo dump ;;
esac
SH
chmod +x "$backing/bin/stand-in"
for program in podman restic curl; do
    ln -s stand-in "$backing/bin/$program"
done
CALLS="$backing/calls" HOME="$backing/home" PATH="$backing/bin:$PATH" bash "$backing/backup.sh" >"$backing/log" 2>&1 ||
    { cat "$backing/log" >&2; echo "check-infra: backup.sh failed" >&2; exit 1; }
# Without --remove-all: a lock of a restic that still runs stays.
restic_calls="$(sed -nE 's/^(podman unshare )?restic (unlock$|unlock .*|backup|forget) ?.*/\2/p' "$backing/calls" | paste -sd ' ')"
[ "$restic_calls" = "unlock backup forget" ] ||
    { cat "$backing/calls" >&2; echo "check-infra: backup.sh ran restic '$restic_calls', want 'unlock backup forget'" >&2; exit 1; }
echo "  removes a stale lock before it backs up"

# After a reboot this script is what stands between a village and its data, and
# whoever runs it may have only a phone, so it must say what is wrong (D-64). The
# stand-ins keep a server as files: `open` is there while the volume is, and
# `started` while the user's manager is, `fstab` and `mounted` say what is
# mounted on the home, and a `no-...` takes something away. The home shows what
# is on the volume once that is mounted.
echo "check-infra: pranata-unlock"
unlocking="$work/unlocking"
mkdir -p "$unlocking/bin"
touch "$unlocking/home.luks"
cat >"$unlocking/bin/stand-in" <<'SH'
#!/bin/sh
has() { [ -e "$SERVER/$1" ]; }
# lacks <what> <exit status> <message>: ends like a program that misses it.
lacks() { ! has "no-$1" || { echo "$3" >&2; exit "$2"; }; }
call="${0##*/} $*"
echo "$call" >>"$SERVER/calls"
case "$call" in
    "id -u") if has no-root; then echo 1000; else echo 0; fi ;;
    "id -u pranata") lacks user 1 "id: 'pranata': no such user"; echo 1001 ;;
    "cryptsetup status pranata-home") has open || exit 4 ;;
    # As the real one, it takes all of stdin for the key, a line's end too.
    "cryptsetup open --type luks2 --key-file - "*" pranata-home")
        cat >"$SERVER/key"
        lacks volume 1 "Device is not a valid LUKS device."
        [ -s "$SERVER/key" ] || { echo "Nothing to read on input." >&2; exit 1; }
        cmp -s "$SERVER/key" "$SERVER/../passphrase" || { echo "No key available with this passphrase." >&2; exit 2; }
        touch "$SERVER/open" ;;
    "mountpoint --quiet "*) has mounted || exit 32 ;;
    "e2fsck -p /dev/mapper/pranata-home")
        ! has repairs || exit 1
        ! has damaged || { echo "pranata-home: UNEXPECTED INCONSISTENCY" >&2; exit 4; } ;;
    "mount "*)
        lacks file-system 32 "mount: wrong fs type, bad option, bad superblock on /dev/mapper/pranata-home."
        echo /dev/mapper/pranata-home >"$SERVER/mounted"
        [ ! -d "$SERVER/volume" ] || cp -R "$SERVER/volume/." "$SERVER/home" ;;
    "systemctl is-active --quiet user@1001.service") has started || exit 3 ;;
    "systemctl start user@1001.service") lacks manager 1 "Job for user@1001.service failed."; touch "$SERVER/started" ;;
    "findmnt --fstab --types swap "*) cat "$SERVER/fstab-swap" 2>/dev/null ;;
    "findmnt --fstab "*) cat "$SERVER/fstab" 2>/dev/null ;;
    "findmnt "*) cat "$SERVER/mounted" 2>/dev/null ;;
    "swapon "*) ! has swap || cat "$SERVER/swap" ;;
    "curl "*/api/healthz) lacks answer 7 "curl: (7) Failed to connect"; echo '{"status":"ok","version":"1.0.0"}' ;;
    "curl "*) echo 200 ;;
    *) echo "stand-in: nothing for $call" >&2; exit 99 ;;
esac
SH
chmod +x "$unlocking/bin/stand-in"
for program in id cryptsetup mountpoint mount e2fsck systemctl findmnt swapon curl; do
    ln -s stand-in "$unlocking/bin/$program"
done
# Spaces side by side, a backslash and signs that a shell would expand.
# shellcheck disable=SC2016
passphrase='kuda  hujan\pasar * $HOME'
printf %s "$passphrase" >"$unlocking/passphrase"
render pranata-unlock.sh.j2 "$unlocking/pranata-unlock" "{\"pranata_unlock_place\":\"$unlocking/home.luks\"}"
render pranata-unlock.sh.j2 "$unlocking/pranata-unlock-no-file" "{\"pranata_unlock_place\":\"$unlocking/gone.luks\"}"
render pranata-unlock.sh.j2 "$unlocking/pranata-unlock-no-disk" '{"pranata_unlock_place":"/dev/disk/by-uuid/no-such-volume"}'
chmod +x "$unlocking/pranata-unlock"*
# unlock_steps <server>: what was done to it, without the calls that only read.
unlock_steps() {
    sed -nE 's/^cryptsetup open .*/open/p; s/^(e2fsck|mount|systemctl start) .*/\1/p' "$unlocking/$1/calls" 2>/dev/null | paste -sd ' '
}
# expect_unlock <exit status> <steps> <message> <what the server has> <stdin> [script]
expect_unlock() {
    local status=0 file
    rm -rf "$unlocking/server"
    mkdir "$unlocking/server"
    [ "$4" = no-fstab ] || echo /dev/mapper/pranata-home >"$unlocking/server/fstab"
    for file in $4; do touch "$unlocking/server/$file"; done
    printf %s "$5" >"$unlocking/stdin"
    SERVER="$unlocking/server" PATH="$unlocking/bin:$PATH" bash "$unlocking/${6:-pranata-unlock}" \
        <"$unlocking/stdin" >"$unlocking/log" 2>&1 || status=$?
    cat "$unlocking/log" "$unlocking/server/calls" >>"$unlocking/shown"
    if [ "$status" != "$1" ] || [ "$(unlock_steps server)" != "$2" ] || ! grep -qF -- "pranata-unlock: $3" "$unlocking/log"; then
        cat "$unlocking/log" >&2
        echo "check-infra: pranata-unlock on a server with '$4' ended with $status after '$(unlock_steps server)'; want $1 after '$2', and: $3" >&2
        exit 1
    fi
}
opened="the encrypted home is open and Pranata is starting"
wrong="that passphrase does not open the encrypted home"
# The end of the line is not part of the passphrase, also not that of Windows, and
# neither is the blank that a phone's keyboard adds after a word.
for typed in "$passphrase" "$passphrase"$'\n' "$passphrase"$'\r\n' "$passphrase "$'\n' $' \t'"$passphrase"$' \t \r\n'; do
    expect_unlock 0 "open e2fsck mount systemctl start" "$opened" "" "$typed"
done
expect_unlock 2 "open" "$wrong" "" $'bukan kata sandi yang benar\n'
expect_unlock 2 "open" "$wrong" "" $'kuda hujan\\pasar * $HOME\n'
for typed in "" $'\n' $' \r\n'; do
    expect_unlock 2 "" "no passphrase was given" "" "$typed"
done
# Nobody has to give a passphrase for an open volume.
expect_unlock 0 "" "the encrypted home was open already" "open e2fsck mounted started" ""
expect_unlock 0 "systemctl start" "$opened" "open e2fsck mounted" ""
expect_unlock 0 "e2fsck mount systemctl start" "$opened" "open" ""
expect_unlock 1 "open" "could not open $unlocking/home.luks" "no-volume" "$passphrase"
grep -qF "Device is not a valid LUKS device." "$unlocking/log" ||
    { echo "check-infra: pranata-unlock hides why cryptsetup failed" >&2; exit 1; }
expect_unlock 1 "" "$unlocking/gone.luks, which holds the encrypted home, is not there. Look for it with: sudo ls -l $unlocking" \
    "" "$passphrase" pranata-unlock-no-file
no_disk="the disk with the encrypted home, /dev/disk/by-uuid/no-such-volume, is not attached"
expect_unlock 1 "" "$no_disk" "" "$passphrase" pranata-unlock-no-disk
# mount ends with 32, which must not pass for one of the script's own.
broken="the volume is open, but its file system could not be mounted. Check it with: sudo e2fsck -f /dev/mapper/pranata-home"
expect_unlock 1 "open e2fsck mount" "$broken" "no-file-system" "$passphrase"
expect_unlock 1 "e2fsck mount" "$broken" "open no-file-system" ""
grep -qF "wrong fs type" "$unlocking/log" ||
    { echo "check-infra: pranata-unlock hides why mount failed" >&2; exit 1; }
expect_unlock 1 "open e2fsck mount systemctl start" "the encrypted home is open, but Pranata did not start" "no-manager" "$passphrase"
# The role adds the home to fstab after it has made the volume, and the user after
# that. Checking the file system would lead whoever stopped there nowhere.
for lacking in no-fstab no-user; do
    expect_unlock 1 "" "provisioning never finished on this server, so there is nothing to unlock yet: run just provision" "$lacking" "$passphrase"
done
expect_unlock 1 "" "run it with sudo" "no-root" "$passphrase"
# The file system is checked before it is mounted: what e2fsck could repair by
# itself is fine, anything else needs somebody.
expect_unlock 0 "open e2fsck mount systemctl start" "$opened" "repairs" "$passphrase"
expect_unlock 1 "open e2fsck" "$broken" "damaged" "$passphrase"
grep -qF "UNEXPECTED INCONSISTENCY" "$unlocking/log" ||
    { echo "check-infra: pranata-unlock hides what e2fsck found" >&2; exit 1; }
# Swap on a disk is worth a warning, not a locked server: the last line and the
# exit status stay.
# unlock_warns <what the server has>
unlock_warns() {
    local file status=0
    rm -rf "$unlocking/server"
    mkdir "$unlocking/server"
    echo /dev/mapper/pranata-home >"$unlocking/server/fstab"
    for file in $1; do touch "$unlocking/server/$file"; done
    printf '/dev/zram0\n/swapfile\n' >"$unlocking/server/swap"
    printf %s "$passphrase" | SERVER="$unlocking/server" PATH="$unlocking/bin:$PATH" \
        bash "$unlocking/pranata-unlock" >"$unlocking/out" 2>"$unlocking/log" || status=$?
    [ "$status" = 0 ] && grep -qF "pranata-unlock: warning: swap on a disk is in use (/swapfile)" "$unlocking/log" &&
        grep -qF "swapoff" "$unlocking/log" && grep -qF "/etc/fstab" "$unlocking/log"
}
for has in "" "open mounted started"; do
    unlock_warns "$has" ||
        { cat "$unlocking/log" >&2; echo "check-infra: pranata-unlock does not warn of swap on a disk" >&2; exit 1; }
done
[ "$(tail -n 1 "$unlocking/out")" = "pranata-unlock: the encrypted home was open already" ] ||
    { cat "$unlocking/out" >&2; echo "check-infra: the warning changed the last line of pranata-unlock" >&2; exit 1; }
# expect_no_passphrase <file>...: not whole, because a log can write the
# backslash in another way.
expect_no_passphrase() {
    if grep -nF -e "kuda  hujan" -e "bukan kata sandi" "$@" >&2; then
        echo "check-infra: the lines above show a passphrase" >&2
        exit 1
    fi
}
expect_no_passphrase "$unlocking/shown"
echo "  takes the passphrase without the line's end, and says which of its steps failed"

# A locked server looks like one that was never provisioned: its home is empty.
# So deploy, rollback and create-admin ask first whether it is locked, and they
# ask the server, because an inventory can be wrong. Every server below is one
# state, with what its operator has in the inventory. The playbooks are the real
# ones, but for the stand-ins.
echo "check-infra: a locked server"
cat >"$unlocking/inventory.yml" <<YAML
all:
  vars:
    ansible_connection: local
    # The playbooks become root, which the stand-ins do not need.
    ansible_become: false
    script: $unlocking/pranata-unlock
    pranata_home: "$unlocking/{{ inventory_hostname }}/home"
    # A user that every machine has.
    pranata_user: root
    pranata_domain: localhost
    # Not what runs there, so waiting for it would fail.
    pranata_version: 2.0.0
    pranata_health_timeout: 1
    pranata_db_owner_password: owner
    pranata_db_app_password: app
    pranata_purge_token: token
    pranata_encrypted_home_file: $unlocking/home.luks
    pranata_encrypted_home_passphrase: '$passphrase'
  hosts:
YAML
units() {
    mkdir -p "$1/.config/containers/systemd"
    echo "Image=localhost/pranata-api:1.0.0" >"$1/.config/containers/systemd/pranata-api.container"
    touch "$1/.config/containers/systemd/pranata-db.network"
}
# server <name> <what it has> [its inventory]
server() {
    local dir="$unlocking/$1" what
    mkdir -p "$dir/home"
    for what in $2; do
        case "$what" in
            in-home) units "$dir/home" ;;
            on-volume) units "$dir/volume" ;;
            fstab | mounted) echo /dev/mapper/pranata-home >"$dir/$what" ;;
            own-disk) echo /dev/vdb1 | tee "$dir/fstab" >"$dir/mounted" ;;
            swap) echo /swapfile >"$dir/swap" ;;
            *) touch "$dir/$what" ;;
        esac
    done
    echo "    $1: { ${3:-} }" >>"$unlocking/inventory.yml"
}
encrypted="pranata_encrypted_home: true"
server ordinary "in-home"
server ordinary-own-disk "in-home own-disk"
server open "in-home fstab open mounted started" "$encrypted"
server open-old-inventory "in-home fstab open mounted started"
# Somebody deleted the line of the home from fstab while the server was open.
server open-without-fstab "in-home open mounted started" "$encrypted"
server open-without-fstab-old-inventory "in-home open mounted started"
server locked-with-swap "on-volume fstab swap" "$encrypted"
server locked "on-volume fstab" "$encrypted"
server locked-old-inventory "on-volume fstab"
server locked-and-incomplete "on-volume fstab" "$encrypted, pranata_domain: ''"
server locked-disk-gone "on-volume fstab" "$encrypted, script: $unlocking/pranata-unlock-no-disk"
server not-encrypted "in-home" "$encrypted, pranata_encrypted_home_file: $unlocking/gone.luks"
server not-encrypted-second-disk "in-home" "$encrypted, pranata_encrypted_home_device: $unlocking/home.luks"
server not-encrypted-own-disk "in-home own-disk" "$encrypted"
server never-provisioned "" "$encrypted, pranata_encrypted_home_file: $unlocking/gone.luks"
server provision-stopped "" "$encrypted"
# What only unlocking can meet.
server wrong-passphrase "on-volume fstab" "$encrypted, pranata_encrypted_home_passphrase: bukan kata sandi yang benar"
server forgotten-vault "on-volume fstab" "$encrypted, pranata_encrypted_home_passphrase: '{{ vault_passphrase }}'"
server broken-file-system "on-volume fstab no-file-system" "$encrypted"
server no-script "on-volume fstab" "$encrypted, script: $unlocking/no-such-script"
server empty-volume "fstab" "$encrypted"
server slow "on-volume fstab no-answer" "$encrypted"
python3 -I - "$unlocking" <<'PY'
import json
import sys

import yaml

for name in ("deploy", "rollback", "create-admin", "unlock", "provision"):
    with open(f"infra/{name}.yml", encoding="utf-8") as file:
        [play] = yaml.safe_load(file)
    play["environment"] = {
        "PATH": sys.argv[1] + "/bin:{{ lookup('env', 'PATH') }}",
        "SERVER": sys.argv[1] + "/{{ inventory_hostname }}",
    }
    with open(f"{sys.argv[1]}/{name}.yml", "w", encoding="utf-8") as file:
        file.write(json.dumps([play]).replace("/usr/local/sbin/pranata-unlock", "{{ script }}"))
PY
# run_playbook <name> [options...]: each server ends in its own way, so the log
# is judged, not the exit status.
run_playbook() {
    ansible-playbook -i "$unlocking/inventory.yml" --forks 20 "$unlocking/$1.yml" "${@:2}" >"$unlocking/$1.log" 2>&1 || true
}
# playbook_failed <name of the log> <what is wrong>
playbook_failed() {
    cat "$unlocking/$1.log" >&2
    echo "check-infra: ${1%-verbose}.yml $2" >&2
    exit 1
}
# expect_failed <playbook> <server> <message>
expect_failed() {
    local failure
    failure="$(grep -F "fatal: [$2]: FAILED!" "$unlocking/$1.log")" || playbook_failed "$1" "accepts $2"
    grep -qF -- "$3" <<<"$failure" || playbook_failed "$1" "does not say about $2: $3"
}
# expect_refused <playbook> <server> <message>: says so and has changed nothing.
expect_refused() {
    expect_failed "$@"
    grep -Eq "^$2 +: ok=[0-9]+ +changed=0 +unreachable=0 +failed=1 " "$unlocking/$1.log" ||
        playbook_failed "$1" "changed something on $2 before it refused it"
}
for playbook in deploy rollback; do
    ANSIBLE_GATHERING=explicit run_playbook "$playbook" --limit locked
    expect_refused "$playbook" locked "locked is locked: run just unlock locked first"
done
# Without a user name, so what passes the shared checks ends at its own first one.
run_playbook create-admin
for server in ordinary ordinary-own-disk open open-old-inventory open-without-fstab; do
    expect_refused create-admin "$server" "pranata_admin_username must be"
done
for server in locked locked-old-inventory locked-and-incomplete locked-disk-gone; do
    expect_refused create-admin "$server" "$server is locked: run just unlock $server first"
done
for server in not-encrypted not-encrypted-second-disk not-encrypted-own-disk; do
    expect_refused create-admin "$server" "$server was provisioned without an encrypted home"
    expect_refused create-admin "$server" "Encrypt an Installation that already runs"
done
for server in never-provisioned provision-stopped; do
    expect_refused create-admin "$server" "$server has no pranata-api unit; run just provision first"
done
echo "  is called locked by deploy, rollback and create-admin, before anything else and whatever the inventory says"

# provision.yml would otherwise stop only at "Wait for the user's bus", on a
# server that its inventory, an old copy, does not know to be locked. Only the
# tasks tagged always run here: the others would set up this machine.
ANSIBLE_GATHERING=explicit run_playbook provision --tags always \
    --limit locked-old-inventory,ordinary,open-old-inventory,open-without-fstab-old-inventory \
    -e pranata_db_superuser_password=superuser -e pranata_restic_password=restic \
    -e pranata_restic_repository=/restic
expect_refused provision locked-old-inventory "locked-old-inventory is locked: run just unlock locked-old-inventory first"
grep -Eq '^ordinary +: ok=[1-9][0-9]* +changed=0 +unreachable=0 +failed=0 ' "$unlocking/provision.log" ||
    playbook_failed provision "refuses an ordinary Installation"
# The role does not take encryption away. A green run would let the operator
# throw the passphrase away, and nobody could open the server after a reboot.
# A locked server, above, is named as locked first.
for server in open-old-inventory open-without-fstab-old-inventory; do
    expect_refused provision "$server" "$server has an encrypted home, but pranata_encrypted_home is not true for it in your inventory"
    expect_refused provision "$server" "after the next reboot nobody can open this server without it"
done
# Before the first part that changes anything, whatever the tags.
listing="$(tasks_with --tags ssh)" || { cat "$work/list-tasks.log" >&2; exit 1; }
for refusal in "Refuse a locked server" "Refuse resident data without an encrypted home"; do
    awk -v refusal="pranata : $refusal" -F '\t' '
        { sub(/^ +/, "", $1) }
        $1 == refusal { found = 1 }
        $1 ~ /^pranata : (Install|Create|Turn off)/ { exit }
        END { exit !found }' <<<"$listing" ||
        { echo "check-infra: provision.yml does not run '$refusal' before it changes the server" >&2; exit 1; }
done
echo "  is called locked by provision too, which refuses an open one whose inventory does not know it is encrypted"

# A deploy renders api.env, so it refuses what provisioning refuses; a locked
# server is named first. One host a run: a deploy stops at the first that fails.
ANSIBLE_GATHERING=explicit run_playbook deploy --limit ordinary -e pranata_resident_data=demo
expect_refused deploy ordinary "needs pranata_encrypted_home: true"
ANSIBLE_GATHERING=explicit run_playbook deploy --limit locked-old-inventory -e pranata_resident_data=demo
expect_refused deploy locked-old-inventory "locked-old-inventory is locked: run just unlock locked-old-inventory first"
echo "  and a deploy refuses resident data where provisioning would"

# Without a domain, a deploy that gets past the checks of the server stops at
# that, before it changes anything.
ANSIBLE_GATHERING=explicit run_playbook deploy --limit open-without-fstab -e pranata_domain=
grep -qF "Set pranata_domain in your inventory" "$unlocking/deploy.log" ||
    playbook_failed deploy "takes an open server without its fstab line for one without an encrypted home"

# A server can get swap after it was provisioned, and keep it for the next boot.
# deploy_with_swap <mode> <what the server swaps to>
deploy_with_swap() {
    echo "$2" >"$unlocking/open/swap"
    : >"$unlocking/open/calls"
    ANSIBLE_GATHERING=explicit run_playbook deploy --limit open -e "pranata_resident_data=$1" -e pranata_domain=
    rm "$unlocking/open/swap"
}
# The domain is asked for in a loop, whose failures Ansible words differently.
expect_past_swap() {
    grep -qF "Set pranata_domain in your inventory" "$unlocking/deploy.log" ||
        playbook_failed deploy "does not get past the swap"
}
deploy_with_swap demo /swapfile
expect_refused deploy open "open swaps to a disk (in use now: /swapfile)"
echo /swapfile >"$unlocking/open/fstab-swap"
ANSIBLE_GATHERING=explicit run_playbook deploy --limit open -e pranata_resident_data=demo -e pranata_domain=
rm "$unlocking/open/fstab-swap"
expect_refused deploy open "open swaps to a disk (in /etc/fstab: /swapfile)"
deploy_with_swap demo /dev/zram0
expect_past_swap
grep -q '^swapon ' "$unlocking/open/calls" || playbook_failed deploy "does not ask for swap before it writes demo"
deploy_with_swap off /swapfile
expect_past_swap
if grep -q '^swapon ' "$unlocking/open/calls"; then playbook_failed deploy "asks for swap although no residents are stored"; fi
echo "  and swap on a disk where it would let residents in"

run_playbook unlock
# expect_unlocked <server> <report> <steps> <changed>
expect_unlocked() {
    grep -qF "\"msg\": \"$2\"" "$unlocking/unlock.log" || playbook_failed unlock "does not say: $2"
    [ "$(unlock_steps "$1")" = "$3" ] || playbook_failed unlock "did '$(unlock_steps "$1")' to $1, want '$3'"
    grep -Eq "^$1 +: ok=[1-9][0-9]* +changed=$4 +unreachable=0 +failed=0 " "$unlocking/unlock.log" ||
        playbook_failed unlock "did not end well on $1, or did not count $4 changes"
}
expect_unlocked locked "Unlocked locked; Pranata 1.0.0 answers." "open e2fsck mount systemctl start" 1
expect_unlocked locked-with-swap "Unlocked locked-with-swap; Pranata 1.0.0 answers." "open e2fsck mount systemctl start" 1
grep -qF "pranata-unlock: warning: swap on a disk is in use (/swapfile)" "$unlocking/unlock.log" ||
    playbook_failed unlock "does not show the warning of pranata-unlock about swap"
expect_unlocked open "open was open already; Pranata 1.0.0 answers." "" 0
# `just unlock all` meets ordinary servers too, which are no failures.
grep -qF '"msg": "ordinary has no encrypted home, so nothing is locked: after a reboot its site comes back by itself."' "$unlocking/unlock.log" ||
    playbook_failed unlock "does not say that nothing is locked on ordinary"
grep -Eq '^ordinary +: ok=[1-9][0-9]* +changed=0 +unreachable=0 +failed=0 ' "$unlocking/unlock.log" ||
    playbook_failed unlock "fails or changes something on an ordinary server"
expect_refused unlock locked-old-inventory "locked-old-inventory has an encrypted home, but pranata_encrypted_home is not true for it in your inventory"
expect_refused unlock locked-disk-gone "$no_disk"
for server in not-encrypted not-encrypted-second-disk not-encrypted-own-disk; do
    expect_refused unlock "$server" "$server was provisioned without an encrypted home"
done
for server in never-provisioned provision-stopped; do
    expect_refused unlock "$server" "$server has no encrypted home yet: run just provision $server"
done
expect_refused unlock wrong-passphrase "The passphrase in the inventory does not open the encrypted home on wrong-passphrase"
expect_refused unlock forgotten-vault "Set pranata_encrypted_home_passphrase in your inventory"
expect_refused unlock no-script "run just provision no-script"
for server in ordinary locked-old-inventory locked-disk-gone forgotten-vault never-provisioned provision-stopped; do
    [ -z "$(unlock_steps "$server")" ] || playbook_failed unlock "did '$(unlock_steps "$server")' to $server"
done
# These three are open now.
expect_failed unlock broken-file-system "$broken"
expect_failed unlock empty-volume "run just provision empty-volume"
expect_failed unlock slow "The encrypted home of slow is open, but Pranata does not answer yet"
# Like this Ansible shows all that it gives a module, and the file on the server
# that it puts that into. The step with the passphrase must do neither, also when
# it fails.
ANSIBLE_INJECT_INVOCATION=True ansible-playbook -vvv -i "$unlocking/inventory.yml" --limit open,wrong-passphrase \
    "$unlocking/unlock.yml" >"$unlocking/unlock-verbose.log" 2>&1 || true
opening="$(sed -n '/^TASK \[Open the encrypted home/,/^TASK \[Report why/p' "$unlocking/unlock-verbose.log")"
for server in open wrong-passphrase; do
    grep -q "^<$server> EXEC .*python" <<<"$opening" ||
        playbook_failed unlock-verbose "does not show how it opens $server, so the next checks prove nothing"
done
for shown in '"module_args"' ' PUT .*AnsiballZ_stat'; do
    grep -q "$shown" "$unlocking/unlock-verbose.log" ||
        playbook_failed unlock-verbose "shows no $shown, so the next checks prove nothing"
done
if grep ' PUT ' <<<"$opening" >&2; then
    playbook_failed unlock-verbose "puts the passphrase into a file on the server"
fi
expect_no_passphrase "$unlocking/"*.log "$unlocking/"*/calls
echo "  is opened by just unlock, which waits for the release that runs there and says what stands in the way"

echo "check-infra: Caddyfile routes match infra/dev/Caddyfile"
render Caddyfile.j2 "$work/Caddyfile"
# Compare from the `encode` line: the global options and site address differ on purpose.
if ! diff <(sed -n '/encode zstd gzip/,$p' infra/dev/Caddyfile) <(sed -n '/encode zstd gzip/,$p' "$work/Caddyfile"); then
    echo "check-infra: Caddyfile.j2 routes differ from infra/dev/Caddyfile" >&2
    exit 1
fi
# The server options too: e2e runs the dev Caddyfile, so it must time out alike.
servers_block() { sed -n '/^\tservers {$/,/^\t}$/p' "$1"; }
if ! diff <(servers_block infra/dev/Caddyfile) <(servers_block "$work/Caddyfile"); then
    echo "check-infra: Caddyfile.j2 server options differ from infra/dev/Caddyfile" >&2
    exit 1
fi
servers_block "$work/Caddyfile" | grep -q 'read_header 10s' ||
    { echo "check-infra: Caddyfile.j2 sets no read_header timeout" >&2; exit 1; }

# Without trusted proxies Caddy overwrites a client's X-Forwarded-For with the
# real address, which the api trusts for its per-address limit (D-34, ADR 0009).
# Caddy's own port-80 redirect names the server, so the role writes its own,
# which must send the visitor to the port Caddy serves https on (D-36).
echo "check-infra: the port-80 redirect"
# redirect_block <Caddyfile>
redirect_block() { sed -n '/^http:\/\/localhost {$/,/^}$/p' "$1"; }
render Caddyfile.j2 "$work/Caddyfile-8443" '{"pranata_https_port":8443}'
for expected in "$work/Caddyfile|https://{host}{uri}" "$work/Caddyfile-8443|https://{host}:8443{uri}"; do
    block="$(redirect_block "${expected%%|*}")"
    grep -qxF "	redir ${expected#*|} 308" <<<"$block" ||
        { echo "check-infra: port 80 does not redirect to ${expected#*|}" >&2; exit 1; }
    grep -qxF "	header -Server" <<<"$block" ||
        { echo "check-infra: the port-80 redirect names the server" >&2; exit 1; }
done
echo "  redirects to https, with the port when it is not 443, without a Server header"

echo "check-infra: no trusted_proxies in the Caddyfiles"
for caddyfile in "$work/Caddyfile" infra/dev/Caddyfile; do
    if grep -En '^[^#]*trusted_proxies' "$caddyfile" >&2; then
        echo "check-infra: $caddyfile sets trusted_proxies; the api would trust a client-chosen address" >&2
        exit 1
    fi
done

echo "check-infra: Quadlet dry-run"
mkdir -p "$work/units"
for unit in pranata.network pranata-db.network pranata-postgres.container pranata-migrate.container pranata-api.container pranata-web.container pranata-caddy.container; do
    render "$unit" "$work/units/$unit"
done
# Quadlet differs between Podman versions, so the dry-run uses the Podman of
# Debian 13, the production target, not whatever the runner has installed.
podman build --quiet --target quadlet -f infra/test/Containerfile -t localhost/pranata-infra-quadlet:latest infra/test >/dev/null
podman run --rm --volume "$work/units:/units:ro,z" localhost/pranata-infra-quadlet:latest sh -c '
    quadlet=$(ls /usr/lib/podman/quadlet /usr/libexec/podman/quadlet 2>/dev/null | head -n 1)
    podman --version >&2
    QUADLET_UNIT_DIRS=/units "$quadlet" -dryrun -user' >"$work/dryrun.txt"
cat "$work/dryrun.txt"
for service in pranata-postgres pranata-migrate pranata-api pranata-web pranata-caddy pranata-network pranata-db-network; do
    grep -q "^---$service.service---" "$work/dryrun.txt" || { echo "check-infra: Quadlet generated no $service.service" >&2; exit 1; }
done
echo "check-infra: ok"
