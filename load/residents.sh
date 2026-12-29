#!/usr/bin/env bash
# Loads 6,000 synthetic Residents (residents.sql) into the running e2e pod and
# times search, the recap and the prints on them (residents.ts), for `just perf`.
# residents.ts locks the Baseline for good, so this runs once on a database.
# Usage: load/residents.sh   (after infra/dev/stack.sh up and load/seed.sh)
#
# Only for a database that already holds invented residents (mode `demo`, as
# load/seed.sh leaves it): residents.sql refuses any other, an empty one too.
#
# Another server than the pod: set PRANATA_LOAD_ORIGIN, PRANATA_API_PID (its
# API's process) and, for the database, PGHOST, PGPORT, PGUSER (the owner
# role), PGPASSWORD and PGDATABASE, so no password stands on a command line.
# Unless it has the seed's User, set PRANATA_LOAD_USERNAME and
# PRANATA_LOAD_PASSWORD. Restart its API first: the memory figure is the highest
# the process ever reached.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
pod="pranata-e2e"
sql="$root/load/residents.sql"

if [ -n "${PRANATA_LOAD_ORIGIN:-}" ]; then
    : "${PRANATA_API_PID:?set it to the process of the API}"
    : "${PGHOST:?set it to the host of the database}"
    : "${PGDATABASE:?set it to the database}"
    psql -v ON_ERROR_STOP=1 -q -f "$sql"
else
    podman exec -i "$pod-db" psql -h 127.0.0.1 -U pranata_owner -d pranata -v ON_ERROR_STOP=1 -q <"$sql"
    # The seed processed photos in this process, which left its highest memory
    # far above what a print takes.
    podman restart "$pod-api" >/dev/null
    origin="https://localhost:${PRANATA_E2E_PORT:-8443}"
    for _ in $(seq 90); do
        curl -fsk "$origin/api/healthz" >/dev/null 2>&1 && break
        sleep 1
    done
    if ! curl -fsk "$origin/api/healthz" >/dev/null; then
        echo "residents: the API did not answer at $origin within 90 s of its restart" >&2
        exit 1
    fi
    PRANATA_API_PID="$(podman inspect "$pod-api" --format '{{.State.Pid}}')"
    export PRANATA_API_PID
fi

# Under another user id, but a process's status is readable by all.
if ! grep -q '^VmHWM:' "/proc/$PRANATA_API_PID/status"; then
    echo "residents: cannot read the API's memory from /proc/$PRANATA_API_PID/status" >&2
    exit 1
fi
exec bun "$root/load/residents.ts"
