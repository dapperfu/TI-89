#!/usr/bin/env python3
"""Render every me365 screen from me365.TXT onto a TI-89 LCD (and calculator skin)."""
import os
import re
import sys

from PIL import Image, ImageDraw

sys.path.insert(0, os.path.dirname(__file__))
import ti_lcd as L  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "docs", "img", "me365")
SKIN = os.path.join(os.path.dirname(__file__), "ti89t_skin.png")

TOK = {
    "->": "→", "theta": "θ", "sigma": "σ", "mu": "μ", "pi": "π", "omega": "ω", "zeta": "ζ",
    "tau": "τ", "phi": "φ", "psi": "ψ", "alpha": "α", "beta": "β", "Delta": "Δ", "delta": "∂",
    "Sigma": "Σ", "integral": "∫", "root": "√", "e": "e", "i": "i", "infinity": "∞", "(-)": "-",
    "^2": "²", "^-1": "⁻¹", "^+": "±", "<=": "≤", ">=": "≥", "!=": "≠", "diff": "d", "/_": "∠",
    "ee": "E", "o": "°", "xmean": "x̄", "ymean": "ȳ",
}


def detok(s):
    s = re.sub(r"\\([^\\]+)\\", lambda m: TOK.get(m.group(1), m.group(1)), s)
    return s.replace("x̄", "x̄").replace("ȳ", "ȳ")


def split_args(s):
    return re.findall(r'"((?:[^"])*)"', s)


def parse(path):
    src = open(path, encoding="latin-1").read().splitlines()
    titles, menus, cur = [], [], None
    screens, label = {}, None
    for ln in src:
        m = re.match(r'Title\s+"(.*?)"', ln)
        if m:
            titles.append(detok(m.group(1)))
            cur = []
            menus.append(cur)
            continue
        m = re.match(r'Item\s+"(.*?)",(.*)', ln)
        if m:
            cur.append((detok(m.group(1)), m.group(2).strip()))
            continue
        m = re.match(r"Lbl\s+(\S+)", ln)
        if m:
            label = m.group(1)
            screens[label] = []
            continue
        m = re.match(r"Disp\s+(.*)", ln)
        if m and label:
            screens[label] += [detok(a) for a in split_args(m.group(1))]
    return titles, menus, screens


def draw_combining(img):
    """5x7 lacks combining overline: emulate x̄ / ȳ by post-processing is overkill; we
    simply let the font fall back. (Kept for clarity.)"""
    return img


def base(titles, active=None):
    im = L.screen()
    L.toolbar(im, titles, active)
    L.statusbar(im, "MAIN", "RAD AUTO", "FUNC   PAUSE" if False else "FUNC")
    return im


def text_lines(lines):
    # Combining overline is not in the font; write x̄ as x̅ substitute "x‾"
    return [ln.replace("x̄", "x̅").replace("ȳ", "y̅") for ln in lines]


def save(im, name):
    L.scaled(im, 3).save(os.path.join(OUT, name + ".png"))


def photo(im, name):
    if not os.path.exists(SKIN):
        return
    sk = Image.open(SKIN).convert("RGB")
    sk.paste(im, (31, 46))
    sk.resize((sk.width * 2, sk.height * 2), Image.NEAREST).save(os.path.join(OUT, "photo-" + name + ".png"))


def main():
    os.makedirs(OUT, exist_ok=True)
    titles, menus, screens = parse(os.path.join(ROOT, "me365.TXT"))
    # TI-89 shows 8 tabs max; StrainG (9th) is unreachable on the 89 (TI-92 only)
    tabs = titles[:8]
    im = base(tabs)
    L.io_lines(im, [])
    save(im, "start")
    photo(im, "start")
    slugmap = {"mk\\theta\\k": "mkthetak"}
    for fi, items in enumerate(menus[1:8], start=1):
        fk = f"F{fi + 1}"
        im = base(tabs, fi)
        L.dropdown(im, tabs, fi, [t for t, _ in items])
        save(im, "menu-" + fk)
        photo(im, "menu-" + fk)
        for n, (t, lbl) in enumerate(items):
            im = base(tabs)
            L.io_lines(im, text_lines(screens.get(lbl, [])))
            slug = slugmap.get(lbl, lbl)
            save(im, slug)
            if n == 0:
                photo(im, slug)
    print("rendered", len(os.listdir(OUT)), "files")


if __name__ == "__main__":
    main()
