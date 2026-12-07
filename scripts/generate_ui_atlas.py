"""Regenerate the bundled UI glyph atlas. Requires Pillow and a CJK font.
Example: python scripts/generate_ui_atlas.py --font C:/Windows/Fonts/msyh.ttc
The application itself needs neither Python nor an installed font.
"""
import argparse
import math
from pathlib import Path
import re
from PIL import Image, ImageDraw, ImageFont

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--font", required=True, help="Path to a Chinese-capable TrueType/OpenType font")
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
source = (root / "src/render/sidebar.rs").read_text(encoding="utf-8")
chars = "".join(sorted(set("".join(re.findall(r'"([^"\n]*)"', source)) + "0123456789.%")))
if len(chars) > 255:
    raise ValueError("Glyph atlas capacity exceeded; increase atlas dimensions first")
out = root / "src/render/ui"
out.mkdir(exist_ok=True)
(out / "chars.txt").write_text(chars, encoding="utf-8")
image = Image.new("L", (512, 512))
draw = ImageDraw.Draw(image)
font = ImageFont.truetype(args.font, 24)
advances = bytearray()
for i, char in enumerate(chars):
    # Use a shared baseline so punctuation stays at its typographic position.
    # Render in an isolated cell with a transparent border for linear filtering.
    cell = Image.new("L", (32, 32))
    ImageDraw.Draw(cell).text((2, 26), char, font=font, fill=255, anchor="ls")
    cell_draw = ImageDraw.Draw(cell)
    cell_draw.rectangle((0, 0, 31, 1), fill=0)
    cell_draw.rectangle((0, 30, 31, 31), fill=0)
    cell_draw.rectangle((0, 0, 1, 31), fill=0)
    cell_draw.rectangle((30, 0, 31, 31), fill=0)
    image.paste(cell, (i % 16 * 32, i // 16 * 32))
    bounds = cell.getbbox()
    ink_width = bounds[2] - 2 if bounds else 0
    advances.append(min(31, max(math.ceil(font.getlength(char)), ink_width) + 2))
# A solid texel lets the same shader draw panel rectangles.
draw.rectangle((510, 510, 511, 511), fill=255)
(out / "atlas.bin").write_bytes(image.tobytes())
(out / "advances.bin").write_bytes(advances)
print(f"Generated {len(chars)} glyphs in a 512x512 R8 atlas")
