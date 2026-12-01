"""Summarise the game's own per-system tick timings (milestone M4.5). Python 3 standard library only.

The console commands `gamestate_timer on` + `timer_restart`, later `timer_dump`, make the game write
`logs/timer_dump_<id>.txt`: a header line (build, OS, CPU), a column line (DATE, FULL_TICK, then one column per
system), then one row per in-game hour with milliseconds per column. Observed 2026-12-01 on revision 0fd124c5: the
system columns add up to FULL_TICK within 0.5%.

usage: python oracle/tools/timer_summary.py [--by month|year] <timer_dump file> [more files ...]

Prints, per period, the mean FULL_TICK in milliseconds per in-game hour and each system's share of it, so growth
with in-game time shows as rising numbers down the table.
"""
import csv
import sys


def read_dump(path):
    """Return (column names, rows); each row is (date string, list of ints). Malformed rows are skipped."""
    with open(path, encoding="utf-8", errors="replace", newline="") as f:
        lines = list(csv.reader(f))
    header_at = next((i for i, r in enumerate(lines) if r and r[0] == "DATE"), None)
    if header_at is None:
        raise ValueError(f"{path}: no DATE header line")
    names = lines[header_at][1:]
    rows = []
    for r in lines[header_at + 1 :]:
        if len(r) != len(names) + 1:
            continue
        try:
            rows.append((r[0], [int(x) for x in r[1:]]))
        except ValueError:
            continue
    return names, rows


def period(date, by):
    # Dates look like 1936_01_31_04 (year, month, day, hour).
    parts = date.split("_")
    return parts[0] if by == "year" else "_".join(parts[:2])


def main(argv):
    args = argv[1:]
    by = "month"
    if len(args) >= 2 and args[0] == "--by":
        by = args[1]
        args = args[2:]
    if by not in ("month", "year") or not args:
        print(__doc__)
        return 2

    names = None
    groups = {}
    order = []
    for path in args:
        file_names, rows = read_dump(path)
        if names is None:
            names = file_names
        elif file_names != names:
            print(f"{path}: different columns, skipped")
            continue
        for date, values in rows:
            key = period(date, by)
            if key not in groups:
                groups[key] = [0, [0] * len(names)]
                order.append(key)
            groups[key][0] += 1
            for i, v in enumerate(values):
                groups[key][1][i] += v
    if not groups:
        print("no rows")
        return 1

    # Columns that ever take time, largest first; the same name can appear more than once (INVALID_SCOPE).
    full = names.index("FULL_TICK")
    totals = [sum(g[1][i] for g in groups.values()) for i in range(len(names))]
    shown = sorted((i for i in range(len(names)) if i != full and totals[i] > 0), key=lambda i: -totals[i])

    print(f"{'period':>8} {'hours':>6} {'ms/hour':>8}  " + " ".join(f"{names[i][:12]:>12}" for i in shown))
    for key in sorted(order):
        hours, sums = groups[key]
        tick = sums[full]
        cells = " ".join(f"{(100.0 * sums[i] / tick if tick else 0):11.1f}%" for i in shown)
        print(f"{key:>8} {hours:6d} {tick / hours:8.1f}  {cells}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
