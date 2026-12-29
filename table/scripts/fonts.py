"""Cuts the fonts the client carries to what it shows. Every program and the browser's
module hold them, so each byte is paid everywhere.

- Inter (text): Latin, Greek and Cyrillic, the theme's weights only (400 to 600), one
  optical size; 877 KB whole, about 317 KB cut.
- Fraunces (display): Latin, the theme's one weight (600) and its calm shapes (SOFT 0,
  WONK 0), no axis left; 360 KB whole, about 63 KB cut.
- The browser's two symbol fonts: arrows, shapes and signs; 1.6 MB whole.

Run: python3 ax.py table fonts FOLDER (needs fontTools: pip install fonttools), where FOLDER
holds the whole files (Google Fonts, SIL Open Font License): Inter.ttf and Fraunces.ttf
(the variable files), NotoSansSymbols2-Regular.ttf and NotoSansMath-Regular.ttf. A file
that is not there is left as it is. Writes the cut files in table/kit/assets/fonts, which are
committed. Only after a character or a weight the client lacks is needed: add its block
to the ranges below, or widen the weights (`fonts.rs`: `TEXT_WEIGHTS`, `DISPLAY_WEIGHT`).
"""

import os
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

OUT = Path(__file__).resolve().parent.parent / "kit" / "assets" / "fonts"
# Arrows, technical signs, circled numbers, shapes, symbols and dingbats, stars and colored
# squares, pictographs.
SYMBOLS = "2190-21FF,2300-23FF,2460-24FF,25A0-25FF,2600-27BF,2B00-2BFF,1F300-1F9FF"
# Arrows and operators only (the two-way arrow of a swap is there, not in Symbols 2).
MATH = "2190-21FF,2200-22FF,27F0-27FF,2900-297F"
# Latin with its accents, punctuation, signs of money and numbers, and what the faces have
# of arrows, operators, shapes and dingbats.
LATIN = ("0020-007E,00A0-024F,02B0-02FF,0300-036F,1E00-1EFF,2000-206F,2070-209F,20A0-20BF,"
	"2100-214F,2150-218F,2190-21FF,2200-22FF,2300-23FF,2460-24FF,25A0-25FF,2600-26FF,"
	"2700-27BF,FB00-FB06,FEFF,FFFD")
# Greek and Cyrillic: a player's name is drawn in the text face where it can be.
GREEK_CYRILLIC = "0370-03FF,0400-052F,1F00-1FFF"
# What lays text out keeps: kerning, ligatures, marks. The faces' many alternates go.
FEATURES = "kern,liga,calt,ccmp,locl,mark,mkmk,rlig"


def cut(folder, name, ranges, *more):
	vWhole = Path(folder) / name
	if not vWhole.is_file():
		print(f"{name}: not in {folder}, left as it is")
		return
	subset.main([str(vWhole), f"--unicodes={ranges}", f"--output-file={OUT / name}",
		"--layout-features=*", "--notdef-outline", "--name-IDs=*", *more])
	print(f"{name}: {vWhole.stat().st_size:,} -> {(OUT / name).stat().st_size:,} bytes")


def cut_variable(folder, name, ranges, axes):
	"""A variable font with its axes narrowed (a number pins one, a pair limits it), then cut."""
	vWhole = Path(folder) / name
	if not vWhole.is_file():
		print(f"{name}: not in {folder}, left as it is")
		return
	vFont = instancer.instantiateVariableFont(TTFont(vWhole), axes)
	vNarrowed = OUT / (name + ".tmp")
	vFont.save(vNarrowed)
	subset.main([str(vNarrowed), f"--unicodes={ranges}", f"--output-file={OUT / name}",
		f"--layout-features={FEATURES}", "--notdef-outline", "--name-IDs=*", "--no-hinting"])
	os.remove(vNarrowed)
	print(f"{name}: {vWhole.stat().st_size:,} -> {(OUT / name).stat().st_size:,} bytes")


if __name__ == "__main__":
	if len(sys.argv) != 2:
		sys.exit(__doc__)
	cut_variable(sys.argv[1], "Inter.ttf", LATIN + "," + GREEK_CYRILLIC,
		{"opsz": 14, "wght": (400, 600)})
	cut_variable(sys.argv[1], "Fraunces.ttf", LATIN,
		{"opsz": 9, "wght": 600, "SOFT": 0, "WONK": 0})
	cut(sys.argv[1], "NotoSansSymbols2-Regular.ttf", SYMBOLS)
	cut(sys.argv[1], "NotoSansMath-Regular.ttf", MATH, "--drop-tables+=MATH")
