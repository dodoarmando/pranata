# An encrypted home, unlocked by hand

The home of the `pranata` user, which holds the database, media, secrets, images and backup dumps, is a LUKS2 volume: on a second disk when the inventory names one, otherwise in a file on the VPS's disk. The inventory asks for it with `pranata_encrypted_home`. At boot nothing opens it: SSH answers, and nothing of Pranata runs until someone gives the passphrase, with `just unlock <host>` or `sudo pranata-unlock`. The passphrase is never stored on the VPS. Resident data requires it: with `pranata_resident_data` at `demo` or `real` and no encrypted home, the role refuses. A website-only Installation may leave it out.

R2 brings names, birth dates, NIK and family card numbers of every resident, and ADR 0005 left the choice for before then. The volume protects a disk that is stolen or discarded, a leaked snapshot and a reused volume. It does not protect a running, unlocked server that is broken into, nor anything from the VPS provider, who can read the memory of a running machine.

## Considered Options

- **Network unlocking with Clevis and Tang**: no one has to type after a reboot, but it needs a second server that must always run, and a village's site stays down while that server is unreachable. It can be added to the same volume later, in its own key slot.
- **Encrypting only NIK and family card numbers in the database**: names, birth dates and addresses stay readable, in the database, its files and the dumps, and the key has to lie on the same server.
- **Staying unencrypted**: the cheapest to run, but a discarded disk or a leaked snapshot then gives away a village's residents.

## Consequences

The site stays down after an unplanned reboot until someone types the passphrase, so more than one person must be able to. Losing the passphrase loses the server's data; the backups, which have their own password, are the way back. The journal is outside the volume, so logs may hold no personal data (D-70). Swap on a disk is refused. The role never converts a home that holds data: an Installation from before R2 moves through a backup, a rebuild and a restore, and then changes the backup's credentials, which older releases left in the journal.
