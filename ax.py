#!/usr/bin/env python3
"""Arbiter X: every action that is not a cargo command, from one entry.

This file only hands a command to its part: the project's (tools/), the client's
(table/scripts/build.py) and each game's, which also run by themselves. The games are the
ones this checkout holds: each gives its command and its help in games/<id>/ax_game.py
(tools/axgames.py). A new project command gets its line in HELP below.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "tools"))
import axgames  # noqa: E402

GAMES = axgames.found()
# A command's name -> the script that runs it; the script reads the words after the name.
PARTS = {
	"setup": "tools/setup.py",
	"verify": "tools/verify.py",
	"selfplay": "tools/selfplay.py",
	"audit": "tools/audit.py",
	"table": "table/scripts/build.py",
}
for gGame in GAMES:
	if hasattr(gGame, "COMMAND"):
		PARTS[gGame.COMMAND] = f"games/{gGame.ID}/{gGame.SCRIPT}"


HELP = """\
usage: python3 ax.py COMMAND [OPTIONS]
       python3 ax.py COMMAND -h          a command's own options
       python3 ax.py {parts} -h         a part's commands

Arbiter X: every action that is not a cargo command. Python 3.9 or later, any terminal
(`python` on Windows if `python3` is missing).

Project (from any directory):
  setup [--web] [--android] [--all] [--check]
                        check the tools the builds need and install what is missing
  verify [--no-table]     every check a commit needs: the scripts' tests, fmt, clippy, tests,
                        release build, each game's checks, the client, what ships compiled
  verify --slow         only the slow tests the others leave out (minutes)
  selfplay [SEED]       the long runs: fuzz, real decks, random decks, rules checked
                        (about 7 minutes; log in target/runs/selfplay.log)
  audit [--list]        before a release: cargo audit and cargo deny check in every
                        workspace (the root's, the client's, each game's)

Graphical client, AxTable (from any directory):
  table desktop [FOLDER] [--universal] [--no-art]
                        build the client into a play folder (default ~/Desktop/AxTable);
                        --no-art: a build to give away, with no card image in it
  table web [--serve [PORT]]
                        the browser build in target/web, served on 127.0.0.1 with --serve
  table export-web [FOLDER] [--no-build]
                        the browser build as a self-contained folder
  table release-web [FOLDER] [--art]
                        the browser build for a public site (no card image in it)
  table apk [--install] [--no-art]
                        the Android APK in target/apk
  table install-apk APK install an APK on the connected phone and start it
  table ios [--install] [--no-art]
                        the iOS app in target/ios (macOS)
  table ship [FOLDER] [--install] [--no-art]
                        every local release in one folder (macOS)
  table check           compile what ships without building it: the desktop program with
                        every game found, the browser's when its tools are here
  table version         print the build version (the shell's, then each game's commit)
  table icon            draw the icon and the logo again (needs Pillow)
  table fonts FOLDER    cut the fonts the client carries again (needs fontTools)
  table sounds FOLDER   make the client's sounds again from the CC0 pack (needs ffmpeg)

{games}examples:
  python3 ax.py setup --check
  python3 ax.py verify
  python3 ax.py table desktop
{examples}
Games here: {names}.
More: {more}."""


def help_text():
	"""HELP with what the games here add: their commands, an example each, their pages."""
	vParts = "|".join(["table"] + [g.COMMAND for g in GAMES if hasattr(g, "COMMAND")])
	vBlocks = "".join(g.HELP + "\n\n" for g in GAMES if hasattr(g, "HELP"))
	vExamples = "".join(f"  {g.EXAMPLE}\n" for g in GAMES if hasattr(g, "EXAMPLE"))
	vMore = ["tools/README.md", "table/scripts/README.md"] + [g.README for g in GAMES if hasattr(g, "README")]
	vNames = ", ".join(f"{g.NAME} ({g.ID})" for g in GAMES) or "none (clone one into games/)"
	return HELP.format(parts=vParts, games=vBlocks, examples=vExamples, names=vNames, more=", ".join(vMore))


def main():
	vArgs = sys.argv[1:]
	if not vArgs or vArgs[0] in ("-h", "--help", "help"):
		print(help_text())
		sys.exit(0 if vArgs else 2)
	if vArgs[0] not in PARTS:
		print(f"ax.py: unknown command '{vArgs[0]}' (one of: {', '.join(PARTS)}); "
			"python3 ax.py -h lists every command", file=sys.stderr)
		sys.exit(2)
	vScript = ROOT / PARTS[vArgs[0]]
	sys.argv = [f"ax.py {vArgs[0]}", *vArgs[1:]]
	sys.path.insert(0, str(vScript.parent))
	# Not runpy: it would put the script's path back in sys.argv[0], which names the command in help.
	vCode = compile(vScript.read_text(encoding="utf-8"), str(vScript), "exec")
	exec(vCode, {"__name__": "__main__", "__file__": str(vScript)})


if __name__ == "__main__":
	main()
