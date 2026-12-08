#!/usr/bin/env bash
# Gives the e2e stack the public site's content (news, events, pages, hero, ...)
# for the end-to-end, Lighthouse and load gates. The work is in
# apps/web/e2e/seed/run.ts; running it twice on one stack is harmless.
# Usage: load/seed.sh   (after infra/dev/stack.sh up)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
exec bun "$root/apps/web/e2e/seed/run.ts"
