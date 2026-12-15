#!/usr/bin/env python3
"""Prints the snapshot times restic must keep for a retention policy.

Reads `restic snapshots --json` on stdin and the policy as arguments
(--daily N --weekly N --monthly N), or --all to print every time without a
policy (the test compares what is left after the forget). Run it with
`python3 -I`: standard library only, no clock and no locale, so the same input
always gives the same output.

The rules are restic's for `forget --keep-daily/--keep-weekly/--keep-monthly`
(https://restic.readthedocs.io/en/v0.20.0/060_forget.html):
- snapshots fall, newest first, into natural calendar buckets: a day, a
  Monday-to-Sunday ISO week, a month; only buckets that hold a snapshot count;
- a rule keeps the newest snapshot of each of the newest N buckets;
- the three rules are independent, and a snapshot kept by several is kept once;
- when a rule finds fewer buckets than N, the oldest snapshot is kept as well.
  The docs say "If there are not enough snapshots to keep one for each duration
  related --keep-{within-,}* option, the oldest snapshot is kept additionally",
  and `{within-,}` covers plain --keep-daily too. So 120 days of snapshots fill
  five of 12 months and the oldest one stays;
- the test's snapshots share one host and one tag set, which is one group of
  `--group-by host,tags`, so the whole list is one group. Times are read in UTC.

Output: the kept times, oldest first, one RFC 3339 UTC time per line.
"""

import argparse
import json
import sys
from datetime import datetime, timezone


def parse_time(text):
    # restic prints nanoseconds, which fromisoformat rejects before Python 3.11
    # and which a second-level calendar does not need.
    head, sep, rest = text.partition(".")
    if sep:
        digits = len(rest) - len(rest.lstrip("0123456789"))
        text = head + rest[digits:]
    return datetime.fromisoformat(text.replace("Z", "+00:00")).astimezone(timezone.utc)


def day(t):
    return (t.year, t.month, t.day)


def week(t):
    iso = t.isocalendar()
    return (iso[0], iso[1])


def month(t):
    return (t.year, t.month)


def keep_newest_per_bucket(times_newest_first, bucket, count):
    kept, seen = [], set()
    for t in times_newest_first:
        key = bucket(t)
        if key in seen:
            continue
        if len(seen) == count:
            return kept
        seen.add(key)
        kept.append(t)
    # Every bucket was used and some of the count is left over.
    if 0 < count and len(seen) < count:
        kept.append(times_newest_first[-1])
    return kept


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--daily", type=int)
    parser.add_argument("--weekly", type=int)
    parser.add_argument("--monthly", type=int)
    args = parser.parse_args()
    if not args.all and None in (args.daily, args.weekly, args.monthly):
        parser.error("give --daily, --weekly and --monthly, or --all")

    snapshots = json.load(sys.stdin)
    times = sorted((parse_time(s["time"]) for s in snapshots), reverse=True)

    if args.all:
        for t in sorted(times):
            print(t.strftime("%Y-%m-%dT%H:%M:%SZ"))
        return

    kept = set()
    for bucket, count in ((day, args.daily), (week, args.weekly), (month, args.monthly)):
        kept.update(keep_newest_per_bucket(times, bucket, count))

    for t in sorted(kept):
        print(t.strftime("%Y-%m-%dT%H:%M:%SZ"))


if __name__ == "__main__":
    main()
