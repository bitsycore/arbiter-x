"""Lantern Duel for the project's scripts (tools/axgames.py): the least a game with a table
gives. Its cards are in its code, so it has no pack, no art and no command of its own."""

from pathlib import Path

ID = "lantern"
NAME = "Lantern Duel"

# Its table in AxTable, beside the other games on a desktop and in a browser; a phone's
# program holds it only when it is the one game here.
CLIENT = Path(__file__).resolve().parent / "client"
CLIENT_CRATE = "arbiter-x-table-lantern"
CLIENT_KINDS = ("desktop", "web")
