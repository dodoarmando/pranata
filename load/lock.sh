#!/usr/bin/env bash
# Locks the Baseline of the seeded e2e stack and records every kind of change
# after it, for `just compat` and `just load`. The work is in
# apps/web/e2e/seed/lock.ts; running it twice on one stack is harmless, but
# nothing unlocks it again.
# Usage: load/lock.sh   (after load/seed.sh)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
exec bun "$root/apps/web/e2e/seed/lock.ts"
