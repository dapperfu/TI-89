"""What docs/index.html says about each program, and the key presses that produce its screenshots.

Every example is played on TI's own OS by the emulator, so the pictures are what the calculator
shows. Steps: plain text is typed (⏎ is ENTER), "@KEY" taps a key, ">name|caption" takes a picture.
"""

F6, F7, F8 = "@Second+F1", "@Second+F2", "@Second+F3"
PHI = ["@Diamond+LParen", "@Alpha+Pipe"]
CLEAR = ["@Clear", "@F1", "8", "@Clear"]
STATS_APP = ("The last screens, with F and p-values, call <code>tistat.fcdf</code> from TI's <em>Statistics with List Editor</em> app. "
             "Without that app the program stops there with “Flash application not found”.")
HELPER = ("Needs <code>ct\\poly2cof</code>, a helper this repository does not include. "
          "The <a href=\"#poly2cof\">one-line replacement below</a> was used for this example.")


def fn(call, what, example, steps, note=""):
    return {"call": call, "what": what, "example": example, "steps": steps, "note": note}


def menu(key, title, what, items):
    """A me365 toolbar menu: each item is a formula screen."""
    steps = [key, f">menu|The {title} menu"]
    for n, (slug, label, text) in enumerate(items, 1):
        steps += ([] if n == 1 else [key]) + [str(n), f">{slug}|<b>{label}</b> {text}"]
    fkey = {F6: "F6", F7: "F7", F8: "F8"}.get(key, key[1:])
    return fn(f"{fkey} · {title}", what, f"me365() ▸ {fkey}", steps)


A = "[[0,1][¯2,¯3]]"
BLOCK = "[[9.3,9.4,9.6,10][9.4,9.3,9.8,9.9][9.2,9.4,9.5,9.7][9.7,9.6,10,10.2]]"
LATIN = "[[10,14,7,8][7,18,11,8][5,10,11,9][10,10,12,14]]"
MASK = "[[3,4,1,2][2,3,4,1][1,2,3,4][4,1,2,3]]"
GRAECO = "[[12,15,11,18][14,13,17,16][16,19,12,14][15,11,16,20]]"
M1 = "[[1,2,3,4][2,1,4,3][3,4,1,2][4,3,2,1]]"
M2 = "[[1,2,3,4][3,4,1,2][4,3,2,1][2,1,4,3]]"
BATTERY = ("[[130,155,34,40,20,70][74,180,80,75,82,58][150,188,136,122,25,70]"
           "[159,126,106,115,58,45][138,110,174,120,96,104][168,160,150,139,82,60]]")
POLY = ("Define ct\\poly2cof(p,v)=Func:Local l:{}→l:While getType(p)≠\"NUM\":augment({p|v=0},l)→l:"
        "expand((p-(p|v=0))/v)→p:EndWhile:Return augment({p},l):EndFunc")

CLASSES = [
    {
        "id": "me365", "code": "ME 365", "name": "Systems and Measurements", "folder": "main",
        "start": ["me365()⏎"],
        "lead": "One program, <code>me365()</code>, is a formula sheet for the whole course. Each toolbar menu lists topics; "
                "choosing one shows its equations and leaves the toolbar ready for the next. F1 quits. "
                "On the TI-89, F6 to F8 are <kbd>2nd</kbd> with F1 to F3.",
        "functions": [
            menu("@F2", "Calibration", "Static instrument calibration.", [
                ("def", "Definition.", "Linear model Out = K·In + B, bias, and non-linearity."),
                ("hy", "Hysteresis.", "Largest gap between increasing and decreasing readings."),
                ("res", "Resolution.", "Input resolution from output resolution and sensitivity."),
            ]),
            menu("@F3", "ADC", "Analog-to-digital conversion.", [
                ("pro", "Problems.", "Aliasing, sampling rate, and filter cut-off."),
                ("q", "Q.", "Quantization step from span and bit count."),
                ("vtq", "V→Q.", "Voltage to converter code."),
                ("qtv", "Q→V.", "Converter code back to voltage."),
                ("tfn", "T[a], F, n.", "Aperture time against frequency and bits."),
                ("ti", "True input.", "Nominal and true input range."),
                ("mbn", "Minimum bits.", "Bits needed for a required resolution."),
            ]),
            menu("@F4", "Statistics", "Distributions, intervals, and error propagation.", [
                ("gauss", "Gauss.", "The Gaussian density."),
                ("mx", "μ and σ.", "Population and sample mean and variance."),
                ("pdf", "PDF.", "Normalisation, mean, and probability."),
                ("ci", "Confidence interval.", "Normal and Student-t forms."),
                ("prop", "Propagation of error.", "Uncertainty through y = f(a, b)."),
                ("ls", "Least squares.", "Straight-line fit and its standard error."),
            ]),
            menu("@F5", "Systems", "Signals through linear systems.", [
                ("id", "d and ∫.", "Derivative and integral of a complex exponential."),
                ("yss", "y[ss].", "Steady-state response through a transfer function."),
                ("yt", "y[trans].", "Left empty in the program."),
            ]),
            menu(F6, "ODE", "First- and second-order instruments.", [
                ("fso", "1st and 2nd order.", "Standard forms and roll-off."),
                ("cha", "Characteristics.", "Resonance and phase of a second-order system."),
                ("fid", "1st-order ID.", "Time constant from step data."),
                ("sid", "2nd-order ID.", "Damping by logarithmic decrement."),
                ("sidt", "2nd-order ID, 2.", "Rise time, overshoot, and settling time."),
            ]),
            menu(F7, "FLO", "Filters, loading, and op-amps.", [
                ("fil", "Filters.", "RC transfer functions."),
                ("loa", "Loading.", "Loading factor between two stages."),
                ("oa", "Op-amp.", "Properties of the ideal op-amp."),
                ("rl", "Reduce loading.", "Passive and active options."),
            ]),
            menu(F8, "Periodic", "Fourier series.", [
                ("frequ", "Frequency.", "Fundamental and harmonics."),
                ("akbk", "A[k] and B[k].", "Trigonometric coefficients."),
                ("mkthetak", "M[k] and θ[k].", "Magnitude and phase, cosine form."),
                ("mkyk", "M[k] and ψ[k].", "Magnitude and phase, sine form."),
                ("comfo", "Complex form.", "Exponential series."),
                ("comfo2", "Complex form, 2.", "How c[k] relates to the other forms."),
                ("asps", "Amplitude spectra.", "Amplitude and phase spectra."),
                ("oe", "Odd and even.", "Which terms symmetry removes."),
            ]),
        ],
    },
    {
        "id": "me452", "code": "ME 452", "name": "Machine Design II", "folder": "me452",
        "setup": ["setMode(\"Angle\",\"DEGREE\")⏎"],
        "lead": "Three toolbar programs for gears, fatigue, bearings, and shafts. Page and table numbers on the screens refer to "
                "Shigley's <em>Mechanical Engineering Design</em>. Set the calculator to degrees first: "
                "<code>setMode(\"Angle\",\"DEGREE\")</code>.",
        "functions": [
            fn("gears()", "Smallest pinion, largest gear, contact ratio, bending and wear references, and helical springs.",
               "gears() ▸ F2 ▸ 1: equal gears, full depth, φ = 20°",
               ["gears()⏎", "@F2", ">menu|The Gears menu", "1", "1", "1", "1", ">pinion|Smallest pinion without interference: 13 teeth",
                "@F2", "2", "13⏎", "1", "1", ">gear|Largest gear a 13-tooth pinion can drive",
                "@F2", "3", "⏎", "20⏎.125⏎1.5⏎3⏎", ">action|Length of action for a = 0.125, r[p] = 1.5, r[g] = 3",
                "@F4", ">springs|The Springs menu", "6", ">rateeq|Spring rate equations",
                "⏎", ".55⏎.05⏎11500000⏎10⏎", ">rate|Rate for D[o] = 0.55, d = 0.05, G = 11.5×10⁶, N[a] = 10"]),
            fn("fatigue()", "Principal stresses, endurance limit, Marin factors, notch sensitivity, and the Goodman, Gerber, and ASME criteria.",
               "fatigue() ▸ F2 ▸ 1: σ[x] = 100, σ[y] = 50, τ[xy] = 30",
               ["fatigue()⏎", "@F2", ">menu|The σ menu", "1", "100⏎50⏎30⏎", ">principal|Plane-stress principal stresses",
                "@F3", "1", "200⏎", ">hardness|Ultimate strength of steel from a Brinell hardness of 200",
                "@F3", "2", "1", "105⏎", ">endurance|Endurance limit for S[ut] = 105 kpsi",
                "@F5", "2", "2", "1", "105⏎", ".1⏎1.7⏎", ">notch|K[t] to K[f] at a shoulder, r = 0.1 in",
                F6, ">marin|The Marin factor menu", "1", "2", "105⏎", "1", ">surface|Surface factor, machined, 105 kpsi",
                F6, "5", "4", ">reliability|Reliability factor at 99 %",
                F7, "3", "20⏎10⏎30⏎105⏎", ">goodman|Modified Goodman safety factor",
                F7, "4", "20⏎10⏎105⏎30⏎", ">gerber|Gerber safety factor for the same stresses"]),
            fn("brng()", "Rolling bearings, journal bearings, and shaft diameter or safety factor by four criteria.",
               "brng() ▸ F4 ▸ 6: K[f] = 1.58, K[fs] = 1.37, M[a] = 1260, T[m] = 1100, S[e] = 29 300, S[ut] = 105 000, S[y] = 82 000, d = 1.1",
               ["brng()⏎", "@F2", ">roller|The Roller menu", "2", "5000⏎1725⏎", ">life|Life in revolutions: 5000 h at 1725 rpm",
                "@F2", "4", "400⏎540⏎", "1", ">catalog|Catalogue rating for a 400 lbf ball bearing, x[d] = 540",
                "@F3", ">journal|The Journal menu", "3", "⏎", "500⏎.000004⏎30⏎200⏎", ">sommerfeld|Sommerfeld number",
                "@F4", ">shafts|The Shafts &amp; Axles menu", "6", "1", "1.58⏎1.37⏎1260⏎1100⏎29300⏎105000⏎82000⏎1.1⏎",
                ">factors|Shaft safety factor by all four criteria"]),
        ],
    },
    {
        "id": "me572", "code": "ME 572", "name": "Analysis and Design of Robotic Manipulators", "folder": "me572",
        "lead": "Functions for manipulator kinematics and dynamics, called from the home screen. "
                "Run <code>setFold(me572)</code> first, because they call each other.",
        "functions": [
            fn("rotx(θ)", "Rotation matrix about the x axis.", "rotx(θ)", ["rotx(θ)⏎", ">rotx|Symbolic angle"]),
            fn("roty(θ)", "Rotation matrix about the y axis.", "roty(θ)", ["roty(θ)⏎", ">roty|Symbolic angle"]),
            fn("rotz(θ)", "Rotation matrix about the z axis.", "rotz(π/6)", ["rotz(π/6)⏎", ">rotz|An exact result for π/6"]),
            fn("arbrot(x,y,z,φ,t)", "Rotation by φ about the axis (x, y, z). With t = 1 it multiplies elementary rotations; "
               "with any other t it uses the closed form.", "arbrot(1,1,1,2*π/3,0)",
               ["arbrot(1,1,1,2*π/3,0)⏎", ">closed|120° about (1, 1, 1) permutes the axes",
                *CLEAR, "arbrot(0,0,1,t,1)⏎", ">steps|About z, by elementary rotations"]),
            fn("rφ(φ)", "4×4 homogeneous rotation about z. Type φ as <kbd>◆</kbd> <kbd>(</kbd> <kbd>alpha</kbd> <kbd>F</kbd>.", "rφ(t)",
               ["r", *PHI, "(t)⏎", ">rphi|Homogeneous rotation"]),
            fn("pφ(d)", "4×4 homogeneous translation along z.", "pφ(d)", ["p", *PHI, "(d)⏎", ">pphi|Homogeneous translation"]),
            fn("dh(θ,d,a,α)", "Denavit–Hartenberg transform from one link frame to the next.", "dh(π/2,0,a,0)",
               ["dh(π/2,0,a,0)⏎", ">dh|A link of length a turned by 90°", *CLEAR, "dh(0,d,0,π/2)⏎", ">twist|Offset d with a 90° twist"]),
            fn("adecomp(a)", "Splits a homogeneous transform into R, Rᵀ, P, and P* = RᵀP, one screen at a time.", "adecomp(dh(π/2,2,3,0))",
               ["adecomp(dh(π/2,2,3,0))⏎", ">a|The transform", "⏎", ">r|Its rotation", "⏎", "⏎", ">p|Its position", "⏎", ">pstar|The position in the link's own frame"]),
            fn("j1(a1,type)", "6×1 Jacobian of a one-joint arm, stored in <code>j</code>. The type is \"r\" for revolute or \"p\" for prismatic.",
               "j1(dh(t1,0,l1,0),\"r\")",
               ["j1(dh(t1,0,l1,0),\"r\")⏎", "subMat(j,1,1,3,1)⏎", ">linear|Rows 1 to 3: linear velocity",
                *CLEAR, "subMat(j,4,1,6,1)⏎", ">angular|Rows 4 to 6: angular velocity"]),
            fn("j2(a1,a2,type)", "6×2 Jacobian of a two-joint arm, stored in <code>j</code>.",
               "b1*b2→tn2 : j2(b1,b2,\"rr\")",
               ["dh(0,0,l1,0)→b1⏎", "dh(π/2,0,l2,0)→b2⏎", "b1*b2→tn2⏎", "j2(b1,b2,\"rr\")⏎", *CLEAR, "subMat(j,1,1,3,2)⏎",
                ">linear|Linear part, second joint at 90°", *CLEAR, "subMat(j,4,1,6,2)⏎", ">angular|Angular part"],
               "Store <code>a1*a2</code> in <code>tn2</code> first. The program's loop stops one joint short, and without this it ends in a “Data type” error."),
            fn("manip(j)", "Manipulability ellipse of a Jacobian: semi-axes and orientation.", "manip([[1,2][0,1]])",
               ["manip([[1,2][0,1]])⏎", ">manip|Semi-axes and angle"]),
            fn("manip2(b)", "The same, starting from B = J·Jᵀ.", "manip2([[2,1][1,2]])",
               ["manip2([[2,1][1,2]])⏎", ">manip2|Semi-axes 1 and √3; the first lies at −45°"]),
            fn("iwi(r,w,qd,t)", "Angular velocity of link i in its own frame, stored in <code>w</code>. "
               "In these four, q is the joint rate and p the joint acceleration.",
               "iwi(rotz(0),[[0][0][0]],q,\"r\")",
               ["iwi(rotz(0),[[0][0][0]],q,\"r\")⏎", "w⏎", ">iwi|A revolute joint turning at rate q"]),
            fn("iai(r,w,α,qd,qdd,t)", "Angular acceleration of link i.", "iai(rotz(0),[[0][0][0]],[[0][0][0]],q,p,\"r\")",
               ["iai(rotz(0),[[0][0][0]],[[0][0][0]],q,p,\"r\")⏎", ">iai|Joint acceleration p about z"]),
            fn("iaba(r,ab,α,qd,qdd,w,wi,p*,t)", "Linear acceleration of the origin of link i.", "iaba(rotz(0), … ,[[0][0][q]],[[l][0][0]],\"r\")",
               ["iaba(rotz(0),[[0][0][0]],[[0][0][0]],q,p,[[0][0][0]],[[0][0][q]],[[l][0][0]],\"r\")⏎", ">iaba|Centripetal acceleration −l·q²"]),
            fn("iagi(ab,α,g,w)", "Linear acceleration of the centre of gravity.", "iagi([[0][0][0]],[[0][0][p]],[[l][0][0]],[[0][0][q]])",
               ["iagi([[0][0][0]],[[0][0][p]],[[l][0][0]],[[0][0][q]])⏎", ">iagi|Centripetal and tangential parts"]),
            fn("dr()", "Derivative operator Q for a revolute joint.", "dr()", ["dr()⏎", ">dr|Revolute"]),
            fn("dp()", "Derivative operator Q for a prismatic joint.", "dp()", ["dp()⏎", ">dp|Prismatic"]),
            fn("traj(x0,xf,steps,acc,dec,dt)", "Trajectory from x0 to xf with acceleration and deceleration phases. "
               "The table goes to <code>path</code> and the positions to <code>pa</code>.", "traj(0,10,10,3,3,1)",
               ["traj(0,10,10,3,3,1)⏎", ">traj|Ten steps, three speeding up and three slowing down", *CLEAR,
                "path[2]⏎", "path[3]⏎", ">path|Position and velocity, columns 2 and 3 of the table"]),
        ],
        "footnote": "<code>zerovec</code> is also in the folder, but its body is empty.",
    },
    {
        "id": "me575", "code": "ME 575", "name": "Theory and Design of Control Systems", "folder": "me575",
        "lead": "State-space functions for controllability, observability, and canonical forms. "
                "Run <code>setFold(me575)</code> first. The examples use A = [[0,1][−2,−3]], B = [[0][1]], C = [[1,0]].",
        "functions": [
            fn("ssce(a)", "Characteristic polynomial det(sI − A).", f"ssce({A})", [f"ssce({A})⏎", ">ssce|s² + 3s + 2"]),
            fn("ss2tf(a,b,c)", "Transfer function C(sI − A)⁻¹B.", f"ss2tf({A},[[0][1]],[[1,0]])",
               [f"ss2tf({A},[[0][1]],[[1,0]])⏎", ">ss2tf|State space to transfer function"]),
            fn("wc(a,b)", "Controllability matrix [B AB … Aⁿ⁻¹B].", f"wc({A},[[0][1]])", [f"wc({A},[[0][1]])⏎", ">wc|Controllability matrix"]),
            fn("wo(a,c)", "Observability matrix [C; CA; …; CAⁿ⁻¹].", f"wo({A},[[1,0]])", [f"wo({A},[[1,0]])⏎", ">wo|Observability matrix"]),
            fn("rank(m)", "Rank, counted from the reduced row echelon form.", f"rank(wc({A},[[0][1]]))",
               [f"rank(wc({A},[[0][1]]))⏎", ">rank|Rank 2, so the system is controllable"],
               "It counts a row by the sum of its entries, so a reduced row such as [1 −1] adds to zero and is missed: <code>rank([[1,−1][0,0]])</code> gives 0 instead of 1."),
            fn("w_inv(a)", "Matrix of characteristic-polynomial coefficients for the canonical transform. <code>woinv(a)</code> is the same function.",
               f"w_inv({A})", ["#poly", f"w_inv({A})⏎", ">w_inv|Coefficient matrix"], HELPER),
            fn("φa(a,cl)", "Evaluates a desired closed-loop polynomial at A, for Ackermann's formula. Type φ as <kbd>◆</kbd> <kbd>(</kbd> <kbd>alpha</kbd> <kbd>F</kbd>.", f"φa({A},s^2+6*s+8)",
               ["#poly", *PHI, f"a({A},s^2+6*s+8)⏎", ">phia|A² + 6A + 8I"], HELPER),
            fn("t1sc(a,b)", "Transform for a system that is not fully controllable. Rows beyond the rank are filled with free symbols x1, x2, …",
               "t1sc([[1,0][0,2]],[[1][0]])", ["t1sc([[1,0][0,2]],[[1][0]])⏎", ">t1sc|The second row is free"]),
        ],
        "footnote": "<code>cc</code> is unfinished: it calls <code>wcinv</code>, which does not exist.",
        "extra": ("poly2cof", "Replacement for ct\\poly2cof",
                  "Type this once on the home screen, after <code>NewFold ct</code>. It lists a polynomial's coefficients, highest power first.", POLY),
    },
    {
        "id": "stat514", "code": "STAT 514", "name": "Design of Experiments", "folder": "statvars",
        "lead": "Analysis of variance. Each program prints means, effects, sums of squares, and mean squares, one screen at a time; "
                "press <kbd>ENTER</kbd> to go on. Run <code>setFold(statvars)</code> first. " + STATS_APP,
        "functions": [
            fn("block(data)", "Randomised complete block design. Rows are treatments and columns are blocks.", f"block({BLOCK})",
               [f"block({BLOCK})⏎", ">means|Treatment and block means", "⏎", ">effects|Effects", "⏎", ">ss|Sums of squares", "⏎", "@Escape", ">ms|Mean squares"]),
            fn("latin(data,mask)", "Latin square. The mask gives each cell's treatment as a number.", f"latin({LATIN},{MASK})",
               [f"latin({LATIN},{MASK})⏎", ">means|Row, treatment, and column means", "⏎", ">effects|Effects", "⏎", ">ss|Sums of squares", "⏎", "@Escape", ">ms|Mean squares"]),
            fn("graeco(data,m1,m2)", "Graeco-Latin square, with one mask for each alphabet.", f"graeco({GRAECO},m1,m2)",
               [f"{M1}→m1⏎", f"{M2}→m2⏎", f"graeco({GRAECO},m1,m2)⏎", ">means|Row and treatment means", "⏎", ">means2|Column and Greek means",
                "⏎", ">effects|Effects", "⏎", "⏎", ">ss|Sums of squares", "⏎", "⏎", "@Escape", ">ms|Mean squares"]),
            fn("fact(m,nx,ny)", "Two-factor factorial. Each cell of m is a block of nx × ny replicates.", "fact(m,2,2)",
               [f"{BATTERY}→m⏎", "fact(m,2,2)⏎", ">means|Battery life in hours: three materials, three temperatures", "⏎", ">totals|Totals",
                "⏎", ">effects|Main effects", "⏎", ">inter|Interaction effects", "⏎", ">ss|Sums of squares", "⏎", "@Escape", ">ms|Mean squares"]),
            fn("kfact(factk,data)", "2ᵏ factorial: main effects and interactions of up to four factors.", "kfact([[¯1,¯1][1,¯1][¯1,1][1,1]],data)",
               ["kfact([[¯1,¯1][1,¯1][¯1,1][1,1]],[[28,25,27][36,32,32][18,19,23][31,30,29]])⏎", ">ss|Sums of squares, degrees of freedom, and the grand mean",
                "⏎", "@Escape", ">a|Mean square and F for factor A", "@Home", *CLEAR, "me1⏎", "me2⏎", ">effects|Effects of A and B, then of AB, kept in me1 and me2"]),
            fn("matred(m,nx,ny)", "Adds up each block of replicates. Used by <code>fact</code>.", "matred(m,2,2)",
               [f"{BATTERY}→m⏎", *CLEAR, "matred(m,2,2)⏎", ">matred|Cell totals for the battery data"]),
            fn("summask(data,m)", "Adds up the data for each treatment number and stores it in <code>tot</code>. Used by the Latin squares.",
               "summask([[1,2][3,4]],[[1,2][2,1]])",
               ["summask([[1,2][3,4]],[[1,2][2,1]])⏎", "tot⏎", ">summask|Totals for treatments 1 and 2"]),
        ],
    },
    {
        "id": "units", "code": "Units", "name": "Custom unit names", "folder": "main",
        "lead": "Six expressions that add large units the calculator lacks: <code>_kpa</code>, <code>_mpa</code>, <code>_gpa</code>, "
                "<code>_kj</code>, <code>_mj</code>, and <code>_mw</code>.",
        "functions": [
            fn("_mpa, _gpa, …", "Use them like built-in units.", "207*_gpa", ["207*_gpa⏎", "_kj⏎", "_mw⏎", ">units|Converted to SI base names"]),
        ],
    },
]


def slug(call):
    name = call.split("(")[0].split(",")[0].replace("φ", "phi").strip()
    return "".join(c for c in name.split(" ")[0].lower() if c.isalnum() or c == "_").strip("_")


def scenes():
    """(scene, lines) for the emulator's `capture` example."""
    for c in CLASSES:
        for f in c["functions"]:
            lines = [f"type setFold({c['folder']})⏎"] + [f"type {s}" for s in c.get("setup", [])]
            if "#poly" in f["steps"]:
                lines += ["type NewFold ct⏎", f"type setFold({c['folder']})⏎", f"type {POLY}⏎"]
            for s in CLEAR + c.get("start", []) + [s for s in f["steps"] if s != "#poly"]:
                if s[0] == "@":
                    lines.append("key " + s[1:])
                elif s[0] == ">":
                    lines.append("shot " + s[1:].split("|")[0])
                else:
                    lines.append("type " + s)
            yield f"{c['id']}/{slug(f['call'])}", lines
    yield "hero", ["type setFold(me572)⏎"] + [("key " + s[1:]) if s[0] == "@" else "type " + s for s in CLEAR] + ["type rotz(θ)⏎", "photo hero"]


if __name__ == "__main__":
    for name, lines in scenes():
        print("scene", name)
        print("\n".join(lines))
