#!/usr/bin/env python3
"""Bake Vape's GUI fonts into glyph atlases the click GUI draws 1:1 in physical pixels.

Vape packs Proxima with stb_truetype at 2x2 oversampling and draws each glyph as a quad scaled by
0.6 physical pixels per glyph unit, sampled with GL_LINEAR. This script reproduces that: it packs
the font with Vape's own stb port (Bake.java), then renders every glyph the way the GPU would at
four horizontal sub-pixel phases, so the mod can draw a glyph as a nearest-sampled blit at a whole
pixel and still land within a quarter pixel of where Vape puts it.

Writes assets/openvape/textures/gui/font/<name>.png (white, coverage in alpha) and
src/ui/vape/font_data.rs. Run from horizon-mod/: python3 tools/fontbake/bake.py
Needs numpy, Pillow and a JDK (JAVA_HOME or /usr/lib/jvm/java-25-openjdk).
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
MOD = os.path.dirname(os.path.dirname(HERE))
REPO = os.path.dirname(MOD)
FONT_SRC = os.path.join(REPO, "src/main/java/gg/vape/ui/font")
TTF = os.path.join(REPO, "src/main/resources/resources")
JDK = os.environ.get("JAVA_HOME", "/usr/lib/jvm/java-25-openjdk")

# (name, ttf, D): D is the size handed to stb (Vape's renderer size after its Proxima `--n`).
FONTS = [(f"r{d}", "proxima", d) for d in (16, 18, 20, 22, 24, 26, 28)] + [
    (f"b{d}", "proximabd", d) for d in (18, 20, 22, 24, 26)
]
PX = 0.6  # physical pixels per glyph unit at GUI scale 2 (Vape's 0.6 / guiScale, times the scale)
PHASES = 4
FIRST, LAST = 32, 126


def build_tool(work):
    src = os.path.join(work, "src/gg/vape/ui/font")
    os.makedirs(os.path.join(src, "stb"))
    for f in ("SmoothFontRasterState.java", "SmoothFontGlyph.java"):
        shutil.copy(os.path.join(FONT_SRC, f), src)
    for f in os.listdir(os.path.join(FONT_SRC, "stb")):
        if not f.startswith("StbGlyphCache"):
            shutil.copy(os.path.join(FONT_SRC, "stb", f), os.path.join(src, "stb"))
    strip = re.compile(r"^import (gg\.vape\.Vape|gg\.vape\.wrapper\.|org\.lwjgl\.|gg\.vape\.ui\.font\.stb\.StbGlyphCacheEntry).*\n", re.M)
    for root, _, files in os.walk(os.path.join(work, "src")):
        for f in files:
            p = os.path.join(root, f)
            with open(p) as fh:
                text = fh.read()
            with open(p, "w") as fh:
                fh.write(strip.sub("", text))
    sources = [os.path.join(r, f) for r, _, fs in os.walk(os.path.join(work, "src")) for f in fs]
    sources.append(os.path.join(HERE, "Bake.java"))
    subprocess.run([f"{JDK}/bin/javac", "-nowarn", "-d", os.path.join(work, "out")] + sources, check=True,
                   stderr=subprocess.DEVNULL)


def pack(work, ttf, d):
    pre = os.path.join(work, f"{ttf}{d}")
    subprocess.run([f"{JDK}/bin/java", "-cp", os.path.join(work, "out"), "Bake", os.path.join(TTF, ttf + ".ttf"),
                    str(d), pre], check=True)
    lines = open(pre + ".txt").read().split("\n")
    head = lines[0].split()
    ascent = int(head[1]) * float(head[3])
    glyphs = {}
    for line in lines[1:]:
        if line.strip():
            p = line.split()
            glyphs[int(p[0])] = tuple(int(v) for v in p[1:5]) + tuple(float(v) for v in p[5:])
    raw = open(pre + ".pgm", "rb").read()
    hdr, data = raw.split(b"\n", 1)
    _, w, h, _ = hdr.split()
    bmp = np.frombuffer(data, np.uint8).reshape(int(h), int(w)).astype(np.float64) / 255.0
    return ascent, glyphs, bmp


def sample(bmp, u, v):
    """GL_LINEAR at texel coordinates (texel centres at +0.5); outside the atlas reads 0."""
    x, y = u - 0.5, v - 0.5
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = x - x0, y - y0
    H, W = bmp.shape

    def t(yy, xx):
        ok = (xx >= 0) & (xx < W) & (yy >= 0) & (yy < H)
        return np.where(ok, bmp[np.clip(yy, 0, H - 1), np.clip(xx, 0, W - 1)], 0.0)

    return (t(y0, x0) * (1 - fx) * (1 - fy) + t(y0, x0 + 1) * fx * (1 - fy)
            + t(y0 + 1, x0) * (1 - fx) * fy + t(y0 + 1, x0 + 1) * fx * fy)


def raster(glyph, bmp, ox, oy):
    """The glyph's coverage when its origin sits at (ox, oy) in a pixel grid: (left, top, alpha)."""
    x0, y0, x1, y1, xo, yo, _adv, xo2, yo2 = glyph
    L, T, R, B = ox + xo * PX, oy + yo * PX, ox + xo2 * PX, oy + yo2 * PX
    if R <= L or B <= T:
        return 0, 0, np.zeros((0, 0))
    xs = np.arange(int(np.floor(L)), int(np.ceil(R)))
    ys = np.arange(int(np.floor(T)), int(np.ceil(B)))
    cx, cy = xs + 0.5, ys + 0.5
    # A pixel is drawn when its centre lies inside the quad (the rasteriser's rule).
    inx, iny = (cx >= L) & (cx < R), (cy >= T) & (cy < B)
    if not inx.any() or not iny.any():
        return 0, 0, np.zeros((0, 0))
    u = x0 + (cx - L) / (R - L) * (x1 - x0)
    v = y0 + (cy - T) / (B - T) * (y1 - y0)
    U, V = np.meshgrid(u, v)
    a = sample(bmp, U, V) * np.outer(iny, inx)
    rows, cols = np.nonzero(a > 1 / 512)
    if len(rows) == 0:
        return 0, 0, np.zeros((0, 0))
    a = a[rows.min():rows.max() + 1, cols.min():cols.max() + 1]
    return int(xs[cols.min()]), int(ys[rows.min()]), a


class Packer:
    """Shelf packing into a fixed-width atlas."""

    def __init__(self, width):
        self.w, self.x, self.y, self.row = width, 0, 0, 0
        self.items = []

    def add(self, img):
        h, w = img.shape
        if self.x + w + 1 > self.w:
            self.x, self.y, self.row = 0, self.y + self.row + 1, 0
        at = (self.x, self.y)
        self.items.append((at, img))
        self.x += w + 1
        self.row = max(self.row, h)
        return at

    def image(self):
        h = self.y + self.row + 1
        h = 1 << (h - 1).bit_length()
        out = np.zeros((h, self.w))
        for (x, y), img in self.items:
            out[y:y + img.shape[0], x:x + img.shape[1]] = img
        rgba = np.zeros((h, self.w, 4), np.uint8)
        rgba[..., :3] = 255
        rgba[..., 3] = np.round(np.clip(out, 0, 1) * 255).astype(np.uint8)
        return Image.fromarray(rgba, "RGBA"), h


def main():
    out_tex = os.path.join(MOD, "assets/openvape/textures/gui/font")
    os.makedirs(out_tex, exist_ok=True)
    rust = ["// @generated by tools/fontbake/bake.py: Vape's GUI fonts as glyph atlases. Do not edit.",
            "use super::font::{FontData, Glyph, Quad};", ""]
    with tempfile.TemporaryDirectory() as work:
        build_tool(work)
        for name, ttf, d in FONTS:
            ascent, glyphs, bmp = pack(work, ttf, d)
            base = ascent * PX
            fy = base - np.floor(base)
            packer = Packer(512)
            entries = []
            for c in range(FIRST, LAST + 1):
                g = glyphs[c]
                quads = []
                for k in range(PHASES):
                    left, top, a = raster(g, bmp, k / PHASES, fy)
                    if a.size == 0:
                        quads.append((0, 0, 0, 0, 0, 0))
                        continue
                    u, v = packer.add(a)
                    # Offsets from the pen's whole-pixel x and the text's top y.
                    quads.append((u, v, a.shape[1], a.shape[0], left, top + int(np.floor(base))))
                entries.append((c, g[6] * PX, quads))
            img, h = packer.image()
            img.save(os.path.join(out_tex, f"{name}.png"))
            # Line metrics: Vape's string height is D * 0.6 (in glyph units) times the draw scale.
            rust.append(f"pub static {name.upper()}: FontData = FontData {{")
            rust.append(f'    texture: "openvape:gui/font/{name}",')
            rust.append(f"    size: [512, {h}],")
            rust.append(f"    height: {d * 0.6 * PX:.4f},")
            rust.append(f"    ascent: {base:.4f},")
            rust.append("    glyphs: [")
            for c, adv, quads in entries:
                qs = ", ".join(f"Quad {{ u: {q[0]}, v: {q[1]}, w: {q[2]}, h: {q[3]}, x: {q[4]}, y: {q[5]} }}" for q in quads)
                rust.append(f"        Glyph {{ advance: {adv:.5f}, quads: [{qs}] }}, // {chr(c)!r}")
            rust.append("    ],")
            rust.append("};")
            rust.append("")
            print(name, "atlas 512x%d" % h, file=sys.stderr)
    with open(os.path.join(MOD, "src/ui/vape/font_data.rs"), "w") as fh:
        fh.write("\n".join(rust))


if __name__ == "__main__":
    main()
