# shellcheck shell=bash
# default_of <key>[.<subkey>]: a value of the role's defaults, as YAML reads it.
# A missing or empty value is an error. Sourced by check.sh, test/run.sh and
# test/vm.sh, which set $root and put the Ansible venv's python3, which has
# PyYAML, first on PATH.
default_of() {
    python3 -I -c '
import sys

import yaml

key, path = sys.argv[1], sys.argv[2]
with open(path, encoding="utf-8") as defaults:
    value = yaml.safe_load(defaults)
for part in key.split("."):
    value = value.get(part) if isinstance(value, dict) else None
if value is None or value == "":
    sys.exit(f"default_of: no {key} in {path}")
print(value)
' "$1" "${root:?}/infra/roles/pranata/defaults/main.yml"
}
