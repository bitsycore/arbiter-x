"""The games this checkout holds: each folder of games/ with an ax_game.py.

A game tells the project's scripts what it adds through that one file; nothing here or in
ax.py, verify.py, selfplay.py or the client's build script names a game. Every name but ID and
NAME may be left out:

	ID, NAME        its folder's name, and the name people read
	COMMAND, SCRIPT `ax.py COMMAND ...` runs SCRIPT (a path from the game's folder)
	HELP            its block of `ax.py -h`, EXAMPLE one line for the examples, README its
	                scripts' page (a path from the repository's root)
	SETUP_NOTE      a line `ax.py setup` ends with
	verify(step)    its checks, after the workspace's own (`step(title, *command, cwd=)`
	                runs one, stops on a failure and returns the output). A workspace's fmt,
	                clippy, tests and release build: `axgames.workspace_checks`; its
	                scripts' tests: `axgames.script_tests`
	verify_client(step, count)
	                the checks of its client, after the shell's (skipped with --no-table;
	                `count(output)` prints how many tests passed)
	verify_slow(step, count)
	                its slow tests, for `ax.py verify --slow`
	CLIENT, CLIENT_CRATE
	                its table in AxTable: the folder and the name of the crate that gives
	                its `ENTRY`. `ax.py table` writes the program that links the shell with
	                every game found (AX_GAME=ID[,ID] names them instead). CLIENT_KINDS:
	                the kinds of program that hold it beside other games (desktop, web,
	                android, ios; all when left out). RANK: its place on the screen that
	                chooses a game (lower first, 100 when left out)
	TAG             what its release tags begin with (`mygame-v`): a build's version then
	                says its version in place of its commit (`ax.py table version`)
	BUILT_FROM      what a program is built from in its repository (paths from its folder):
	                a commit that touches nothing of it leaves the build's version as it
	                was (every commit counts when left out)
	selfplay(runs)  its long runs (`runs.say`, `runs.step(name, *command)`, `runs.seed`,
	                `runs.folder`)
	PACK            the file the packs it needs are zipped into for a client build. PACKS: the
	                folder of its packs, BASE: the names of those there (its cards, its starter
	                decks), EXTRAS: the files of the others, each with its packs' names. With
	                build_tools(run) and zip_packs(run, folders, out)
	ART, ART_BUILT, ART_LINKS
	                the art pack's name in a build, and where the built one and the pack of
	                image addresses are; a build to give away (--no-art) takes the second,
	                written by art_links(run) when it is missing
	BACKUP_SKIP     the parts of the player's folder an Android backup leaves out (what
	                the game downloads again by itself)
	HOSTED          a public page holds it, with art_links(run), art_static(run, out) and
	                art_embedded(run, out)
	ART_HOST        the one host a browser's page may fetch its card images from
	                (`https://HOST/`), when its art pack can hold addresses
	NOTICE          a sentence the browser's page shows under its own (whose the game and
	                its cards are). ABOUT: what a public page's manifest says of it
"""

import importlib.util
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GAMES = ROOT / "games"
# The games left out because their ax_game.py does not load: its path -> why.
BROKEN = {}


def found():
	"""Every game here, by its folder's name. One whose ax_game.py does not load is named, once,
	and left out (BROKEN): the commands go on with the others."""
	vGames = []
	for vFile in sorted(GAMES.glob("*/ax_game.py")):
		vSpec = importlib.util.spec_from_file_location(f"ax_game_{vFile.parent.name}", vFile)
		vGame = importlib.util.module_from_spec(vSpec)
		try:
			vSpec.loader.exec_module(vGame)
			for vName in ("ID", "NAME"):
				if not hasattr(vGame, vName):
					raise AttributeError(f"it has no {vName}")
		except Exception as vError:
			vPath = vFile.as_posix()
			if vPath not in BROKEN:
				BROKEN[vPath] = f"{type(vError).__name__}: {vError}"
				print(f"left out: {vPath} does not load ({BROKEN[vPath]})", file=sys.stderr)
			continue
		vGames.append(vGame)
	return vGames


def having(name):
	"""The games that give `name`."""
	return [vGame for vGame in found() if hasattr(vGame, name)]


# ==================
# MARK: Checks
# ==================

def test_count(output):
	"""Prints how many tests passed and failed in cargo test's output."""
	vCounts = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", output)
	print(f"{sum(int(p) for p, _ in vCounts)} passed, {sum(int(f) for _, f in vCounts)} failed")


def script_tests(step, folder, title="script tests"):
	"""The tests of the scripts in `folder` (unittest files named test_*.py)."""
	vOutput = step(title, sys.executable, "-m", "unittest", "discover", "-s", folder)
	vRan = re.search(r"Ran (\d+) tests?", vOutput)
	print(f"{vRan.group(1) if vRan else 0} passed")


def workspace_checks(step, name, folder, release_tests=False):
	"""The checks every workspace owes: fmt, clippy without a warning, the tests, then the
	release build. With `release_tests` (a client) the tests run in release and stand for the
	build. `name` starts each step's title."""
	step(f"{name} fmt".strip(), "cargo", "fmt", "--all", "--check", cwd=folder)
	step(f"{name} clippy".strip(), "cargo", "clippy", "-q", "--locked", "--workspace", "--all-targets",
		"--", "-D", "warnings", cwd=folder)
	vRelease = ["--release"] if release_tests else []
	test_count(step(f"{name} tests".strip(), "cargo", "test", "-q", "--locked", *vRelease, "--workspace", cwd=folder))
	if not release_tests:
		step(f"{name} release build".strip(), "cargo", "build", "-q", "--locked", "--release", cwd=folder)
