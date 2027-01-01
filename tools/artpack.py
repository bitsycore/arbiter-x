"""Writes card art packs, for a game's own art script: a zip of one or several pack folders
(`<id>.arts/`), each `manifest.json`, `index.json` and its files, as `arbiter_x_pack::art`
reads them.

An index's `cards` give each card's id its entry: `file` (the image, in the pack's folder) or
`url` (where it is online), with `artist` and what else the game's client reads.

What such a script does before that is here too: a picture fetched (`fetch`), kept (`put`) and
made small (`fitted`, `webp`: these two need Pillow).
"""

import io
import json
import os
import time
import urllib.request
import zipfile
from pathlib import Path

FORMAT = 3
# Files worth compressing: an image is stored as it is.
TEXTS = (".json", ".svg")
# WebP's quality: the art drawn the same at a card's size, for about half a JPEG's bytes.
WEBP_QUALITY = 80


# ==================
# MARK: Pictures
# ==================

def fetch(url, client, most, timeout=60):
	"""What `url` answers, asked under the name `client`. An OSError when it is over `most`
	bytes: no picture is that large."""
	vRequest = urllib.request.Request(url, headers={"User-Agent": client})
	with urllib.request.urlopen(vRequest, timeout=timeout) as vAnswer:
		vData = vAnswer.read(most + 1)
	if len(vData) > most:
		raise OSError(f"{url}: over {most} bytes")
	return vData


def put(path, data):
	"""Writes a file whole or not at all: one cut short would be taken for one that is there."""
	vPath = Path(path)
	vPart = vPath.with_name(vPath.name + ".part")
	vPart.write_bytes(data)
	vPart.replace(vPath)


def fitted(image, long_side):
	"""A Pillow image with its long side at most `long_side`; never made larger."""
	from PIL import Image
	vScale = long_side / max(image.size)
	if vScale >= 1:
		return image
	return image.resize((round(image.width * vScale), round(image.height * vScale)), Image.LANCZOS)


def webp(image):
	"""A Pillow image as the bytes of a WebP file."""
	vOut = io.BytesIO()
	image.save(vOut, "WEBP", quality=WEBP_QUALITY, method=6)
	return vOut.getvalue()


# ==================
# MARK: Packs
# ==================


def quoted(value):
	"""A value as JSON, as the pack's files hold it."""
	return json.dumps(value, ensure_ascii=False)


def today():
	"""An art pack's version: the day it was built."""
	return time.strftime("%Y.%m.%d", time.gmtime())


def manifest(id, name, ruleset, notes, uses=()):
	"""The manifest of an art pack of the game `ruleset`; `uses`: the packs its cards come from."""
	vManifest = {"format": FORMAT, "kind": "arts", "id": id, "name": name, "version": today(), "ruleset": ruleset}
	if uses:
		vManifest["uses"] = list(uses)
	vManifest["notes"] = notes
	return vManifest


def index(cards, **more):
	"""An index of `cards` (id -> entry, what is None left out), then the game's own keys."""
	return {
		"generated": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
		"cards": {
			vId: {vKey: vValue for vKey, vValue in vEntry.items() if vValue is not None}
			for vId, vEntry in sorted(cards.items())
		},
		**more,
	}


def write(out, packs):
	"""Zips `packs` into `out`, whole or not at all. Each is (manifest, index, files): a file's
	name in the pack's folder -> its bytes, its text or the path to read it from."""
	os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
	vTemp = f"{out}.tmp"
	with zipfile.ZipFile(vTemp, "w") as vZip:
		for vManifest, vIndex, vFiles in packs:
			vAll = {"manifest.json": quoted(vManifest), "index.json": quoted(vIndex), **vFiles}
			for vName, vBody in vAll.items():
				vBytes = vBody.read_bytes() if isinstance(vBody, Path) else vBody
				vKind = zipfile.ZIP_DEFLATED if vName.endswith(TEXTS) else zipfile.ZIP_STORED
				vZip.writestr(f"{vManifest['id']}.arts/{vName}", vBytes, vKind)
	os.replace(vTemp, out)
