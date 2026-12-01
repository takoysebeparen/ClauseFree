"""Summarise the game's own profiler output (milestone M4.5). Python 3 standard library only.

The console command `profile` (no argument; `profile on` answers "invalid args" on revision 0fd124c5) starts the
game's profiler, a second `profile` stops it and writes `logs/profiler.log`. The file is JSON: a root with
`duration` (in 100 ns units: `duration` / `duration_in_ms` = 10000 in the run of 2026-12-01) and nested blocks
named `<number>_<label>`, each with `duration`, `entry` (calls) and, for some, `num_threads` and `profiled` (per cent
of the block covered by named children). Top-level blocks are sections the profiler tracks separately; a section with
`num_threads` > 1 ran on several threads, and its children's summed duration can exceed its own wall duration.

usage: python oracle/tools/profile_tree.py <profiler.log> [children per block, default 12]

Only timings and the game's own labels are printed; they say where time goes, not how anything is computed.
"""
import json
import re
import sys

UNITS_PER_MS = 1e4


def get(node, key):
    for k, v in node:
        if k == key:
            return v
    return None


def blocks(node):
    return [(k, v) for k, v in node if isinstance(v, list)]


def label(key):
    return re.sub(r"^\d+_", "", key)


def main(argv):
    if len(argv) not in (2, 3):
        print(__doc__)
        return 2
    limit = int(argv[2]) if len(argv) == 3 else 12
    with open(argv[1], encoding="utf-8", errors="replace") as f:
        # Keep pairs: the same label can occur twice under one parent.
        root = json.load(f, object_pairs_hook=lambda pairs: pairs)
    total = get(root, "duration") or 0
    print(f"profile length: {total / UNITS_PER_MS:.0f} ms (includes time paused, if the game was paused)")
    for key, section in blocks(root):
        dur = get(section, "duration") or 0
        threads = get(section, "num_threads")
        children = sorted(blocks(section), key=lambda kv: -(get(kv[1], "duration") or 0))
        child_sum = sum(get(v, "duration") or 0 for _, v in children)
        print()
        print(f"{label(key)}: {dur / UNITS_PER_MS:.0f} ms wall, threads={threads}, "
              f"named children {child_sum / UNITS_PER_MS:.0f} ms, profiled={get(section, 'profiled')}%")
        for ck, cv in children[:limit]:
            cd = get(cv, "duration") or 0
            print(f"    {label(ck)[:60]:60s} {cd / UNITS_PER_MS:9.0f} ms  calls={get(cv, 'entry')}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
