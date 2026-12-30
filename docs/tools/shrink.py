#!/usr/bin/env python3
"""Copy captures into docs/screens/ as small files: shrink.py FROM TO"""
import os
import sys

from PIL import Image

source, target = sys.argv[1:]
for folder, _, names in os.walk(source):
    for name in names:
        path = os.path.join(folder, name)
        out = os.path.join(target, os.path.relpath(path, source))
        picture = Image.open(path)
        if name == "photo-hero.png":
            picture.save(os.path.join(target, "hero.webp"), quality=88, method=6)
            continue
        os.makedirs(os.path.dirname(out), exist_ok=True)
        # The screen has two colours and the blends between them, so a small palette loses nothing visible.
        picture.convert("RGB").quantize(32, dither=Image.Dither.NONE).save(out, optimize=True)
