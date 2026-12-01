"""Find land border province pairs between two countries for oracle scenarios (needs numpy; reads only the installed
game's map/definition.csv, map/provinces.bmp, map/rivers.bmp and history/states).

usage: python oracle/tools/find_border_pairs.py <game dir> <TAG_attacker> <TAG_defender>
Prints pairs (attacker province, defender province, defender terrain, attacker terrain, border pixels, river pixels on
the border, bunker in either) sorted by defender terrain. Provinces of states marked `impassable = yes` and borders of
type `impassable` in map/adjacencies.csv are skipped.
"""
import glob
import os
import re
import sys

import numpy as np


def read_bmp(path):
    with open(path, "rb") as f:
        data = f.read()
    off = int.from_bytes(data[10:14], "little")
    w = int.from_bytes(data[18:22], "little", signed=True)
    h = int.from_bytes(data[22:26], "little", signed=True)
    bpp = int.from_bytes(data[28:30], "little")
    row = ((w * bpp + 31) // 32) * 4
    arr = np.frombuffer(data, dtype=np.uint8, count=row * abs(h), offset=off).reshape(abs(h), row)
    if bpp == 24:
        px = arr[:, : w * 3].reshape(abs(h), w, 3)
        ids = (px[:, :, 2].astype(np.uint32) << 16) | (px[:, :, 1].astype(np.uint32) << 8) | px[:, :, 0]
        return ids
    return arr[:, :w].copy()


def main():
    game, att, dfn = sys.argv[1], sys.argv[2], sys.argv[3]
    color_to_id, terrain, kind = {}, {}, {}
    for line in open(os.path.join(game, "map/definition.csv"), encoding="latin-1"):
        parts = line.strip().split(";")
        if len(parts) < 8 or not parts[0].isdigit():
            continue
        pid = int(parts[0])
        r, g, b = int(parts[1]), int(parts[2]), int(parts[3])
        color_to_id[(r << 16) | (g << 8) | b] = pid
        terrain[pid] = parts[6]
        kind[pid] = parts[4]
    owner, bunker, impassable = {}, set(), set()
    for path in glob.glob(os.path.join(game, "history/states/*.txt")):
        text = open(path, encoding="utf-8-sig", errors="replace").read()
        text = re.sub(r"#[^\n]*", "", text)
        m = re.search(r"\bowner\s*=\s*([A-Z0-9]{3})", text)
        p = re.search(r"\bprovinces\s*=\s*\{([^}]*)\}", text)
        if not m or not p:
            continue
        # A state with `impassable = yes` cannot be fought through: combat_analyzer answers "Failed to start combat"
        # for a pair inside one (observed 2026-12-01, O4 desert pair North Darfur -> B.E.T.).
        blocked = re.search(r"\bimpassable\s*=\s*yes\b", text) is not None
        for pid in p.group(1).split():
            if pid.isdigit():
                owner[int(pid)] = m.group(1)
                if blocked:
                    impassable.add(int(pid))
    # Borders listed as `impassable` in map/adjacencies.csv (From;To;Type;...).
    blocked_borders = set()
    for line in open(os.path.join(game, "map/adjacencies.csv"), encoding="latin-1"):
        parts = line.strip().split(";")
        if len(parts) >= 3 and parts[0].isdigit() and parts[1].isdigit() and parts[2] == "impassable":
            blocked_borders.add((int(parts[0]), int(parts[1])))
            blocked_borders.add((int(parts[1]), int(parts[0])))
        for b in re.finditer(r"\b(\d+)\s*=\s*\{[^{}]*\bbunker\s*=", text):
            bunker.add(int(b.group(1)))
    ids = read_bmp(os.path.join(game, "map/provinces.bmp"))
    lut_keys = np.array(sorted(color_to_id), dtype=np.uint32)
    lut_vals = np.array([color_to_id[k] for k in lut_keys], dtype=np.int32)
    idx = np.searchsorted(lut_keys, ids)
    idx = np.clip(idx, 0, len(lut_keys) - 1)
    prov = np.where(lut_keys[idx] == ids, lut_vals[idx], -1)
    rivers = read_bmp(os.path.join(game, "map/rivers.bmp"))
    is_river = rivers <= 11
    pairs = {}
    for a, b, ra, rb in [
        (prov[:, :-1], prov[:, 1:], is_river[:, :-1], is_river[:, 1:]),
        (prov[:-1, :], prov[1:, :], is_river[:-1, :], is_river[1:, :]),
    ]:
        mask = a != b
        for x, y, r in zip(a[mask], b[mask], (ra | rb)[mask]):
            key = (min(int(x), int(y)), max(int(x), int(y)))  # one row per border, whichever side the pixel is on
            c = pairs.setdefault(key, [0, 0])
            c[0] += 1
            c[1] += int(r)
    rows = []
    for (x, y), (n, r) in pairs.items():
        for p, q in [(x, y), (y, x)]:
            if p in impassable or q in impassable or (p, q) in blocked_borders:
                continue
            if owner.get(p) == att and owner.get(q) == dfn and kind.get(p) == "land" and kind.get(q) == "land":
                rows.append((terrain[q], q, p, terrain[p], n, r, p in bunker or q in bunker))
    for t, q, p, tp, n, r, bk in sorted(set(rows)):
        print(f"defender {q:>6} {t:<9} <- attacker {p:>6} {tp:<9} border {n:>4} river {r:>3}{' BUNKER' if bk else ''}")


if __name__ == "__main__":
    main()
