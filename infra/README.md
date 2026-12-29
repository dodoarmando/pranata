# Pranata infrastructure

This guide takes you from a fresh VPS and a domain to a running Pranata
Installation with its first Administrator. One Installation serves one village
and runs on its own VPS (ADR 0001). Ansible, run from your own computer,
provisions it. Nothing is deployed from CI, and CI holds no SSH keys to village
servers.

Placeholders in angle brackets, such as `<your-domain>`, are yours to replace.
Code blocks say where they run: on your computer, on the VPS as your sudo user,
or on the VPS in the `pranata` shell (see [What runs](#what-runs)). If the
VPS's SSH listens on a port other than 22, add `-p <port>` to every `ssh` and
`ssh-copy-id` command in this guide, and set `ansible_port` in the inventory.

Words used in this guide:

| Word | Meaning |
| ---- | ------- |
| Installation | One running copy of Pranata: one village's site and admin, on one VPS. |
| Village | The village an Installation serves; its identity is entered once in the Setup Wizard. |
| Administrator | A staff account with every permission. The first one is created by provisioning. |
| Access Link | A one-time link that lets a User set their password. It replaces email. |
| Setup Wizard | The admin screen "Siapkan desa", where the first Administrator creates the Village. |
| Passkey | A sign-in with the device's fingerprint, face or PIN instead of a password. |
| Inventory | Your private YAML file that lists your Installations and their settings and secrets. |
| Host | One entry in the inventory: one Installation on one VPS. |
| Vault | Ansible Vault, which encrypts the secrets inside the inventory. |
| Release | A published version of Pranata, such as `0.5.0`, with its images. |
| Encrypted home | An encrypted volume for everything Pranata stores, opened by hand after a reboot ([An encrypted server](#an-encrypted-server)). |

References such as "ADR 0009" or "D-50" point to the project's design records
in `docs/`. They explain why something is so; you do not need them to install.

## Before you start

### What to buy or prepare

The choice of providers is yours. This guide names what each part must offer
and recommends no vendor: any provider that meets the requirement works.

| What                 | Must offer                                                                                   |
| -------------------- | -------------------------------------------------------------------------------------------- |
| VPS                  | Debian 13 on amd64 (the images are built for amd64 only), 2 GB RAM, 1–2 vCPU, at least 40 GB disk (60 GB or more for an Installation with residents), a public IPv4 address, and root or sudo access over SSH. A plain Debian 13 image, with no control panel or web server: the VPS runs nothing but Pranata (see [The VPS runs nothing but Pranata](#the-vps-runs-nothing-but-pranata)). A location in or near Indonesia is faster for residents. For an Installation with residents it must be in Indonesia. |
| Domain               | A domain or subdomain whose DNS you can edit, with an `A` record pointing at the VPS's public IPv4 address (and an `AAAA` record only if the VPS has IPv6). |
| Backup bucket        | An S3-compatible bucket at a different provider from the VPS, so that one provider's outage, suspension or mistake cannot take both the site and its backups. A provider in Indonesia is preferred, and required for an Installation with residents. Create the bucket before you provision. It must be empty and used for nothing else, with no object lock (immutability, WORM) and no lifecycle rule that deletes or moves objects: the backup deletes old data itself. You need its endpoint URL, its region (if the provider names one), and an access key ID and secret key that can list, read, write and delete objects in that bucket, ideally in that bucket only. |
| Uptime-check service | Checks an HTTPS address from outside every 5 minutes, looks at the status code and the response body, and alerts you (email, chat or SMS). See [Site up: an external check](#site-up-an-external-check). |
| Ping service         | Accepts Healthchecks.io-style pings (`<url>` for success, `<url>/fail` for failure) and alerts you when a ping fails or does not arrive. Up to three URLs: `backup`, `restore`, `disk`. Provisioning works without them, but then nobody hears of a failed backup. Many uptime-check services also do this. |
| Your machine         | Linux or macOS (on Windows, use WSL2 with Debian or Ubuntu) with `git`, `ssh`, `openssl`, an SSH key pair, [`just`](https://just.systems) (the guide is tested with 1.59), and Python 3.13 or newer with the `venv` module (the pinned Ansible needs 3.13). Podman, only for `just check-infra`. [Bun](https://bun.sh), only for the demo seed. See [Prepare your machine](#prepare-your-machine) for install hints. |

**Decide now whether the server is encrypted.** It must be if it will ever hold
residents' data, and it has to be chosen before the first provision: see [An
encrypted server](#an-encrypted-server). A website-only Installation may leave
it out.

If you have no SSH key pair yet (`ls ~/.ssh/*.pub` lists nothing), create one
with `ssh-keygen -t ed25519`. Many providers ask for the public key
(`~/.ssh/id_ed25519.pub`) when you create the VPS; give it to them.

The DNS record must resolve to the VPS before you provision, or the
certificate cannot be issued (see [Troubleshooting](#troubleshooting)).
Ports 80 and 443 must be reachable from the internet; the role also opens SSH.
If the provider has its own firewall in front of the VPS, allow SSH, 80 and
443 there too.

### The VPS runs nothing but Pranata

Caddy, the web server in front of Pranata, runs on the VPS's host network, so
that it sees each visitor's own address (ADR 0009). It binds ports 80 and 443
on every address. The API and the web server listen on `127.0.0.1:8080` and
`127.0.0.1:3000`, on the loopback address only. Therefore:

- ports 80, 443, 3000 and 8080 must be free. Install no other web server,
  control panel or application on the VPS. On a fresh VPS this prints only a
  header line:

  ```sh
  ss -ltn '( sport = :80 or sport = :443 or sport = :3000 or sport = :8080 )'
  ```

- give no one else an account on the VPS. A local user can reach the API and
  the web server on those loopback ports, past Caddy (see
  [Security notes](#security-notes)).

Provisioning turns off SSH root login and SSH password login, and it refuses to
do so unless you connect as a non-root user that has your key. Read the next
section before you run it.

### A non-root sudo user on the VPS

Ansible connects as an ordinary user and uses `sudo` without a password prompt.
On the VPS it needs two packages that minimal Debian images often lack: `sudo`,
and `python3`, which Ansible runs its steps with. Most providers give you only
`root` on a new VPS. Create the user once.

First make sure `root` accepts your SSH key. If you gave the provider your
public key when you created the VPS, it does. If the provider gave you a root
password instead, copy your key from your computer, typing that password once:

```sh
ssh-copy-id root@<vps-ip>
```

If neither works (some providers turn off root login over SSH), open the
provider's web console for the VPS, log in there as root, and paste your
public key, the one line in `~/.ssh/id_ed25519.pub` on your computer, into
`/root/.ssh/authorized_keys`. Some images instead come with a sudo user of
their own, often `debian`: log in as that user and run `sudo -i` to become
root, then continue below.

Then log in, from your computer:

```sh
ssh root@<vps-ip>
```

The first time, `ssh` asks whether to trust the VPS's host key
(`Are you sure you want to continue connecting`); answer `yes`. If it later
says `REMOTE HOST IDENTIFICATION HAS CHANGED` because you rebuilt the VPS on
the same address, remove the old key with `ssh-keygen -R <vps-ip>` and connect
again.

Then, on the VPS as root, create the user. Replace `deploy` if you prefer
another name, but not `operator`: Debian already has a group of that name, and
`adduser` refuses the name with "The group ... already exists".

```sh
apt-get update && apt-get install -y sudo python3
adduser --disabled-password --comment "" deploy
usermod -aG sudo deploy
echo 'deploy ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/90-deploy
chmod 0440 /etc/sudoers.d/90-deploy
visudo -cf /etc/sudoers.d/90-deploy
install -d -m 0700 -o deploy -g deploy /home/deploy/.ssh
cp /root/.ssh/authorized_keys /home/deploy/.ssh/authorized_keys
chown deploy:deploy /home/deploy/.ssh/authorized_keys
chmod 0600 /home/deploy/.ssh/authorized_keys
```

Type the `adduser` line exactly as shown:

- `--disabled-password` gives `deploy` no password at all. That is intended:
  `deploy` logs in only with your SSH key, and the `sudoers` line lets it use
  `sudo` without a password. Without the flag, `adduser` stops and asks you to
  set a password.
- `--comment ""` leaves the full name empty, so `adduser` asks no further
  questions. Older guides write `--gecos ""`; Debian 13 accepts both.

The `cp` line copies root's authorized keys, so `deploy` accepts the same key
as `root`. Check them first with `cat /root/.ssh/authorized_keys`: each line
must start with the key type, such as `ssh-ed25519` or `ssh-rsa`. If a line
starts with options such as `command=` or `no-port-forwarding`, the provider
limits root's logins, and `deploy` would inherit that. Then replace the `cp`
line with one that writes your own public key instead:

```sh
echo '<the line from ~/.ssh/id_ed25519.pub>' > /home/deploy/.ssh/authorized_keys
```

Before you leave the root session, open a second terminal and check that this
works:

```sh
ssh deploy@<vps-ip> sudo -n true
```

If it prints nothing and exits 0, you are ready. If it asks for a password or
fails, fix it first: after provisioning, only key logins as a non-root user
work.

## Prepare your machine

Run everything in this section on your computer.

0. Install the tools if you lack them:

   - Debian 13 or Ubuntu 25.04 and later:

     ```sh
     sudo apt install git openssh-client openssl just python3 python3-venv
     ```

     Older Ubuntu releases ship a Python older than 3.13 and an old `just`;
     use WSL2 with Debian 13, or install both from their own sites.
   - macOS, with [Homebrew](https://brew.sh): `brew install just python`.
     The `python3` that comes with macOS is too old.
   - Check: `python3 --version` prints 3.13 or newer, and `just --version`
     prints a version.

1. Clone the repository, enter it, and check out the tag of the release you
   install: the newest version on the
   [releases page](https://github.com/dodoarmando/pranata/releases), for
   example `v0.5.0`. Use the same version, without the `v`, as
   `pranata_version` below.

   ```sh
   git clone https://github.com/dodoarmando/pranata.git
   cd pranata
   git checkout v<version>
   ```

   The Ansible role, the `just` recipes and this guide are versioned with the
   release they were written for. The `main` branch can already expect a
   release that is not published yet, so do not run it against a village.
   From here on, follow `infra/README.md` in your checkout: it is the guide
   for that release. Git reports a "detached HEAD" after the checkout; that is
   expected.

2. Install the infrastructure tooling once:

   ```sh
   just infra-tools
   ```

   It creates a Python virtual environment in `target/infra` with the pinned
   Ansible and its collections. The commands below use `ansible-vault` from
   there. If you have Podman, also run `just check-infra`: it lints the role
   and builds a small Debian 13 image to dry-run the service units. Without
   Podman, skip it.

3. Create your private inventory outside the repository, for example:

   ```sh
   mkdir -p ~/pranata-inventory
   cp infra/inventory.example.yml ~/pranata-inventory/inventory.yml
   chmod 0600 ~/pranata-inventory/inventory.yml
   ```

   The inventory holds your domain, IP address and secrets. Never put it, or a
   copy of it, in the repository.

4. Tell the recipes where it is, in every shell where you run them:

   ```sh
   export PRANATA_INVENTORY=~/pranata-inventory/inventory.yml
   ```

   You will add a second line for the vault password in
   [Set up the vault password](#set-up-the-vault-password). To avoid typing
   them in every new terminal, keep both lines in a file and load it:

   ```sh
   cat > ~/pranata-inventory/env <<'EOF'
   export PRANATA_INVENTORY=~/pranata-inventory/inventory.yml
   export ANSIBLE_VAULT_PASSWORD_FILE=~/pranata-inventory/vault-password
   EOF
   . ~/pranata-inventory/env
   ```

   Run every `just` and `target/infra/...` command from the repository root,
   the `pranata` directory you cloned, in a terminal where you loaded that
   file.

### Fill in the inventory

The inventory is a YAML file. Everything sits under the group `pranata`: the
values under `vars:` apply to every village, and each entry under `hosts:` is
one village on its own VPS, with its own domain, address and secrets. The name
of a host entry, `village-a` in the example, is the `<host>` you pass to
`just`; rename it to something that identifies the village.

The example file has two villages. With one village, it is this (the example
with its second host, `village-b`, removed); the secrets are filled in, in the
next sections:

```yaml
---
# Copy this file somewhere outside the repository, fill it in and point
# PRANATA_INVENTORY at it. Encrypt the secrets with ansible-vault, for example:
#   openssl rand -hex 32 | tr -d '\n' |
#     target/infra/bin/ansible-vault encrypt_string --stdin-name pranata_purge_token
# and paste the output in place of the placeholders below (infra/README.md,
# "Generate and encrypt the secrets").
all:
  children:
    pranata:
      # Shared by every village below; a host can set any of them itself.
      vars:
        # Connect as a user that can use sudo, not as root: SSH root login is turned off.
        ansible_user: deploy
        # The release to run; see the GitHub releases page
        # (https://github.com/dodoarmando/pranata/releases). It is the tag you
        # checked out (infra/README.md, "Prepare your machine"), without the "v".
        pranata_version: "X.Y.Z"
        pranata_tls: acme
        # Before asking for a certificate, provisioning checks that each
        # domain resolves to its VPS (see pranata_public_ip below). Turn the
        # check off when a CDN or proxy sits in front of the domain.
        # pranata_dns_check: false
      # One host per village, each on its own VPS, with its own domain and
      # secrets. `just deploy all 0.6.0` moves them one at a time, in this
      # order, and stops at the first host that fails or cannot be reached;
      # `just deploy village-a 0.6.0` moves one.
      hosts:
        village-a:
          ansible_host: 203.0.113.10
          pranata_domain: village-a.example
          # The address the domain must resolve to. The default is the VPS's
          # IPv4 address on its default route; set it behind NAT, or to the
          # IPv6 address for a domain with only an AAAA record.
          # pranata_public_ip: 203.0.113.10
          # Used only while the Installation has no User yet.
          pranata_admin_username: admin
          pranata_admin_name: Example Administrator
          # Secrets: use letters, digits, "-" and "_" in pranata_purge_token.
          pranata_db_owner_password: CHANGE-ME-with-ansible-vault
          pranata_db_app_password: CHANGE-ME-with-ansible-vault
          pranata_db_superuser_password: CHANGE-ME-with-ansible-vault
          pranata_purge_token: CHANGE-ME-with-ansible-vault
          pranata_restic_password: CHANGE-ME-with-ansible-vault
          pranata_restic_repository: s3:https://s3.example/village-a-backups
          pranata_restic_env:
            AWS_ACCESS_KEY_ID: CHANGE-ME-with-ansible-vault
            AWS_SECRET_ACCESS_KEY: CHANGE-ME-with-ansible-vault
            # The bucket's region, if the provider names one (restic assumes
            # us-east-1 otherwise).
            # AWS_DEFAULT_REGION: <bucket-region>
          # Keeps everything Pranata stores on an encrypted volume. After every
          # reboot someone has to open it with the passphrase before the site
          # answers again. Decide before the first provision: the role never
          # hides or converts a home that holds data.
          # pranata_encrypted_home: true
          # At least 20 characters. You may have to type it on a phone, so prefer
          # a few random words.
          # pranata_encrypted_home_passphrase: CHANGE-ME-with-ansible-vault
          # The volume is a file that takes three quarters of the disk. Name an
          # empty second disk to use that instead, or a size in GiB for the file.
          # pranata_encrypted_home_device: /dev/disk/by-id/virtio-1a2b3c4d
          # pranata_encrypted_home_size: 40
          # Whose residents this Installation may hold: "off" none (the default),
          # "demo" invented ones on staging, "real" the village's own. "demo" and
          # "real" need pranata_encrypted_home.
          # pranata_resident_data: "off"
          # Country codes of the VPS and of the backup bucket. "real" needs ID for
          # both: a village's data stays in Indonesia.
          # pranata_server_country: ID
          # pranata_backup_country: ID
          # Optional monitoring pings.
          pranata_monitor_ping_urls:
            backup: https://monitor.example/ping/village-a-backup
            restore: https://monitor.example/ping/village-a-restore
            disk: https://monitor.example/ping/village-a-disk
```

Indentation matters in YAML: use spaces, never tabs, and keep each line at the
depth shown. The host's keys (`ansible_host`, `pranata_domain`, ...) start at
column 11, ten spaces in.

| Variable                    | Needed   | Meaning                                                                                  |
| --------------------------- | -------- | ---------------------------------------------------------------------------------------- |
| `ansible_host`              | Required | The VPS IP address.                                                                      |
| `ansible_user`              | Required | The sudo user you created, `deploy` in this guide. It must not be `root`.                |
| `ansible_port`              | Optional, default 22 | Only if SSH is not on 22. The firewall keeps this port open.                 |
| `pranata_domain`            | Required | Your domain, for example `<your-domain>`.                                                |
| `pranata_version`           | Required | The release to install, the tag you checked out without the leading `v` (for example `0.5.0`). It is the tag of the published images. |
| `pranata_tls`               | Optional, default `acme` | `acme` (Let's Encrypt through Caddy). `internal` is for tests only.          |
| `pranata_admin_username`    | Required on the first run | The first Administrator's sign-in name: 3 to 64 characters of `a-z`, `0-9`, `.`, `_`, `-`, starting with a letter or digit. |
| `pranata_admin_name`        | Required on the first run | The first Administrator's display name.                                     |
| `pranata_db_owner_password` | Required | Password of the database owner role. Secret.                                             |
| `pranata_db_app_password`   | Required | Password of the database role the API uses. Secret.                                      |
| `pranata_db_superuser_password` | Required | Password of the Postgres superuser. Kept on the VPS as a Podman secret, not in a file. Secret. |
| `pranata_purge_token`       | Required | Shared secret between the API and the web server for cache purges. Secret.               |
| `pranata_restic_password`   | Required | Encrypts the backups. Secret. If you lose it, the backups are unreadable.                |
| `pranata_restic_repository` | Required | Where backups go: `s3:` followed by the bucket's endpoint URL and the bucket name, for example `s3:https://<s3-endpoint>/<bucket>`. |
| `pranata_restic_env`        | Required for a bucket | `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY` of the bucket key (secret), and `AWS_DEFAULT_REGION`, the bucket's region, if the provider names one. Without it restic assumes `us-east-1`. |
| `pranata_encrypted_home`    | Optional, default `false` | `true` keeps everything Pranata stores on an encrypted volume. Choose before the first provision ([An encrypted server](#an-encrypted-server)). |
| `pranata_encrypted_home_passphrase` | Required with an encrypted home | Opens the volume: at least 20 characters, no space at either end. Secret. |
| `pranata_encrypted_home_device` | Optional, default: a file on `/` | An empty second disk for the volume ([A second disk](#before-the-first-provision)). |
| `pranata_encrypted_home_size` | Optional, default: three quarters of the disk | Size of that file, a whole number of GiB. Not used with a second disk. |
| `pranata_resident_data`     | Optional, default `off` | Whose residents the Installation may hold: `off` none, `demo` invented ones, `real` the village's own. `demo` and `real` need an encrypted home. A database that holds `demo` residents is refused under `real` ([Before the first real resident](#before-the-first-real-resident)). |
| `pranata_server_country`    | Required for `real` | Country code of the VPS. `real` needs `ID`.                                     |
| `pranata_backup_country`    | Required for `real` | Country code of the backup bucket. `real` needs `ID`.                           |
| `pranata_monitor_ping_urls` | Optional | Ping URLs, see [Monitoring](#monitoring).                                               |
| `pranata_dns_check`         | Optional, default `true` | Set `false` only when a CDN or proxy sits in front of the domain (see [The certificate is not issued](#the-certificate-is-not-issued)). |
| `pranata_public_ip`         | Optional, default: the VPS's IPv4 address | The address the domain must resolve to. Set it behind NAT, or for a domain with only an AAAA record. |
| `pranata_search_indexing`   | Optional, default `true` | `false` asks search engines to leave the site out of their results. Set it for a staging or demo Installation. |
| `pranata_https_port`        | Optional, default 443 | Leave it. Only tests change it.                                           |
| `pranata_image_registry`    | Optional, default `ghcr.io/dodoarmando` | Where the `pranata-api` and `pranata-web` images come from. Leave it. |
| `pranata_health_timeout`    | Optional, default 120 | Seconds a deploy waits for the new version to answer.                       |

Provisioning stops with a message if a required variable is empty.

Other variables exist, such as the restic version. Their defaults are in
`infra/roles/pranata/defaults/main.yml` in your checkout; most Installations
change none of them.

### Set up the vault password

The secrets in the inventory are encrypted with Ansible Vault, under one
password of your own: the vault password. Create it once, before you encrypt
anything, and keep a copy in a password manager. Without it the secrets in the
inventory are lost.

```sh
(umask 077 && openssl rand -hex 32 > ~/pranata-inventory/vault-password)
export ANSIBLE_VAULT_PASSWORD_FILE=~/pranata-inventory/vault-password
```

Every recipe (`just provision`, `just deploy`, `just rollback`,
`just unlock`, `just create-admin`) and every `ansible-vault` command needs the vault
password. Ansible's command-line flags for it, `--vault-password-file` and
`--ask-vault-pass`, cannot be added to a `just` recipe. These environment
variables do the same:

- `ANSIBLE_VAULT_PASSWORD_FILE=<file>`, as above, reads it from the file;
- `ANSIBLE_ASK_VAULT_PASS=true` asks for it at every run instead.

Export one of them in every shell, next to `PRANATA_INVENTORY`. Without
either, a run stops with `Attempting to decrypt but no vault secrets found`.
Without a password file, `ansible-vault encrypt_string` asks for a new vault
password every time; type the same one each time.

### Generate and encrypt the secrets

Hex has only digits and `a-f`, so a hex secret never contains a quote, a
backslash or a space. Generate and encrypt each of the four secrets that only
the servers need in one step, so the value never appears on screen:

```sh
openssl rand -hex 32 | tr -d '\n' |
  target/infra/bin/ansible-vault encrypt_string --stdin-name pranata_db_owner_password
```

Run it once each for `pranata_db_owner_password`, `pranata_db_app_password`,
`pranata_db_superuser_password` and `pranata_purge_token`. `tr -d '\n'`
removes the line break that `openssl` prints at the end; `ansible-vault` would
otherwise keep it as part of the secret.

It prints a block that starts with `pranata_db_owner_password: !vault |`.
Replace the placeholder line `pranata_db_owner_password: CHANGE-ME-with-ansible-vault`
with it, and fix the indentation: the name line starts with ten spaces, like
the host's other keys, and every line below it (`$ANSIBLE_VAULT;1.1;AES256` and
the lines of digits) with twelve:

```yaml
          pranata_db_owner_password: !vault |
            $ANSIBLE_VAULT;1.1;AES256
            62313365396662343061393464336163383764373764613633653236653664613439336161
            ...
```

The restic password is the one secret that is printed on purpose: you must
keep a copy outside the VPS and the inventory, because without it no backup
can be read, even by you. Generate it and save the printed value in your
password manager:

```sh
openssl rand -hex 32
```

Then encrypt it without putting it in your shell history: `read -r -s` waits
for you to paste the value and shows nothing, and `printf %s` passes it on
without a line break:

```sh
read -r -s value
printf %s "$value" |
  target/infra/bin/ansible-vault encrypt_string --stdin-name pranata_restic_password
unset value
```

Encrypt the bucket's `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY` the same
way, with `--stdin-name AWS_ACCESS_KEY_ID` and `--stdin-name AWS_SECRET_ACCESS_KEY`.
They go under `pranata_restic_env`, so their name lines start with twelve
spaces and their other lines with fourteen:

```yaml
          pranata_restic_env:
            AWS_ACCESS_KEY_ID: !vault |
              $ANSIBLE_VAULT;1.1;AES256
              ...
            AWS_SECRET_ACCESS_KEY: !vault |
              $ANSIBLE_VAULT;1.1;AES256
              ...
            AWS_DEFAULT_REGION: <bucket-region>
```

Several of these values end up in environment files that systemd reads, where
quotes and backslashes would change them. The role therefore refuses a
`pranata_restic_repository`, `pranata_restic_password`, any `pranata_restic_env`
value or any `pranata_monitor_ping_urls` value that

- is empty (restic values only),
- contains a single quote, a double quote or a backslash anywhere,
- contains a line break, or
- starts or ends with whitespace.

If your bucket's secret key contains a quote or backslash, create a new key.
The purge token should use only letters, digits, `-` and `_`.

Ping URLs (see [Monitoring](#monitoring)) are credentials too: anyone who has
one can report for the Installation. Encrypt each the same way, pasting the URL
at the silent `read`; repeat with `restore` and `disk`:

```sh
read -r -s value
printf %s "$value" |
  target/infra/bin/ansible-vault encrypt_string --stdin-name backup
unset value
```

Under `pranata_monitor_ping_urls` each name line starts with twelve spaces and
the lines below it with fourteen:

```yaml
          pranata_monitor_ping_urls:
            backup: !vault |
              $ANSIBLE_VAULT;1.1;AES256
              ...
            restore: !vault |
              $ANSIBLE_VAULT;1.1;AES256
              ...
            disk: !vault |
              $ANSIBLE_VAULT;1.1;AES256
              ...
```

### Check the inventory

From the repository root, check that the file parses and has the shape above.
This prints the group and its hosts, and no secret:

```sh
target/infra/bin/ansible-inventory -i "$PRANATA_INVENTORY" --graph
```

It should print `@pranata:` with your host names under it. A YAML error names
the line to fix, usually its indentation. Then check that each secret decrypts
and has no stray line break; a secret made with `openssl rand -hex 32` has 64
characters:

```sh
target/infra/bin/ansible <host> -i "$PRANATA_INVENTORY" -c local \
  -m ansible.builtin.debug -a 'msg={{ pranata_db_owner_password | length }}'
```

Repeat it with each secret's name. It prints only the length (`"msg": 64`).

## An encrypted server

This section is only for an Installation that keeps its data encrypted; a
website-only one may skip to [Provision](#provision).

With `pranata_encrypted_home: true`, the database, the photos and documents,
the secrets, the images and the database dumps live on an encrypted volume
(LUKS2): a file on the VPS's disk, or a second disk. Choose it for any
Installation that will hold residents' data. It protects a disk that is stolen
or thrown away, a leaked snapshot and a reused volume. It does not protect a
running, unlocked server that is broken into, nor hide anything from the VPS
provider, who can read the memory of a running machine.

The price: **after every reboot the site stays down until a person types the
passphrase.** And nobody can recover a lost passphrase. Without it the server's
data is gone, and the way back is the backup, which has its own password.

### Before the first provision

The role never converts a server that already holds data; for that, see
[Encrypt an Installation that already runs](#encrypt-an-installation-that-already-runs).

1. Make a passphrase of **six random words** with a single space between them,
   from a password manager's passphrase generator, or with dice and EFF's long
   word list. It needs at least 20 characters and no space at either end.
2. Keep it in **two places**: in the inventory, encrypted (next step), and on
   paper in the village's safe, with the server's address and the user name.
   Keep the restic password in two places too.
3. On your computer, encrypt it for the inventory. `read` shows nothing while
   you type or paste:

   ```sh
   read -r -s value
   printf %s "$value" |
     target/infra/bin/ansible-vault encrypt_string --stdin-name pranata_encrypted_home_passphrase
   unset value
   ```

4. Add it to the host's entry, indented like the other secrets:

   ```yaml
             pranata_encrypted_home: true
             pranata_encrypted_home_passphrase: !vault |
               $ANSIBLE_VAULT;1.1;AES256
               ...
   ```

5. The VPS must have no swap on a disk, and many images come with some. On the
   VPS, both commands print nothing when there is none. The first shows the swap
   in use, the second what `/etc/fstab` turns on again at the next boot:

   ```sh
   sudo swapon --show
   findmnt --fstab --types swap
   ```

   Otherwise turn it off with `sudo swapoff -a`, **and** delete the swap line
   from `/etc/fstab`. Provisioning refuses either one. Swap on `zram` is fine.

6. Only for a **second disk**: name it by its stable path, so that a reboot that
   renames the disks changes nothing. On the VPS, `ls -l /dev/disk/by-id/`
   shows which path points to the empty disk (`lsblk` shows its size). Set
   `pranata_encrypted_home_device: /dev/disk/by-id/<name>`. The disk must be
   empty. Provisioning refuses one on which it recognises something, such as a
   file system or a partition table. A disk encrypted by another program looks
   empty to it: **make sure yourself that nothing on the disk is needed.** Never
   attach a provider's snapshot of this disk next to the original: both carry
   the same identity.

Then [provision](#provision) as usual, and
[try the paper](#after-the-first-provision-try-the-paper).

### After the first provision: try the paper

You typed the passphrase into `read` without seeing it, and nobody has yet typed
it from the paper. Do that now, **before anything is entered**, while a mistake
costs nothing. Reboot the server and unlock it by hand, not with `just unlock`,
which takes the passphrase from the inventory:

```sh
ssh -t <ansible_user>@<vps-ip> sudo reboot
```

Wait a minute or two until SSH answers again, then:

```sh
ssh -t <ansible_user>@<vps-ip> sudo pranata-unlock
```

At the prompt, type the words from the paper. It must print
`pranata-unlock: the encrypted home is open and Pranata is starting`.

If it says `that passphrase does not open the encrypted home`, run it again and
type slowly. If it still does, the paper and the server differ. On a server
that holds data, never reinstall: `just unlock <host>` still opens it, and you
replace the paper by [changing the passphrase](#change-the-passphrase). The
command of [Check the inventory](#check-the-inventory) shows the words of the
present one with `msg={{ pranata_encrypted_home_passphrase | split(" ") }}`;
without `split`, Ansible hides it. Only on a server on which nothing has been
entered (a restored backup does not count), start again while that is cheap:
reinstall the VPS (with a second disk, also delete that disk at the provider and
create a new one), run `ssh-keygen -R <vps-ip>` on your computer, create the
[sudo user](#a-non-root-sudo-user-on-the-vps) again, redo [the steps
above](#before-the-first-provision) and [provision](#provision).

### After a reboot: unlock it

SSH answers, but nothing of Pranata runs and the site is down. On your
computer, from the repository root:

```sh
just unlock <host>
```

It sends the passphrase from your inventory and waits for the site. It ends with
`Unlocked <host>; Pranata <version> answers.` On a server that is open it says
`<host> was open already` and changes nothing.

Without that computer, connect with any SSH app as the sudo user and run:

```sh
sudo pranata-unlock
```

At `Passphrase of the encrypted home:` type the words and press Enter. Nothing
appears while you type; turn off your phone keyboard's auto-correct and
capital letters. It prints
`pranata-unlock: the encrypted home is open and Pranata is starting`. Open
`https://<your-domain>` a few minutes later. In one line from a computer:

```sh
ssh -t <ansible_user>@<vps-ip> sudo pranata-unlock
```

A server is locked only by rebooting it (`sudo reboot`).

### Let a phone or a second person unlock

The server accepts SSH keys only, so set this up **before** it is needed. In
the phone's SSH app, make a key and copy its **public** key, one line. On a
computer that can already log in, save that line in a file `phone-key.pub` and
add it to the server:

```sh
ssh-copy-id -f -i phone-key.pub <ansible_user>@<vps-ip>
```

Do the same for the second person. These keys are not in the encrypted home, so
they work while the server is locked; a rebuilt VPS needs them added again.
Whoever holds one has full rights on the server: give it only to someone the
village trusts with everything on it.

### Change the passphrase

Do this when someone who knows it leaves the village office, and also remove
their line from `~/.ssh/authorized_keys` on the VPS. The new passphrase is added
before the old one is removed, so that one you know always opens the server.

Below, `<place>` is `/var/lib/pranata/home.luks`, or with a second disk its
`/dev/disk/by-id/<name>`. Run the `cryptsetup` commands on the unlocked VPS.

1. Make the new passphrase by the same rules as
   [the first one](#before-the-first-provision) and write it on a **new** paper.
   Keep the old paper.
2. Add it next to the old one. It asks `Enter any existing passphrase:` (the old
   one), `Enter new passphrase for key slot:` and `Verify passphrase:`.

   ```sh
   sudo cryptsetup luksAddKey --pbkdf argon2id --pbkdf-memory 262144 <place>
   ```

3. Check that the new one opens the volume, typed from the new paper. It prints
   nothing when it does; otherwise repeat step 2.

   ```sh
   sudo cryptsetup open --test-passphrase <place>
   ```

4. Encrypt the new passphrase into the inventory
   ([step 3 there](#before-the-first-provision)) and run
   `just provision <host>`, which tries it. If it says that the passphrase does
   not open the encrypted home, nothing is lost: the old one still does. Correct
   the inventory, or repeat from step 2.
5. Only after that run has passed, remove the old one. At
   `Enter passphrase to be deleted:` type the **old** passphrase. If it warns
   `This is the last keyslot`, answer `no`: the new one was never added.

   ```sh
   sudo cryptsetup luksRemoveKey <place>
   ```

6. Repeat the test of step 3, typed from the new paper. If it fails, the new one
   is not on the volume: the old one still opens the server, so keep both papers
   and repeat from step 2. If it passes, run `just provision <host>`; should that
   say that the passphrase does not open, only the inventory is wrong: correct it
   and run again. Last, run the test with the old passphrase, typed from the old
   paper, which must now answer `No key available with this passphrase.`
   (otherwise repeat step 5).
7. At the VPS provider, delete the snapshots and images of the VPS, and of a
   second disk, that were made before this change: they still open with the old
   passphrase. Only then destroy the old paper.

### When unlocking says something else

| Message contains | What to do |
| ---------------- | ---------- |
| `that passphrase does not open the encrypted home` | Type it again, slowly: small letters, one space between the words. Or take it from the paper. |
| `The passphrase in the inventory does not open the encrypted home` | The inventory is out of date (the passphrase was changed?). Unlock with `sudo pranata-unlock`, then correct the inventory. |
| `no passphrase was given` | Run it again and type the words. |
| `run it with sudo` | `sudo pranata-unlock`. |
| `provisioning never finished on this server` | Run `just provision <host>`. |
| `warning: swap on a disk is in use` | The server is open. Run the `sudo swapoff` command the message gives, and delete the swap line from `/etc/fstab`, or the swap comes back at the next reboot. |
| `has an encrypted home, but pranata_encrypted_home` or `Set pranata_encrypted_home_passphrase in your inventory` | Your copy of the inventory is old. Add the variables the message names. |
| `has no encrypted home, so nothing is locked` | Nothing to do: this server's site comes back by itself. |
| `has no encrypted home yet` | Run `just provision <host>`. |
| `has no /usr/local/sbin/pranata-unlock` | Run `just provision <host>`, which opens the home and installs it. |
| `is not attached` | The second disk is missing. Attach it at the VPS provider, then unlock again. |
| `which holds the encrypted home, is not there` | The volume's file is missing. Look with the command the message gives. Change nothing else; [restore from the backup](#disaster-restore-onto-a-fresh-vps) if it is gone. |
| `its file system could not be mounted` | Only while the home is not mounted (`findmnt /home/pranata` prints nothing): run `sudo e2fsck -f /dev/mapper/pranata-home`, then `sudo pranata-unlock`, or `just provision <host>` if provisioning said this. |
| `could not open`, or `Could not unlock` | Read the words after it and above it. |
| `but Pranata did not start` | Run the `sudo systemctl status` command the message gives. |
| `has no pranata-api unit` | The home is open, but no provisioning ever finished: run `just provision <host>`. |
| `but Pranata does not answer yet` | Wait, then run `just unlock <host>` again. If it stays so, read [the logs](#where-the-logs-are). |
| `UNREACHABLE` | The VPS does not answer over SSH: look at it in the provider's console. |

## Provision

Check that the release exists as images: the package pages of
[`pranata-api`](https://github.com/dodoarmando/pranata/pkgs/container/pranata-api)
and [`pranata-web`](https://github.com/dodoarmando/pranata/pkgs/container/pranata-web)
must both list the tag `pranata_version`. If a page does not open, or a tag is
missing, stop and ask on the project's
[issue tracker](https://github.com/dodoarmando/pranata/issues). Never pick a
different version to get going: the checkout, the inventory and the images
must name the same release. (A private package does not open either; see
[A private image package](#a-private-image-package).) Then run, from the
repository root:

```sh
just provision <host> 2>&1 | tee ~/pranata-provision.log
```

`<host>` is the name of the host entry in your inventory, or `all`. The run
takes several minutes. `tee` keeps a copy of the output in
`~/pranata-provision.log`, because the first run prints the Administrator's
Access Link only once (see
[The first Administrator's Access Link](#the-first-administrators-access-link)).
Delete that file once the link is used: `rm ~/pranata-provision.log`.

The run ends with a `PLAY RECAP` line for each host. `failed=0` and
`unreachable=0` mean it worked; otherwise the lines above it that start with
`fatal:` say why (see [Troubleshooting](#troubleshooting)). Provisioning:

- upgrades the system and installs Podman, nftables, unattended security
  upgrades and a pinned `restic`;
- turns off SSH root login and password login, after checking that you connect
  as a non-root user with an authorized key;
- opens only SSH, 80 and 443 inbound;
- with `pranata_encrypted_home: true`, creates the encrypted volume, opens it
  and mounts it as the `pranata` user's home (on a locked server it unlocks it,
  whatever tags you give it);
- creates the unprivileged `pranata` user, which runs everything in rootless
  Podman under systemd (Postgres, the API, the web server and Caddy);
- keeps Postgres on an internal network, `pranata-db`, that only the
  migrations and the API join. The web server shares the `pranata` network
  with the API and cannot reach the database (D-10);
- runs the database migrations in their own unit, `pranata-migrate`, before
  every start of the API. Only that unit gets the database owner's password
  (in `~/.config/pranata/migrate.env`); the API connects with the restricted
  app role. A long migration may take up to 30 minutes;
- runs Caddy on the host network, so that it sees each visitor's own address,
  and publishes the API and the web server for it on `127.0.0.1:8080` and
  `127.0.0.1:3000` only (ADR 0009, see [Security notes](#security-notes));
- sets the public address of the site, `PRANATA_PUBLIC_ORIGIN`, for the API
  and the web server (see
  [The public address](#the-public-address-pranata_public_origin));
- starts the services and waits until they answer. On the first start the
  migrations also create two Postgres extensions (see
  [Database extensions](#database-extensions));
- on the first run only (no User exists yet), creates the first Administrator;
  the Village is set up afterwards in the Setup Wizard;
- installs the encrypted backup, the monthly restore check and the disk check,
  creates the restic repository in the bucket if it is empty, and starts the
  timers.

Running it again is safe. An Installation that already runs a release keeps that
release: provisioning never moves it. If the inventory's `pranata_version`
differs from what runs, you get a warning; use [Deploy](#deploy-a-new-version)
to move it.

Provisioning never reboots the VPS, and neither do the automatic security
updates, so a new kernel waits for a reboot. About once a month, at a quiet
hour, run `sudo reboot` as your sudo user. An ordinary server starts Pranata by
itself. On an encrypted one, run `just unlock <host>` once SSH answers again
(or [by hand](#after-a-reboot-unlock-it)). Check the site as below a minute or
two later.

### A private image package

The project publishes its images as public packages, and the VPS pulls them
without logging in. ghcr.io refuses that for a private package with 401 or 403,
and also answers 403 for a package that does not exist. The run then fails at
the task `Pull the images`. Check the package name and tag first.

A wrong tag stays after you correct the inventory. If no run has succeeded yet, do
not deploy: run `sudo rm /home/pranata/.config/containers/systemd/pranata-api.container`
on the VPS, then provision again. On a running Installation, keep that file.

For a private package, either the maintainer makes it public, or the VPS logs
in. The login needs a GitHub personal access token (classic) with only the
`read:packages` scope, from an account that has been given access to both
packages. The role does not log in, so do it by hand, once per VPS, as the
`pranata` user. The failed run has already created that user. On the VPS, as
your sudo user:

```sh
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) bash
cd ~
podman login --authfile ~/.config/containers/auth.json \
  --username <github-username> ghcr.io
exit
```

Paste the token at the `Password:` prompt. Keep `--authfile`: without it Podman
stores the login under `/run`, which a reboot empties. The file holds the token
unencrypted. Then run `just provision <host>` again. Later deploys use the same
login, so renew it before the token expires.

The project's own release checks (`tools/ci/previous-release.sh`) look the
images up without logging in, so they work only while the packages are public.

### Check that the site answers

On an encrypted server, first [try the passphrase from the
paper](#after-the-first-provision-try-the-paper).

Before you use the Access Link, open `https://<your-domain>/api/healthz` in a
browser. It must show `{"status":"ok","version":"<version>"}`, with the version
you installed, and `https://<your-domain>/` must show "Situs desa belum
disiapkan." If the browser warns about the certificate or cannot connect, see
[The certificate is not issued](#the-certificate-is-not-issued).

### The public address: `PRANATA_PUBLIC_ORIGIN`

The API and the web server both need the site's public address. Provisioning
writes it as `PRANATA_PUBLIC_ORIGIN` into `api.env` and `web.env` in
`~pranata/.config/pranata/` on the VPS. It is `https://` followed by
`pranata_domain`, plus `:` and `pranata_https_port` when that port is not 443
(443 is the default; leave it). The API puts it in Access Links and checks
Passkeys against it; the web server uses it for canonical links, the sitemap
and the RSS feed.

Do not edit those files on the VPS: the next provision or deploy overwrites
them. To move the site to another domain, point the new domain's record at the
VPS, change `pranata_domain` in the inventory, and run `just provision <host>`;
the API and the web server restart with the new address. Passkeys belong to
the old domain and stop working, so Users sign in with their password and add
a new Passkey.

### Database extensions

The public search uses two Postgres extensions, `unaccent` and `pg_trgm`. Both
are trusted extensions, so the migrations create them as the database owner
(`pranata_owner`), without the superuser. They come with the Postgres image;
there is nothing to install. A restored backup contains them too.

## The first run

Provisioning an empty Installation does one thing for the application: it
creates the first Administrator. It does not create the Village. The
Administrator does that in the Setup Wizard ("Siapkan desa") after signing in,
and until then the public site answers "Situs desa belum disiapkan."

`just seed demo` fills an empty Installation with an invented village and its
content. It is for staging and demos only, never for a village's production
site: see [A staging or demo Installation](#a-staging-or-demo-installation).

### The first Administrator's Access Link

Near the end of the first run, Ansible prints the link as the `msg` of a debug
message, in the output of the task `Show the Access Link`:

```text
TASK [pranata : Show the Access Link] ******************************************
ok: [<host>] => {
    "msg": "Access Link for <admin-username> (shown once, keep it safe): https://<your-domain>/akses#<token>"
}
```

Copy only the address, from `https://` to the end of the token, without the
closing quote. It is not stored on the server and not shown again; if it
scrolled away, it is in `~/pranata-provision.log`
(`grep 'Access Link' ~/pranata-provision.log`).

1. Open the link in a browser. It opens `/akses#...`.
2. Set a password for the Administrator: 10 to 128 characters. There are no
   other rules; a phrase of several words works well.
3. Sign in at `https://<your-domain>/masuk`. The site sends you to "Siapkan
   desa".
4. Complete "Siapkan desa" ("Set up the village"). Until then the public site
   answers "Situs desa belum disiapkan." ("The village site is not set up
   yet."). The fields:

   | Field (Indonesian)            | Meaning                                    | Example |
   | ----------------------------- | ------------------------------------------ | ------- |
   | Kode desa                     | The Village Code: the village's 10-digit Kemendagri region code, with or without dots. It is on the village's official letters and in the Ministry of Home Affairs' region-code list; the village office or the district office (kecamatan) knows it. Press **Periksa** ("Check") and confirm the village, district, regency and province it finds. | `NN.NN.NN.NNNN` |
   | Sebutan wilayah di bawah desa | What the village calls the areas below it (its Hamlets). | `Dusun`, `Banjar`, `Jorong` |
   | Desa memakai RW               | Tick it if the village has RW (Rukun Warga) between its Hamlets and its RT (Rukun Tetangga); leave it empty if RT sit directly under the Hamlets. | ticked |

   Press **Siapkan desa**. The admin then asks you to complete the village's
   settings ("Lengkapi pengaturan desa").
5. Take the first backup now rather than waiting for the night, and check
   that it reached the bucket: see
   [Run a backup now and list snapshots](#run-a-backup-now-and-list-snapshots).
   You should see one snapshot.

The link works once and expires after 24 hours. Treat it like a password: send
it only to the Administrator. If it is lost, expired or already used, see
[Lost Access Link or failed first run](#lost-access-link-or-failed-first-run).

### A staging or demo Installation

`just seed demo` fills an empty Installation through its admin API, the way an
Administrator would: it runs the Setup Wizard with an invented village and adds
pages, news, photos, documents and the rest. What it does about residents
follows `pranata_resident_data`: with `demo` it also adds 60 invented Families,
marks every RT as checked on paper, [locks the data](#lock-the-initial-data)
with this month as the first, and records invented events, moves and Temporary
Stays in it; with `off` it fills the website only, and says so; an Installation
with `real` it refuses. Use it on a staging or demo Installation, never on a
village's production site. It refuses an Installation that already has a
Village.

After the demo seed nobody can type or import initial data there any more, and
that lock cannot be undone. To try the typing, the import or the lock itself, do
not run the seed: provision an Installation with `demo`, open its Access Link
yourself, complete the Setup Wizard as
[above](#the-first-administrators-access-link), and add Hamlets, RW and RT under
Desa, **Wilayah**. Type only invented people, with numbers that start with `99`.

The demo village carries the name of a real one, with invented officials, news
and budget figures. Before you provision, set `pranata_search_indexing: false`
for the staging host in the inventory, so that search engines leave the site
out of their results. Anyone with the address can still open it.

To try what a server with residents needs, set `pranata_encrypted_home: true`
with its [passphrase](#before-the-first-provision), and
`pranata_resident_data: demo`, before you provision. Such a server may be in
any country, and must never hold real residents.

It runs on your computer and needs [Bun](https://bun.sh). Use the seed of the
release that the Installation runs: a newer one asks for things that an older
release does not have, and stops half-way. In the repository:

```sh
git checkout v<version>
bun install
```

Then provision the staging Installation as above, but do not open its Access
Link in a browser: the seed redeems it itself. It reads the username, the new
password and the link from the environment, never from the command line. Type
them at the prompts. These lines are for `bash`; on macOS, whose default shell
is `zsh`, type `bash` first:

```sh
read -r -p 'Administrator username: ' PRANATA_SEED_USERNAME
read -r -s -p 'New password (10 to 128 characters): ' PRANATA_SEED_PASSWORD; echo
read -r -s -p 'Access Link: ' PRANATA_SEED_ACCESS_LINK; echo
export PRANATA_SEED_USERNAME PRANATA_SEED_PASSWORD PRANATA_SEED_ACCESS_LINK
just seed demo https://<staging-domain>
unset PRANATA_SEED_PASSWORD PRANATA_SEED_ACCESS_LINK
```

The username is `pranata_admin_username` of the staging host. If you already
redeemed the link and set a password in the browser, press Enter at the Access
Link prompt and give that password instead. Afterwards, sign in at `/masuk`
with the same username and password.

| Exit status | Meaning |
| ----------- | ------- |
| 0           | The demo content is in. |
| 3           | The Installation already has a Village. Nothing was written. |
| 1           | Anything else; the message says what failed. An Installation with `real` is refused before any demo content is written, but if you gave an Access Link, it is used up by then and the password is set. If the message says the Installation "now holds part of the demo content", start again on a fresh Installation (a new or rebuilt VPS). |

### Choose the map tiles

The village map on the public site draws its background from a tile source,
chosen in the admin under Desa, Pengaturan desa, card "Peta", field "Sumber
peta":

- **OpenStreetMap** (`openstreetmap`) is the default.
- **Citra satelit (Esri)** (`esri_world_imagery`) shows Esri's World Imagery.
  Choose it only after you have read Esri's terms of use for that layer: the
  "Terms of use" section of the
  [World Imagery item](https://www.arcgis.com/home/item.html?id=10df2279f9684e4a9f6a7f08febac2a9),
  which refers to the
  [Esri Master License Agreement](https://www.esri.com/en-us/legal/terms/master-agreement).
  Whether the village's site may use it is your decision.

Either way the map always shows the source's attribution in its corner, and
it cannot be turned off. For Esri it reads "Tiles © Esri — Source: Esri,
Vantor, Earthstar Geographics, and the GIS User Community".

## Lost Access Link or failed first run

Three situations need this:

- the link was lost or expired before the Administrator used it;
- the first run stopped before it created the Administrator (the error says
  so);
- the first run stopped later, after it created the Administrator. The link
  was printed before the failure: look for it in `~/pranata-provision.log`.
  Running `just provision <host>` again prints no new link, because a User now
  exists.

After fixing the cause, and if you have no usable link, create an
Administrator again:

```sh
just create-admin <host> <username> "<Display Name>"
```

For example `just create-admin <host> admin "Village Administrator"`. It prints
a new Access Link in the same way. It needs the vault password like the other
recipes (see [Set up the vault password](#set-up-the-vault-password)): before
it creates the User it checks the Installation as a deploy does, and those
checks read encrypted secrets from your inventory. Username rules are the same
as above. If the username already exists, the command fails with the reason;
pick another username.

While an Administrator can still sign in, this command is not needed: they
issue a new link to an existing User on the Users screen (Pengguna, row menu,
"Buat tautan akses"), after confirming their own password.

## A locked account

Ten wrong passwords for one username within 15 minutes lock that account for
the rest of the window, even for the right password. The sign-in screen then
says there were too many attempts. To get back in, do one of these:

- Sign in with a Passkey, if the User has one. A Passkey sign-in does not
  depend on the password count.
- Ask another Administrator for an Access Link. Redeeming it sets a new
  password and clears the count.
- Wait 15 minutes from the oldest failed attempt.
- If no Administrator can sign in, create a new Administrator on the server
  with `just create-admin <host> <username> "<Display Name>"` (see the section
  above), then use that account.

Sudo Mode (the password confirmation before sensitive changes) has its own
counter: ten wrong Sudo passwords lock only Sudo, and a locked sign-in does not
block a signed-in Administrator's admin writes. Each counter clears when its own
check succeeds.

## A taken-over account

If someone else may be using a User's account, for example with a stolen
password or Passkey, recover it on the Users screen (Pengguna) in this order:

1. Issue the User a new Access Link (row menu, "Buat tautan akses"). This
   revokes any earlier unused link.
2. The person redeems it. That sets a new password and ends every session of
   the account.
3. Remove all of the User's Passkeys (row menu, "Hapus semua passkey"). This
   also ends every session again, together with any Passkey registration still
   in progress, so an intruder who signed in with a stolen Passkey after step 2
   is signed out too.

Removing the Passkeys first is not enough: whoever knows the old password can
sign in again and register a new Passkey before the person resets it. If the
person cannot redeem a link straight away, deactivate the account first
("Nonaktifkan"; this ends its sessions and revokes its links), remove its
Passkeys, and reactivate it and issue a link when the person is ready.

## Deploy a new version

Releases are published as images and listed on the
[releases page](https://github.com/dodoarmando/pranata/releases), with their
changes. Updates at a glance:

| To                                          | Run or read                                                    |
| ------------------------------------------- | -------------------------------------------------------------- |
| Move one Installation to a release          | `just deploy <host> <version>`                                 |
| Move every Installation, one at a time      | `just deploy all <version>` ([Several Installations](#several-installations)) |
| Go back one release                         | `just rollback <host>` ([Manual rollback](#manual-rollback))   |
| Go back more than one release               | Restore a backup ([Going back more than one release](#going-back-more-than-one-release)) |

Rollback is supported one release back only (D-50). Anything older needs the
backup you took before the deploy, so take one first.

### Back up before a deploy that migrates

The nightly backup can be almost a day old. Before any deploy that migrates the
database, back up each host by hand, so that you can return to the data as it
was right before the deploy. To see whether a release migrates, compare the
migrations of the running version (`/api/healthz` shows it) and the new one in
your clone of the repository:

```sh
curl -s https://<your-domain>/api/healthz
git fetch --tags
git diff --stat v<running-version> v<new-version> -- apps/api/migrations
```

If it lists any file, the release migrates. When in doubt, back up anyway. From
your computer:

```sh
ssh <ansible_user>@<vps-ip> 'sudo -u pranata -H \
  env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) \
  systemctl --user start pranata-backup.service'
```

The command returns when the backup is done, and fails if the backup failed.
Then note the ID of the newest snapshot and the version it was taken with, as
in [Run a backup now and list snapshots](#run-a-backup-now-and-list-snapshots).

### Deploy

First move your checkout to the new release's tag, and read the guide in it
for anything new:

```sh
git fetch --tags
git checkout v<new-version>
just infra-tools
```

The newer checkout can still return a host to the release before it (see
[Manual rollback](#manual-rollback)), so keep it after the deploy. Then move
the Installation:

```sh
just deploy <host> <version>
```

for example `just deploy <host> 0.2.0`, or `just deploy all 0.2.0` for every
Installation in the inventory (see [Several Installations](#several-installations)).

For each host the deploy pulls the new images first (a missing tag changes
nothing), restarts the API, whose start first applies the database migrations
in the `pranata-migrate` unit, restarts the web
server, and then waits until `/api/healthz` reports the new version and the web
server answers. The wait lasts `pranata_health_timeout` seconds, 120 by default.

Afterwards, set `pranata_version` in your inventory to the new version so that
provisioning does not warn about a mismatch.

Release 0.12.0 stores the [figures for the public site](#the-figures-on-the-public-site)
but does not show them. A village that locked its data under it shows them as
soon as a later release with the page `/penduduk` is deployed. Tell the village
head before that deploy.

A deploy changes the application only. Caddy, the firewall and the backup
scripts stay as the last provision left them. A change to them that the newer
checkout brings, such as the redirect on port 80 that no longer names the
server, takes effect at the next `just provision <host>`, which keeps the
release that runs. It restarts Caddy if its configuration changed, which
interrupts the site for a moment.

A deploy refuses an Installation that was provisioned by an older version of
this repository, before the database had its own network
(`lacks the pranata-db network`). Run `just provision <host>` first, then
deploy.

A deploy, a rollback and `just create-admin` also refuse a locked server
(`is locked: run just unlock`; with `deploy all`, the run ends there) and
whatever `just provision` refuses about `pranata_resident_data`, swap on a disk
with `demo` or `real` included.

### Several Installations

`just deploy all <version>` moves the hosts of the inventory one at a time, in
the order the inventory lists them. After each host it prints every host that
has the new version so far:

```text
Deployed 0.6.0 to: village-a, village-b
```

The first host that fails its health check (and is rolled back), or that
Ansible cannot reach, ends the run. Ansible names it in a `fatal: [<host>]`
line and in the recap at the end. The hosts before it keep the new version;
the hosts after it are not touched and keep running their old version.

Fix the cause, then move the rest. `just deploy <host> <version>` moves one
host; `just deploy all <version>` again is fine too. A host that already runs
the version is restarted on it once more, and keeps the version it ran before
as the one `just rollback` returns to.

### When the health check fails: automatic rollback

The deploy returns the host to the version it ran before and ends with:

```text
Deploying <version> failed its health check; rolled back to <previous>.
```

The site is on the old version again. Find out why the new one did not start
before you retry. On your computer, log in to the VPS:

```sh
ssh <ansible_user>@<vps-ip>
```

Then, on the VPS as your sudo user:

```sh
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) \
  journalctl --user -u pranata-api --since "30 minutes ago"
```

If that prints `No journal files were found` or nothing, read the system
journal instead (see [Where the logs are](#where-the-logs-are)).

A failed migration of the new version stays in the log of that run
(`journalctl --user -u pranata-migrate`). The schema
is designed so that the previous version keeps working on it, so the rollback is
safe. Report the failure, and deploy again only with a release that fixes it.

### When the rollback fails: ROLLBACK FAILED

If the previous version cannot start either, the deploy (or a
[rollback](#manual-rollback)) ends with:

```text
ROLLBACK FAILED on <host>: still on <version>; site may be down. Previous version was <previous>.
```

Act at once, the site may be down:

1. Open `https://<your-domain>` and check, then log in to the VPS from your
   computer with `ssh <ansible_user>@<vps-ip>`.
2. Read the state and logs, on the VPS as your sudo user:

   ```sh
   sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) \
     systemctl --user status pranata-api pranata-web pranata-caddy pranata-postgres
   sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) \
     podman logs pranata-api
   ```

3. Fix the cause. Typical ones are a full disk (`df -h / /home/pranata`), an unreachable image
   registry, Postgres not running, or a failed migration
   (`journalctl --user -u pranata-migrate`, in the `pranata` shell).
4. On your computer, run `just deploy <host> <previous>` again with the
   previous version from the message. If that is healthy, the site is back.

If you cannot find the cause, see [Restore from a backup](#backups-and-restore).

### Manual rollback

You can go back to the previous release on purpose, for example when a problem
shows up after a deploy that passed its health check:

```sh
just rollback <host>
```

Every deploy records the version the host ran before in
`~pranata/.pranata-version` on the VPS. `just rollback` moves the host back to
that version, with the same health check as a deploy, and records the version
it left in its place. Running `just rollback <host>` a second time therefore
returns to the newer release. When it is done it prints:

```text
Rolled back <host> from <version> to <previous>.
```

If the recorded version fails its health check, the host returns to the
version it left and the run ends with
`Rolling back to <previous> failed its health check; returned to <version>.`
If that fails too, it ends with `ROLLBACK FAILED` (see above). A deploy or
rollback that fails and returns leaves the recorded version as it was, so
`just rollback` still means one release back.

A host that no deploy has moved yet has no recorded version, and the rollback
stops with:

```text
no recorded previous version on <host>; deploy a version with just deploy instead
```

Then name the version you want: `just deploy <host> <version>`. A recorded
version that is the one the host runs stops it too, with
`the recorded version on <host> is the one it runs; nothing to roll back to`.

Rolling back never undoes database migrations. The migrations follow an
expand/contract scheme so that the previous release still runs on the newer
schema, but this is only guaranteed for one release back (D-50). For an older
release, or if you need the data as it was, restore a backup instead (see
[Going back more than one release](#going-back-more-than-one-release)).

Release 0.12.0 does not show the public figures. After a rollback to it, the
page `/penduduk`, its menu entry and the home page section are gone. The stored
figures are kept, and show again when you deploy the newer release.

Release 0.11.0 has no events, no recap and no books. After a rollback to it, an
Installation whose [data is locked](#lock-the-initial-data) keeps everything
that was recorded, but until you deploy the newer release again:

- Staff can look residents up and print lists, but change none of them: every
  such save answers that the data is locked. Let them write events down on
  paper.
- Someone whose arrival or birth was voided is shown as a person who left.
- The Audit Log shows a few kinds of record by their English names.
- Deleting an RT where nobody lives now, but which a recorded change names, ends
  in a general error. Nothing is deleted or lost.

### Going back more than one release

Do not deploy a release older than the previous one over a newer schema: it
may not run on it, and nothing undoes a migration. Restore instead the backup
you took before the deploy (see
[Back up before a deploy that migrates](#back-up-before-a-deploy-that-migrates))
onto a **new VPS** running the older release. Never restore onto the VPS that
serves the village now.

1. Check out the older release's tag (`git checkout v<older-version>`, then
   `just infra-tools`) and set `pranata_version` for the host to that release,
   the one the backup was taken with.
2. Follow [Disaster restore onto a fresh VPS](#disaster-restore-onto-a-fresh-vps)
   on the new VPS, with that snapshot's ID in place of `latest`.

A release from before encrypted servers ignores `pranata_encrypted_home` and
provisions **without encryption, without a word**. Never do that with an
Installation that holds residents.

Everything written after that backup is lost. The restore points the domain
at the new VPS (its step 1); keep the old VPS, untouched, until the new one
serves the site, then delete it.

## Backups and restore

### What runs

Three systemd timers run as the `pranata` user (all persistent, so a VPS that
was off catches up; an encrypted one runs none until it is unlocked):

| Timer                          | When                                    | What                                                                     |
| ------------------------------ | --------------------------------------- | ------------------------------------------------------------------------ |
| `pranata-backup.timer`         | daily at 02:00, up to 30 minutes late   | dumps the database and backs up the dump and the media directory with restic |
| `pranata-restore-check.timer`  | monthly, day 1 at 04:00                 | restores the latest dump into a scratch database, counts the Village rows, drops it |
| `pranata-disk-check.timer`     | hourly                                  | checks that `/`, and an encrypted home, are at most 80 % full            |

Snapshots are tagged `pranata` and encrypted with `pranata_restic_password`
before they leave the VPS. Retention is 7 daily, 4 weekly and 12 monthly
snapshots (`pranata_backup_keep`): the newest snapshot of each of the newest 7
days, 4 ISO weeks and 12 months, plus the oldest snapshot while the repository
spans fewer than 12 months. The rest are pruned after each backup.
`backup.sh --forget-only` applies the policy without taking a backup, and
`just infra-test` checks it against 130 snapshots over 15 months. Before each
backup the script runs `restic unlock`, which removes the lock that an
interrupted restic left in the repository.

One snapshot is never pruned: the one with the second tag `before-lock`, taken
[right before the lock](#lock) of the residents' data. Remove it once the first
month is marked as sent. In the `pranata` shell (below), take its ID from
`restic snapshots --tag before-lock` and run `restic forget --prune <ID>`.

The whole media directory is backed up, the private originals and the public
image variants, together with the database.

The signed books of the population lie in the database, so every backup holds
them. Once a village [closes its months](#every-month), the database and its
backups grow each month by two PDFs and the stored recap.

For the commands below, log in to the VPS as your sudo user and open a shell as
the `pranata` user (its login shell is disabled, so use `sudo` like this). This
guide calls it the `pranata` shell (on an encrypted server,
[unlock it](#after-a-reboot-unlock-it) first):

```sh
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) bash
cd ~
while IFS= read -r line; do export "$line"; done < ~/.config/pranata/backup.env
```

`-H` sets `HOME` to `/home/pranata`, where Podman, systemd and restic keep the
user's settings; without it `sudo` may keep your own home directory, and
Podman then fails or looks in the wrong place. `XDG_RUNTIME_DIR` lets
`systemctl --user` and `journalctl --user` find the user's own systemd. Every
`sudo -u pranata` command in this guide uses both.

The last line loads the repository address, password and bucket key that the
timers use. It takes every line as it is, so a space, `;` or `$` in a password
does no harm.
Leave the shell with `exit`, which also forgets those variables.

### Run a backup now and list snapshots

In the `pranata` shell (see [What runs](#what-runs)):

```sh
systemctl --user start pranata-backup.service
journalctl --user -u pranata-backup.service -n 20
restic snapshots --tag pranata
```

Each snapshot has an ID, a time and the paths it holds: the dump
`/home/pranata/.local/state/pranata/backup/pranata.dump` and
`/home/pranata/media` (`originals/` and `public/`). Run the restore check on demand with
`systemctl --user start pranata-restore-check.service`.

### Inspect a backup in a scratch database

Use this to look at old data, or to prove a backup is good, without touching the
live database. It is the manual version of the monthly restore check. In the
`pranata` shell (see [What runs](#what-runs)):

```sh
podman exec pranata-postgres psql --username postgres --dbname postgres \
  --command "CREATE DATABASE pranata_scratch"

restic dump --tag pranata latest \
  /home/pranata/.local/state/pranata/backup/pranata.dump |
  podman exec --interactive pranata-postgres pg_restore --username postgres \
    --dbname pranata_scratch --no-owner --no-privileges --exit-on-error

podman exec pranata-postgres psql --username postgres --dbname pranata_scratch \
  --command '\dt' --command 'SELECT count(*) FROM village'
```

To use an older snapshot, replace `latest` with the ID from `restic snapshots`.
Look around with `psql` in the same way, then remove the scratch database:

```sh
podman exec pranata-postgres psql --username postgres --dbname postgres \
  --command "DROP DATABASE pranata_scratch WITH (FORCE)"
```

### Disaster restore onto a fresh VPS

Use this when the VPS is lost, or corrupted beyond repair. You need your private
inventory (with the restic and database secrets), the bucket, and a new VPS.
Provisioning is automated; the restore itself is a manual runbook. The scratch
restore above is exercised by the project's infra test, but this full procedure
is not rehearsed by CI, so practice it on a scratch VPS before you need it (see
[Rehearse a disaster restore](#rehearse-a-disaster-restore)).

**Run every step below on the new VPS only, never on a VPS that still serves the
village.** Step 5 deletes the database it finds there.

1. Create the new VPS and the sudo user as in [Before you start](#before-you-start).
   Point the domain's DNS record at its IP address and update `ansible_host` in
   the inventory. Keep every secret in the inventory unchanged, in particular
   `pranata_restic_repository`, `pranata_restic_password` and
   `pranata_restic_env`, and the database passwords. Set `pranata_version` to
   the release the backup was taken with, or a newer one (see the end of this
   section). For an encrypted server, first turn off swap there
   ([step 5](#before-the-first-provision)); add the phones' keys again
   [afterwards](#let-a-phone-or-a-second-person-unlock). A second disk has
   another name on the new VPS: put it in `pranata_encrypted_home_device`
   ([step 6](#before-the-first-provision)).
2. Run `just provision <host>`. It installs everything and starts an empty
   Installation. Because there is no User yet, it also creates a new
   Administrator and prints an Access Link. Ignore that link: the restore
   replaces that data. The run finds the existing restic repository in the
   bucket and keeps it. Go straight on: from 02:00 the new, empty server would
   back itself up into that repository, until step 4 stops the timer.
3. On the VPS, open the `pranata` shell as in [What runs](#what-runs), then
   check that the snapshots are visible:

   ```sh
   restic snapshots --tag pranata
   ```

   Note the ID of the snapshot to restore. The commands below use `latest`, the
   newest snapshot; to restore another one, put its ID in place of `latest` in
   steps 5 and 6. Do so if the newest one is of the new, empty server.
4. Steps 4 to 7 run in the same `pranata` shell. Stop the API and the web
   server, so nothing writes to the database, and the backup timer:

   ```sh
   systemctl --user stop pranata-web.service pranata-api.service pranata-backup.timer
   ```

5. Replace the database with the dump. This deletes the empty database that
   provisioning created, so the command first checks that it is that empty
   one: it goes on only if the database holds no Village, and otherwise stops
   without changing anything. The dump holds no database roles, so it is
   restored as the `pranata_owner` role that provisioning already created:

   ```sh
   set -o pipefail
   if [ "$(podman exec pranata-postgres psql --username postgres --dbname pranata \
         --tuples-only --no-align --command 'SELECT count(*) FROM village')" = 0 ]; then
     podman exec pranata-postgres psql --username postgres --dbname postgres \
       --command "DROP DATABASE pranata WITH (FORCE)" \
       --command "CREATE DATABASE pranata OWNER pranata_owner" &&
       restic dump --tag pranata latest \
         /home/pranata/.local/state/pranata/backup/pranata.dump |
       podman exec --interactive pranata-postgres pg_restore --username postgres \
         --dbname pranata --no-owner --role pranata_owner --single-transaction
   else
     echo 'STOP: this database holds a Village, or could not be read. Nothing was changed.'
   fi
   ```

   Unless it prints `STOP`, run `echo $?` right after the block. It must print
   `0`: with `set -o pipefail`, the pipe fails when `restic dump` fails, not only
   when `pg_restore` does. Any other number means the restore did not complete,
   and left the database empty. Run `systemctl --user start pranata-api.service`,
   which sets it up again, then begin again at step 4.

   If it prints `STOP`, nothing was changed in the database. Make sure that you
   are on the new VPS. On any other, step 4 has stopped a village's site: start
   it again with the `systemctl --user start` command of step 7, then leave. On
   the new one, an earlier try that stopped half-way leaves a database that
   cannot be read: start the API as above and begin again at step 4. If `echo $?`
   had already printed `0`, the data is in: go on with step 6. In any other case,
   do not go on.
6. Restore the media directory (`originals/` and `public/`). They belong to a
   subordinate user id, so restore them from inside the user namespace, as the
   backup reads them:

   ```sh
   podman unshare restic restore --tag pranata latest \
     --include /home/pranata/media --target /home/pranata/restore-tmp
   podman unshare mkdir -p /home/pranata/media
   podman unshare cp -alf /home/pranata/restore-tmp/home/pranata/media/. \
     /home/pranata/media/
   podman unshare rm -rf /home/pranata/restore-tmp
   ```

   `cp -al` makes links, not a second copy, so the files do not need their space
   twice. If this step stops half-way, run it again from the first command.

   If the snapshot has no media directory (nothing had been uploaded yet), the
   restore finds nothing to include; skip this whole step.
7. Start the services and check the site:

   ```sh
   systemctl --user start pranata-api.service pranata-web.service pranata-backup.timer
   exit
   ```

   Then open `https://<your-domain>` and sign in with an account from the
   backup. The Administrator that provisioning created is gone, and so are its
   sessions and Access Link. Open a news photo and a document too, and go on
   with step 8 only when they are there, because its backup can replace the old
   server's snapshot of the same day. If they are not, do not back up: repeat
   from step 6 if only the files are missing, else from step 4 with the right ID
   (if step 5 then says `STOP`, reinstall the new VPS and start at step 1).
8. Open the `pranata` shell again (step 3), start a backup
   (`systemctl --user start pranata-backup.service`) and confirm with
   `restic snapshots --tag pranata` that a new snapshot appears. On an encrypted
   server, then [try the passphrase from the
   paper](#after-the-first-provision-try-the-paper), and restore again if it
   made you reinstall the VPS.

What is not automated, and what to expect:

- Everything written after the last backup, up to a day, is lost. If the village
  sent a monthly recap in that time, or recorded an event, go on with [After
  restoring an older backup](#after-restoring-an-older-backup).
- The restore needs the same release in the images as the dump was made with, or
  a newer one: a newer release migrates the restored database when the API
  starts in step 7. If the inventory's `pranata_version` was older than the
  dump, the API does not start in step 7; deploy the right version with
  [Deploy](#deploy-a-new-version).

### Rehearse a disaster restore

Rehearse the restore once before you rely on the backups, and again every year
or after a large change. The rehearsal restores the real backup onto a scratch
VPS and leaves the village's Installation and its bucket alone. With real
residents, the scratch VPS and the rehearsal bucket must be in Indonesia too.
The rehearsal entry, a copy of the village's, is encrypted if the village's is.

The scratch Installation gets **its own restic repository**, in a second,
empty bucket. Never give it the village's `pranata_restic_repository`: its
timers start when it is provisioned, and its scheduled backup and retention
would then write into, and prune, the village's repository. You copy the
village's latest snapshot into the scratch repository instead and restore
from there.

- [ ] Create a scratch VPS that meets the same requirements, and its sudo user
  (see [Before you start](#before-you-start)). Point a scratch name, such as
  `restore-test.<your-domain>`, at it.
- [ ] At the village's bucket provider, create a second, empty bucket for the
  rehearsal, and an access key that can list and read the village's bucket
  and list, read, write and delete in the rehearsal bucket. Read-only on the
  village's bucket is enough because the copy below runs with `--no-lock`.
  (`restic copy` uses one key for both buckets, so both must be at the same
  provider.)
- [ ] In the inventory, copy the village's host entry to a new host, for
  example `<host>-rehearsal`, and change in it:
  - `ansible_host` and `pranata_domain` to the scratch ones;
  - `pranata_version` to the version the village runs;
  - `pranata_restic_repository` to the rehearsal bucket,
    `s3:https://<s3-endpoint>/<rehearsal-bucket>`;
  - `pranata_restic_env` to the rehearsal key (encrypted as before);
  - set `pranata_monitor_ping_urls: {}` in the rehearsal entry, so the
    scratch never reports for the village. An empty value in the host entry
    also overrides URLs set under the group's `vars:`;
  - on an encrypted server, `pranata_encrypted_home_device` to the scratch
    VPS's disk (or remove it if there is none), and a smaller
    `pranata_encrypted_home_size` if the scratch disk is smaller. Turn off
    [swap](#before-the-first-provision) on the scratch VPS.

  Keep `pranata_restic_password` and the database passwords. While this entry
  exists, do not run `just deploy all` or `just provision all`.
- [ ] Run `just provision <host>-rehearsal`. Ignore the Access Link it prints.
  It creates an empty repository in the rehearsal bucket.
- [ ] On the scratch VPS, open the `pranata` shell (see [What runs](#what-runs))
  and copy the village's newest snapshot into the scratch repository. Both use
  the same restic password:

  ```sh
  export RESTIC_FROM_PASSWORD="$RESTIC_PASSWORD"
  restic --no-lock copy --from-repo s3:https://<s3-endpoint>/<village-bucket> \
    --tag pranata latest
  unset RESTIC_FROM_PASSWORD
  restic snapshots --tag pranata
  ```

  Without `--no-lock`, `restic copy` writes a lock file into the village's
  repository, and a read-only key fails with `unable to create lock in
  backend`. With it, nothing is written there. Run the copy away from the
  village's nightly backup at 02:00, whose retention could remove data the
  unlocked copy is reading; if the copy fails, run it again.
- [ ] Follow steps 3 to 8 of
  [Disaster restore onto a fresh VPS](#disaster-restore-onto-a-fresh-vps) on the
  scratch VPS. They now read and write the rehearsal bucket only.
- [ ] On `https://restore-test.<your-domain>`, check:
  - [ ] the public home page shows the village's name and its recent content;
  - [ ] an image loads: open a News Post or an Album with photos;
  - [ ] a PDF opens: on `/dokumen`, open a Transparency Document;
  - [ ] signing in works: at `/masuk`, with a real account's username and
    password. Passkeys are tied to the village's domain and do not work on the
    scratch name.
- [ ] In the `pranata` shell on the scratch VPS, check the repository you
  copied into and restored from. It must end with `no errors were found`:

  ```sh
  restic check
  ```

- [ ] Write down the date, the snapshot you restored and how long it took, next
  to your inventory.
- [ ] Delete the scratch VPS, its DNS record, the rehearsal bucket and the
  rehearsal key, and remove the `<host>-rehearsal` entry from the inventory.

### Move the backups to another bucket

For example to a bucket in Indonesia, before the first real resident.

1. Create a new, empty bucket as described under [What to buy or
   prepare](#what-to-buy-or-prepare), with a key for that bucket only.
2. In the inventory, put its address in `pranata_restic_repository`, and its key
   and region in `pranata_restic_env`
   ([how](#generate-and-encrypt-the-secrets)). Keep `pranata_restic_password`.
3. Run `just provision <host>`, which creates the repository there. If it stops
   at `Initialise the restic repository`, the address, key or region is wrong,
   and backups fail until it passes.
4. [Run a backup and list the
   snapshots](#run-a-backup-now-and-list-snapshots), in a new `pranata` shell.
   The list must hold **at least one snapshot made since step 3, and none
   older**. If it is empty or the backup failed, delete nothing:
   `journalctl --user -u pranata-backup.service -n 20` says why; fix that and
   repeat this step. If older ones are in it, the server still uses the old
   bucket: delete nothing, correct `pranata_restic_repository` and repeat from
   step 3.
5. Only then, and when you no longer need the older snapshots, delete the old
   bucket and its key.

## Encrypt an Installation that already runs

This is only for an Installation whose home is not encrypted yet. The role never
converts a home in place: you back up, build a new VPS with an encrypted home,
and restore. The site is down from step 2 to the end of step 5. Allow a few
hours, at a quiet time, and do not let them run past 02:00.

Before you start: check out the newest release's tag and run `just infra-tools`
(see [Deploy](#deploy)); prepare the passphrase
([Before the first provision](#before-the-first-provision), steps 1 to 3); and
make sure that the restic password is saved outside the VPS.

1. Tell the staff: nothing may be entered from now until you say so.
2. On the **old** VPS, in the [`pranata` shell](#what-runs), stop the site, back
   up, and check the backup:

   ```sh
   systemctl --user stop pranata-web.service pranata-api.service
   systemctl --user start pranata-backup.service
   restic snapshots --tag pranata
   systemctl --user start pranata-restore-check.service
   ```

   **Write down the ID** of the newest snapshot; its time must be a few minutes
   ago. The last command prints nothing when the check passes. If anything
   fails, go no further: start the site again with
   `systemctl --user start pranata-api.service pranata-web.service`.
3. Switch the old VPS off at the provider. **Do not delete it.** Never let the
   old and the new server run at the same time, as both would write to one
   backup repository. To give up before anything is entered on the new one:
   switch the new VPS off, point the domain and `ansible_host` back, remove what
   step 4 added to the inventory, and switch the old VPS on. Its site comes back
   by itself.
4. In the inventory, add `pranata_encrypted_home: true` and the passphrase
   ([step 4](#before-the-first-provision)).
5. On a **new** VPS, follow [Disaster restore onto a fresh
   VPS](#disaster-restore-onto-a-fresh-vps) from its step 1, with the ID you
   wrote down in place of `latest` in its steps 5 and 6.
6. After the check at the end of that runbook's step 7, [try the passphrase
   from the paper](#after-the-first-provision-try-the-paper), if you have not.
   Then tell the staff that they can go on; from now on, do not give up as step 3
   describes.
7. [Change the backup's credentials](#change-the-backups-credentials).
8. A few days later, delete the old VPS with its disks and snapshots.

If your provider only lets you reinstall the same VPS, that erases the old data,
and the backup is then the only copy. Instead of step 3, after the restore check
has passed, run `restic check` (it must end with `no errors were found`), then
reinstall, and remove the old host key with `ssh-keygen -R <vps-ip>`.

### Change the backup's credentials

Releases from before encrypted servers left the restic password and the bucket
key in the server's journal. So the old disk can still open the backups, the new
ones too, until both are changed. Do all of this in one sitting.

1. Make a new restic password with `openssl rand -hex 32` and save it in your
   password manager **now**, next to the old one.
2. At the bucket's provider, make a second access key for the bucket.
3. On the new VPS, in a new [`pranata` shell](#what-runs), run the command
   below. At `enter new password:` and `enter password again:`, paste the new
   password. Then `exit`: this shell still holds the old one. (If it says
   `wrong password or no key found` instead, it was changed already: go on. If
   it says that the repository is already locked, run `restic unlock` and try
   again.)

   ```sh
   restic key passwd
   ```

4. Encrypt the new password and the new key into the inventory, in place of the
   old ones ([how](#generate-and-encrypt-the-secrets)).
5. Run `just provision <host>`. Until it has run, the server's backups fail. If
   it stops at `Initialise the restic repository`, the password or the key in
   the inventory is wrong.
6. [Run a backup and list the snapshots](#run-a-backup-now-and-list-snapshots):
   there is a new one, and the older ones are still there.
7. Only now, revoke the old access key at the provider, and replace every
   other copy of the old restic password, the paper included.

## Enlarge the encrypted home

This is only for an encrypted server, when the disk check says that
`/home/pranata` is full. The site is down from step 3 to step 6.

1. [Back up](#run-a-backup-now-and-list-snapshots). If that fails because the
   home is full, run `podman image prune -f` in the `pranata` shell to free some
   space, and try again.
2. Enlarge the disk at the VPS provider: the VPS's disk, or the second disk that
   holds the volume.
3. Run `sudo reboot`, and **leave the server locked**.
4. With a volume in a file, check that `df -h /` shows the larger disk. If it
   does not, unlock the server, ask the provider how to grow the partition, and
   go no further.
5. Only with a volume in a file: make the file larger. `<size>` is the **new
   total** in GiB, not what you add, and it must leave at least 10 GB of `/`
   free. So at most: the present size (`sudo ls -lh /var/lib/pranata/home.luks`)
   plus `Avail` of `df -h /`, minus 10. Never use `truncate`, and never make the
   file smaller.

   ```sh
   sudo fallocate --length <size>GiB /var/lib/pranata/home.luks
   ```

   If it answers `fallocate: fallocate failed: No space left on device`, the
   data is untouched, but the file has grown until `/` is full, and a smaller
   size does not shrink it. Enlarge the VPS's disk at the provider by at least
   10 GB more, `sudo reboot`, check `/` as in step 4, and go on with step 6.

6. Unlock it, then grow the file system:

   ```sh
   sudo pranata-unlock
   sudo resize2fs /dev/mapper/pranata-home
   df -h /home/pranata
   ```

   The last command shows the new size. Do not run `sudo e2fsck -f` here: it is
   only for a home that is not mounted, and this one is.
7. If the inventory sets `pranata_encrypted_home_size`, put the file's size
   there, in whole GiB, as `sudo ls -lh /var/lib/pranata/home.luks` shows it: a
   rebuilt server uses it.

## Before the first real resident

Only for an Installation that will hold the village's own residents. Complete
all of it before anyone types or imports the first one:

- [ ] The VPS and the backup bucket are in Indonesia (PP 71/2019 art. 20), and
  so is any scratch server that receives a restore, with its bucket. A bucket
  elsewhere: [move the backups](#move-the-backups-to-another-bucket).
- [ ] The home is encrypted ([An encrypted server](#an-encrypted-server)).
- [ ] The passphrase and the restic password are each kept in two places, not
  only on the server or on one computer.
- [ ] Someone other than the operator has [unlocked the
  server](#after-a-reboot-unlock-it) once, with the passphrase from the paper.
- [ ] A [restore was rehearsed](#rehearse-a-disaster-restore).
- [ ] The village has named who answers for personal data (UU 27/2022 art. 53).
- [ ] The office knows how it checks the identity of someone who asks for their
  own data.
- [ ] The server never held `demo` residents. A village that is on `demo` starts
  over on an empty Installation, because the two never mix: a new or rebuilt
  VPS with a new, empty bucket, and nothing restored from the demo's backups.
  Website content entered on the `demo` server, such as news, photos and
  documents, is lost with it.
- [ ] Set `pranata_server_country: ID`, `pranata_backup_country: ID` and
  `pranata_resident_data: real` in the inventory, and run
  `just provision <host>`.

After that, and before the first resident is typed or imported, set the Roles
under Sistem, **Peran**. The three Permissions for residents appear there only
once the switch is on.

- [ ] Each User's Role has no more of them than their work needs
  ([below](#who-may-see-residents)).

### Who may see residents

A Role grants these under Sistem, **Peran**. Each includes the ones above it.

| Permission in the admin    | Allows                                                   | Give it to |
| -------------------------- | -------------------------------------------------------- | ---------- |
| **Melihat data penduduk**  | See people, Families, events, Temporary Stays and the monthly recap, with NIK and family card numbers masked. Print Check Lists, resident lists without those numbers, and the books B.2 and B.3. B.2 holds names and birth dates. | Staff who only look people up. |
| **Melihat NIK dan nomor KK** | Also show full numbers, and print what holds them: the books B.1 and B.4, a list with numbers, or one resident's data and history. These prints need the password confirmed again. | Staff who write letters, or answer a resident who asks for their own data. |
| **Mengelola data penduduk** | Also type, import and change residents, mark an RT as checked, lock the initial data, record events, and close and send a month. | Staff who keep the data. |

An Administrator has all three. The Audit Log (**Log audit**) records every
time full numbers are shown and every print about residents, and also a search
for a complete NIK or family card number that finds somebody, when the one
searching lacks **Melihat NIK dan nomor KK**.

A User with any of the three is signed out 12 hours after signing in, however
they signed in; "Ingat saya" does not apply to them. Tell the staff, so that it
does not surprise them.

### Switching residents off again

Setting `pranata_resident_data` from `real` or `demo` back to `off` and running
`just provision <host>` hides the residents and **deletes nothing**. The menu
Kependudukan disappears, nobody can open, change or print them, and the Audit
Log no longer shows their details. They stay in the database, and every
backup goes on holding them. So keep protecting the server and its bucket as
before: the encryption, the passphrase and the location in Indonesia are still
needed. The public page `/penduduk`, its menu entry and the home page section
go too, but the web server keeps copies of pages with the figures, and can
serve an old one for up to 24 hours when a new one cannot be made. So after the
provision, restart it, in the `pranata` shell (see [What runs](#what-runs)):

```sh
systemctl --user restart pranata-web.service
```

Its cache is in memory, so the figures are gone at once. Setting the old value
again brings everything back. Never switch from
`real` to `demo` or the other way round
([why](#the-population-screens-say-resident_data_mode_mismatch)).

## Fill the village from Prodeskel

Prodeskel's list of family members fills most of a village at once. It is old
and partly wrong, so every RT is still checked on paper afterwards. You need a
User with **Mengelola data penduduk**. First, every Hamlet, RW and RT of the
village must be under Desa, **Wilayah**: a Family whose RT is not there is not
taken over. Adding them needs **Mengelola data desa**, so ask a User who has it,
such as an Administrator.

1. **Download the XLS of family members** from Prodeskel: menu **DDK**, then
   **KK dan Anggota Keluarga**, button **XLS**, wait for "File berhasil
   dibuat", then **Download**.
2. **Do not open and save it in Excel.** Excel keeps 15 digits of a number, so
   the last digit of a NIK can be lost for good.
3. In the admin open Kependudukan, **Data awal**, **Impor dari berkas**, and
   choose the file. It is checked at once, and nothing is recorded yet. The
   file may be at most 10 MB, with its people on one sheet.
4. If the file uses words that Pranata does not know, such as another spelling
   of a Hamlet, they are listed under **Cocokkan**. Say what each means, then
   press **Periksa lagi**.
5. Under **Hasil**, press **Ambil … keluarga** and confirm. A number that is
   unusable, such as one without 16 digits or one that starts with 0, is left
   empty and listed; fill it in later from the family card. Read these notes
   before you close or reload the page, which forgets them. Afterwards, find who
   has no NIK under **Penduduk**, **Saring**, **NIK**, **Belum diisi**, and the
   Families without a card number under **Keluarga**, **Saring**, **Nomor KK
   belum diisi**.
6. Type the Families listed under **Perlu diketik**: **Ketik** opens a form
   filled with what the file holds. Correct it from the family card and press
   **Simpan**. Someone who stands in the file twice with the same NIK and name,
   such as a married child still on the parents' card, puts both Families on
   this list; keep them in the Family they belong to now, and remove their row
   from the other one.
7. **Delete the file from the computer**, also from the recycle bin, and every
   copy of it that was sent by chat or email. It holds the whole village's
   NIKs.

You can choose the same file again, for example to go on typing: Families that
are recorded already are recognised and left alone. Those that you changed since
may not be recognised, so look at the number under **Siap diambil** before you
press **Ambil … keluarga** a second time. If it is higher than you can explain,
do not press it:

- A Family that you deleted is ready to be taken over again.
- So is a Family without any usable number whose head's name or birth date you
  corrected. Taking it over records it twice.
- A Family whose card number you corrected comes back under **Perlu diketik**.
  It is recorded already: skip it.

An import cannot be undone in one step. The same screen also reads OpenSID's
resident export and the list that the regency's civil registry exports from
SIAK.

**Then print a Check List per RT.** In **Data awal** open an RT, press **Cetak
daftar periksa**, choose F4 or A4, **Siapkan PDF**, **Buka PDF**, and print. It
holds names and birth dates but no NIK or family card number. The RT head marks
what is wrong and who is missing. Correct the data, then tick **Sudah diperiksa
ketua RT**. A Family that changes after the tick is shown at its RT.

When every RT with Families is ticked, [lock the data](#lock-the-initial-data).
After that there is no import and no **Data awal** any more.

## Lock the initial data

The lock ends the first entry. The people and Families of that moment become the
opening figures of the first monthly recap. From then on nobody is added,
removed or moved by typing: every birth, death, arrival, departure and move is
recorded with its date. You need a User with **Mengelola data penduduk**.

The lock also puts the [figures on the public
site](#the-figures-on-the-public-site), at once and without another step.

**What cannot be undone.** The lock can be undone only until something is
recorded after it, which can be the same day. From then on it is final: no
import, no deleting of a person or a Family, and no other first month. Voiding
that first record does not bring the undo back. The only way back is then to
restore a backup from before the lock onto a new VPS, which loses everything
written since, on the website too.

### Choose the moment and the first month

The first month can only be this month or the next. The figures of the lock
count as the opening figures of the first month, whatever the day, so lock
around the turn of a month:

| When you lock | **Bulan pertama yang direkap** | What the data must hold |
| ------------- | ------------------------------ | ----------------------- |
| In the first days of a month | This month | Everyone as at the end of last month. Leave out what happened this month, and record it as events after the lock. |
| In the last days of a month, while this month's report is still made the old way | The next month | Everyone as they are now, with what happened this month included. |

A birth that is typed into **Data awal** in this month and then locked with this
month as the first is already in the opening figures, and is not counted as a
birth. An event that happens after the lock but before the first month begins is
counted in the first month, with a note; leave it out of the last report that is
made the old way, or it is reported twice.

### Before the lock

- [ ] A [restore was rehearsed](#rehearse-a-disaster-restore) from a backup of
  this Installation.
- [ ] Every RT with Families was checked on paper by its RT head, the data was
  corrected, and **Sudah diperiksa ketua RT** is ticked.
- [ ] Kependudukan, **Data awal**, card **Kunci data awal** says "Semua syarat
  sudah terpenuhi." Until then it lists what blocks the lock: an RT that is not
  ticked, a Family without a head, a person without a birth date or citizenship.
- [ ] You have looked at what the card lists below that. An RT that changed
  since it was checked, and people without a NIK, do not block the lock. A NIK
  can be filled in later.
- [ ] The numbers of people and Families in the dialog agree with what the
  village expects. If they differ from the last report that was sent, the office
  knows why: the next report starts from the new figures. Compare them now: the
  lock makes them public.
- [ ] The village head and the secretary have a Tenure under Desa, **Perangkat
  desa**. They sign the books. Pranata takes as secretary the first Position
  whose name begins with "Sekretaris".

### Lock

1. Ask everybody to stop changing residents for a moment.
2. Right before the lock, [run a backup and note its
   ID](#run-a-backup-now-and-list-snapshots). Then keep this one for good, in the
   same `pranata` shell:

   ```sh
   restic tag --add before-lock <ID>
   ```

   Without the second tag, a later backup of the same day replaces it, because
   only the newest of a day is kept. The nightly run counts too: it starts at
   02:00 by the server's clock, which is 09:00 WIB on a server set to UTC
   (`date` shows the zone). With the tag, this backup is in a group of its own,
   which other backups do not touch. Tagging changes the ID, so note the new one
   from `restic snapshots --tag before-lock`. The backup holds residents' data
   and stays until someone [removes it](#what-runs), once the first month is
   marked as sent.
3. In **Data awal** press **Kunci data awal**. Read the dialog, choose **Bulan
   pertama yang direkap**, press **Kunci data awal** again, and confirm your
   password when it asks.
4. **Data awal** leaves the menu; **Peristiwa** and **Rekap bulanan** appear.
   Before anyone records anything, open **Rekap bulanan** and compare the
   figures once more. If the first month is the next one, the list is still
   empty and says so. Then open `https://<your-domain>/penduduk` and see what
   visitors see.

### The figures on the public site

The page **Data Penduduk** (`/penduduk`, in the menu under Data Desa) and a
section of the home page show how many people and Families the village has, and
the date the figures hold for. The page also has them per Hamlet, age,
education and occupation; the home page has the totals and the ages. No name,
NIK or family card number is in them. A figure from 1 to 4 reads "kurang dari
5", and other figures can be hidden with it, so that it cannot be subtracted
from a total. In education and occupation, groups that small go into the line
"Lainnya" instead. On a server with `pranata_resident_data: demo` they are
marked "Data contoh".

They are the figures of the lock until a month is [marked as
sent](#close-sign-and-send), and then those of the last sent month. They do not
follow what you record day by day. Before the lock there is no page, no menu
entry and no section.

**Tell the village head this before you lock.** Anyone can note the figures of a
month, and web archives keep copies. By comparing two months, anyone can
sometimes work out a figure from 1 to 4, and someone who knows who moved away or
died can sometimes read that person's education and occupation.

### Undo the lock

Open Kependudukan, **Rekap bulanan** and press **Batalkan penguncian**. It is
there only while the undo is possible. The undo also takes the figures off the
public site. Nobody and nothing is lost: the data can
be typed, deleted and imported again, the ticks of the RTs stay, and you lock
again later.

The undo ends with the first event, move, split or join, and also with the first
correction of someone's sex or citizenship. Another correction, such as a name
or a NIK, does not end it, and neither does a Temporary Stay. If a month was
closed before anything was recorded, open it again first.

## Every month

This is the work of the village staff, once the [initial data is
locked](#lock-the-initial-data). It needs **Mengelola data penduduk**. The home
screen of the admin shows them which months wait, under **Data penduduk**. The
[public figures](#the-figures-on-the-public-site) follow the last month that is
marked as sent.

### Record what happens

Record each change as it reaches the office, with the date on which it happened.
In Kependudukan open **Peristiwa**, or the page of the Family, and press **Catat
perubahan**:

| Choose | For |
| ------ | --- |
| **Kelahiran** | A baby of a Family of the village. The name may follow later; until then the baby is called "Belum bernama". |
| **Kematian** | Someone who died. |
| **Kedatangan** | People who move into the village, as a new Family or into one that is there. Someone who left earlier is found by their NIK: press **Ya, orang yang sama**. |
| **Kepindahan** | People who leave the village, a whole Family or some of it. |
| **Pisah atau gabung keluarga** | Members who get a family card of their own or join another Family, for example after a marriage. |
| **Pindah RT** | A Family that moves inside the village. It is on the page of the Family, and in the list **Keluarga** for several at once. |

- **A saved record cannot be changed, only voided.** Open it in **Peristiwa**,
  press **Batalkan catatan** and give a reason. What it changed goes back to
  what it was, the record stays in sight with the reason, and the void itself
  cannot be taken back. When a newer record depends on it, that one has to be
  voided first; the message links to it.
- **Name, NIK, birth date and the other fields** are corrected with **Ubah** on
  the page of the Family or the person.
- **A corrected sex or citizenship** of someone whom an earlier month counted
  shows in the recap as one person who left and one who arrived. It counts in
  the month in which it is typed, also while the month before is still open. So
  correct it as soon as it is seen.
- **Koreksi pencatatan** is a tick on an arrival or a departure. It is for
  someone who lived here all along and was never recorded, or who was recorded
  and never lived here.
- **The place** of a death, an arrival or a departure is printed when that
  person asks for their own data. Write nobody else's name there.
- **An event that is told late** is recorded with its real date. If that month
  is closed or sent, it counts in the first open month, and the form says in
  which.

People who stay for a while and are not residents, such as workers, are recorded
under **Penduduk sementara**, with **Catat kedatangan** and later **Catat
kepergian**. They count in no recap.

### Close, sign and send

A month can be closed from the first day of the next one, and only when the
month before it is marked as sent; the very first month waits for none. Until a
month is closed, its prints say KONSEP on every page: they are for checking, not
for signing.

1. Open Kependudukan, **Rekap bulanan** and the month. Compare the figures and
   the notes under **Keterangan** with what the office knows. Record what is
   missing first.
2. Press **Tutup bulan**. Choose the paper, F4 or A4, and who signs: **Tanda
   tangan kiri: kepala desa** and **Tanda tangan kanan: sekretaris**. Paper and
   signers are fixed with the closing. Press **Tutup bulan** and wait, at most
   two minutes. Pranata makes both books and keeps them.
3. Press **Cetak buku mutasi** and **Cetak buku rekapitulasi**, print both and
   have them signed. From now on these buttons always give the same stored PDFs.
4. **If something is wrong**, press **Buka lagi**. This deletes the stored
   books, and paper that was printed before no longer counts, signed or not.
   Correct the data, close the month again, print again, and ask for new
   signatures. An event that was forgotten counts in this month only if the
   month is opened again; while it stays closed, the event counts in the next
   one.
5. Send the signed report to the district office (kecamatan) and keep a signed
   copy.
6. **The next step is final.** Once a month is marked as sent, nothing opens it
   again, whatever is wrong in it. So do it only when the report has gone out,
   and read the figures once more. Then press **Tandai terkirim**, fill in
   **Tanggal dikirim**, press **Tandai terkirim** again, and confirm your
   password when it asks. A mistake that turns up later is voided or corrected
   as always, and shows in a month that is still open. This step also puts the
   month's figures on the public site; closing a month or opening it again
   changes nothing there.
7. Tell the maintainer, who [runs a
   backup](#run-a-backup-now-and-list-snapshots) the same day. Without it, a
   server lost before the night takes the sent month with it.

If the screen says that something was recorded meanwhile, or that the month has
changed since it was opened, nothing was closed or sent. Look at the figures
again and repeat the step.

### The books

Kependudukan, **Cetak buku dan daftar** has every book and list:

| Book | Print | Note |
| ---- | ----- | ---- |
| B.1 | **Cetak buku induk** | Everyone who lives in the village, a Hamlet or an RT today, with full numbers. |
| B.2 | **Cetak buku mutasi** | One month: who was born, died, arrived or left. |
| B.3 | **Cetak buku rekapitulasi** | One month: the figures per Hamlet. |
| B.4 | **Cetak buku penduduk sementara** | The Temporary Stays that began in one year, with full identity numbers. |

- B.1 and B.4 show the data of today and are not stored. Only those with
  **Melihat NIK dan nomor KK** see them there.
- B.3 can count more arrivals and departures than B.2 lists. A move to another
  Hamlet and a corrected sex or citizenship are in the figures of B.3 and are
  explained in its notes, but nobody came into the village or left it, so B.2
  does not have them.
- B.1 never prints the code AA for an adopted child. The family card's own list
  has no such word, so an adopted child is recorded as a child and prints as AK.
  The import does the same with "anak angkat". If the village wants it on paper,
  write it in the person's notes, which B.1 prints.

**When a resident asks for their own data**, check who asks, then press **Cetak
data dan riwayat** on that person's page. The print has two tables, "Peristiwa
dan perpindahan" and "Riwayat penggunaan data": what happened to the person, and
what the office did with their data and when. After a void or a late record the
two can differ, and that is right: the second also tells what was taken back.

### After restoring an older backup

A restored backup knows nothing of what was written after it. If a month was
closed or sent in that time, the village and the district hold signed paper that
Pranata no longer has. Bring Pranata up to that paper before anyone records
anything new. You need the signed B.2 and B.3 of each month since the backup,
and what the office kept of each event.

Corrections of a name, a NIK or another field, and Temporary Stays, that were
written after the backup are lost too. Make them again.

Take the oldest month first. Its state is on **Rekap bulanan**:

- **It is closed, and only the sending is missing.** Print both books and
  compare them with the signed paper: the figures, the signers, and the line
  "Dicetak" at the foot of each page, which holds the day of closing. If they
  agree, press **Tandai terkirim** with the date on which the report really went
  out. If they differ, the month was closed again after the backup: press **Buka
  lagi** and go on as below.
- **It is open.**
  1. Collect everything first: the signed B.2, and from the office the moves,
     splits and joins, and any voids of them. B.2 has none of these. The notes of
     B.3 only name moves between Hamlets ("orang pindah") and their voids
     ("Pembatalan … orang pindah").
  2. Record all of it together, oldest date first. Pranata takes the changes of a
     person or a Family only in the order of their dates, and the recap replays
     them in the order in which they are recorded. The lines of B.2 already
     follow that order among themselves: keep it, and put each move, split and
     join in between by its date. B.2 holds no NIK and no Family: take them from
     the family cards. Where its notes say "Koreksi pencatatan", tick that. A
     line whose notes begin with "Pembatalan" is no new event: void the record it
     names. In the new B.2 such a line carries the day of this void, in the date
     column and after "dibatalkan tanggal", so there it differs from the signed
     paper. If Pranata refuses a date, or a figure differs because of the order,
     void the newer records, the newest first, and enter them again in date
     order. If a Hamlet's figures still differ around a move, the event was told
     late in the original: record the move first and that event after it, as B.2
     is in the order of recording.
  3. Compare the month with the signed B.3, Hamlet by Hamlet. **Do not close it
     while a figure differs.**
  4. Close it with the same signers. Do not have it signed again: the signed
     paper stays the one that counts. The new PDF carries today's date.
  5. Press **Tandai terkirim** with the date on which the report really went
     out.

**One thing cannot be put back:** a corrected sex or citizenship counts in the
month in which it is typed. If the signed B.3 holds one that was lost
("Pembetulan" in its notes), type it again and expect it in the recap of this
month, not in that of the signed paper. The older month then differs from the
paper by exactly that person. Once you are sure that nothing else differs, close
it, and say so in **Catatan** when you mark it as sent, without a name or a
number.

When the last of these months is marked as sent, record what has happened since,
and [run a backup](#run-a-backup-now-and-list-snapshots).

If the backup is from before the lock, bring **Data awal** up to the closing
figures of the last signed B.3, and [lock again](#lock-the-initial-data). The
first month can only be this month or the next, so the months before it stay on
paper only. [Choose the moment and the first
month](#choose-the-moment-and-the-first-month) as for the first lock: if this
month is the first, do not type this month's events into **Data awal**. Record
them after the lock.

## Monitoring

Each Installation reports three things (D-52): the site is up, the last backup
succeeded, and the disk (`/`, and an encrypted home) is at most 80 % full. A monthly restore check adds a
fourth. The site is checked from outside, by your uptime-check service; the VPS
reports the others itself by pinging URLs of your ping service.

### Site up: an external check

A check that runs on the VPS cannot tell you that the VPS is down, so this one
runs from outside. In your uptime-check service, add one HTTP check per
Installation:

| Setting   | Value                                                  |
| --------- | ------------------------------------------------------ |
| URL       | `https://<your-domain>/api/healthz`                    |
| Interval  | every 5 minutes                                        |
| Expect    | status 200, and the body contains `"status":"ok"`      |

The answer looks like `{"status":"ok","version":"0.5.0"}`. It passes only when
the domain resolves, the certificate is valid, Caddy runs and the API answers.
Let the service alert you after two failed checks in a row, so that the short
restart during a deploy does not wake you.

`/api/healthz` does not ask the database or the web server. If your service
allows more checks, add these two at the same interval:

| URL                                | Expect | Tells you                                                       |
| ---------------------------------- | ------ | --------------------------------------------------------------- |
| `https://<your-domain>/`           | 200    | Caddy, the web server and the API behind it serve the home page |
| `https://<your-domain>/api/readyz` | 200    | The API is up and the database answers                          |

`/api/readyz` answers 503 with the problem code `database_unavailable` when the
database does not.

### Backup, restore check and disk: pings

The VPS pings a URL for each of these. The ping format is the one
Healthchecks.io uses, so any service that speaks it works: a GET on `<url>`
means success, a GET on `<url>/fail` means failure.

| Key       | Pinged by                       | Schedule                          | Fails when                                            |
| --------- | ------------------------------- | --------------------------------- | ----------------------------------------------------- |
| `backup`  | `pranata-backup.service`        | daily at 02:00, up to 30 min late | the dump, `restic backup` or `forget` fails           |
| `restore` | `pranata-restore-check.service` | monthly on day 1 at 04:00         | the latest backup does not restore, or has no Village |
| `disk`    | `pranata-disk-check.service`    | hourly                            | `/` or the encrypted home is more than 80 % full      |

The units are systemd user units of the `pranata` user and their timers are
persistent, so a VPS that was off at 02:00 catches up when it starts (an
encrypted one when it is unlocked). A failed
ping never fails the backup. A key without a URL is skipped.

The backup needs `pranata_restic_password` and `pranata_restic_repository` in
the inventory; provisioning refuses to run without them. While it runs, the
database dump is a temporary file in `~pranata/.local/state/pranata/backup/`
and counts toward the disk usage that the `disk` ping watches. It is removed
when the backup ends.

### Point the pings at a service

1. Create three checks in your ping service. Give them periods that match the
   table with some grace: 1 day (grace 2 hours) for `backup`, 1 month (grace
   1 day) for `restore`, 1 hour (grace 30 minutes) for `disk`. The service
   alerts you when a ping reports failure or does not arrive in time.
2. Copy each check's ping URL into the inventory, ideally encrypted with
   `ansible-vault` because anyone holding a URL can report for the Installation:

   ```yaml
   pranata_monitor_ping_urls:
     backup: https://hc.example/ping/<uuid-of-backup-check>
     restore: https://hc.example/ping/<uuid-of-restore-check>
     disk: https://hc.example/ping/<uuid-of-disk-check>
   ```

3. Run `just provision <host>`. The URLs land in
   `~pranata/.config/pranata/monitor.env` (mode 0600).

### Verify the pings

Run each unit once as the `pranata` user and look at the check in the dashboard:

```sh
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) systemctl --user start pranata-backup.service
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) systemctl --user start pranata-restore-check.service
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) systemctl --user start pranata-disk-check.service
```

Each check turns green. `systemctl --user list-timers` (same prefix) shows the
next runs, and `journalctl --user -u pranata-backup.service` the output of the
last one.

### What an alert means and what to do first

The commands run on the VPS, in the `pranata` shell (see [What runs](#what-runs)).

On an encrypted server, first ask whether it rebooted and is locked. Then the
site is down and every ping is late: [unlock it](#the-site-is-down-after-a-reboot).

| Alert | What it means | First step |
| ----- | ------------- | ---------- |
| Site down (`/api/healthz` fails) | Visitors may not reach the site: the VPS, the domain, the certificate, Caddy or the API is down. | First: did an encrypted server reboot? Then it is [locked](#the-site-is-down-after-a-reboot). Otherwise open `https://<your-domain>` yourself. If the VPS does not answer SSH either, look at it in the provider's console (stopped, suspended, network). Otherwise run `systemctl --user status pranata-api pranata-web pranata-caddy pranata-postgres` and read [the logs](#where-the-logs-are). Right after a deploy, see [When the health check fails](#when-the-health-check-fails-automatic-rollback); for a certificate error, [The certificate is not issued](#the-certificate-is-not-issued). |
| `backup` failed or late | Last night's backup did not happen: the dump, the upload or the retention failed, or the VPS was off. | `journalctl --user -u pranata-backup.service -n 50`. Typical causes are a changed or revoked bucket key, a full or unreachable bucket, and a full disk. Fix it, then [run a backup now](#run-a-backup-now-and-list-snapshots). |
| `restore` failed or late | The latest backup did not restore into a scratch database, or holds no Village. The backups may be unusable: treat it as urgent. | `journalctl --user -u pranata-restore-check.service -n 50`. [Run a backup now](#run-a-backup-now-and-list-snapshots), then the check again (`systemctl --user start pranata-restore-check.service`). If it fails again, [inspect a backup](#inspect-a-backup-in-a-scratch-database) by hand. |
| `disk` failed or late | `/` or the encrypted home is more than 80 % full; `journalctl --user -u pranata-disk-check.service` says which. A full disk stops the database, the backups and deploys. | For the encrypted home, [enlarge it](#enlarge-the-encrypted-home) (as your sudo user, `sudo du -xh --max-depth=2 /home/pranata \| sort -h \| tail -20` shows what grew). For `/`, where the volume's file is large on purpose: as your sudo user, `df -h /`, then find what grew with `sudo du -xh --max-depth=2 / \| sort -h \| tail -20`. The safe fix is to enlarge the VPS's disk with your provider. In the `pranata` shell, `podman system df` shows how much the images take, and `podman image prune -f` removes only dangling images, the unnamed leftover layers. Never add `--all`: it deletes every image that no container uses, the previous release's among them (the release named in `~/.pranata-version`), and `just rollback` then has to download that release again, just when you need it fast. |

## Troubleshooting

### The site is down after a reboot

On an encrypted server this is expected: it is locked until someone types the
passphrase. On your computer run `just unlock <host>`, or in any SSH app run
`sudo pranata-unlock` ([how](#after-a-reboot-unlock-it)). Both are harmless on a
server that is open.

### Provisioning refuses to start

| Message contains                                       | Cause and fix                                                                                          |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------ |
| `Set pranata_domain, pranata_version, ...`             | A required variable is empty. Fill it in the inventory.                                                |
| `Ansible connects as root`                             | The SSH guard. `ansible_user` is `root`. Create the sudo user and set `ansible_user` (see Before you start). |
| `has no non-empty ~/.ssh/authorized_keys`              | The SSH guard. The connecting user has no key on the VPS. Run `ssh-copy-id <ansible_user>@<vps-ip>`, then run again. |
| `The sshd configuration with the Pranata drop-in did not validate` | The role removed its SSH change and did not reload sshd. Check `/etc/ssh/sshd_config` and `/etc/ssh/sshd_config.d/` on the VPS for errors, then run again. |
| `A pranata_restic_* value is empty, contains a quote, ...` | The env-value rule. Replace the value as described under [Generate and encrypt the secrets](#generate-and-encrypt-the-secrets). `no_log` hides which value it is; check the repository, password and bucket key in turn. |
| `A pranata_monitor_ping_urls value contains a quote, ...` | The same rule for the ping URLs. |
| `pranata_admin_username must be 3 to 64 characters ...` | Fix the username. Nothing was changed on the first run yet. |
| `resolves to ..., but this server's public address is ...` | The DNS check. The domain does not point at the VPS yet. See [The certificate is not issued](#the-certificate-is-not-issued). |
| `Attempting to decrypt but no vault secrets found` | Ansible has no vault password. Export `ANSIBLE_VAULT_PASSWORD_FILE` or `ANSIBLE_ASK_VAULT_PASS=true` in this shell (see [Set up the vault password](#set-up-the-vault-password)). |
| `Decryption failed` | The vault password does not match the one the secrets were encrypted with. Use the same vault password for every secret of the inventory. |
| `/dev/vda does not exist, so cannot grub-install to it!` | The provider's Debian image names the wrong disk for the boot loader, so upgrading `grub-pc` fails. See [The boot loader names the wrong disk](#the-boot-loader-names-the-wrong-disk). |
| `Permission denied (publickey)` or `UNREACHABLE` | Ansible cannot log in. Check that `ssh <ansible_user>@<vps-ip> sudo -n true` works from this computer (see [A non-root sudo user on the VPS](#a-non-root-sudo-user-on-the-vps)), and that `ansible_host` and `ansible_port` are right. |

The SSH guard exists because disabling passwords for a user without a key would
lock you out. Do not skip it with `--skip-tags ssh` unless you know another way
into the VPS.

### Refusals about an encrypted server and residents

| Message contains | Cause and fix |
| ---------------- | ------------- |
| `is locked: run just unlock` | [Unlock it](#after-a-reboot-unlock-it), then run the command again. |
| `to at least 20 characters` or `is still the placeholder` | Set a passphrase of your own ([Before the first provision](#before-the-first-provision)). |
| `swaps to a disk` | The message names the swap in use and what `/etc/fstab` turns on at boot. Turn it off and delete its line ([step 5](#before-the-first-provision)). |
| `the role does not take encryption away` | The server is encrypted and the inventory no longer says so. Set `pranata_encrypted_home: true` again, with the passphrase and, for a second disk, `pranata_encrypted_home_device`. **Keep the passphrase.** To give up encryption, see below this table. |
| `is mounted from` | The home is on a disk that is not encrypted. Do what the message says, only after you know what is on that disk. |
| `already holds data` or `was provisioned without an encrypted home` | [Encrypt an Installation that already runs](#encrypt-an-installation-that-already-runs). A new server with no village data yet: reinstall the VPS. A disk mounted there counts too, even one with only an empty `lost+found`: if nothing on it is needed, unmount it, remove its line from `/etc/fstab` and run again. |
| `does not have; lsblk there lists its disks` | `pranata_encrypted_home_device` names no disk of this VPS. |
| `cannot be read, so nobody can tell` | The disk has a fault. Ask the provider before you go on. |
| `and the role formats only` | That disk or file is not empty. Name an empty disk. |
| `already has /home/pranata on`, or `is not the volume on` | The inventory names another place than the one the home was made on, or the disk is gone or damaged. Correct `pranata_encrypted_home_device` or `pranata_encrypted_home_file`. Do not remove the `/etc/fstab` line unless the data may be lost; [restore the backup](#disaster-restore-onto-a-fresh-vps) instead. |
| `Could not reserve the space` | Set `pranata_encrypted_home_size` to fewer GiB. |
| `The passphrase in the inventory does not open` | Correct the inventory. |
| `cryptsetup ended with` | Read what `cryptsetup` said in the message. Remove the volume only if the message says it was never finished. |
| `use off, demo or real` | Correct `pranata_resident_data`. |
| `needs pranata_encrypted_home: true` | `demo` and `real` need an encrypted home. |
| `must be in Indonesia` | `real` needs both country variables to be `ID`, truthfully. |
| `its file system could not be mounted` | See [When unlocking says something else](#when-unlocking-says-something-else). |
| `Operation not permitted` below `/home/pranata` | The server is locked: the empty mount point is protected, so that nothing lands on the unencrypted disk. [Unlock it](#after-a-reboot-unlock-it). |

To give up encryption, which only a website-only Installation can, do not change
the server: move to a new VPS. Follow steps 1 to 3 of [Encrypt an Installation
that already runs](#encrypt-an-installation-that-already-runs), remove
`pranata_encrypted_home` from the inventory entry (and `pranata_resident_data`,
which needs encryption), then [restore onto the new
VPS](#disaster-restore-onto-a-fresh-vps), with the snapshot ID you noted in
place of `latest`. Keep the passphrase until the old VPS
is deleted. Steps 6 and 8 of that move apply here too, and to give up as its
step 3 describes, put the removed lines back and run `just unlock <host>` after
switching the old VPS on: it comes back locked.

### The population screens say `resident_data_mode_mismatch`

Under Kependudukan the admin says "Jenis data penduduk di basis data tidak sama
dengan pengaturan server.", and the API logs `PRANATA_RESIDENT_DATA does not
match the data in the database` when it starts
([logs](#where-the-logs-are)). The website keeps working.

The database holds residents of the other kind than `pranata_resident_data`
says: the value changed between `demo` and `real` after residents were stored,
or a backup from the other kind of Installation was restored here. Nothing was
changed or deleted.

- The value was changed by mistake: set it back and run `just provision <host>`.
- A demo server that should now hold the village's residents: start over on an
  empty Installation ([Before the first real
  resident](#before-the-first-real-resident)).
- A village's real residents on a demo or staging server: they must not be
  there. Rebuild that server, and empty the bucket that it backs up to, which
  may hold a copy. Never empty the village's own bucket.

### The recap does not agree with the residents

Pranata checks its own sums. When they fail, the staff see one of these under
Kependudukan, **Rekap bulanan**:

- "Rekap ini tidak cocok dengan data penduduk: … orang terhitung berbeda." It
  stands on the page of the newest open month. The recap counts people otherwise
  than they are recorded.
- "Belum dapat dihitung. Hubungi pengelola server." It stands in the list of
  months, and that month cannot be opened from there. What is recorded
  contradicts itself, so the open months have no figures.

Both are defects of Pranata, not mistakes of the staff. No month can be closed
until it is solved. Closed and sent months and their prints are not touched. The
staff can go on recording, and must not use the figures of an open month for a
report.

1. Open **Rekap bulanan** once more, so that the log has a fresh line. The list
   is enough. Then, in the `pranata` shell (see [Where the logs
   are](#where-the-logs-are)):

   ```sh
   journalctl --user -u pranata-api --since "1 hour ago" --output cat |
     grep -e 'the recap does not agree with the residents' \
       -e 'the open months cannot be computed'
   ```

   The first line holds the month and a number of people, the second the random
   ids of a change and of a person or a Family. Neither holds a name, a NIK or a
   family card number.
2. [Run a backup](#run-a-backup-now-and-list-snapshots) and note its ID, so that
   today's state is kept.
3. Report it as an [issue](https://github.com/dodoarmando/pranata/issues), which
   **anyone can read**. Send those lines, the running version (`/api/healthz`),
   which of the two messages it is, and what kinds of record were made or voided
   last, for example "a move, then a void of an arrival". Send no name, NIK,
   family card number or address, no screenshot, no print and no backup.
4. Wait for a release that corrects it, and deploy it. Never correct the
   database by hand to make the message go away: a wrong correction stays in
   every later month. If the project asks you to run a command there, run a
   backup right before it.

### The boot loader names the wrong disk

Some providers build their Debian image on a disk called `/dev/vda` and run it
on one called `/dev/sda`. The first upgrade of `grub-pc` then fails, and
provisioning stops at "Upgrade the installed packages". On the VPS, find the
disk that holds `/`; it is the line of type `disk`, for example `sda`:

```sh
lsblk -o NAME,TYPE,MOUNTPOINT
```

Then name it, with your disk in place of `/dev/sda`, and finish the upgrade:

```sh
echo 'grub-pc grub-pc/install_devices multiselect /dev/sda' | sudo debconf-set-selections
sudo DEBIAN_FRONTEND=noninteractive dpkg --configure -a
```

It should print `Installation finished. No error reported.` Run
`just provision <host>` again. Reboot the VPS once before you enter any
content, to see that it starts.

### The certificate is not issued

Provisioning checks the domain first. Before anything changes, it resolves
`pranata_domain` on the VPS and stops unless one of the addresses is the VPS's
public address, because Let's Encrypt rate-limits failed attempts. The message
names the domain, the addresses it resolves to and the address it expected:

```text
<your-domain> resolves to 203.0.113.7, but this server's public address is 198.51.100.4. ...
```

Point the domain's A (or AAAA) record at the VPS, wait until `dig +short
<your-domain>` on your computer prints the VPS address, and run
`just provision <host>` again.

The expected address is by default the IPv4 address on the VPS's default
route, so the domain needs an A record for it. Set `pranata_public_ip` in the
inventory when that is not the address the domain points at:

- behind NAT, where the default route has a private address: the public one;
- for a domain with only an AAAA record: the VPS's IPv6 address.

`pranata_dns_check: false` skips the check. Use it when the domain points at
something other than the VPS on purpose, such as a CDN or proxy in front of
it, which then must pass Let's Encrypt's HTTP challenge on to the VPS; or when
you know the record is right and the VPS cannot see it.

Symptoms after provisioning: the browser shows a certificate error or no
connection on `https://<your-domain>`, though provisioning finished. The usual
causes are a DNS record changed after provisioning, or ports 80 and 443 blocked
by the provider's own firewall.

On your computer, `dig +short <your-domain>` must print the VPS IP. On the VPS,
Caddy's log says why the certificate failed:

```sh
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) \
  podman logs pranata-caddy
```

Fix the DNS record, wait for it to spread, then restart Caddy so it retries:

```sh
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) \
  systemctl --user restart pranata-caddy.service
```

Let's Encrypt limits failed attempts per hour, so do not restart repeatedly.
The provisioning health check talks to Caddy locally and ignores the
certificate, so it passes even when the certificate is missing.

### Where the logs are

On the VPS, as the `pranata` user (the prefix sets the environment that the
user's systemd needs; each command is then written without it below):

```sh
sudo -u pranata -H env XDG_RUNTIME_DIR=/run/user/$(id -u pranata) bash
```

| What               | Command                                          |
| ------------------ | ------------------------------------------------ |
| API                | `journalctl --user -u pranata-api`               |
| Migrations         | `journalctl --user -u pranata-migrate`           |
| Web server         | `journalctl --user -u pranata-web`               |
| Caddy              | `journalctl --user -u pranata-caddy`             |
| Postgres           | `journalctl --user -u pranata-postgres`          |
| Backups            | `journalctl --user -u pranata-backup.service`    |
| Restore check      | `journalctl --user -u pranata-restore-check.service` |
| Container output   | `podman logs pranata-api` (or `pranata-web`, `pranata-caddy`, `pranata-postgres`) |
| Unit state         | `systemctl --user status pranata-api`            |

If `journalctl --user` prints `No journal files were found` or shows nothing,
this VPS keeps no journal of its own for the `pranata` user (for example when
the journal is only kept in memory). Read the same lines from the system
journal instead, as your sudo user (leave the `pranata` shell with `exit`):

```sh
sudo journalctl _UID=$(id -u pranata) _SYSTEMD_USER_UNIT=pranata-api.service --since "30 minutes ago"
```

Replace `pranata-api.service` with the unit you need, such as
`pranata-migrate.service` or `pranata-backup.service`, or leave the
`_SYSTEMD_USER_UNIT=...` part out to see everything the `pranata` user logged.

Is the API up? `curl --fail https://<your-domain>/api/healthz` answers with the
running version.

## Security notes

- **Secrets live only in your private inventory**, encrypted with `ansible-vault`.
  On the VPS they are in files readable by the `pranata` user only (mode 0600).
  Back up the inventory and the vault password separately from the VPS. Do not
  commit them. A ping URL is also a credential.
- **Backups are encrypted.** restic encrypts every snapshot with
  `pranata_restic_password` before upload, so the bucket's operator cannot read
  them. Keep that password outside the VPS; without it a restore is impossible.
- **The disk is encrypted only if you ask** with `pranata_encrypted_home`
  (ADR 0011). That protects a stolen or discarded disk, a leaked snapshot and a
  reused volume. It does not protect a running, unlocked server that is broken
  into, and the VPS provider can read the memory of a running machine. The
  passphrase is never stored on the VPS.
- **The logs are not on the encrypted volume.** Do not type SQL with a
  resident's data in it by hand on the server: PostgreSQL logs the text of a
  statement that fails. `sudo` logs every command line, so put no resident's
  name or number in a command typed after it.
- **CI never holds SSH keys.** CI builds and publishes images only. Every deploy
  runs from an operator's computer with their own SSH key (D-60), so a
  compromised repository cannot reach a village's server.
- **Access Links replace email.** The VPS sends no email; the first
  Administrator's link is shown once in your terminal (ADR 0007). Do not paste
  the output of a provisioning run into a ticket or chat.
- **Minimal exposure.** Only SSH, 80 and 443 accept connections, SSH accepts keys
  only, root cannot log in, and the application runs as an unprivileged user in
  rootless containers. Security updates install automatically. `just
  infra-test` loads the firewall and the SSH settings into its test container
  and checks both.
- **Caddy is locked down too.** Like the api and web containers, Caddy's
  container has a read-only root file system, no capabilities and no way to
  gain privileges; it writes only to its data and config volumes. It drops
  clients that take more than 10 seconds to send their request headers or idle
  for 2 minutes, refuses request bodies over 25 MB on `/api/` (the API's own
  limit for documents is 20 MB), and does not name itself in a `Server` header
  (except in its own redirect on port 80 for a request by IP address or by
  another host name).
- **Only the API reaches the database.** Postgres is on the internal
  `pranata-db` network with the migrations and the API, and publishes no port.
  The web server is not on that network and holds no database credentials
  (D-10).
- **Local users can reach the API past Caddy.** Caddy runs on the host network
  so that it sees each visitor's real address, which the per-address sign-in
  limit needs; the API and the web server therefore listen on
  `127.0.0.1:8080` and `127.0.0.1:3000` (ADR 0009). Nothing outside the VPS
  can reach those ports, but any local user on the VPS can, and can claim any
  client address in `X-Forwarded-For`. This is acceptable because the VPS runs
  nothing but Pranata: do not give other people accounts on it, and keep ports
  80, 443, 3000 and 8080 free for Pranata. A visitor cannot do the same through
  Caddy: it replaces any `X-Forwarded-For` it receives, which `just infra-test`
  checks with a forged header. The web server's cache purge hook,
  `POST /_internal/cache/purge`, is on `127.0.0.1:3000` too; Caddy answers 404
  for `/_internal/` from outside, and a local user still needs the purge token
  to use it.

## Appendix: an Installation provisioned before `pranata_db_superuser_password`

Skip this on a new Installation. It is only for an Installation provisioned
by an older version of this repository, which had no
`pranata_db_superuser_password` in its inventory.

Installations provisioned before this variable existed derived the superuser
password from two other secrets. Add the variable with the value they use
today, then provision again. This prints it in your terminal only; do not
paste it anywhere else:

```sh
target/infra/bin/ansible <host> -i "$PRANATA_INVENTORY" -c local \
  -m ansible.builtin.debug \
  -a "msg={{ (pranata_db_owner_password ~ pranata_purge_token) | hash('sha256') }}"
```

Encrypt the printed value as `pranata_db_superuser_password` (see
[Generate and encrypt the secrets](#generate-and-encrypt-the-secrets)) and
run `just provision <host>`. Provisioning stores it as the Podman secret
`pranata-db-superuser` and sets it on the database; a new value works the same
way.
