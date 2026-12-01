"""Summarise a run of profile_sampler.ps1 (milestone M4.5). Python 3 standard library only.

usage: python oracle/tools/profile_summary.py <sampler output dir> [--merge-seconds S]

Splits the run at autosave rewrites. With the game's autosave set to MONTHLY, each segment between two rewrites is one
in-game month (an assumption the scenario checks against the final date). Per segment it prints the wall seconds it
took, the mean number of cores busy, the mean share of the busiest thread, and the memory at its end. Rewrites closer
than --merge-seconds (default: twice the sampling interval) are treated as one save written across two samples.
"""
import csv
import os
import sys


def read_csv(path, numeric=()):
    """Rows as dicts. NUL bytes are dropped and rows whose `numeric` fields are missing or not numbers are skipped:
    a power cut during a run left NUL-filled, torn last lines (seen 2026-12-01, P1b)."""
    with open(path, encoding="utf-8-sig", newline="") as f:
        text = f.read().replace("\x00", "")
    rows = []
    for row in csv.DictReader(text.splitlines()):
        try:
            for key in numeric:
                float(row[key])
        except (KeyError, TypeError, ValueError):
            continue
        rows.append(row)
    return rows


def read_meta(path):
    meta = {}
    if os.path.exists(path):
        with open(path, encoding="utf-8-sig") as f:
            for line in f:
                if "=" in line:
                    key, value = line.rstrip("\r\n").split("=", 1)
                    meta[key.strip()] = value.strip()
    return meta


def main(argv):
    args = [a for a in argv[1:]]
    merge = None
    if "--merge-seconds" in args:
        i = args.index("--merge-seconds")
        if i + 1 >= len(args):
            print(__doc__)
            return 2
        merge = float(args[i + 1])
        del args[i : i + 2]
    if len(args) != 1:
        print(__doc__)
        return 2
    out = args[0]
    meta = read_meta(os.path.join(out, "meta.txt"))
    interval = float(meta.get("interval_seconds", "5"))
    if merge is None:
        merge = 2 * interval

    samples = read_csv(os.path.join(out, "samples.csv"), ("t_s", "cpu_s", "top_thread_share", "working_set_mb"))
    saves = read_csv(os.path.join(out, "autosaves.csv"), ("t_s",))
    if not samples:
        print("no samples")
        return 1

    cuts = []
    for row in saves:
        # The game writes autosave_temp.hoi4 first and then autosave.hoi4 (seen 2026-12-01): one month, one cut.
        if "_temp" in row.get("file", ""):
            continue
        t = float(row["t_s"])
        if cuts and t - cuts[-1] < merge:
            continue
        cuts.append(t)

    print(f"run: {meta.get('cpu', '?')}, {meta.get('logical_processors', '?')} logical processors, "
          f"interval {interval:g} s, {len(samples)} samples, {len(cuts)} autosaves")
    whole_cpu = sum(float(r["cpu_s"]) for r in samples)
    whole_t = float(samples[-1]["t_s"])
    print(f"whole run: {whole_t:.0f} s wall, {whole_cpu:.0f} s CPU, mean cores busy {whole_cpu / whole_t:.2f}")
    print()
    print("segment  start_s  wall_s  cores_busy  top_thread_share  working_set_mb")

    bounds = [0.0] + cuts + [float("inf")]
    for k in range(len(bounds) - 1):
        lo, hi = bounds[k], bounds[k + 1]
        seg = [r for r in samples if lo < float(r["t_s"]) <= hi]
        if not seg:
            continue
        cpu = sum(float(r["cpu_s"]) for r in seg)
        end = float(seg[-1]["t_s"])
        wall = end - lo
        # Busiest-thread share weighted by CPU, so idle samples do not dilute it.
        top = sum(float(r["top_thread_share"]) * float(r["cpu_s"]) for r in seg)
        share = top / cpu if cpu > 0 else 0.0
        label = "before 1st" if k == 0 else ("after last" if hi == float("inf") else str(k))
        print(f"{label:>10}  {lo:7.0f}  {wall:6.0f}  {cpu / wall if wall > 0 else 0:10.2f}  {share:16.2f}  "
              f"{float(seg[-1]['working_set_mb']):14.0f}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
