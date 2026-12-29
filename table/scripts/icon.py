"""Draws the AxTable icon in the Midnight gold colors: two fanned cards on the lit table, the
front one amber with a diamond. Writes icon.png (512), icon-192.png and icon.ico (16 to 256) in
table/assets/icon, and logo.png: the cards alone on a clear background (the hub's logo).

Run: python3 ax.py table icon (needs Pillow).
"""

import math
import os

from PIL import Image, ImageDraw, ImageFilter

SIZE = 1024
TABLE = (21, 17, 13)
TABLE_LIGHT = (52, 41, 30)
CARD_BODY = (36, 29, 22)
INK = (239, 231, 218)
ACCENT = (240, 181, 74)
MIND = (74, 144, 217)

HERE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets", "icon")


def table() -> Image.Image:
	"""The rounded table tile, lit at its center."""
	light = Image.new("RGB", (SIZE, SIZE), TABLE)
	pixels = light.load()
	center = SIZE / 2
	for y in range(SIZE):
		for x in range(SIZE):
			t = min(1.0, math.hypot(x - center, y - center * 0.92) / (SIZE * 0.62))
			t = t * t
			pixels[x, y] = tuple(round(a + (b - a) * t) for a, b in zip(TABLE_LIGHT, TABLE))
	mask = Image.new("L", (SIZE, SIZE), 0)
	ImageDraw.Draw(mask).rounded_rectangle((40, 40, SIZE - 40, SIZE - 40), radius=210, fill=255)
	tile = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
	tile.paste(light, (0, 0), mask)
	return tile


def card(fill, edge, angle: float, offset: tuple, marked: bool) -> Image.Image:
	"""A card on its own layer, turned `angle` degrees around the tile's center."""
	layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
	draw = ImageDraw.Draw(layer)
	w, h = 400, 560
	left = SIZE / 2 - w / 2 + offset[0]
	top = SIZE / 2 - h / 2 + offset[1]
	box = (left, top, left + w, top + h)
	draw.rounded_rectangle(box, radius=44, fill=fill, outline=edge, width=22)
	if marked:
		cx, cy, r = left + w / 2, top + h / 2, 120
		diamond = [(cx, cy - r * 1.25), (cx + r, cy), (cx, cy + r * 1.25), (cx - r, cy)]
		draw.polygon(diamond, fill=TABLE)
		inner = [(cx, cy - r * 0.62), (cx + r * 0.5, cy), (cx, cy + r * 0.62), (cx - r * 0.5, cy)]
		draw.polygon(inner, fill=ACCENT)
	else:
		# The back card's face: a few ivory lines, as rules text.
		for row in range(4):
			y = top + 330 + row * 46
			draw.rounded_rectangle(
				(left + 60, y, left + w - 60 - (90 if row == 3 else 0), y + 16), radius=8,
				fill=INK + (150,))
		draw.rounded_rectangle((left + 46, top + 46, left + w - 46, top + 270), radius=24,
			fill=MIND + (210,))
	return layer.rotate(angle, resample=Image.BICUBIC, center=(SIZE / 2, SIZE * 0.78))


def shadow(layer: Image.Image) -> Image.Image:
	alpha = layer.split()[3].point(lambda a: a * 0.55)
	shade = Image.new("RGBA", layer.size, (0, 0, 0, 0))
	shade.putalpha(alpha)
	shade = shade.filter(ImageFilter.GaussianBlur(26))
	moved = Image.new("RGBA", layer.size, (0, 0, 0, 0))
	moved.paste(shade, (0, 22), shade)
	return moved


def main() -> None:
	icon = table()
	back = card(CARD_BODY, MIND, 13, (-70, 10), False)
	front = card(ACCENT, (255, 214, 140), -9, (70, 0), True)
	for layer in (back, front):
		icon = Image.alpha_composite(icon, shadow(layer))
		icon = Image.alpha_composite(icon, layer)
	icon.resize((512, 512), Image.LANCZOS).save(os.path.join(HERE, "icon.png"))
	# The size a browser asks for when the page is installed as an app.
	icon.resize((192, 192), Image.LANCZOS).save(os.path.join(HERE, "icon-192.png"))
	icon.save(
		os.path.join(HERE, "icon.ico"),
		sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
	)
	# The hub's logo: the same two cards with no table behind them, cropped to them.
	logo = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
	for layer in (back, front):
		logo = Image.alpha_composite(logo, shadow(layer))
		logo = Image.alpha_composite(logo, layer)
	logo = logo.crop(logo.getbbox())
	logo.thumbnail((384, 384), Image.LANCZOS)
	logo.save(os.path.join(HERE, "logo.png"))


if __name__ == "__main__":
	main()
