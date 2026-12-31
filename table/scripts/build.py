#!/usr/bin/env python3
"""Builds, packages and ships the graphical client, on Windows, Linux and macOS (Python 3.9+).

	python3 ax.py table desktop [FOLDER] [--universal] [--no-art]
	python3 ax.py table web [--serve [PORT]]
	python3 ax.py table export-web [FOLDER] [--no-build]
	python3 ax.py table release-web [FOLDER] [--art]
	python3 ax.py table apk [--install] [--no-art]
	python3 ax.py table install-apk APK
	python3 ax.py table ios [--install] [--no-art]
	python3 ax.py table ship [FOLDER] [--install] [--no-art]
	python3 ax.py table check
	python3 ax.py table version
	python3 ax.py table icon
	python3 ax.py table fonts FOLDER
	python3 ax.py table sounds FOLDER

Run from anywhere: every path is taken from the repository root. What each command does and
what it needs: `table/scripts/README.md`. What these commands build holds the packs of the games
found, an art pack too when one is built, and stays on your machine, but for `release-web`
(the page for a public site, table/web/README.md) and a build made with `--no-art`: those hold
no card image and may be given away.
"""

import argparse
import datetime
import glob
import hashlib
import html
import importlib.util
import json
import os
import plistlib
import re
import runpy
import shutil
import subprocess
import sys
import time
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WINDOWS = os.name == "nt"
MACOS = sys.platform == "darwin"
EXE = ".exe" if WINDOWS else ""
BAT = ".bat" if WINDOWS else ""
sys.path.insert(0, str(ROOT / "tools"))
import axgames  # noqa: E402

# The games this checkout holds (games/<id>/ax_game.py): whose programs a build makes, and
# what each game adds to a build (its packs zipped into one file, its art pack).
GAMES = axgames.found()
PACKED = [g for g in GAMES if hasattr(g, "PACK")]
ARTFUL = [g for g in GAMES if hasattr(g, "ART")]
# The packs of a browser's page that holds several games.
PAGE_PACK = "packs.axpak"
GUI_TARGET = ROOT / "target" / "gui"
# The profile of every build that leaves the machine (table/Cargo.toml: whole-program
# optimization, one code unit, no symbols).
PROFILE = "dist"


def setup_versions():
	"""tools/setup.py, loaded as a module: the one place the tool versions are written (the
	Android platform, build-tools and NDK)."""
	vSpec = importlib.util.spec_from_file_location("arbiter_x_setup", ROOT / "tools" / "setup.py")
	vModule = importlib.util.module_from_spec(vSpec)
	vSpec.loader.exec_module(vModule)
	return vModule


SETUP = setup_versions()
# The Android API level the APK targets and compiles against (tools/setup.py's ANDROID_PLATFORM).
ANDROID_API = int(SETUP.ANDROID_PLATFORM.rsplit("-", 1)[1])


# ==================
# MARK: Helpers
# ==================

def fail(message):
	print(message, file=sys.stderr)
	sys.exit(1)


def run(*args, cwd=ROOT, env=None, check=True, capture=False):
	"""Runs a command (its arguments as strings or paths); stops the script if it fails."""
	vArgs = [str(a) for a in args]
	vEnv = None if env is None else {**os.environ, **env}
	vResult = subprocess.run(vArgs, cwd=cwd, env=vEnv, text=True, capture_output=capture)
	if check and vResult.returncode != 0:
		if capture:
			sys.stderr.write(vResult.stdout + vResult.stderr)
		fail(f"failed: {' '.join(vArgs)}")
	return vResult


def output(*args, cwd=ROOT, env=None):
	return run(*args, cwd=cwd, env=env, capture=True).stdout.strip()


def rust_target(target):
	"""Adds a cross target to the pinned toolchain (rust-toolchain.toml) when it lacks it: the
	file lists none, so each machine downloads only the ones it builds."""
	if not shutil.which("rustup"):
		return
	if target not in output("rustup", "target", "list", "--installed").split():
		print(f"== rustup target add {target}")
		run("rustup", "target", "add", target)


def replace_file(source, target):
	"""Copies a file in through a temporary name, so a running copy is replaced whole."""
	vNew = Path(str(target) + ".new")
	shutil.copy2(source, vNew)
	os.replace(vNew, target)


def remove(*paths):
	for vPath in paths:
		vPath = Path(vPath)
		if vPath.is_symlink() or vPath.is_file():
			vPath.unlink()
		elif vPath.is_dir():
			shutil.rmtree(vPath)


def version_key(path):
	"""Sorts names by the numbers in them, as `sort -V` does (ndk/28.2 after ndk/9.1)."""
	return [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", Path(path).name)]


def newest(pattern):
	vFound = sorted(glob.glob(pattern), key=version_key)
	return Path(vFound[-1]) if vFound else None


def listing(*paths):
	for vPath in paths:
		vPath = Path(vPath)
		vItems = sorted(vPath.iterdir()) if vPath.is_dir() else [vPath]
		for vItem in vItems:
			vSize = vItem.stat().st_size if vItem.is_file() else folder_size(vItem)
			print(f"{vSize:>12,}  {vItem}")


def folder_size(path):
	return sum(f.stat().st_size for f in Path(path).rglob("*") if f.is_file())


def client_version():
	"""The client's version in table/Cargo.toml (tagged table-vX.Y.Z)."""
	vMatch = re.search(r'^version = "(.*)"', (ROOT / "table" / "Cargo.toml").read_text(), re.M)
	if not vMatch:
		fail('no version = "X.Y.Z" line in table/Cargo.toml')
	return vMatch.group(1)


# In any folder a program is built from: its documents.
NOT_BUILT = [":(top,exclude,glob)**/*.md"]


def game_part(id, version, commits, commit, dirty):
	"""What a build's version says of a game: its last tag's `version` when the code is
	exactly that tag (`mygame-0.4.1`), with the `commits` since and the `commit` otherwise
	(`mygame-0.4.1-3-be54531`), the commit alone without a tag (`mygame-be54531`), and
	-dirty when its tracked files are changed."""
	if version is None:
		vPart = f"{id}-{commit}"
	elif commits == 0:
		vPart = f"{id}-{version}"
	else:
		vPart = f"{id}-{version}-{commits}-{commit}"
	return vPart + ("-dirty" if dirty else "")


def game_commits():
	"""Each game that is a repository of its own (cloned into games/<id>) as `game_part`
	says it, from its tags named `TAG`X.Y.Z (the game's `TAG`, when it gives one). As for
	the shell, only what a program is built from counts when the game says what that is
	(its `BUILT_FROM`, paths from its folder): the commits since the tag, the last one's
	hash and -dirty are those of these paths, their documents left out."""
	vParts = []
	for vGame in GAMES:
		vFolder = ROOT / "games" / vGame.ID
		if not (vFolder / ".git").exists():
			continue
		vPaths = [f":(top){vPath}" for vPath in getattr(vGame, "BUILT_FROM", [])]
		vPaths = [*vPaths, *NOT_BUILT] if vPaths else []
		vHash = run("git", "rev-list", "-1", "--abbrev-commit", "HEAD", "--", *vPaths, cwd=vFolder, check=False, capture=True)
		if vHash.returncode != 0 or not vHash.stdout.strip():
			continue
		vVersion, vCommits = None, 0
		vPrefix = getattr(vGame, "TAG", None)
		if vPrefix:
			vTag = run("git", "describe", "--tags", "--match", f"{vPrefix}*", "--abbrev=0", cwd=vFolder, check=False, capture=True)
			if vTag.returncode == 0:
				vTag = vTag.stdout.strip()
				vVersion = vTag.removeprefix(vPrefix)
				vCount = run("git", "rev-list", "--count", f"{vTag}..HEAD", "--", *vPaths, cwd=vFolder, check=False, capture=True)
				vCommits = int(vCount.stdout.strip() or 0) if vCount.returncode == 0 else 1
		vDirty = run("git", "diff", "--quiet", "HEAD", "--", *vPaths, cwd=vFolder, check=False).returncode != 0
		vParts.append(game_part(vGame.ID, vVersion, vCommits, vHash.stdout.strip(), vDirty))
	return vParts


def sources():
	"""The commit of each repository a program is built from, given to it as AX_SOURCES for
	its About page: this one's, then each game's that is a repository of its own, and
	-dirty when tracked files are changed (`arbiter-x 1c41c76, mygame be54531-dirty`). The
	version names tags and counts only what a program is built from; this names the
	checkouts whole. AX_SOURCES, when set, wins."""
	if os.environ.get("AX_SOURCES"):
		return os.environ["AX_SOURCES"]
	vFound = []
	for vName, vFolder in [("arbiter-x", ROOT), *((vGame.ID, ROOT / "games" / vGame.ID) for vGame in GAMES)]:
		if not (vFolder / ".git").exists():
			continue
		vHash = run("git", "rev-parse", "--short", "HEAD", cwd=vFolder, check=False, capture=True)
		if vHash.returncode != 0:
			continue
		vDirty = run("git", "diff", "--quiet", "HEAD", "--", cwd=vFolder, check=False).returncode != 0
		vFound.append(f"{vName} {vHash.stdout.strip()}{'-dirty' if vDirty else ''}")
	return ", ".join(vFound)


def with_games(version, commits):
	"""`version` with each game's part after it (`game_commits`):
	0.6.0+9-main-362728a.mygame-be54531, or 0.6.0+mygame-0.4.1 when both are exact tags."""
	if not commits:
		return version
	return version + ("." if "+" in version else "+") + ".".join(commits)


def build_version():
	"""The build version, given to the program as AX_BUILD (table/build.rs): the shell's
	(`shell_version`), then the version or the commit of each game that is a repository of
	its own (0.1.0+25-main-88391af.mygame-0.4.1-3-be54531). AX_BUILD, when set, wins."""
	if os.environ.get("AX_BUILD"):
		return os.environ["AX_BUILD"]
	return with_games(shell_version(), game_commits())


# What a program is built from in this repository (`:/` is its root, from any folder): a
# commit that touches nothing of it (the server, a document, a script) leaves the version
# as it was. table/build.rs has the same list.
BUILT_FROM = [
	":/table", ":/kernel", ":/pack", ":/relay/client", ":/games/lantern", ":/rust-toolchain.toml",
	":(top,exclude)table/scripts", *NOT_BUILT,
]


def shell_version():
	"""The last table-vX.Y.Z tag's version, then, unless what a program is built from
	(`BUILT_FROM`) is exactly that tag's, +COMMITS-BRANCH-HASH (the commits that touched
	it, the last one's hash) and -dirty when its tracked files are changed
	(0.1.0+25-main-88391af-dirty). Without git or a tag: table/Cargo.toml's version."""
	vTag = run("git", "describe", "--tags", "--match", "table-v*", "--match", "gui-v*", "--abbrev=0", check=False, capture=True)
	if vTag.returncode != 0:
		return client_version()
	vTag = vTag.stdout.strip()
	# `gui-v` is what the tags were called up to 0.18.1.
	vBase = vTag.rpartition("-v")[2]
	vCommits = output("git", "rev-list", "--count", f"{vTag}..HEAD", "--", *BUILT_FROM)
	vBranch = output("git", "rev-parse", "--abbrev-ref", "HEAD").replace("/", "-")
	vDirty = "" if run("git", "diff", "--quiet", "HEAD", "--", *BUILT_FROM, check=False).returncode == 0 else "-dirty"
	if vCommits == "0" and not vDirty:
		return vBase
	vHash = output("git", "rev-list", "-1", "--abbrev-commit", "HEAD", "--", *BUILT_FROM)
	return f"{vBase}+{vCommits}-{vBranch}-{vHash}{vDirty}"


def pack_files(game):
	"""The files a game's packs are shipped in, each with its packs' folders: the one it needs
	(PACK, from BASE), then the others (EXTRAS)."""
	return {n: [Path(game.PACKS) / p for p in vNames]
		for n, vNames in {game.PACK: game.BASE, **game.EXTRAS}.items()}


def game_folder(folder, game, apart):
	"""Where a build keeps a game's packs: in `folder`, or `apart`, in its own there."""
	return Path(folder) / "packs" / game.ID if apart else Path(folder)


def page_pack(games):
	"""The one file of packs a page with these games fetches: the game's own, or PAGE_PACK for
	several; none when no game has packs."""
	vPacked = [g for g in games if hasattr(g, "PACK")]
	return PAGE_PACK if len(vPacked) > 1 else vPacked[0].PACK if vPacked else None


def merge_packs(files, out):
	"""The zips `files` as one, `out`; they are removed."""
	vNew = Path(f"{out}.new")
	with zipfile.ZipFile(vNew, "w", zipfile.ZIP_DEFLATED) as vAll:
		for vFile in files:
			with zipfile.ZipFile(vFile) as vZip:
				for vName in vZip.namelist():
					vAll.writestr(vName, vZip.read(vName))
	remove(*files)
	os.replace(vNew, out)


def zip_packs(folder, games, whole=False, apart=False):
	"""The packs of each game of `games` (the ones the program holds) in `folder`, built with
	its own tools, in their files (`pack_files`). `whole`: all in one, for a browser's page,
	which fetches one (`page_pack`). `apart`: in a folder for each game
	(`game_folder`). Another game's files there are removed."""
	folder = Path(folder)
	folder.mkdir(parents=True, exist_ok=True)
	for vGame in PACKED:
		vFiles = pack_files(vGame)
		if whole:
			vFiles = {n: [] for n in vFiles} | {vGame.PACK: [p for vFrom in vFiles.values() for p in vFrom]}
		vPlace = game_folder(folder, vGame, apart)
		if apart or vGame not in games:
			remove(*(folder / n for n in vFiles))
		if vGame not in games:
			if apart:
				remove(vPlace)
			continue
		vPlace.mkdir(parents=True, exist_ok=True)
		vGame.build_tools(run)
		for vName, vFrom in vFiles.items():
			if not vFrom:
				remove(vPlace / vName)
				continue
			vNew = vPlace / f"{vName}.new"
			vGame.zip_packs(run, vFrom, vNew)
			os.replace(vNew, vPlace / vName)
	if whole:
		remove(folder / PAGE_PACK)
		if page_pack(games) == PAGE_PACK:
			merge_packs([folder / g.PACK for g in games if hasattr(g, "PACK")], folder / PAGE_PACK)


# False for a build to give away (--no-art): never the art pack, the pack of image addresses
# in its place.
WITH_ART = True
# A pack of addresses holds no card image: well under this size.
LINKS_MAX = 2_000_000


def copy_art(folder, games, link=False, apart=False):
	"""The art pack of each game of `games` beside its packs, when it was built; else the
	pack of image addresses, with which the client can fetch each image when the player
	allows it. A build to give away (--no-art) never takes the art pack: the pack of
	addresses, written first when it is missing. Another game's file there is removed."""
	folder = Path(folder)
	for vGame in ARTFUL:
		vTarget = game_folder(folder, vGame, apart) / vGame.ART
		if apart:
			remove(folder / vGame.ART)
		if vGame not in games:
			remove(vTarget)
			continue
		if not WITH_ART and not vGame.ART_LINKS.is_file() and hasattr(vGame, "art_links"):
			vGame.art_links(run)
		if not WITH_ART or not vGame.ART_BUILT.is_file():
			if vGame.ART_LINKS.is_file():
				replace_file(vGame.ART_LINKS, vTarget)
				if vTarget.stat().st_size > LINKS_MAX:
					fail(f"{vTarget} is {vTarget.stat().st_size / 1e6:.1f} MB: not the pack of addresses")
				print(f"{vGame.NAME}: the pack of image addresses (no card image)")
				continue
			remove(vTarget)
			print(f"{vGame.NAME}: no art pack, cards are drawn")
			continue
		if link:
			remove(vTarget)
			try:
				vTarget.symlink_to(vGame.ART_BUILT)
				continue
			except OSError:
				pass  # Windows without the right to make links: a copy.
		replace_file(vGame.ART_BUILT, vTarget)


# ==================
# MARK: The program
# ==================

# Where the program crate is written: a workspace of its own, in the ignored build folder.
PROGRAMS = ROOT / "target" / "gui-programs"
KINDS = ("desktop", "web", "android", "ios")


def held(kind, only=None):
	"""The games a program of `kind` holds, in the order its first screen shows them: every
	game here with a client (CLIENT), but those that leave this kind out (CLIENT_KINDS).
	AX_GAME=ID[,ID] names them instead; `only` is the one game of a public page. A client that
	is not there is named and left out."""
	vAll = []
	for vGame in GAMES:
		if hasattr(vGame, "CLIENT"):
			if (Path(vGame.CLIENT) / "Cargo.toml").is_file():
				vAll.append(vGame)
			else:
				print(f"left out: {vGame.NAME} has no Cargo.toml in {vGame.CLIENT} (CLIENT)", file=sys.stderr)
	vAsked = os.environ.get("AX_GAME")
	if only:
		vGames = [only]
	elif vAsked:
		vNames = [n.strip() for n in vAsked.split(",") if n.strip()]
		vUnknown = [n for n in vNames if n not in [g.ID for g in vAll]]
		if vUnknown:
			fail(f"AX_GAME: no game with a client named {', '.join(vUnknown)} here "
				f"(here: {', '.join(g.ID for g in vAll)})")
		vGames = [g for g in vAll if g.ID in vNames]
	else:
		vGames = [g for g in vAll if kind in getattr(g, "CLIENT_KINDS", KINDS)] or vAll
	if not vGames:
		fail("no game here has a client (CLIENT in its ax_game.py)")
	return sorted(vGames, key=lambda g: getattr(g, "RANK", 100))


def manifest_sections(text, prefixes):
	"""The sections of a Cargo manifest whose header starts with one of `prefixes`, by header."""
	vFound, vNow = {}, None
	for vLine in text.splitlines():
		if vLine.startswith("["):
			vNow = vLine.strip() if vLine.startswith(prefixes) else None
			if vNow:
				vFound[vNow] = []
		if vNow:
			vFound[vNow].append(vLine)
	return vFound


def write_changed(path, text):
	"""Writes `text` unless the file holds it already (cargo builds again what changed)."""
	if path.is_file() and path.read_text(encoding="utf-8") == text:
		return
	path.parent.mkdir(parents=True, exist_ok=True)
	with open(path, "w", encoding="utf-8", newline="\n") as vFile:
		vFile.write(text)


def program(kind, only=None):
	"""Writes the program crate of `kind` (desktop, web, android, ios) for the games found
	and returns its manifest and its package's name. No manifest kept in git can name a game
	that may be missing (Cargo reads every dependency's manifest, an optional one too), so
	the crate that links the shell with the games is written here, in the build folder: the
	shell's own program of that kind (table/<kind>, which holds Lantern Duel alone) with the
	games found in place of its one. The workspace around it takes the shell's version,
	lints and profiles, each game's own profile entries, and starts from the lock file that
	pins the most (the shell's, or a game's client's)."""
	vGames = held(kind, only)
	vShell = ROOT / "table"
	vCrates = [g.CLIENT_CRATE for g in vGames]
	vShellText = (vShell / "Cargo.toml").read_text(encoding="utf-8")

	# ============
	#  The workspace
	vKept = manifest_sections(vShellText, ("[workspace.package]", "[workspace.lints", "[profile."))
	for vGame in vGames:
		vOwn = Path(vGame.CLIENT) / "Cargo.toml"
		for vHeader, vLines in manifest_sections(vOwn.read_text(encoding="utf-8"), ("[profile.",)).items():
			vKept.setdefault(vHeader, vLines)
	vLines = [
		f"# Written by `ax.py table` ({Path(__file__).name}, program): AxTable's {kind} program with the",
		f"# games found ({', '.join(g.ID for g in vGames)}). Not kept: change table/{kind} or table/Cargo.toml.",
		"[workspace]",
		f'members = ["{kind}"]',
		'resolver = "3"',
		"",
		"[workspace.dependencies]",
		f'arbiter-x-table = {{ path = "{vShell.as_posix()}" }}',
	]
	# A game's default features are for its own tests (its test cards).
	vLines += [f'{g.CLIENT_CRATE} = {{ path = "{Path(g.CLIENT).as_posix()}", default-features = false }}'
		for g in vGames]
	for vSection in vKept.values():
		vLines += ["", *vSection]
	write_changed(PROGRAMS / "Cargo.toml", "\n".join(vLines).rstrip() + "\n")

	# ============
	#  The program: the shell's, with these games
	vCrate = PROGRAMS / kind
	vManifest = (vShell / kind / "Cargo.toml").read_text(encoding="utf-8")
	vOne = "arbiter-x-table-lantern.workspace = true\n"
	if vManifest.count(vOne) != 1:
		fail(f"table/{kind}/Cargo.toml: one line `{vOne.strip()}` is where the games go")
	write_changed(vCrate / "Cargo.toml", vManifest.replace(vOne, "".join(f"{c}.workspace = true\n" for c in vCrates)))
	vList = "arbiter_x_table::games!(" + ", ".join(f"{c.replace('-', '_')}::ENTRY" for c in vCrates) + ");"
	vSources = sorted((vShell / kind / "src").glob("*.rs")) + sorted((vShell / kind).glob("build.rs"))
	vListed = 0
	for vSource in vSources:
		vText, vCount = re.subn(r"arbiter_x_table::games!\([^)]*\);", vList, vSource.read_text(encoding="utf-8"))
		vListed += vCount
		# What the shell's program reads beside it is still in the shell's folder.
		vText = vText.replace("../assets/", f"{(vShell / 'assets').as_posix()}/")
		write_changed(vCrate / vSource.relative_to(vShell / kind), vText)
	if vListed != 1:
		fail(f"table/{kind}/src: one `arbiter_x_table::games!(...);` is where the games are listed")

	# ============
	#  The lock file: every version another one pins, then what these games add
	vLocks = [vShell / "Cargo.lock"] + [Path(g.CLIENT) / "Cargo.lock" for g in vGames]
	vSeed = max((l for l in vLocks if l.is_file()), key=lambda l: l.stat().st_size)
	shutil.copyfile(vSeed, PROGRAMS / "Cargo.lock")
	print(f"AxTable ({kind}) with {', '.join(g.NAME for g in vGames)}")
	return PROGRAMS / "Cargo.toml", f"arbiter-x-table-{kind}"


def game_files():
	"""The names of the files the games add to a build."""
	return [n for g in PACKED for n in pack_files(g)] + [g.ART for g in ARTFUL] + [PAGE_PACK]


def backup_lines(files, skipped):
	"""The lines of an Android backup rule file that keep out of a backup what the games add:
	`files` copied out of the APK at start, and the parts `skipped` of the player's folder a
	game fills again by itself (BACKUP_SKIP: what it downloaded)."""
	return ("".join(f'<exclude domain="file" path="{n}" />' for n in files)
		+ "".join(f'<exclude domain="file" path="decks/{n}" />' for n in skipped))


def mark_page(out, games, hosted):
	"""Writes on the page what the build knows: on `<body>`, the game with packs and the names
	of their files (main.js asks for them), the one host its card images may be fetched from
	(ART_HOST), and `data-hosted` on a public page; under the
	page's own notice, the notice of each game held (NOTICE); in a public page's manifest,
	what its game says of itself (ABOUT)."""
	# The one whose pictures the page shows, where there is one.
	vPacked = next((g for g in games if hasattr(g, "ART")), None)
	vPacked = vPacked or next((g for g in games if hasattr(g, "PACK")), None)
	vBody = "<body"
	if vPacked:
		vBody += f' data-game="{vPacked.ID}" data-pack="{page_pack(games)}"'
		if hasattr(vPacked, "ART"):
			vBody += f' data-art="{vPacked.ART}"'
		if hasattr(vPacked, "ART_HOST"):
			vBody += f' data-art-host="{html.escape(vPacked.ART_HOST)}"'
	if hosted:
		vBody += " data-hosted"
	vPage = (out / "index.html").read_text(encoding="utf-8")
	for vMark in ("<body>", "<!-- notices -->"):
		if vMark not in vPage:
			fail(f"index.html has no {vMark} to write on")
	vNotices = "".join(f" {html.escape(g.NOTICE)}" for g in games if hasattr(g, "NOTICE"))
	vPage = vPage.replace("<body>", vBody + ">", 1).replace("<!-- notices -->", vNotices, 1)
	with open(out / "index.html", "w", encoding="utf-8", newline="\n") as vFile:
		vFile.write(vPage)
	if hosted and hasattr(games[0], "ABOUT"):
		vManifest = json.loads((out / "manifest.webmanifest").read_text(encoding="utf-8"))
		vManifest["description"] = games[0].ABOUT
		with open(out / "manifest.webmanifest", "w", encoding="utf-8", newline="\n") as vFile:
			vFile.write(json.dumps(vManifest, indent="\t") + "\n")


def hosted_game():
	"""The game a public page holds: the one AX_GAME names, else the first that can be hosted
	(HOSTED), in the order the first screen shows them (RANK)."""
	vHosted = [g for g in held("web") if getattr(g, "HOSTED", False)]
	if not vHosted:
		fail("a public page holds one game that can be hosted (HOSTED in its ax_game.py): none here"
			+ (" is named by AX_GAME" if os.environ.get("AX_GAME") else ""))
	return vHosted[0]


# ==================
# MARK: Desktop
# ==================

def desktop(folder, universal):
	"""A play folder: the graphical client (release, stripped, no test cards; the first build
	takes about 9 minutes) with SDL's library, each game's packs and art pack. On macOS they
	are one app, AxTable.app (a bare program opens in Terminal from the Finder). The player's
	own files are elsewhere (SDL_GetPrefPath). --universal (macOS): Apple silicon and Intel in
	one program."""
	vOut = Path(folder).expanduser().resolve()
	if universal and not MACOS:
		fail("--universal: macOS only")
	vOut.mkdir(parents=True, exist_ok=True)
	vPrograms = vPacks = vOut
	if MACOS:
		# The loose files of before the app (2026-12-17).
		remove(*(vOut / n for n in ("AxTable", "libSDL3.0.dylib", *game_files())))
		vApp = vOut / "AxTable.app"
		remove(vApp)
		vPrograms = vApp / "Contents" / "MacOS"
		vPacks = vApp / "Contents" / "Resources"
		vPrograms.mkdir(parents=True)
		vPacks.mkdir(parents=True)
	if universal:
		desktop_universal(vPrograms)
	else:
		desktop_native(vPrograms)
	vGames = held("desktop")
	zip_packs(vPacks, vGames, apart=True)
	copy_art(vPacks, vGames, apart=True)
	if MACOS:
		mac_app(vApp)
		listing(vOut, vPrograms, vPacks)
		return
	listing(vOut)


def mac_app(app):
	"""Makes `app` (its program and SDL in Contents/MacOS, the packs in Contents/Resources) an
	app the Finder opens without Terminal: Info.plist, the icon, an ad hoc signature."""
	vResources = app / "Contents" / "Resources"
	vIconset = ROOT / "target" / "tmp" / "AxTable.iconset"
	remove(vIconset)
	vIconset.mkdir(parents=True)
	for vSize in (16, 32, 128, 256, 512):
		for vScale in (1, 2):
			vName = f"icon_{vSize}x{vSize}{'@2x' if vScale == 2 else ''}.png"
			run("sips", "-z", vSize * vScale, vSize * vScale, ROOT / "table" / "assets" / "icon" / "icon.png",
				"--out", vIconset / vName, capture=True)
	run("iconutil", "-c", "icns", vIconset, "-o", vResources / "AxTable.icns")
	vInfo = {
		"CFBundleDevelopmentRegion": "en",
		"CFBundleExecutable": "AxTable",
		"CFBundleIdentifier": "com.bitsycore.axtable",
		"CFBundleInfoDictionaryVersion": "6.0",
		"CFBundleName": "AxTable",
		"CFBundleDisplayName": "AxTable",
		"CFBundlePackageType": "APPL",
		"CFBundleIconFile": "AxTable",
		"CFBundleShortVersionString": client_version(),
		"AxTableBuild": build_version(),
		"CFBundleVersion": output("git", "rev-list", "--count", "HEAD"),
		"LSMinimumSystemVersion": os.environ.get("MACOSX_DEPLOYMENT_TARGET", "11.0"),
		"LSApplicationCategoryType": "public.app-category.card-games",
		"NSHighResolutionCapable": True,
	}
	with open(app / "Contents" / "Info.plist", "wb") as vFile:
		plistlib.dump(vInfo, vFile)
	# SDL's library was signed with the program; the app's seal covers the rest.
	run("codesign", "-s", "-", "-f", app)


def build_desktop(target=None):
	# windowed: no console window on Windows (the program prints nothing there then).
	vManifest, vPackage = program("desktop")
	vArgs = ["cargo", "build", "-q", "--manifest-path", vManifest, "--profile", PROFILE, "-p", vPackage,
		"--features", "windowed"]
	if target:
		rust_target(target)
		vArgs += ["--target", target]
	run(*vArgs, cwd=ROOT / "table")


def desktop_native(out):
	build_desktop()
	vRelease = GUI_TARGET / PROFILE
	vProgram = out / f"AxTable{EXE}"
	replace_file(vRelease / f"AxTable{EXE}", vProgram)
	if (vRelease / "SDL3.dll").is_file():
		shutil.copy2(vRelease / "SDL3.dll", out)
	# Linux: SDL's shared library next to the program (its versioned names, links followed),
	# found through an rpath to the program's folder (patchelf, when installed).
	vLinux = sorted(vRelease.glob("libSDL3.so*"))
	if vLinux:
		for vLib in vLinux:
			shutil.copy(vLib.resolve(), out / vLib.name)
		if shutil.which("patchelf"):
			run("patchelf", "--set-rpath", "$ORIGIN", vProgram)
		else:
			print("patchelf not found: run with LD_LIBRARY_PATH=. or install patchelf", file=sys.stderr)
	# macOS: SDL's library next to the program, found through an rpath to the program's folder
	# (the edit invalidates the ad hoc signature, so the program is signed again).
	if (vRelease / "libSDL3.0.dylib").is_file():
		shutil.copy2(vRelease / "libSDL3.0.dylib", out)
		run("install_name_tool", "-add_rpath", "@executable_path", vProgram, check=False, capture=True)
		run("codesign", "-s", "-", "-f", vProgram, capture=True)


def desktop_universal(out):
	"""Needs rustup target add aarch64-apple-darwin x86_64-apple-darwin, CMake and Ninja (SDL is
	built from source for each architecture) and Xcode's command line tools (lipo, codesign);
	the first build takes about 10 minutes per architecture."""
	# Old enough for most Macs still in use; SDL and Skia build for it.
	os.environ.setdefault("MACOSX_DEPLOYMENT_TARGET", "11.0")
	vTargets = ["aarch64-apple-darwin", "x86_64-apple-darwin"]
	for vTarget in vTargets:
		print(f"== graphical client, {vTarget}")
		build_desktop(vTarget)
	for vName in ("AxTable", "libSDL3.0.dylib"):
		run("lipo", "-create", "-output", out / vName, *[GUI_TARGET / t / PROFILE / vName for t in vTargets])
	# SDL's library is found next to the program (an rpath to its folder); the edit invalidates
	# the ad hoc signature, so both are signed again.
	run("install_name_tool", "-add_rpath", "@executable_path", out / "AxTable", check=False, capture=True)
	run("codesign", "-s", "-", "-f", out / "libSDL3.0.dylib", out / "AxTable")
	run("lipo", "-info", out / "AxTable", out / "libSDL3.0.dylib")


# ==================
# MARK: Web
# ==================

def find_wasi_sdk():
	vClang = f"clang{EXE}"
	vPath = os.environ.get("WASI_SDK_PATH")
	if not vPath:
		vCandidates = ["/opt/wasi-sdk", *sorted(glob.glob(os.path.expanduser("~/.local/share/wasi-sdk-33*")))]
		vPath = next((c for c in vCandidates if (Path(c) / "bin" / vClang).is_file()), None)
	if not vPath or not (Path(vPath) / "bin" / vClang).is_file():
		fail("WASI SDK 33 not found: set WASI_SDK_PATH")
	return Path(vPath)


def shrink_wasm(module):
	"""Binaryen's wasm-opt over the module, for size, when it is installed (`ax.py setup
	--web` names it); without it the module is only larger."""
	if not shutil.which("wasm-opt"):
		print("wasm-opt not found: the module is not shrunk (install binaryen)", file=sys.stderr)
		return
	vBefore = module.stat().st_size
	vSmall = module.with_suffix(".opt.wasm")
	# The features the module uses, by name: what Rust's target has, what the build turns on
	# (simd128) and what Skia is built with (exceptions, tail calls). Never --all-features:
	# wasm-opt then writes encodings no browser reads yet.
	vFeatures = ["simd", "bulk-memory", "bulk-memory-opt", "nontrapping-float-to-int", "sign-ext",
		"mutable-globals", "reference-types", "multivalue", "exception-handling", "tail-call"]
	run("wasm-opt", "-Oz", *[f"--enable-{f}" for f in vFeatures], module, "-o", vSmall)
	os.replace(vSmall, module)
	print(f"wasm-opt: {vBefore:,} -> {module.stat().st_size:,} bytes")


def wasm_bindgen_wanted():
	"""The version of the wasm-bindgen crate in the shell's lock file, which the web program
	starts from (the CLI must match it)."""
	vLock = ROOT / "table" / "Cargo.lock"
	vMatch = re.search(r'^name = "wasm-bindgen"\nversion = "(.*)"', vLock.read_text(), re.M)
	if not vMatch:
		fail(f"no wasm-bindgen crate in {vLock}")
	return vMatch.group(1)


def web_tools_missing():
	"""Why the browser's program cannot be compiled here (None: it can)."""
	vClang = f"clang{EXE}"
	vPath = os.environ.get("WASI_SDK_PATH")
	vCandidates = [vPath] if vPath else ["/opt/wasi-sdk", *sorted(glob.glob(os.path.expanduser("~/.local/share/wasi-sdk-33*")))]
	if not any((Path(c) / "bin" / vClang).is_file() for c in vCandidates):
		return "no WASI SDK (ax.py setup --web)"
	if not shutil.which("ninja"):
		return "no ninja (ax.py setup --web)"
	vTargets = run("rustup", "target", "list", "--installed", check=False, capture=True)
	if vTargets.returncode != 0 or "wasm32-unknown-unknown" not in vTargets.stdout.split():
		return "no Rust target wasm32-unknown-unknown (ax.py setup --web)"
	return None


def web_env():
	"""What cargo needs around it to compile the browser's program (Skia from source with
	the WASI SDK)."""
	vWasi = find_wasi_sdk()
	vEnv = {"WASI_SDK_PATH": str(vWasi)}
	if WINDOWS:
		# bindgen must use the SDK's own libclang, told where its built-in headers are (it can't
		# find them itself there), and no gcc include paths from the environment.
		for vName in ("C_INCLUDE_PATH", "CPLUS_INCLUDE_PATH", "CPATH"):
			os.environ.pop(vName, None)
		vEnv["LIBCLANG_PATH"] = str(vWasi / "bin")
		vResource = newest(str(vWasi / "lib" / "clang" / "*"))
		if vResource:
			vEnv["BINDGEN_EXTRA_CLANG_ARGS"] = f"-resource-dir={vResource.as_posix()}"
	if not shutil.which("ninja"):
		fail("ninja not found (brew install ninja; scoop install ninja on Windows)")
	# WebAssembly SIMD for Skia's raster pipeline, the bindings and the Rust code: frames draw
	# about four times faster (every current browser has it). Only here: on the desktop,
	# SKIA_GN_ARGS would turn off the prebuilt Skia.
	# AX_SKIA_SMALL=1, a trial: Skia compiled for size (-Oz, declared in its gn/skia.gni).
	# It also drops the fast (lowp) stages of the CPU drawing a browser without a GPU falls
	# back to, and distance-field text: measure the module and a frame before it stays.
	vSkia = 'extra_cflags_c=["-msimd128"] extra_cflags_cc=["-msimd128"]'
	if os.environ.get("AX_SKIA_SMALL") == "1":
		vSkia += " skia_enable_optimize_size=true"
	vEnv.update({
		"SKIA_GN_ARGS": vSkia,
		"CFLAGS_wasm32_unknown_unknown": "-msimd128",
		"CXXFLAGS_wasm32_unknown_unknown": "-msimd128",
		"CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS": "-C target-feature=+simd128",
	})
	return vEnv


def check():
	"""Compiles what ships, without building it: the desktop program with every game found
	(no test links it), then the browser's when its tools are here. In the profile of a build
	that leaves the machine, so what `desktop` and `web` compiled for it is not made again."""
	vManifest, vPackage = program("desktop")
	compiles("the desktop program", "cargo", "check", "-q", "--manifest-path", vManifest, "--profile", PROFILE,
		"-p", vPackage, "--features", "windowed", cwd=ROOT / "table")
	vMissing = web_tools_missing()
	if vMissing:
		print(f"the browser's program is not checked: {vMissing}")
		return
	vEnv = web_env()
	vManifest, vPackage = program("web")
	compiles("the browser's program", "cargo", "check", "-q", "--manifest-path", vManifest, "--profile", PROFILE,
		"--target", "wasm32-unknown-unknown", "-p", vPackage, cwd=ROOT / "table", env=vEnv)


def compiles(what, *command, cwd, env=None):
	"""Runs a cargo check of `what`; an error or a warning fails (code only a test uses is
	one in the program)."""
	vResult = run(*command, cwd=cwd, env=env, check=False, capture=True)
	vSaid = vResult.stdout + vResult.stderr
	if vResult.returncode != 0 or "warning:" in vSaid:
		print(vSaid)
		fail(f"{what} does not compile clean")
	print(f"{what} compiles")


def web(serve, port, hosted=False):
	"""The client for the browser in target/web (WebAssembly, Skia compiled from source with the
	WASI SDK, GPU drawing on WebGPU or WebGL2). Needs (python3 ax.py setup --web installs them): the
	Rust target wasm32-unknown-unknown, the WASI SDK 33 (WASI_SDK_PATH, else /opt/wasi-sdk or
	~/.local/share/wasi-sdk-33*), ninja, and wasm-bindgen-cli at the version of the wasm-bindgen
	crate in the program's lock file. The first build compiles Skia (about 75 seconds on 14 cores). Packs
	are loaded by the page at runtime: each game's packs are zipped into target/web, and its
	art pack linked there if it exists. --serve: http://127.0.0.1:PORT (Ctrl-C stops).
	`hosted`: the page for a public site, in target/web-release (release_web)."""
	vOut = ROOT / "target" / ("web-release" if hosted else "web")
	vWanted = wasm_bindgen_wanted()
	vHave = run("wasm-bindgen", "--version", check=False, capture=True) if shutil.which("wasm-bindgen") else None
	vHave = vHave.stdout.split()[1] if vHave and vHave.returncode == 0 else "none"
	if vHave != vWanted:
		fail(f"wasm-bindgen-cli {vWanted} needed (found: {vHave}):\n"
			f"  cargo install wasm-bindgen-cli --version {vWanted} --locked")
	vEnv = web_env()
	rust_target("wasm32-unknown-unknown")
	# A public page holds one game.
	vHosted = hosted_game() if hosted else None
	vManifest, vPackage = program("web", only=vHosted)
	run("cargo", "build", "--manifest-path", vManifest, "--profile", PROFILE, "--target", "wasm32-unknown-unknown",
		"-p", vPackage, cwd=ROOT / "table", env=vEnv)
	vOut.mkdir(parents=True, exist_ok=True)
	# No names of functions in the module (megabytes a player would download for nothing).
	run("wasm-bindgen", "--target", "web", "--no-typescript", "--remove-name-section",
		"--remove-producers-section", "--out-dir", vOut / "pkg",
		"--out-name", "axtable", GUI_TARGET / "wasm32-unknown-unknown" / PROFILE / "arbiter_x_table_web.wasm")
	shrink_wasm(vOut / "pkg" / "axtable_bg.wasm")
	for vFile in ("table/web/page/index.html", "table/web/page/main.js", "table/web/page/bot.js", "table/web/page/sw.js",
			"table/web/page/manifest.webmanifest", "table/assets/icon/icon.png", "table/assets/icon/icon-192.png"):
		shutil.copy2(ROOT / vFile, vOut)
	vGames = held("web", vHosted)
	zip_packs(vOut, vGames, whole=True)
	mark_page(vOut, vGames, hosted)
	if hosted:
		# Never the art pack: the addresses of the card images, the backs and the icons.
		replace_file(vHosted.ART_LINKS, vOut / vHosted.ART)
	else:
		copy_art(vOut, vGames, link=True)
	listing(vOut, vOut / "pkg")
	if serve:
		print(f"serving {vOut} on http://127.0.0.1:{port} (local only)")
		try:
			run(sys.executable, "-m", "http.server", "--bind", "127.0.0.1", "--directory", vOut, port)
		except KeyboardInterrupt:
			pass


def export_web(folder, build):
	"""The browser build in a self-contained folder: the page, the module, each game's packs, the
	art pack (copied, not linked) and serve.py (Python 3, any platform: serves the folder on
	127.0.0.1, relays its games on the local network and opens it; browsers can't run it from
	file://). --no-build copies the last build in target/web."""
	vOut = Path(folder).expanduser().resolve()
	vBuilt = ROOT / "target" / "web"
	if build:
		web(False, 0)
	if not (vBuilt / "index.html").is_file():
		fail("no build in target/web: run without --no-build")
	# Links followed: the art pack in target/web is a link to target/art.
	shutil.copytree(vBuilt, vOut, dirs_exist_ok=True)
	shutil.copy2(ROOT / "table" / "web" / "page" / "serve.py", vOut / "serve.py")
	# serve.py replaced serve.command (2026-12-14).
	remove(vOut / "serve.command")
	print(f"{folder_size(vOut) / 1e6:.1f} MB in {vOut}")
	listing(vOut)


# What a server can send already compressed (table/web/DEPLOY.md, section 2), by its path in
# the release folder.
PRECOMPRESSED = ("pkg/axtable_bg.wasm", "pkg/axtable.js", "main.js", *game_files())


def brotli_bytes(path):
	"""A file's bytes as brotli at its best (quality 11, a 16 MB window), or None without a
	tool: the `brotli` Python module when it loads, else a `brotli` program on the PATH."""
	try:
		import brotli
		return brotli.compress(path.read_bytes(), quality=11, lgwin=24)
	except ImportError:
		pass
	vTool = shutil.which("brotli")
	if not vTool:
		return None
	vResult = subprocess.run([vTool, "-q", "11", "-w", "24", "-c", str(path)], capture_output=True)
	return vResult.stdout if vResult.returncode == 0 and vResult.stdout else None


def precompress(folder):
	"""Writes NAME.br beside each file of PRECOMPRESSED, for a server that sends it as it is
	instead of compressing on every request. A copy of an older build is removed first, so a
	stale one is never served; one that saves nothing (a pack is a zip already) is not kept."""
	remove(*(folder / (n + ".br") for n in PRECOMPRESSED))
	for vName in PRECOMPRESSED:
		vFile = folder / vName
		vSmall = folder / (vName + ".br")
		if not vFile.is_file():
			continue
		vBytes = brotli_bytes(vFile)
		if vBytes is None:
			print("no brotli tool (pip install brotli, or a brotli program on the PATH): no .br files, the server compresses")
			return
		vSize = vFile.stat().st_size
		if len(vBytes) < vSize * 0.95:
			vSmall.write_bytes(vBytes)
			print(f"brotli: {vName} {vSize:,} -> {len(vBytes):,} bytes")


def release_web(folder, art=False):
	"""The browser build for a public site, in a folder to put on a server as it is: the page,
	the module (the one game that can be hosted), its packs and, as its art pack, the pack of
	image addresses (written again here): no card image, the card
	backs and the icons. No games on the local network (no relay: serve.py is not in it);
	Online games go to the common server. What the server must do: table/web/DEPLOY.md.
	`art`: the card images too, as files under art/ (from the art pack built): the page then takes them from its own server and never asks
	another host. Only when the site's owner chose to host the art."""
	vOut = Path(folder).expanduser().resolve()
	vGame = hosted_game()
	vGame.art_links(run)
	if not vGame.ART_LINKS.is_file():
		fail(f"{vGame.NAME}: no pack of image addresses was written")
	web(False, 0, hosted=True)
	vBuilt = ROOT / "target" / "web-release"
	if vOut.exists():
		for vOld in ("pkg", "art", "index.html", "main.js", "bot.js", "sw.js", "manifest.webmanifest", "icon.png", "icon-192.png", *game_files(), "serve.py"):
			remove(vOut / vOld)
	shutil.copytree(vBuilt, vOut, dirs_exist_ok=True)
	vArt = (vOut / vGame.ART).stat().st_size
	if vArt > 2_000_000:
		fail(f"{vOut / vGame.ART} is {vArt / 1e6:.1f} MB: not the pack of addresses")
	if art:
		if not vGame.ART_BUILT.is_file():
			fail(f"{vGame.NAME}: no art pack built")
		vGame.art_static(run, vOut / "art")
		# What the page shows at once comes with the pack: the wall, the table's painting.
		vGame.art_embedded(run, vOut / vGame.ART)
	precompress(vOut)
	print(f"{folder_size(vOut) / 1e6:.1f} MB in {vOut}" + (" (with the card images, under art/)" if art else " (no card image)"))
	listing(vOut, vOut / "pkg")


# ==================
# MARK: Android
# ==================

def android_home():
	vHome = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
	if not vHome:
		vCandidates = [Path(os.environ.get("LOCALAPPDATA", "~")) / "Android" / "Sdk",
			Path("~/Library/Android/sdk"), Path("~/Android/Sdk")]
		vHome = next((str(c.expanduser()) for c in vCandidates if c.expanduser().is_dir()), None)
	return Path(vHome) if vHome else None


def apk(install):
	"""The client as an Android APK, target/apk/AxTable.apk (arm64-v8a, signed with the debug
	key). Needs (docs/table/PLATFORMS.md section 5; python3 ax.py setup --android installs them):
	the Android SDK (ANDROID_HOME) with build-tools, the platform tools/setup.py names (ANDROID_PLATFORM) and an NDK
	(ANDROID_NDK_HOME, else the newest in the SDK); a JDK (javac, keytool), CMake and Ninja;
	rustup target add aarch64-linux-android and cargo install cargo-ndk. No Gradle: javac, d8,
	aapt2, zipalign and apksigner from the SDK do it all."""
	# ============
	#  Tools
	vSdk = android_home()
	if not vSdk or not vSdk.is_dir():
		fail("no Android SDK: set ANDROID_HOME")
	vNdk = os.environ.get("ANDROID_NDK_HOME")
	vNdk = Path(vNdk) if vNdk else newest(str(vSdk / "ndk" / "*"))
	if not vNdk or not vNdk.is_dir():
		fail(f'no NDK: sdkmanager "ndk;{SETUP.NDK_VERSION}"')
	vBuildTools = newest(str(vSdk / "build-tools" / "*"))
	vPlatform = vSdk / "platforms" / SETUP.ANDROID_PLATFORM
	if not vPlatform.is_dir():
		vPlatform = newest(str(vSdk / "platforms" / "android-*"))
	vAndroidJar = vPlatform / "android.jar"
	vMinSdk, vTargetSdk = 24, ANDROID_API
	print(f"SDK {vSdk}\nNDK {vNdk}\nbuild-tools {vBuildTools}, platform {vPlatform}")

	vOut = ROOT / "target" / "apk"
	vWork = vOut / "work"
	remove(vWork)
	vLib = vWork / "lib" / "arm64-v8a"
	for vDir in (vLib, vWork / "classes", vWork / "assets", vWork / "res" / "mipmap-xxxhdpi"):
		vDir.mkdir(parents=True)

	# ============
	#  Native: the client (libmain.so) and SDL (libSDL3.so)
	# SDL builds from source with CMake: the NDK's toolchain file and Ninja (CMake would pick
	# Visual Studio on Windows). Its own target folder, as the client's desktop build has.
	vTargetDir = ROOT / "target" / "gui-android"
	vEnv = {
		"ANDROID_HOME": str(vSdk),
		"ANDROID_NDK_HOME": str(vNdk),
		"CMAKE_TOOLCHAIN_FILE": str(vNdk / "build" / "cmake" / "android.toolchain.cmake"),
		"CMAKE_GENERATOR": "Ninja",
		"ANDROID_PLATFORM": f"android-{vMinSdk}",
		"ANDROID_ABI": "arm64-v8a",
		"CARGO_TARGET_DIR": str(vTargetDir),
		# The build version, for the program and the APK's version name.
		"AX_BUILD": build_version(),
	}
	# The Android program, shipped build.
	rust_target("aarch64-linux-android")
	vManifest, vPackage = program("android")
	run("cargo", "ndk", "-t", "arm64-v8a", "-P", vMinSdk, "build", "--manifest-path", vManifest,
		"--profile", PROFILE, "-p", vPackage, cwd=ROOT / "table", env=vEnv)
	vNative = vTargetDir / "aarch64-linux-android" / PROFILE
	shutil.copy2(vNative / "libmain.so", vLib)
	if not (vNative / "libSDL3.so").is_file():
		fail(f"libSDL3.so not found in {vNative}")
	shutil.copy2(vNative / "libSDL3.so", vLib)
	# Skia is C++: ship the NDK's shared C++ runtime when a library asks for it.
	vPrebuilt = vNdk / "toolchains" / "llvm" / "prebuilt"
	vReadelf = next(vPrebuilt.glob(f"*/bin/llvm-readelf{EXE}"), None)
	if not vReadelf:
		fail(f"no llvm-readelf{EXE} in {vPrebuilt}: is {vNdk} a complete NDK?")
	vNeeds = output(vReadelf, "-d", *sorted(vLib.glob("*.so")))
	if "libc++_shared.so" in vNeeds:
		vCxx = next(vPrebuilt.glob("*/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so"), None)
		if not vCxx:
			fail(f"the native libraries need libc++_shared.so, not found in {vPrebuilt}")
		shutil.copy2(vCxx, vLib)
	listing(vLib)

	# ============
	#  Java: SDL's activity, from the SDL sources the sdl3-sys crate built
	vMeta = json.loads(output("cargo", "metadata", "--manifest-path", vManifest, "--format-version", "1",
		cwd=ROOT / "table"))
	vSdlSrc = next((Path(p["manifest_path"]).parent for p in vMeta["packages"] if p["name"] == "sdl3-src"), None)
	if not vSdlSrc:
		fail(f"no sdl3-src crate in the dependencies of {vManifest} (cargo metadata): SDL's Java sources come from it")
	vJavaDir = vSdlSrc / "SDL" / "android-project" / "app" / "src" / "main" / "java"
	if not vJavaDir.is_dir():
		fail(f"SDL's Java sources not found in {vSdlSrc}")
	vJavaFiles = vWork / "java-files.txt"
	vSources = [*vJavaDir.rglob("*.java"), *(ROOT / "table" / "android" / "java").rglob("*.java")]
	with open(vJavaFiles, "w", newline="\n") as vFile:  # write_text(newline=) needs 3.10
		vFile.write("\n".join(p.as_posix() for p in vSources) + "\n")
	vJavac = run("javac", "-nowarn", "-Xlint:none", "--release", "11", "-classpath", vAndroidJar,
		"-d", vWork / "classes", f"@{vJavaFiles}", capture=True)
	for vLine in (vJavac.stdout + vJavac.stderr).splitlines():
		if not vLine.startswith("Note:"):
			print(vLine)
	vClasses = sorted((vWork / "classes").rglob("*.class"))
	run(vBuildTools / f"d8{BAT}", "--release", "--min-api", vMinSdk, "--lib", vAndroidJar,
		"--output", vWork, *vClasses)

	# ============
	#  Assets: the packs (copied into the app's storage on first start) and the icon
	vGames = held("android")
	zip_packs(vWork / "assets", vGames)
	copy_art(vWork / "assets", vGames)
	shutil.copy2(ROOT / "table" / "assets" / "icon" / "icon.png", vWork / "res" / "mipmap-xxxhdpi" / "ic_launcher.png")
	# The window theme (the table's color before the first frame).
	shutil.copytree(ROOT / "table" / "android" / "res", vWork / "res", dirs_exist_ok=True)
	# The files the games add stay out of a backup: one line each in the two rule files.
	vKept = backup_lines(game_files(), [n for g in GAMES for n in getattr(g, "BACKUP_SKIP", ())])
	for vRules in ("backup_rules.xml", "data_extraction_rules.xml"):
		vFile = vWork / "res" / "xml" / vRules
		vText = vFile.read_text(encoding="utf-8")
		if "<!-- packs -->" not in vText:
			fail(f"{vRules} has no <!-- packs --> to write on")
		with open(vFile, "w", encoding="utf-8", newline="\n") as vWritten:
			vWritten.write(vText.replace("<!-- packs -->", vKept))

	# ============
	#  Package, align, sign
	# Android takes an update only when this number grew: kept in a file and raised by hand
	# for each APK given away, not counted from the history.
	vVersionCode = (ROOT / "table" / "android" / "VERSION_CODE").read_text().strip()
	if not vVersionCode.isdigit() or int(vVersionCode) < 1:
		fail("table/android/VERSION_CODE must hold a whole number, 1 or more")
	vAapt = vBuildTools / f"aapt2{EXE}"
	run(vAapt, "compile", "--dir", vWork / "res", "-o", vWork / "res.zip")
	run(vAapt, "link", "-o", vWork / "unsigned.apk", "-I", vAndroidJar,
		"--manifest", ROOT / "table" / "android" / "AndroidManifest.xml", "-A", vWork / "assets",
		"--min-sdk-version", vMinSdk, "--target-sdk-version", vTargetSdk,
		"--version-code", vVersionCode, "--version-name", vEnv["AX_BUILD"], vWork / "res.zip")
	# The dex and the libraries go in beside what aapt2 wrote (the packs are already compressed).
	with zipfile.ZipFile(vWork / "unsigned.apk", "a", zipfile.ZIP_DEFLATED) as vApk:
		vApk.write(vWork / "classes.dex", "classes.dex")
		for vFile in sorted((vWork / "lib").rglob("*")):
			if vFile.is_file():
				vApk.write(vFile, "lib/" + vFile.relative_to(vWork / "lib").as_posix())
	run(vBuildTools / f"zipalign{EXE}", "-f", "-P", "16", "4", vWork / "unsigned.apk", vWork / "aligned.apk")
	# The debug key: Android Studio's when there is one, else one made here once.
	vKeystore = Path("~/.android/debug.keystore").expanduser()
	if not vKeystore.is_file():
		vKeystore = vOut / "debug.keystore"
		if not vKeystore.is_file():
			run("keytool", "-genkeypair", "-keystore", vKeystore, "-storepass", "android",
				"-keypass", "android", "-alias", "androiddebugkey", "-keyalg", "RSA", "-keysize", "2048",
				"-validity", "10000", "-dname", "CN=Android Debug,O=Android,C=US")
	vApkFile = vOut / "AxTable.apk"
	run(vBuildTools / f"apksigner{BAT}", "sign", "--ks", vKeystore, "--ks-pass", "pass:android",
		"--key-pass", "pass:android", "--out", vApkFile, vWork / "aligned.apk")
	listing(vApkFile)
	if install:
		install_apk(vApkFile)


def install_apk(apk_file):
	"""Installs an APK and starts it, only on the phone named by AX_PHONE (an adb serial)
	or, unset, on the only device connected: never whatever else happens to be plugged in."""
	apk_file = Path(apk_file)
	if not apk_file.is_file():
		fail(f"no APK at {apk_file}")
	vSdk = android_home()
	vAdb = vSdk / "platform-tools" / f"adb{EXE}" if vSdk else None
	vAdb = str(vAdb) if vAdb and vAdb.is_file() else "adb"
	vLines = output(vAdb, "devices").splitlines()[1:]
	vDevices = [l.split()[0] for l in vLines if len(l.split()) >= 2 and l.split()[1] == "device"]
	vPhone = os.environ.get("AX_PHONE")
	if vPhone:
		if vPhone not in vDevices:
			fail(f"phone {vPhone} is not connected (adb sees: {' '.join(vDevices)}); not installed")
	elif len(vDevices) != 1:
		fail(f"not one device connected (adb sees: {' '.join(vDevices)}); set AX_PHONE")
	else:
		vPhone = vDevices[0]
	print(f"installing on {vPhone}")
	vEnv = {"ANDROID_SERIAL": vPhone}
	run(vAdb, "install", "-r", apk_file, env=vEnv)
	run(vAdb, "shell", "monkey", "-p", "org.arbiterx.axtable", "-c", "android.intent.category.LAUNCHER", "1",
		env=vEnv, capture=True)
	print("installed and started (logs: adb logcat -s SDL)")


# ==================
# MARK: iOS
# ==================

IOS_ICONS = [("AppIcon60x60@2x", 120), ("AppIcon60x60@3x", 180), ("AppIcon76x76@2x~ipad", 152),
	("AppIcon83.5x83.5@2x~ipad", 167)]


def find_profile(bundle, identity):
	"""The newest development profile (get-task-allow, a device list) for this id or every id,
	not expired, naming the certificate when a SHA-1 was given; this id's own first."""
	vBest = None
	for vFolder in ("~/Library/Developer/Xcode/UserData/Provisioning Profiles",
		"~/Library/MobileDevice/Provisioning Profiles"):
		for vPath in glob.glob(os.path.expanduser(vFolder) + "/*.mobileprovision"):
			vRaw = subprocess.run(["security", "cms", "-D", "-i", vPath], capture_output=True).stdout
			try:
				vProfile = plistlib.loads(vRaw)
			except Exception:
				continue
			vRights = vProfile.get("Entitlements", {})
			vApp = vRights.get("application-identifier", "").split(".", 1)[-1]
			if not vRights.get("get-task-allow") or "ProvisionedDevices" not in vProfile:
				continue
			if vApp not in (bundle, "*"):
				continue
			if vProfile["ExpirationDate"] < datetime.datetime.now():
				continue
			vCertificates = [hashlib.sha1(der).hexdigest().upper() for der in vProfile.get("DeveloperCertificates", [])]
			if len(identity) == 40 and identity.upper() not in vCertificates:
				continue
			vRank = (vApp == bundle, vProfile["CreationDate"])
			if vBest is None or vRank > vBest[0]:
				vBest = (vRank, vPath)
	return vBest[1] if vBest else None


def ios(install):
	"""The client as an iOS app for an iPad or iPhone, target/ios/AxTable.app (arm64, SDL inside
	the program, signed for development). Needs (docs/table/PLATFORMS.md section 6): Xcode,
	rustup target add aarch64-apple-ios, CMake and Ninja, an "Apple Development" certificate in
	the keychain and a provisioning profile naming it, the device and the app's id. No Xcode
	project: cargo builds the program, this makes the bundle and signs it.
	IOS_BUNDLE_ID (default com.bitsycore.axtable), IOS_IDENTITY (the certificate's name or
	SHA-1; default the first valid Apple Development), IOS_PROFILE (the .mobileprovision file;
	default the newest that fits), IOS_DEVICE (for --install; default the first connected)."""
	if not MACOS:
		fail("macOS only")
	vBundle = os.environ.get("IOS_BUNDLE_ID", "com.bitsycore.axtable")
	# Skia needs iOS 14.
	vMinOs = os.environ.setdefault("IPHONEOS_DEPLOYMENT_TARGET", "14.0")
	vTarget = "aarch64-apple-ios"
	vOut = ROOT / "target" / "ios"
	vApp = vOut / "AxTable.app"

	# ============
	#  The program
	rust_target(vTarget)
	vManifest, vPackage = program("ios")
	run("cargo", "build", "--manifest-path", vManifest, "--profile", PROFILE, "-p", vPackage, "--target", vTarget,
		cwd=ROOT / "table")
	remove(vApp)
	vApp.mkdir(parents=True)
	shutil.copy2(GUI_TARGET / vTarget / PROFILE / "arbiter-x-table-ios", vApp / "AxTable")

	# ============
	#  The packs (read from the bundle) and the icons
	vGames = held("ios")
	zip_packs(vApp, vGames)
	copy_art(vApp, vGames)
	# Loose icon files named by Info.plist (no asset catalog): iPhone 60 pt, iPad 76 and 83.5 pt.
	for vName, vSize in IOS_ICONS:
		run("sips", "-z", vSize, vSize, ROOT / "table" / "assets" / "icon" / "icon.png",
			"--out", vApp / f"{vName}.png", capture=True)

	# ============
	#  Info.plist
	vInfo = {
		"CFBundleDevelopmentRegion": "en",
		"CFBundleExecutable": "AxTable",
		"CFBundleIdentifier": vBundle,
		"CFBundleInfoDictionaryVersion": "6.0",
		"CFBundleName": "AxTable",
		"CFBundleDisplayName": "AxTable",
		"CFBundlePackageType": "APPL",
		"CFBundleShortVersionString": client_version(),
		"AxTableBuild": build_version(),
		"CFBundleVersion": output("git", "rev-list", "--count", "HEAD"),
		"CFBundleSupportedPlatforms": ["iPhoneOS"],
		"DTPlatformName": "iphoneos",
		"MinimumOSVersion": vMinOs,
		"LSRequiresIPhoneOS": True,
		"UIDeviceFamily": [1, 2],
		"UIRequiredDeviceCapabilities": ["arm64"],
		# The whole screen at its own resolution (no storyboard).
		"UILaunchScreen": {},
		"UIRequiresFullScreen": True,
		"UIApplicationSupportsIndirectInputEvents": True,
		# A phone stays upright (as on Android); a tablet turns every way.
		"UISupportedInterfaceOrientations": ["UIInterfaceOrientationPortrait"],
		"UISupportedInterfaceOrientations~ipad": [
			"UIInterfaceOrientationPortrait",
			"UIInterfaceOrientationPortraitUpsideDown",
			"UIInterfaceOrientationLandscapeLeft",
			"UIInterfaceOrientationLandscapeRight",
		],
		# The player's decks, settings and games (Documents) show in the Files app.
		"UIFileSharingEnabled": True,
		"LSSupportsOpeningDocumentsInPlace": True,
		"CFBundleIcons": {"CFBundlePrimaryIcon": {"CFBundleIconFiles": ["AppIcon60x60"]}},
		"CFBundleIcons~ipad": {"CFBundlePrimaryIcon": {
			"CFBundleIconFiles": ["AppIcon60x60", "AppIcon76x76", "AppIcon83.5x83.5"]}},
	}
	with open(vApp / "Info.plist", "wb") as vFile:
		plistlib.dump(vInfo, vFile, fmt=plistlib.FMT_BINARY)

	# ============
	#  Signing: a valid development certificate and a profile that names it and the app's id
	vIdentity = os.environ.get("IOS_IDENTITY")
	if not vIdentity:
		vFound = re.findall(r'^\s*\d+\) ([0-9A-F]{40}) "Apple Development',
			output("security", "find-identity", "-v", "-p", "codesigning"), re.M)
		vIdentity = vFound[0] if vFound else None
	if not vIdentity:
		fail(f"built {vApp}, not signed: no valid Apple Development certificate in the keychain\n"
			"(Xcode, Settings, Accounts, Manage Certificates, +; then run this again)")
	vProfile = os.environ.get("IOS_PROFILE") or find_profile(vBundle, vIdentity)
	if not vProfile:
		fail(f"built {vApp}, not signed: no provisioning profile names the certificate and {vBundle}\n"
			"(a team profile made by Xcode after the certificate; IOS_PROFILE picks a file)")
	print(f"signing with {vIdentity}, profile {Path(vProfile).name}")
	shutil.copy2(vProfile, vApp / "embedded.mobileprovision")
	# The profile's entitlements, its wildcard id replaced by the app's.
	vDecoded = plistlib.loads(subprocess.run(["security", "cms", "-D", "-i", vProfile], capture_output=True).stdout)
	vRights = vDecoded["Entitlements"]
	vRights["application-identifier"] = f"{vDecoded['TeamIdentifier'][0]}.{vBundle}"
	vEntitlements = vOut / "entitlements.plist"
	with open(vEntitlements, "wb") as vFile:
		plistlib.dump(vRights, vFile)
	run("codesign", "-f", "-s", vIdentity, "--entitlements", vEntitlements, "--generate-entitlement-der", vApp)
	print(f"{folder_size(vApp) / 1e6:.1f} MB in {vApp}")

	if install:
		vDevice = os.environ.get("IOS_DEVICE")
		if not vDevice:
			vList = run("xcrun", "devicectl", "list", "devices", check=False, capture=True).stdout
			for vLine in vList.splitlines():
				vMatch = re.search(r"\b([0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F-]+)\b", vLine)
				if vMatch and ("available (paired)" in vLine or "connected" in vLine):
					vDevice = vMatch.group(1)
					break
		if not vDevice:
			fail("no connected device (xcrun devicectl list devices)")
		run("xcrun", "devicectl", "device", "install", "app", "--device", vDevice, vApp)
		run("xcrun", "devicectl", "device", "process", "launch", "--device", vDevice, "--terminate-existing", vBundle)
		print(f"installed and started (logs: xcrun devicectl device process launch --console --device {vDevice} {vBundle})")


# ==================
# MARK: Ship
# ==================

def desktop_named(folder, universal):
	"""`desktop` in a folder named with the build version, inside `folder`:
	AxTable-0.6.0+9-main-362728af-windows (-macos, -linux; -dirty before the system when tracked
	files are changed). The build before it (an older version's folder of this system, or the
	plain `desktop` folder of before 2026-12-20) is renamed and built over, so its art pack is
	not copied again; if it cannot be (the game is running from it), it stays and a new folder
	is made."""
	vRoot = Path(folder).expanduser().resolve()
	vSystem = "macos" if MACOS else "windows" if WINDOWS else "linux"
	vVersion = build_version()
	os.environ["AX_BUILD"] = vVersion
	vOut = vRoot / f"AxTable-{vVersion}-{vSystem}"
	vRoot.mkdir(parents=True, exist_ok=True)
	vOlder = sorted(
		(p for p in vRoot.iterdir() if p.is_dir() and p != vOut
			and (p.name == "desktop" or re.match(rf"^AxTable-\d.*-{vSystem}$", p.name))),
		key=lambda p: p.stat().st_mtime)
	for vOld in reversed(vOlder):
		try:
			if vOut.exists():
				trash(vOld)
				print(f"older build removed: {vOld}")
			else:
				os.replace(vOld, vOut)
		except OSError as vError:
			print(f"warning: {vOld} stays ({vError})", file=sys.stderr)
	desktop(vOut, universal)


# Only what `ship` makes: a version's folder or file (AxTable-X.Y.Z-macos, -web, -ios.app, or
# AxTable-X.Y.Z.apk); a suffix after it ("-web.zip", ".apk-a") is the user's copy.
SHIPPED = re.compile(r"^AxTable-\d.*\.\d.*\.\d.*(-macos|-web|-ios\.app|\.apk)$")


def trash(path):
	vTrash = Path("~/.Trash").expanduser()
	if vTrash.is_dir():
		shutil.move(str(path), vTrash / f"{path.name}.{int(time.time())}")
	else:
		remove(path)


def ship(folder, install):
	"""Every local release in one folder, named with the build version: AxTable-X.Y.Z-macos/
	(universal programs), AxTable-X.Y.Z-web/ (with serve.py), AxTable-X.Y.Z.apk and
	AxTable-X.Y.Z-ios.app (skipped, with a warning, if it fails). Older builds then go to the
	Trash, so only the current version stays (the player's files are in the system's folder for
	the user's app data, not in a build). --install
	puts the APK on the phone (AX_PHONE, or the only one connected; the builds are kept even
	if it is not there). macOS only (the universal build)."""
	if not MACOS:
		fail("macOS only (the universal build); elsewhere: ax.py table desktop")
	vOut = Path(folder).expanduser().resolve()
	# The build version, given to every build so the programs show the same one as the names.
	vVersion = build_version()
	os.environ["AX_BUILD"] = vVersion
	vName = f"AxTable-{vVersion}"
	vOut.mkdir(parents=True, exist_ok=True)
	vMacos = vOut / f"{vName}-macos"
	desktop(vMacos, True)
	export_web(vOut / f"{vName}-web", True)
	apk(False)
	shutil.copy2(ROOT / "target" / "apk" / "AxTable.apk", vOut / f"{vName}.apk")
	vIos = vOut / f"{vName}-ios.app"
	remove(vIos)
	vResult = subprocess.run([sys.executable, __file__, "ios"] + ([] if WITH_ART else ["--no-art"]))
	if vResult.returncode == 0:
		shutil.copytree(ROOT / "target" / "ios" / "AxTable.app", vIos, symlinks=True)
	else:
		print("warning: no iOS build (ax.py table ios failed: signing set up?)", file=sys.stderr)

	# Older builds: anything else in the folder (a zip, a renamed copy) is the user's and stays.
	vCurrent = {f"{vName}-macos", f"{vName}-web", f"{vName}.apk", f"{vName}-ios.app"}
	for vOld in sorted(vOut.iterdir()):
		vBase = vOld.name
		if vBase in vCurrent:
			continue
		if vBase in ("macos", "web", "android"):
			vOk = vOld.is_dir()
		elif SHIPPED.match(vBase):
			vOk = vOld.is_file() if vBase.endswith(".apk") else vOld.is_dir()
		else:
			vOk = False
		if vOk:
			trash(vOld)
			print(f"older build to the Trash: {vOld}")
	listing(vOut)
	if install:
		install_apk(vOut / f"{vName}.apk")


# ==================
# MARK: Commands
# ==================

def main():
	vParser = argparse.ArgumentParser(description="Builds, packages and ships the graphical client.")
	vCommands = vParser.add_subparsers(dest="command", required=True)
	vDesktop = vCommands.add_parser("desktop", help="a play folder for this computer")
	vDesktop.add_argument("folder", nargs="?", help="default: ~/Desktop/AxTable/AxTable-VERSION-SYSTEM")
	vDesktop.add_argument("--universal", action="store_true", help="macOS: Apple silicon and Intel in one program")
	vNoArt = "to give away: never the art pack, the pack of image addresses in its place"
	vDesktop.add_argument("--no-art", action="store_true", help=vNoArt + " (default folder: ~/Desktop/AxTable/release)")
	vWeb = vCommands.add_parser("web", help="the browser build in target/web")
	vWeb.add_argument("--serve", nargs="?", const=8000, type=int, metavar="PORT")
	vExport = vCommands.add_parser("export-web", help="the browser build in a self-contained folder")
	vExport.add_argument("folder", nargs="?", default="~/Desktop/AxTable/web")
	vExport.add_argument("--no-build", action="store_true")
	vRelease = vCommands.add_parser("release-web", help="the browser build for a public site (no card image in it)")
	vRelease.add_argument("folder", nargs="?", default="~/Desktop/AxTable/AxTable-web-release")
	vRelease.add_argument("--art", action="store_true", help="with the card images as files under art/ (hosting the art)")
	vApk = vCommands.add_parser("apk", help="the Android APK in target/apk")
	vApk.add_argument("--install", action="store_true")
	vApk.add_argument("--no-art", action="store_true", help=vNoArt)
	vInstall = vCommands.add_parser("install-apk", help="install an APK on the phone and start it")
	vInstall.add_argument("apk")
	vIos = vCommands.add_parser("ios", help="the iOS app in target/ios (macOS)")
	vIos.add_argument("--install", action="store_true")
	vIos.add_argument("--no-art", action="store_true", help=vNoArt)
	vShip = vCommands.add_parser("ship", help="every local release in one folder (macOS)")
	vShip.add_argument("folder", nargs="?", default="~/Desktop/AxTable")
	vShip.add_argument("--install", action="store_true")
	vShip.add_argument("--no-art", action="store_true", help=vNoArt)
	vCommands.add_parser("check", help="compile what ships without building it (the desktop program, the browser's)")
	vCommands.add_parser("version", help="print the build version")
	vCommands.add_parser("icon", help="draw the icon and the logo again (needs Pillow)")
	vFonts = vCommands.add_parser("fonts", help="cut the fonts the client carries again (needs fontTools)")
	vFonts.add_argument("folder", help="where the whole Noto Sans Symbols 2 and Noto Sans Math files are")
	vSounds = vCommands.add_parser("sounds", help="make the client's sounds again from the CC0 pack (needs ffmpeg)")
	vSounds.add_argument("folder", help="where the pack's WAV files are")
	vArgs = vParser.parse_args()
	# One version for every program a command builds: the shell's, and each game's commit.
	os.environ["AX_BUILD"] = build_version()
	os.environ["AX_SOURCES"] = sources()
	if getattr(vArgs, "no_art", False):
		global WITH_ART
		WITH_ART = False

	if vArgs.command == "desktop":
		if vArgs.folder:
			desktop(vArgs.folder, vArgs.universal)
		else:
			# A build to give away has a folder of its own: the play folder keeps its art.
			desktop_named("~/Desktop/AxTable" if WITH_ART else "~/Desktop/AxTable/release", vArgs.universal)
	elif vArgs.command == "web":
		web(vArgs.serve is not None, vArgs.serve or 8000)
	elif vArgs.command == "export-web":
		export_web(vArgs.folder, not vArgs.no_build)
	elif vArgs.command == "release-web":
		release_web(vArgs.folder, vArgs.art)
	elif vArgs.command == "apk":
		apk(vArgs.install)
	elif vArgs.command == "install-apk":
		install_apk(vArgs.apk)
	elif vArgs.command == "ios":
		ios(vArgs.install)
	elif vArgs.command == "ship":
		ship(vArgs.folder, vArgs.install)
	elif vArgs.command == "check":
		check()
	elif vArgs.command == "version":
		print(build_version())
	elif vArgs.command == "fonts":
		sys.argv = ["fonts.py", vArgs.folder]
		runpy.run_path(str(Path(__file__).resolve().parent / "fonts.py"), run_name="__main__")
	elif vArgs.command == "sounds":
		sys.argv = ["sounds.py", vArgs.folder]
		runpy.run_path(str(Path(__file__).resolve().parent / "sounds.py"), run_name="__main__")
	elif vArgs.command == "icon":
		runpy.run_path(str(Path(__file__).resolve().parent / "icon.py"), run_name="__main__")


if __name__ == "__main__":
	main()
