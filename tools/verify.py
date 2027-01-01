#!/usr/bin/env python3
"""Every check a commit needs, except the long runs (ax.py selfplay).

	python3 ax.py verify            # the scripts, the workspace, each game's own checks and the
	                                # client (table/), then what ships compiled
	python3 ax.py verify --no-table   # without the client (no SDL or Skia build)
	python3 ax.py verify --slow     # only the slow tests the others leave out (minutes)

Run from anywhere, on Windows, Linux or macOS. Cargo runs with --locked: a Cargo.lock that is
not current fails (update it with cargo, then commit it). Each step's own exit status decides; its output is
shown only when it fails.
"""

import argparse
import ast
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import audit  # noqa: E402
import axgames  # noqa: E402
from axgames import script_tests, test_count, workspace_checks  # noqa: E402


def step(title, *args, cwd=ROOT):
	"""Runs a command; on failure prints its output and stops. Returns the output."""
	print(f"== {title}", flush=True)
	vResult = subprocess.run([str(a) for a in args], cwd=cwd, capture_output=True, text=True,
		encoding="utf-8", errors="replace")
	vOutput = vResult.stdout + vResult.stderr
	if vResult.returncode != 0:
		print(vOutput)
		print(f"FAILED: {' '.join(str(a) for a in args)}")
		sys.exit(1)
	return vOutput


# The oldest Python the scripts must run on (tools/setup.py's PYTHON_MIN). Grammar is checked by
# the parser; library calls newer than it, from a list of the ones these scripts could reach for.
PYTHON_MIN = (3, 9)
NEWER_CALLS = {
	"pairwise": "itertools.pairwise (3.10)",
	"batched": "itertools.batched (3.12)",
	"bit_count": "int.bit_count (3.10)",
	"file_digest": "hashlib.file_digest (3.11)",
	"hardlink_to": "Path.hardlink_to (3.10)",
	"is_junction": "Path.is_junction (3.12)",
	"full_match": "Path.full_match (3.13)",
	"StrEnum": "enum.StrEnum (3.11)",
	"UTC": "datetime.UTC (3.11)",
}
NEWER_KEYWORDS = {
	("write_text", "newline"): "Path.write_text(newline=) (3.10)",
	("read_text", "newline"): "Path.read_text(newline=) (3.13)",
	("zip", "strict"): "zip(strict=) (3.10)",
	("glob", "root_dir"): "glob(root_dir=) (3.10)",
	("glob", "include_hidden"): "glob(include_hidden=) (3.11)",
	("relative_to", "walk_up"): "Path.relative_to(walk_up=) (3.12)",
}
NEWER_MODULES = {"tomllib": "3.11"}


def python_floor():
	"""Every tracked Python script parses and calls only what Python PYTHON_MIN has."""
	print(f"== python {PYTHON_MIN[0]}.{PYTHON_MIN[1]}", flush=True)
	vFiles = subprocess.run(["git", "ls-files", "*.py"], cwd=ROOT, capture_output=True, text=True).stdout.split()
	# A game cloned into games/ is a repository of its own: its scripts too, and its submodules'.
	for vGame in sorted((ROOT / "games").iterdir()):
		if (vGame / ".git").exists():
			vOwn = subprocess.run(["git", "ls-files", "--recurse-submodules", "*.py"], cwd=vGame, capture_output=True, text=True).stdout.split()
			vFiles += [f"games/{vGame.name}/{vName}" for vName in vOwn]
	vProblems = []
	for vName in vFiles:
		vSource = (ROOT / vName).read_text(encoding="utf-8")
		try:
			vTree = ast.parse(vSource, vName, feature_version=PYTHON_MIN)
		except SyntaxError as vError:
			vProblems.append(f"{vName}:{vError.lineno}: {vError.msg}")
			continue
		for vNode in ast.walk(vTree):
			if isinstance(vNode, ast.Attribute) and vNode.attr in NEWER_CALLS:
				vProblems.append(f"{vName}:{vNode.lineno}: {NEWER_CALLS[vNode.attr]}")
			elif isinstance(vNode, ast.Call):
				vFunc = vNode.func
				vCalled = vFunc.attr if isinstance(vFunc, ast.Attribute) else getattr(vFunc, "id", "")
				for vKeyword in vNode.keywords:
					if (vCalled, vKeyword.arg) in NEWER_KEYWORDS:
						vProblems.append(f"{vName}:{vNode.lineno}: {NEWER_KEYWORDS[(vCalled, vKeyword.arg)]}")
			elif isinstance(vNode, (ast.Import, ast.ImportFrom)):
				vModules = [a.name for a in vNode.names] if isinstance(vNode, ast.Import) else [vNode.module or ""]
				for vModule in vModules:
					if vModule.split(".")[0] in NEWER_MODULES:
						vProblems.append(f"{vName}:{vNode.lineno}: {vModule} ({NEWER_MODULES[vModule.split('.')[0]]})")
				if isinstance(vNode, ast.ImportFrom):
					for vAlias in vNode.names:
						if vAlias.name in NEWER_CALLS:
							vProblems.append(f"{vName}:{vNode.lineno}: {NEWER_CALLS[vAlias.name]}")
	if vProblems:
		print("\n".join(vProblems))
		print(f"FAILED: newer than Python {PYTHON_MIN[0]}.{PYTHON_MIN[1]}")
		sys.exit(1)
	print(f"{len(vFiles)} scripts")


def lint_list(manifest):
	"""The lines of a workspace's lint sections (`[workspace.lints.clippy]`…), sorted, without
	the comments."""
	vLines = []
	vSection = ""
	for vLine in manifest.splitlines():
		vLine = vLine.split("#")[0].strip()
		if re.match(r"\[[^\[]", vLine):
			vSection = vLine.strip("[]")
		elif vLine and vSection.startswith("workspace.lints"):
			vLines.append(f"{vSection}: {vLine}")
	return sorted(vLines)


def same_lints(places):
	"""Every workspace of `places` has the first one's lints: each has its own copy, as cargo
	shares none between two workspaces. Returns what differs, a line each."""
	vLists = [(vPlace, set(lint_list((Path(vPlace) / "Cargo.toml").read_text(encoding="utf-8")))) for vPlace in places]
	vFirst = vLists[0][1]
	return [f"{vPlace}: {vWhat} {vLint}" for vPlace, vList in vLists[1:]
		for vWhat, vLints in (("lacks", vFirst - vList), ("adds", vList - vFirst)) for vLint in sorted(vLints)]


def lints():
	"""One list of lints in the workspaces here (`same_lints`)."""
	print("== lints", flush=True)
	vPlaces = audit.here()
	vDifferent = same_lints(vPlaces)
	if vDifferent:
		print("\n".join(vDifferent))
		print(f"FAILED: not the lints of {vPlaces[0]}")
		sys.exit(1)
	print(f"{len(vPlaces)} workspaces, the same list")


# The slow tests of this repository that check something (a measurement or a test that
# needs a device is run by hand): a folder to run cargo in, its package, the tests.
SLOW = (
	(ROOT, "arbiter-x-relay-client", ("a_quiet_link_stays_up",)),
)


def slow():
	"""The tests marked #[ignore] for their length, here and in each game (verify_slow)."""
	for vFolder, vPackage, vTests in SLOW:
		test_count(step(f"slow tests: {vPackage}", "cargo", "test", "-q", "--locked", "--release",
			"-p", vPackage, "--", "--ignored", *vTests, cwd=vFolder))
	for vGame in axgames.having("verify_slow"):
		vGame.verify_slow(step, test_count)
	print("all slow tests passed")


def client():
	"""The graphical client: the shell, the toolkit, the card layer and Lantern Duel's table
	(table/, its own workspace), then each game's own client: fmt, clippy and the tests, in
	release as the owner runs them; then what ships, compiled: the program that links the
	shell with every game found, which no test builds, and the browser's when its tools are
	here (`ax.py table check`). The first run builds SDL and Skia (several minutes)."""
	vGui = ROOT / "table"
	workspace_checks(step, "client", vGui, release_tests=True)
	for vGame in axgames.having("verify_client"):
		vGame.verify_client(step, test_count)
	vShips = step("what ships", sys.executable, ROOT / "ax.py", "table", "check")
	print("\n".join(vLine for vLine in vShips.splitlines() if "compiles" in vLine or "not checked" in vLine))


def every_game_loads():
	"""A game left out is a game not checked: that is a failure here."""
	axgames.found()
	if axgames.BROKEN:
		print("\n".join(f"{vPath}: {vWhy}" for vPath, vWhy in axgames.BROKEN.items()))
		print("FAILED: a game's ax_game.py does not load")
		sys.exit(1)


def main():
	vParser = argparse.ArgumentParser(description="Every check a commit needs, except the long runs.")
	vParser.add_argument("--no-table", action="store_true", help="skip the graphical client (table/)")
	vParser.add_argument("--slow", action="store_true", help="only the slow tests (#[ignore]) of this repository and of each game")
	vArgs = vParser.parse_args()
	every_game_loads()
	if vArgs.slow:
		slow()
		return
	python_floor()
	lints()
	script_tests(step, ROOT / "tools" / "tests")
	workspace_checks(step, "", ROOT)
	for vGame in axgames.having("verify"):
		vGame.verify(step)
	if not vArgs.no_table:
		client()
	print("all checks passed")


if __name__ == "__main__":
	main()
