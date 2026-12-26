#!/usr/bin/env python3
"""The long runs before a commit that touches an engine or its bots, with progress shown:
each game here gives its own (games/<id>/ax_game.py, `selfplay`): games played by bots, each checked for crashes and for the rules. What a game
runs is in its own notes; a game without long runs adds nothing.

Each must end with 0 errors; the script exits 1 if any run fails (or the build, or it is
interrupted).

	python3 ax.py selfplay        # a random seed (printed first): new games each run
	python3 ax.py selfplay 17     # the games of seed 17 again

A failing game prints its own seed. Everything shown is also written to
target/runs/selfplay.log, which always ends with "== done" (also after a failure or Ctrl-C),
so a tool can wait for the end and read the results.
"""

import secrets
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[1]
RUNS = ROOT / "target" / "runs"
sys.path.insert(0, str(ROOT / "tools"))
import axgames  # noqa: E402


def main():
	if len(sys.argv) > 1 and sys.argv[1] in ("-h", "--help"):
		print(__doc__.strip())
		sys.exit(0)
	vSeed = sys.argv[1] if len(sys.argv) > 1 else str(secrets.randbelow(2**32))
	RUNS.mkdir(parents=True, exist_ok=True)
	vFailed = []
	with open(RUNS / "selfplay.log", "w", encoding="utf-8", newline="\n") as vLog:

		def say(text):
			print(text, flush=True)
			vLog.write(text + "\n")
			vLog.flush()

		def run(*args):
			"""Runs a command, its output shown and logged line by line; returns its exit status."""
			vProcess = subprocess.Popen([str(a) for a in args], cwd=ROOT, stdout=subprocess.PIPE,
				stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
			try:
				for vLine in vProcess.stdout:
					say(vLine.rstrip("\n"))
				return vProcess.wait()
			finally:
				if vProcess.poll() is None:
					vProcess.kill()
					vProcess.wait()

		def step(name, *args):
			vStatus = run(*args)
			say(f"== exit {vStatus}")
			if vStatus != 0:
				vFailed.append(name)

		try:
			say(f"== Seed {vSeed}")
			vGames = axgames.having("selfplay")
			if not vGames:
				say("== no game here has long runs")
			for vGame in vGames:
				vGame.selfplay(SimpleNamespace(say=say, step=step, seed=vSeed, folder=RUNS))
		except KeyboardInterrupt:
			say("== interrupted")
			vFailed.append("interrupted")
		except Exception as vError:
			say(f"== error: {vError!r}")
			vFailed.append("error")
		finally:
			say(f"== failed: {', '.join(vFailed)}" if vFailed else "== all runs clean")
			say("== done")
	sys.exit(1 if vFailed else 0)


if __name__ == "__main__":
	main()
