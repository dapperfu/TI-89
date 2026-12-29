#!/usr/bin/env python3
"""Render screens for ME 452, ME 572, ME 575 and STAT 514."""
import os
import sys

import sympy as sp
from PIL import ImageDraw

sys.path.insert(0, os.path.dirname(__file__))
import ti_lcd as L  # noqa: E402
from render_me365 import ROOT, parse, text_lines  # noqa: E402

IMG = os.path.join(ROOT, "docs", "img")


def save(im, cls, name):
    os.makedirs(os.path.join(IMG, cls), exist_ok=True)
    L.scaled(im, 3).save(os.path.join(IMG, cls, name + ".png"))


# ------------------------------------------------------------------ toolbar programs
def toolbar_program(cls, txt, prog, sample):
    titles, menus, screens = parse(os.path.join(ROOT, cls, txt))
    tabs = titles[:8]
    for fi, items in enumerate(menus[1:8], start=1):
        im = L.screen()
        L.toolbar(im, tabs, fi)
        L.dropdown(im, tabs, fi, [t for t, _ in items][:9])
        L.statusbar(im, cls.upper(), "RAD AUTO", "FUNC")
        save(im, cls, f"{prog}-F{fi + 1}_{''.join(c for c in titles[fi] if c.isascii() and c.isalnum()) or 'sigma'}_menu")
    for lbl in sample:
        im = L.screen()
        L.toolbar(im, tabs)
        L.io_lines(im, text_lines([l for l in screens[lbl]]))
        L.statusbar(im, cls.upper(), "RAD AUTO", "FUNC")
        save(im, cls, f"{prog}-{lbl}")


# ------------------------------------------------------------------ home screen
def ti(e):
    s = sp.sstr(e).replace("**", "^").replace("sqrt", "√").replace("pi", "π")
    for g in ("theta", "alpha", "phi"):
        s = s.replace(g, {"theta": "θ", "alpha": "α", "phi": "φ"}[g])
    return s


def mat_lines(M):
    cells = [[ti(M[i, j]) for j in range(M.cols)] for i in range(M.rows)]
    w = [max(len(cells[i][j]) for i in range(M.rows)) for j in range(M.cols)]
    out = []
    for i in range(M.rows):
        out.append("[" + " ".join(cells[i][j].rjust(w[j]) for j in range(M.cols)) + "]")
    return out


def home(entries, folder, entry_line=""):
    """entries: list of (input, result) where result is str or Matrix."""
    im = L.screen()
    d = ImageDraw.Draw(im)
    # Home toolbar
    L.toolbar(im, ["Tools", "Algebra", "Calc", "Other", "PrgmIO", "Clean Up"])
    rows = []
    for inp, res in entries:
        rows.append(("L", inp))
        if isinstance(res, sp.MatrixBase):
            for ln in mat_lines(res):
                rows.append(("R", ln))
        else:
            rows.append(("R", res))
    rows = rows[-8:]
    y = 16
    for side, s in rows:
        if side == "L":
            L.text(im, 1, y, s)
        else:
            L.text(im, max(1, 159 - L.width(s)), y, s)
        y += 8
        d.line([0, y - 1, 159, y - 1], fill=L.BG)
    d.rectangle([0, 81, 159, 91], fill=L.BG, outline=L.FG)
    L.text(im, 2, 83, entry_line)
    L.statusbar(im, folder.upper(), "RAD AUTO", f"FUNC {len(entries)}/30")
    return im


def me572():
    th, d, a, al = sp.symbols("theta d a alpha")
    rotz = sp.Matrix([[sp.cos(th), -sp.sin(th), 0], [sp.sin(th), sp.cos(th), 0], [0, 0, 1]])
    save(home([("rotz(θ)", rotz)], "me572", "rotz(θ)"), "me572", "1-rotz")
    r = rotz.subs(th, sp.pi / 6)
    save(home([("rotz(π/6)", r)], "me572", "rotz(π/6)"), "me572", "2-rotz_pi6")

    def dh(t, dd, aa, alp):
        return sp.Matrix([[sp.cos(t), -sp.sin(t) * sp.cos(alp), sp.sin(t) * sp.sin(alp), aa * sp.cos(t)],
                          [sp.sin(t), sp.cos(t) * sp.cos(alp), -sp.cos(t) * sp.sin(alp), aa * sp.sin(t)],
                          [0, sp.sin(alp), sp.cos(alp), dd], [0, 0, 0, 1]])
    save(home([("dh(π/2,0,a,0)", dh(sp.pi / 2, 0, a, 0))], "me572", "dh(π/2,0,a,0)"), "me572", "3-dh")
    save(home([("dh(0,d,0,π/2)", dh(0, d, 0, sp.pi / 2))], "me572", "dh(0,d,0,π/2)"), "me572", "4-dh_twist")


def me575():
    s = sp.symbols("s")
    A = sp.Matrix([[0, 1], [-2, -3]])
    B = sp.Matrix([[0], [1]])
    C = sp.Matrix([[1, 0]])
    Wc = sp.Matrix.hstack(B, A * B)
    Wo = sp.Matrix.vstack(C, C * A)
    ce = sp.expand((s * sp.eye(2) - A).det())
    tf = sp.simplify((C * (s * sp.eye(2) - A).inv() * B)[0, 0])
    save(home([("ssce(a)", ti(ce)), ("ss2tf(a,b,c)", ti(tf))], "me575", "ss2tf(a,b,c)"), "me575", "1-ssce_ss2tf")
    save(home([("wc(a,b)", Wc), ("rank(wc(a,b))", str(Wc.rank()))], "me575", "rank(wc(a,b))"), "me575", "2-wc_rank")
    save(home([("wo(a,c)", Wo), ("w_inv(a)", sp.Matrix([[3, 1], [1, 0]]))], "me575", "w_inv(a)"), "me575", "3-wo_winv")


def stat514():
    import numpy as np
    from scipy import stats
    data = np.array([[9.3, 9.4, 9.6, 10.0], [9.4, 9.3, 9.8, 9.9], [9.2, 9.4, 9.5, 9.7], [9.7, 9.6, 10.0, 10.2]])
    a, b = data.shape
    mu = data.mean()
    row, col = data.mean(1), data.mean(0)
    tau, beta = row - mu, col - mu
    ssr, ssc = b * (tau ** 2).sum(), a * (beta ** 2).sum()
    sst = ((data - mu) ** 2).sum()
    sse = sst - ssr - ssc
    msr, msc, mse = ssr / (a - 1), ssc / (b - 1), sse / ((a - 1) * (b - 1))
    fr, fc = msr / mse, msc / mse
    pr, pc = stats.f.sf(fr, a - 1, (a - 1) * (b - 1)), stats.f.sf(fc, b - 1, (a - 1) * (b - 1))
    g = lambda v: "{" + ",".join(f"{x:g}" for x in np.round(v, 2)) + "}"
    screens = [
        ["ȳ[i*](rows/trt)=", g(row), "ȳ[*j](cols/blck)=", g(col), f"μ=ȳ[**]={mu:.2f}"],
        ["τ=", g(np.round(tau, 3)), "β=", g(np.round(beta, 3))],
        [f"SS[trt]={ssr:.6g}", f"SS[blk]={ssc:.6g}", f"SS[e]={sse:.6g}", f"SS[T]={sst:.6g}"],
        [f"MS[trt]={msr:.6g}", f"MS[blck]={msc:.6g}", f"MS[e]={mse:.6g}"],
        [f"F[trt]={fr:.2f}", f"P[trt]={pr:.4f}", f"F[col]={fc:.2f}", f"P[col]={pc:.4f}"],
    ]
    for i, lines in enumerate(screens, 1):
        im = L.screen()
        L.toolbar(im, ["Tools", "Algebra", "Calc", "Other", "PrgmIO", "Clean Up"])
        L.io_lines(im, lines)
        d = ImageDraw.Draw(im)
        L.statusbar(im, "STATVARS", "RAD AUTO", "FUNC   PAUSE")
        save(im, "stat514", f"block-{i}")
    print("block() example data:\n", data)


if __name__ == "__main__":
    toolbar_program("me452", "gears.TXT", "gears", ["cs", "sb"])
    toolbar_program("me452", "fatigue.TXT", "fatigue", [])
    toolbar_program("me452", "brng.TXT", "brng", ["jsomm", "deg"])
    me572()
    me575()
    stat514()
