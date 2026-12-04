"""Oracle M4: in which colour space does the original blend its thin border lines?

usage: python oracle/tools/line_blend_fit.py <shot dir>

Reads the oracle M4 shots (`<view>_n32*.png`, all frames of one view are averaged), finds thin dark line crossings
(3 to 5 screen pixels wide, flat background on both sides) in fixed screen regions, and fits two models per colour
channel over all crossings:

    stored values:  core = (1 - a) * background + K
    linear light:   dec(core) = (1 - a) * dec(background) + K      (dec = the sRGB decoding curve)

A border line drawn by alpha blending a dark texel must give K >= 0 (a colour cannot be negative) in the model that
matches the original. Needs numpy only; the PNG reader handles the 8-bit RGB files that `m1_window.ps1 wshot` writes.
"""
import glob
import os
import struct
import sys
import zlib

import numpy as np

# Screen regions (1920 x 1080 shots) holding land with province lines and no haze; see oracle/README.md, M4.
REGIONS = {
    "ger_green": ("gerhol", 1000, 1920, 300, 1080),
    "nl_sand": ("gerhol", 560, 940, 380, 1000),
    "pol_land": ("gerpol", 0, 1300, 640, 1080),
    "sic_land": ("messina", 0, 1100, 600, 1080),
    "cal_land": ("messina", 1150, 1650, 0, 700),
    "tur_land": ("bosph", 0, 1920, 0, 1080),
    "fyn_land": ("fyn", 0, 1920, 0, 1080),
    "tsu_land": ("tsugaru", 0, 1920, 0, 1080),
}


def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, idat, w, h, ch = 8, b"", 0, 0, 0
    while pos < len(data):
        n, typ = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        pos += 12 + n
        if typ == b"IHDR":
            w, h, depth, ctype, _, _, inter = struct.unpack(">IIBBBBB", body)
            if depth != 8 or inter != 0 or ctype not in (2, 6):
                raise ValueError(f"{path}: unsupported PNG format")
            ch = 3 if ctype == 2 else 4
        elif typ == b"IDAT":
            idat += body
    raw = np.frombuffer(zlib.decompress(idat), dtype=np.uint8)
    stride = w * ch
    out = np.zeros((h, stride), dtype=np.int32)
    prev = np.zeros(stride, dtype=np.int32)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)].astype(np.int32)
        cur = line.copy()
        if f == 1:
            for x in range(ch, stride):
                cur[x] = (cur[x] + cur[x - ch]) & 255
        elif f == 2:
            cur = (line + prev) & 255
        elif f == 3:
            for x in range(stride):
                left = cur[x - ch] if x >= ch else 0
                cur[x] = (cur[x] + ((left + prev[x]) >> 1)) & 255
        elif f == 4:
            for x in range(stride):
                a = cur[x - ch] if x >= ch else 0
                b = prev[x]
                c = prev[x - ch] if x >= ch else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                cur[x] = (cur[x] + (a if pa <= pb and pa <= pc else (b if pb <= pc else c))) & 255
        out[y] = cur
        prev = cur
    return out.reshape(h, w, ch)[:, :, :3]


def dec(v):
    v = np.clip(np.asarray(v, dtype=float) / 255.0, 0, 1)
    return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def enc(lin):
    lin = np.clip(np.asarray(lin, dtype=float), 0, 1)
    return 255.0 * np.where(lin <= 0.0031308, lin * 12.92, 1.055 * lin ** (1 / 2.4) - 0.055)


def crossings(lum, px, wmin=3, wmax=5, gap=3, side=4, tol=8.0, depth=20.0):
    """Dark runs of wmin..wmax pixels in one scan line with a flat, equal background on both sides."""
    found = []
    n = len(lum)
    i = side + gap
    while i < n - side - gap:
        if lum[i] < lum[i - 1] - depth / 2:
            for w in range(wmin, wmax + 1):
                j = i + w
                if j + gap + side > n:
                    break
                if lum[j] > lum[j - 1] + depth / 2:
                    left, right = px[i - gap - side:i - gap], px[j + gap:j + gap + side]
                    core = px[i:j]
                    a, b = left.mean(0), right.mean(0)
                    flat = left.std(0).max() <= tol and right.std(0).max() <= tol and np.abs(a - b).max() <= tol
                    if flat and core.std(0).max() <= 2.5 * tol and (a + b).mean() / 2 - core.mean() >= depth:
                        found.append(((a + b) / 2, core.mean(0)))
                        i = j
                    break
        i += 1
    return found


def fit(x, y):
    """Least squares line y = s x + k, refitted three times without the worst 10 %."""
    m = np.vstack([x, np.ones_like(x)]).T
    p = np.linalg.lstsq(m, y, rcond=None)[0]
    for _ in range(3):
        r = np.abs(m @ p - y)
        keep = r <= np.percentile(r, 90)
        p = np.linalg.lstsq(m[keep], y[keep], rcond=None)[0]
    return p, keep


def main():
    shots = sys.argv[1]
    means = {}
    bg_all, core_all = [], []
    for name, (view, x0, x1, y0, y1) in REGIONS.items():
        if view not in means:
            files = sorted(glob.glob(os.path.join(shots, f"{view}_n32*.png")))
            if not files:
                print(f"{view}: no shots, skipped")
                means[view] = None
                continue
            means[view] = np.mean([read_png(f).astype(float) for f in files], axis=0)
        img = means[view]
        if img is None:
            continue
        sub = img[y0:y1, x0:x1]
        lum = sub.mean(2)
        pairs = []
        for r in range(sub.shape[0]):
            pairs += crossings(lum[r], sub[r])
        for k in range(sub.shape[1]):
            pairs += crossings(lum[:, k], sub[:, k])
        bg = np.array([p[0] for p in pairs]).reshape(-1, 3)
        core = np.array([p[1] for p in pairs]).reshape(-1, 3)
        keep = (core.mean(1) < 0.55 * bg.mean(1)) & (core[:, 2] >= core[:, 0])  # dark, not reddish: border lines
        bg, core = bg[keep], core[keep]
        bg_all.append(bg)
        core_all.append(core)
        if len(bg):
            b, c = np.median(bg, 0), np.median(core, 0)
            print(f"{name:10} n={len(bg):5} background {b.round()} core {c.round()}")
    bg, core = np.concatenate(bg_all), np.concatenate(core_all)
    print(f"crossings {len(bg)}, background luminance {bg.mean(1).min():.0f}..{bg.mean(1).max():.0f}")
    for ch, label in enumerate("RGB"):
        (sg, kg), _ = fit(bg[:, ch], core[:, ch])
        (sl, kl), _ = fit(dec(bg[:, ch]), dec(core[:, ch]))
        print(f"{label}: stored values a={1 - sg:.3f} K={kg:+6.1f} | linear light a={1 - sl:.3f} K={kl:+.4f}")


if __name__ == "__main__":
    main()
