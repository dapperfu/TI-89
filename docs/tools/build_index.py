#!/usr/bin/env python3
"""Generate docs/index.html from the screenshots in docs/img/."""
import html
import os

DOCS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
IMG = os.path.join(DOCS, "img")


def img(path, alt, cls="lcd"):
    if not os.path.exists(os.path.join(DOCS, path)):
        return ""
    return f'<img class="{cls}" src="{path}" alt="{html.escape(alt)}" loading="lazy">'


# ---------------------------------------------------------------- ME 365
ME365 = [
    ("F2", "Cal.", "Static instrument calibration", [
        ("def", "Def.", "Linear calibration model Out = K·In + B: sensitivity, bias, and max non-linearity %."),
        ("hy", "Hysteresis", "Max hysteresis = max|O<sub>inc</sub> − O<sub>dec</sub>| / (O<sub>max</sub> − O<sub>min</sub>)."),
        ("res", "Resolution", "Input resolution ΔI = ΔO / K from the output device resolution."),
    ]),
    ("F3", "ADC", "Analog-to-digital conversion", [
        ("pro", "Prob.", "Aliasing: f<sub>s</sub> &gt; 2·f<sub>highest</sub>, filter cut-off f<sub>c</sub> ≪ f<sub>s</sub>/2."),
        ("q", "Q", "Quantization step Q from nominal or true span and bit count; max error Q/2."),
        ("vtq", "V→Q", "Voltage to ADC code."),
        ("qtv", "Q→V", "ADC code back to voltage: C·Q + offset."),
        ("tfn", "T[a],F,n", "Aperture time / frequency / bits trade-off: t<sub>a</sub> ≤ 1/(2ⁿπf)."),
        ("ti", "True Input", "Nominal vs. true input range (−x to x−Q)."),
        ("mbn", "MinBitsNeeded", "Minimum bits from required resolution (round up)."),
    ]),
    ("F4", "Stat.", "Statistics", [
        ("gauss", "Gauss", "Gaussian PDF."),
        ("mx", "μ &amp; σ", "Expected value, population vs. sample mean and variance."),
        ("pdf", "pdf", "PDF normalisation, mean and probability between a and b."),
        ("ci", "C.I.", "Confidence intervals: normal (N&gt;60) vs. Student-t, ν = N−1."),
        ("prop", "Prop. of Err", "Propagation of uncertainty through y = f(a,b)."),
        ("ls", "Least²", "Linear least-squares fit and standard error, ν = N−2."),
    ]),
    ("F5", "Sys.", "Signals through systems", [
        ("id", "d &amp; ∫", "Derivative and integral of e<sup>iωt</sup>."),
        ("yss", "y[ss]", "Steady-state sinusoidal response via the transfer function T1."),
        ("yt", "y[trans]", "Placeholder (empty screen in the source)."),
    ]),
    ("F6", "ODE", "Dynamic instrument characteristics", [
        ("fso", "1st &amp; 2nd", "First- and second-order ODE forms; roll-off 20 dB/decade per order."),
        ("cha", "Characteristics", "Resonant peak frequency and phase of a 2nd-order system."),
        ("fid", "1st ID", "First-order system identification from step data (τ from log slope)."),
        ("sid", "2nd ID", "Second-order ID: damped period, ω<sub>d</sub>, ζ by log decrement."),
        ("sidt", "2nd ID,2", "Rise time, % overshoot and 2 %/1 % settling time."),
    ]),
    ("F7", "FLO", "Filters, loading, op-amps", [
        ("fil", "Filters", "RC low/high/band-pass/band-stop transfer functions."),
        ("loa", "Loading", "Loading factor between stages from Z<sub>in</sub> and Z<sub>out</sub>."),
        ("oa", "Op-Amp", "Ideal op-amp properties."),
        ("rl", "Reduce Loading", "Passive (R2 ≫ R1) vs. active (voltage follower)."),
    ]),
    ("F8", "Per.", "Periodic signals and Fourier series", [
        ("frequ", "Frequency", "Fundamental and k-th harmonic frequencies."),
        ("akbk", "A[k] &amp; B[k]", "Trigonometric Fourier series coefficients."),
        ("mkthetak", "M[k] &amp; θ[k]", "Magnitude/phase (cosine) form."),
        ("mkyk", "M[k] &amp; ψ[k]", "Magnitude/phase (sine) form."),
        ("comfo", "Complex Form", "Complex exponential series and c<sub>k</sub>."),
        ("comfo2", "Complex Form", "Relation of c<sub>k</sub> to M<sub>k</sub>, θ<sub>k</sub>, A<sub>k</sub>, B<sub>k</sub>."),
        ("asps", "Amp. Spectra", "Amplitude and phase spectra."),
        ("oe", "Odd &amp; Even", "Odd → no cosine terms, even → no sine terms."),
    ]),
]

# ---------------------------------------------------------------- other classes
CLASSES = [
    ("me452", "ME 452", "Mechanical Design II",
     "Menu-driven toolbar programs, like me365, for shafts, bearings, fatigue, gears and springs (Shigley). Many menu items prompt for inputs and compute the answer.",
     [("gears()", "Gears: minimum pinion teeth, contact ratio Z, gear bending and wear (AGMA), K<sub>v</sub>; springs: end types, S<sub>ut</sub>, S<sub>sy</sub>, rate k, deflection, buckling, spring index C."),
      ("fatigue()", "Fatigue: 2-D/3-D principal stresses, stress concentration, S<sub>ut</sub>↔hardness, endurance limit S′<sub>e</sub>, Marin factors k<sub>a</sub>–k<sub>f</sub>, notch sensitivity, fatigue strength S<sub>f</sub>/life N, Goodman, Gerber and ASME criteria."),
      ("brng()", "Bearings and shafts: rolling bearing life and catalogue load rating C<sub>10</sub>, equivalent load F<sub>e</sub>; journal bearings (Sommerfeld number, film thickness, friction, flow, power loss); shaft diameter or safety factor by DE-Gerber, DE-Elliptic, Soderberg and DE-Goodman.")]),
    ("me572", "ME 572", "Analysis and Design of Robotic Manipulators",
     "A library of functions for manipulator kinematics and dynamics, used from the Home screen.",
     [("rotx(θ), roty(θ), rotz(θ)", "3×3 elementary rotation matrices."),
      ("arbrot(x,y,z,φ,t)", "Rotation φ about an arbitrary axis, by composing elementary rotations (t=1) or the closed-form Rodrigues matrix."),
      ("dh(θ,d,a,α)", "4×4 Denavit–Hartenberg homogeneous transform."),
      ("adecomp(A)", "Splits a homogeneous transform into R, Rᵀ, P and P* = RᵀP, shown one screen at a time."),
      ("j1(a1,type), j2(a1,a2,type)", "Build the 6×n Jacobian for 1- or 2-joint chains; type is a string such as \"rr\" or \"rp\" for revolute/prismatic."),
      ("manip(j), manip2(b)", "Manipulability ellipsoid: principal semi-axes from the eigenvalues of (J Jᵀ)⁻¹ and orientation β."),
      ("iwi, iai, iaba, iagi", "Recursive Newton–Euler terms: angular velocity, angular acceleration, linear acceleration of the frame origin and of the centre of gravity."),
      ("dr(), dp()", "Derivative operator matrices Q for revolute and prismatic joints."),
      ]),
    ("me575", "ME 575", "Theory and Design of Control Systems",
     "State-space analysis functions for controllability, observability and canonical forms.",
     [("ssce(A)", "Characteristic polynomial det(sI − A)."),
      ("ss2tf(A,B,C)", "Transfer function C(sI − A)⁻¹B."),
      ("wc(A,B)", "Controllability matrix [B AB … Aⁿ⁻¹B]."),
      ("wo(A,C)", "Observability matrix [C; CA; …; CAⁿ⁻¹]."),
      ("rank(M)", "Matrix rank from the non-zero rows of rref(M)."),
      ("w_inv(A), woinv(A)", "Toeplitz matrix of characteristic-polynomial coefficients, used for the controllable/observable canonical transform."),
      ("t1sc(A,B)", "Similarity transform for a system that is not fully controllable: controllable columns plus symbolic fill."),
      ("φa(A,cl) (phia)", "Ackermann: evaluates the desired closed-loop polynomial at A."),
      ("cc(a,b)", "Helper that calls wc and wcinv."),
      ]),
    ("stat514", "STAT 514", "Design of Experiments",
     "ANOVA programs. Each prints treatment means, effects, sums of squares, mean squares, F statistics and p-values, one screen at a time.",
     [("block(data)", "Randomised complete block design: rows are treatments, columns are blocks."),
      ("latin(data,mask)", "Latin square; mask is the matrix of treatment letters as numbers."),
      ("graeco(data,m1,m2)", "Graeco-Latin square with two masks."),
      ("fact(m,nx,ny)", "Two-factor factorial with replicates (nx × ny cells); uses matred."),
      ("kfact(factk,data)", "2ᵏ factorial: main effects and 2-, 3- and 4-way interactions with SS."),
      ("matred(m,nx,ny)", "Sums replicate blocks of a matrix into cell totals."),
      ("summask(data,m)", "Sums data by mask level, used by latin and graeco."),
      ]),
]

CSS = """
:root{--gold:#CFB991;--boiler:#DAAA00;--aged:#8E6F3E;--dust:#EBD99F;--black:#000;--steel:#555960;--gray:#6F727B;--paper:#FBF8F1}
*{box-sizing:border-box}body{margin:0;font-family:"Helvetica Neue",Arial,sans-serif;color:#1d1d1d;background:var(--paper);line-height:1.55}
header{background:var(--black);color:#fff;padding:56px 24px 48px;border-bottom:6px solid var(--boiler)}
.wrap{max-width:1120px;margin:0 auto;padding:0 24px}
header .eyebrow{color:var(--gold);letter-spacing:.18em;text-transform:uppercase;font-size:13px;font-weight:700}
header h1{font-size:44px;margin:.2em 0 .25em;font-weight:800}header p{max-width:720px;color:#ddd;font-size:18px}
header img.hero{float:right;width:220px;margin:-12px 0 0 32px;filter:drop-shadow(0 10px 24px rgba(0,0,0,.6))}
nav{background:var(--gold);position:sticky;top:0;z-index:5}nav a{display:inline-block;padding:12px 16px;color:#000;font-weight:700;text-decoration:none;font-size:14px}nav a:hover{background:var(--boiler)}
section{padding:48px 0;border-bottom:1px solid #e6dcc5}h2{font-size:30px;margin:0 0 4px}h2 small{color:var(--aged);font-weight:600;font-size:18px;margin-left:8px}
h3{border-left:6px solid var(--boiler);padding-left:10px;margin:36px 0 12px}
.lead{color:var(--steel);max-width:780px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:18px}
.card{background:#fff;border:1px solid #e3d7bb;border-radius:8px;overflow:hidden;box-shadow:0 1px 3px rgba(0,0,0,.05)}
.card .cap{padding:10px 12px 14px;font-size:14px}.card .cap b{display:block;color:#000;margin-bottom:2px}
img.lcd{display:block;width:100%;image-rendering:pixelated;background:#cfe6c6}
.photos{display:flex;gap:18px;overflow-x:auto;padding-bottom:8px}.photos figure{margin:0;flex:0 0 auto;text-align:center;font-size:13px;color:var(--steel)}
.photos img{height:420px;border-radius:8px}
table{border-collapse:collapse;width:100%;background:#fff;font-size:15px}td,th{padding:8px 12px;border-bottom:1px solid #eee;text-align:left;vertical-align:top}th{background:var(--black);color:var(--gold)}
td code{white-space:nowrap;color:var(--aged);font-weight:700}
.note{background:var(--dust);padding:12px 16px;border-radius:6px;font-size:14px}
footer{background:var(--black);color:#aaa;padding:28px 0;font-size:14px}footer a{color:var(--gold)}
"""


def build():
    out = []
    a = out.append
    a('<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">')
    a('<title>TI-89 Engineering Programs — Purdue ME coursework</title><style>' + CSS + '</style></head><body>')
    a('<header><div class="wrap">' + img("img/me365/photo-menu-F8.png", "TI-89 Titanium running me365", "hero"))
    a('<div class="eyebrow">Purdue Mechanical Engineering · TI-BASIC</div><h1>TI-89 Engineering Programs</h1>')
    a('<p>Study aids written on a TI-89 for Purdue ME and STAT courses. Writing each formula into a program was how the material got learned. '
      'Each screen below was drawn from the program source onto a 160×100 TI-89 LCD at the calculator\'s own layout. Menus, labels and formulas are exactly what the code displays, and Home-screen results were computed with the same formulas.</p></div></header>')
    a('<nav><div class="wrap"><a href="#me365">ME 365</a>' + ''.join(f'<a href="#{c[0]}">{c[1]}</a>' for c in CLASSES) + '<a href="#install">Install</a></div></nav>')

    # ME 365
    a('<section id="me365"><div class="wrap"><h2>ME 365 <small>Systems and Measurements</small></h2>')
    a('<p class="lead">A single menu-driven program, <code>me365()</code>, that works as a formula reference for the whole course: calibration, '
      'A/D conversion, statistics, dynamic response, filters and Fourier series. Each toolbar menu (F2–F8) opens a list of topics. Choosing one '
      'shows its key equations and leaves the toolbar ready for the next topic. F1 quits.</p>')
    photos = [("start", "Launched"), ("menu-F2", "F2 Cal. menu"), ("def", "Calibration"), ("menu-F4", "F4 Stat. menu"), ("gauss", "Gaussian"),
              ("menu-F6", "F6 ODE menu"), ("fso", "1st & 2nd order"), ("menu-F8", "F8 Per. menu"), ("frequ", "Fourier frequency")]
    figs = [f'<figure>{img(f"img/me365/photo-{p}.png", t, "photo")}<figcaption>{t}</figcaption></figure>' for p, t in photos]
    figs = [f for f in figs if "<img" in f]
    if figs:
        a('<h3>On the calculator</h3><div class="photos">' + ''.join(figs) + '</div>')
    for fk, title, desc, items in ME365:
        a(f'<h3>{fk} · {title} — {desc}</h3><div class="grid">')
        m = img(f"img/me365/menu-{fk}.png", f"{title} menu")
        if m:
            a(f'<div class="card">{m}<div class="cap"><b>{fk} menu</b>The {title} menu open.</div></div>')
        for slug, label, text in items:
            a(f'<div class="card">{img(f"img/me365/{slug}.png", label)}<div class="cap"><b>{label}</b>{text}</div></div>')
        a('</div>')
    a('</div></section>')

    for cid, code, name, lead, funcs in CLASSES:
        a(f'<section id="{cid}"><div class="wrap"><h2>{code} <small>{name}</small></h2><p class="lead">{lead}</p>')
        shots = sorted(f for f in os.listdir(os.path.join(IMG, cid))) if os.path.isdir(os.path.join(IMG, cid)) else []
        if shots:
            a('<div class="grid">')
            for s in shots:
                cap = os.path.splitext(s)[0].replace("-", " · ", 1).replace("_", " ").lstrip("0123456789 ·")
                a(f'<div class="card">{img(f"img/{cid}/{s}", cap)}<div class="cap"><b>{html.escape(cap)}</b></div></div>')
            a('</div>')
        a('<h3>Functions</h3><table><tr><th>Call</th><th>What it does</th></tr>')
        for call, text in funcs:
            a(f'<tr><td><code>{html.escape(call)}</code></td><td>{text}</td></tr>')
        a('</table></div></section>')

    a('<section id="install"><div class="wrap"><h2>Install</h2><p class="lead">Send the <code>.89p/.89f/.89e</code> files with TI Connect, TiLP or an emulator '
      '(TiEmu on Linux, Graph 89 on Android), then run, for example, <code>me365()</code> or <code>me452\\gears()</code> from the Home screen. '
      'Plain-text versions of every program are next to the binaries (<code>*.TXT</code>).</p>'
      '<p class="note">Screens are regenerated with <code>docs/tools/render_me365.py</code> and <code>docs/tools/render_classes.py</code>, and this page with '
      '<code>docs/tools/build_index.py</code>. They are rendered rather than emulator captures because TiEmu 3.04 reliably rejected the <code>me365</code> transfer.</p></div></section>')
    a('<footer><div class="wrap">BSD 3-Clause · <a href="https://github.com/jed-frey/TI-89">github.com/jed-frey/TI-89</a> · '
      'Not affiliated with Purdue University; colours follow the Purdue palette.</div></footer></body></html>')
    open(os.path.join(DOCS, "index.html"), "w", encoding="utf-8").write("\n".join(out))


if __name__ == "__main__":
    build()
