"""Lantern Duel for the project's scripts (tools/axgames.py): the least a game with a table
gives. Its cards are in packs written as the client reads them (JSON), so a zip is all a build
makes of them; it has no art and no command of its own."""

import zipfile
from pathlib import Path

ID = "lantern"
NAME = "Lantern Duel"

# Its table in AxTable, beside the other games on a desktop and in a browser; a phone's
# program holds it only when it is the one game here.
CLIENT = Path(__file__).resolve().parent / "client"
CLIENT_CRATE = "arbiter-x-table-lantern"
CLIENT_KINDS = ("desktop", "web")

PACK = "lantern.axpak"
PACKS = Path(__file__).resolve().parent / "data" / "packs"
# The packs in it, in PACKS: the card list, then the deck both players play. No other file.
BASE = ("lantern.cards", "lantern-starter.decks")
EXTRAS = {}


def build_tools(run):
	"""None to build."""


def zip_packs(run, folders, out):
	"""The packs `folders` zipped into the file `out`, each in a folder of its name."""
	with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as vZip:
		for vFolder in folders:
			for vFile in sorted(f for f in vFolder.rglob("*") if f.is_file()):
				vZip.write(vFile, f"{vFolder.name}/{vFile.relative_to(vFolder).as_posix()}")
