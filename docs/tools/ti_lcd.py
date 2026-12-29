"""Render TI-89 style LCD screens (160x100) from program source.

Uses the X11 misc-fixed 5x7 / 4x6 bitmap fonts (ISO 10646), which match the
TI-89 large/small fonts closely, read with a minimal PCF parser.
"""
import gzip
import struct

from PIL import Image, ImageDraw

W, H = 160, 100
BG = (207, 230, 198)  # LCD green-grey
FG = (34, 46, 40)

PCF_METRICS, PCF_BITMAPS, PCF_BDF_ENCODINGS = 1 << 2, 1 << 3, 1 << 5


class PCF:
    def __init__(self, path):
        data = gzip.open(path).read()
        assert data[:4] == b"\x01fcp"
        (n,) = struct.unpack_from("<I", data, 4)
        tables = {}
        for i in range(n):
            t, fmt, size, off = struct.unpack_from("<IIII", data, 8 + 16 * i)
            tables[t] = off
        self.d = data
        self.metrics = self._metrics(tables[PCF_METRICS])
        self.bitmaps, self.bfmt = self._bitmaps(tables[PCF_BITMAPS])
        self.enc = self._encodings(tables[PCF_BDF_ENCODINGS])

    def _fmt(self, off):
        (fmt,) = struct.unpack_from("<I", self.d, off)
        return fmt, (">" if fmt & 4 else "<")

    def _metrics(self, off):
        fmt, e = self._fmt(off)
        out = []
        if fmt & 0x100:  # compressed
            (cnt,) = struct.unpack_from(e + "H", self.d, off + 4)
            p = off + 6
            for _ in range(cnt):
                l, r, w, a, dsc = (b - 0x80 for b in self.d[p:p + 5])
                out.append((l, r, w, a, dsc))
                p += 5
        else:
            (cnt,) = struct.unpack_from(e + "I", self.d, off + 4)
            p = off + 8
            for _ in range(cnt):
                l, r, w, a, dsc, _attr = struct.unpack_from(e + "hhhhhH", self.d, p)
                out.append((l, r, w, a, dsc))
                p += 12
        return out

    def _bitmaps(self, off):
        fmt, e = self._fmt(off)
        (cnt,) = struct.unpack_from(e + "I", self.d, off + 4)
        offs = struct.unpack_from(e + "%dI" % cnt, self.d, off + 8)
        p = off + 8 + 4 * cnt
        sizes = struct.unpack_from(e + "4I", self.d, p)
        base = p + 16
        return [base + o for o in offs], fmt

    def _encodings(self, off):
        fmt, e = self._fmt(off)
        c2min, c2max, c1min, c1max, default = struct.unpack_from(e + "5H", self.d, off + 4)
        p = off + 14
        n = (c2max - c2min + 1) * (c1max - c1min + 1)
        idx = struct.unpack_from(e + "%dH" % n, self.d, p)
        enc = {}
        k = 0
        for b1 in range(c1min, c1max + 1):
            for b2 in range(c2min, c2max + 1):
                if idx[k] != 0xFFFF:
                    enc[(b1 << 8) | b2] = idx[k]
                k += 1
        return enc

    def glyph(self, ch):
        gi = self.enc.get(ord(ch))
        if gi is None:
            gi = self.enc.get(ord("?"))
        l, r, w, a, dsc = self.metrics[gi]
        pad = [1, 2, 4, 8][self.bfmt & 3]
        msb = bool(self.bfmt & 8)
        rowbytes = (((r - l) + 7) // 8 + pad - 1) // pad * pad
        p = self.bitmaps[gi]
        rows = []
        for y in range(a + dsc):
            row = self.d[p + y * rowbytes:p + (y + 1) * rowbytes]
            bits = []
            for x in range(r - l):
                byte = row[x // 8]
                bit = (byte >> (7 - x % 8)) & 1 if msb else (byte >> (x % 8)) & 1
                bits.append(bit)
            rows.append(bits)
        return l, w, a, rows


FONTS = {}


def font(name):
    if name not in FONTS:
        FONTS[name] = PCF(f"/usr/share/fonts/X11/misc/{name}.pcf.gz")
    return FONTS[name]


def text(img, x, y, s, fnt="5x7", color=FG, ascent=None):
    """Draw string with top-left at (x,y). Returns end x."""
    f = font(fnt)
    px = img.load()
    asc = ascent if ascent is not None else (6 if fnt == "5x7" else 5)
    for ch in s:
        l, w, a, rows = f.glyph(ch)
        for gy, row in enumerate(rows):
            for gx, b in enumerate(row):
                X, Y = x + l + gx, y + asc - a + gy
                if b and 0 <= X < W and 0 <= Y < H:
                    px[X, Y] = color
        x += w + (1 if fnt == "5x7" else 0)
    return x


def width(s, fnt="5x7"):
    f = font(fnt)
    return sum(f.glyph(c)[1] + (1 if fnt == "5x7" else 0) for c in s)


def screen():
    return Image.new("RGB", (W, H), BG)


def toolbar(img, titles, active=None):
    """Draw a program toolbar (titles = list of strings, F1..)."""
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, W - 1, 13], fill=BG)
    x = 0
    for i, t in enumerate(titles):
        lab = f"F{i + 1}"
        cw = max(width(lab, "4x6"), width(t, "4x6")) + 4
        if x + cw > W:
            break
        if i == active:
            d.rectangle([x, 0, x + cw, 13], fill=FG)
            col = BG
        else:
            col = FG
        d.line([x + cw, 0, x + cw, 13], fill=FG)
        text(img, x + (cw - width(lab, "4x6")) // 2 + 1, 1, lab, "4x6", col)
        text(img, x + (cw - width(t, "4x6")) // 2 + 1, 7, t, "4x6", col)
        x += cw
    d.line([0, 13, W - 1, 13], fill=FG)
    d.line([0, 14, W - 1, 14], fill=FG)
    return img


def statusbar(img, left="MAIN", mid="RAD AUTO", right="FUNC"):
    d = ImageDraw.Draw(img)
    d.line([0, 92, W - 1, 92], fill=FG)
    text(img, 1, 94, left, "4x6")
    text(img, 50, 94, mid, "4x6")
    text(img, 110, 94, right, "4x6")


def dropdown(img, titles, active, items):
    """Open menu under toolbar tab `active` listing items."""
    x = 0
    for i, t in enumerate(titles[:active]):
        lab = f"F{i + 1}"
        x += max(width(lab, "4x6"), width(t, "4x6")) + 4
    x = min(x, W - 2 - max(width(f"{i + 1}:{s}") for i, s in enumerate(items)) - 6)
    wbox = max(width(f"{i + 1}:{s}") for i, s in enumerate(items)) + 5
    hbox = 8 * len(items) + 3
    d = ImageDraw.Draw(img)
    d.rectangle([x, 14, x + wbox, 14 + hbox], fill=BG, outline=FG)
    d.line([x + 1, 15 + hbox, x + wbox + 1, 15 + hbox], fill=FG)
    d.line([x + wbox + 1, 15, x + wbox + 1, 15 + hbox], fill=FG)
    for i, s in enumerate(items):
        y = 16 + 8 * i
        if i == 0:
            d.rectangle([x + 1, y - 1, x + wbox - 1, y + 7], fill=FG)
            text(img, x + 3, y, f"{i + 1}:{s}", color=BG)
        else:
            text(img, x + 3, y, f"{i + 1}:{s}")


def io_lines(img, lines, top=16, wrap=True):
    """Program I/O screen lines (Disp). Scrolls like the calculator: last lines kept."""
    maxc = 26
    out = []
    for ln in lines:
        while wrap and len(ln) > maxc:
            out.append(ln[:maxc])
            ln = ln[maxc:]
        out.append(ln)
    rows = (91 - top) // 8
    out = out[-rows:]
    for i, ln in enumerate(out):
        text(img, 1, top + 8 * i, ln)


def scaled(img, k=3):
    return img.resize((W * k, H * k), Image.NEAREST)
