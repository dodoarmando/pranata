#!/usr/bin/env python3
"""Checks that an nftables ruleset lets in ssh, http and https and nothing else.

Reads `nft -j list ruleset` on stdin and fails with an AssertionError when the
input chain does otherwise. Run it with `python3 -I`: standard library only.
check.sh feeds it sample rulesets, test/run.sh the one of its container.
"""

import json
import sys

objects = json.load(sys.stdin)["nftables"]
# A packet passes every base chain on the input hook; the one whose policy
# drops it decides what gets in, whatever another chain accepts.
inputs = [o["chain"] for o in objects if o.get("chain", {}).get("hook") == "input"]
owners = [c for c in inputs if c.get("policy") == "drop"]
assert len(owners) == 1, f"want one input chain with policy drop, got {inputs}"
chain = owners[0]


def members(right):
    """The values a match's right side stands for: one value, a list of flags
    or an anonymous set. None when it is anything else: a range, a map, a named
    set or an element with its own options."""
    if isinstance(right, dict):
        right = right.get("set") if set(right) == {"set"} else None
    values = right if isinstance(right, list) else [right]
    if values and all(isinstance(v, str) and not v.startswith("@") for v in values):
        return set(values)
    return None


def harmless(match):
    """iif lo, an established or related connection, or ICMP: the accept rules that open no port."""
    left, op, values = match["left"], match.get("op"), members(match["right"])
    if values is None:
        return False
    if left.get("meta", {}).get("key") in ("iif", "iifname"):
        return op == "==" and values <= {"lo"}
    if left.get("ct", {}).get("key") == "state":
        return op in ("==", "in") and values <= {"established", "related"}
    if left.get("meta", {}).get("key") == "l4proto":
        return op == "==" and values <= {"icmp", "ipv6-icmp"}
    return False


ports = set()
for o in objects:
    rule = o.get("rule")
    if not rule or (rule["family"], rule["table"], rule["chain"]) != (chain["family"], chain["table"], chain["name"]):
        continue
    expr = rule["expr"]
    # A jump or goto would hand the decision to a chain this check does not read.
    assert not any("jump" in e or "goto" in e for e in expr), f"a rule leaves the input chain: {expr}"
    if not any("accept" in e for e in expr):
        continue
    matches = [e["match"] for e in expr if "match" in e]
    dports = [m for m in matches if m["left"].get("payload", {}).get("field") == "dport"]
    if not dports:
        assert matches and all(harmless(m) for m in matches), f"an accept rule that is not for a port: {expr}"
        continue
    for m in dports:
        assert m["left"]["payload"]["protocol"] == "tcp", f"a non-tcp port is accepted: {m}"
        assert m.get("op") == "==", f"a port match that is not equality: {m}"
        right = m["right"]
        ports.update(right["set"] if isinstance(right, dict) and "set" in right else [right])
assert ports == {22, 80, 443}, f"accepted tcp ports {sorted(ports)}, want [22, 80, 443]"
print(f"  input policy drop; tcp ports accepted: {sorted(ports)}")
