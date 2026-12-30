#!/usr/bin/env python3
"""Turn TI-GraphLink text exports (.TXT) into Unicode text that reads like the TI-89 program editor.

    ti89_unicode.py SOURCE_DIR OUTPUT_DIR
"""
import re
import sys
from pathlib import Path

# GraphLink's ASCII escape -> (what the calculator shows, the calculator's character code)
ESCAPES = {
    "->": ("→", 0x16), "(C)": ("©", 0xA9), "(-)": ("¯", 0xAD), "root": ("√", 0xA8),
    "!=": ("≠", 0x9D), "<=": ("≤", 0x9C), ">=": ("≥", 0x9E), "/_": ("∠", 0x9F),
    "to": ("▶", 0x12), "infinity": ("∞", 0xBE), "integral": ("∫", 0xBD), "diff": ("𝑑", 0xBC),
    "ee": ("ᴇ", 0x95), "e": ("ℯ", 0x96), "i": ("𝒊", 0x97), "t": ("ᵀ", 0x99), "o": ("°", 0xB0),
    "^2": ("²", 0xB2), "^3": ("³", 0xB3), "^-1": ("⁻¹", 0xB4), "^+": ("±", 0xB1),
    "xmean": ("x̄", 0x9A), "ymean": ("ȳ", 0x9B),
    "alpha": ("α", 0x80), "beta": ("β", 0x81), "Delta": ("Δ", 0x84), "delta": ("δ", 0x85),
    "epsilon": ("ε", 0x86), "zeta": ("ζ", 0x87), "theta": ("θ", 0x88), "pi": ("π", 0x8C),
    "Sigma": ("Σ", 0x8E), "sigma": ("σ", 0x8F), "tau": ("τ", 0x90), "phi": ("φ", 0x91),
    "psi": ("ψ", 0x92), "omega": ("ω", 0x94), "mu": ("μ", 0xB5),
}
ESCAPE = re.compile(r"\\(" + "|".join(map(re.escape, sorted(ESCAPES, key=len, reverse=True))) + r")\\")


RAW = {code: shown for shown, code in ESCAPES.values()}


def decode(text):
    """Escapes, plus the raw calculator bytes GraphLink leaves in names such as φa."""
    return ESCAPE.sub(lambda m: ESCAPES[m[1]][0], text.translate(RAW))


def convert(export):
    lines = export.replace("\r\n", "\n").split("\n")
    start, stop = lines.index("\\START92\\"), lines.index("\\STOP92\\")
    name = next(l for l in lines if l.startswith("\\NAME="))[6:]
    body = lines[start + 4:stop]
    if body and body[-1] == "":
        body.pop()  # GraphLink adds one blank line before \STOP92\
    # The first body line is the argument list; the calculator shows it after the name.
    body[0] = name + body[0]
    # GraphLink puts two spaces after a command, the calculator one.
    return "".join(":" + decode(re.sub(r"^(\w+)  (?=\S)", r"\1 ", l)) + "\n" for l in body)


def main(source, output):
    for path in sorted(Path(source).rglob("*.TXT")):
        out = Path(output) / path.relative_to(source).with_suffix(".txt")
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(convert(path.read_bytes().decode("latin-1")), "utf-8")
        print(out)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
