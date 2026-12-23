#!/usr/bin/env python3
"""Regenerate the shell glyphs from Noto Sans SC using Pillow."""
import argparse
from pathlib import Path
import struct

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("font", type=Path, help="NotoSansSC[wght].ttf")
args = parser.parse_args()
locale = (ROOT / 'src/kernel/src/locale.rs').read_text(encoding="utf-8")
chars = set(chr(n) for n in range(32, 127))
chars.update(c for c in locale if ord(c) > 127)
chars.update("←→↑↓")
font = ImageFont.truetype(str(args.font), 18)
font.set_variation_by_axes([550])
rows = 24
data = bytearray()
for char in sorted(chars):
    advance = round(font.getlength(char)) + 1
    image = Image.new("L", (24, rows))
    ImageDraw.Draw(image).text((1, 18), char, font=font, fill=255, anchor="ls")
    data.extend(struct.pack("<HB", ord(char), advance))
    for y in range(rows):
        bits = sum(1 << x for x in range(24) if image.getpixel((x, y)) >= 110)
        data.extend(bits.to_bytes(3, "little"))
(ROOT / 'src/kernel/assets/ui-font.bin').write_bytes(data)
