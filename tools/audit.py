#!/usr/bin/env python3
"""The dependencies of every workspace, checked before a release.

	python3 ax.py audit             # cargo audit, then cargo deny check, in each workspace
	python3 ax.py audit --list      # only say which workspaces

The workspaces are the root's, the client's (table/) and, for each game found that is a
workspace of its own, its folder and its client's. `cargo audit` reads the advisories against
each lock file; `cargo deny check` (the root's deny.toml for all of them) adds the licenses,
the sources and the banned crates. Both must be installed (`cargo install cargo-audit
cargo-deny`); both read the advisory database from the network. Every workspace is checked
even after one failed; the exit status says whether all passed.
"""

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import axgames  # noqa: E402


def is_workspace(folder):
	"""True when `folder` holds a Cargo workspace of its own (a manifest with `[workspace]`)."""
	vManifest = Path(folder) / "Cargo.toml"
	if not vManifest.is_file():
		return False
	return any(vLine.strip() == "[workspace]" for vLine in vManifest.read_text(encoding="utf-8").splitlines())


def workspaces(root, games):
	"""Every workspace to check, in order: the root's, the client's, then each game's own and
	its client's. `games`: (folder, client folder or None) pairs."""
	vFound = [Path(root), Path(root) / "table"]
	for vFolder, vClient in games:
		for vPlace in (vFolder, vClient):
			if vPlace and is_workspace(vPlace) and Path(vPlace) not in vFound:
				vFound.append(Path(vPlace))
	return vFound


def here():
	"""The workspaces of this checkout."""
	vGames = [(ROOT / "games" / g.ID, getattr(g, "CLIENT", None)) for g in axgames.found()]
	return workspaces(ROOT, vGames)


def main():
	vParser = argparse.ArgumentParser(description="cargo audit and cargo deny check in every workspace.")
	vParser.add_argument("--list", action="store_true", help="only print the workspaces")
	vArgs = vParser.parse_args()
	vPlaces = here()
	if vArgs.list:
		print("\n".join(str(p) for p in vPlaces))
		return
	vFailed = []
	for vPlace in vPlaces:
		vName = vPlace.relative_to(ROOT).as_posix() if vPlace != ROOT else "."
		for vTitle, vCommand in (
			("audit", ["cargo", "audit"]),
			("deny", ["cargo", "deny", "--config", str(ROOT / "deny.toml"), "check"]),
		):
			print(f"== {vTitle} {vName}", flush=True)
			if subprocess.run(vCommand, cwd=vPlace).returncode != 0:
				vFailed.append(f"{vTitle} {vName}")
	if vFailed:
		print(f"FAILED: {', '.join(vFailed)}")
		sys.exit(1)
	print(f"{len(vPlaces)} workspaces: no advisory, every license and source allowed")


if __name__ == "__main__":
	main()
