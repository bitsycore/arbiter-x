"""Tests of the project's scripts: what they work out, without building anything.

	python3 -m unittest discover -s tools/tests

`ax.py verify` runs them.
"""

import importlib.util
import io
import json
import contextlib
import os
import re
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]


def load(name, path):
	"""A script as a module (none of them is a package)."""
	vSpec = importlib.util.spec_from_file_location(name, ROOT / path)
	vModule = importlib.util.module_from_spec(vSpec)
	sys.modules[name] = vModule
	vSpec.loader.exec_module(vModule)
	return vModule


BUILD = load("ax_build", "table/scripts/build.py")
AUDIT = load("ax_audit", "tools/audit.py")
VERIFY = load("ax_verify", "tools/verify.py")
AXGAMES = load("ax_games", "tools/axgames.py")
ARTPACK = load("artpack", "tools/artpack.py")


class BuildVersion(unittest.TestCase):
	def test_a_game_commit_follows_the_shell_version(self):
		self.assertEqual(BUILD.with_games("0.6.0+9-main-362728a", ["mygame-be54531"]),
			"0.6.0+9-main-362728a.mygame-be54531")

	def test_a_game_on_its_tag_shows_its_version(self):
		self.assertEqual(BUILD.game_part("mygame", "0.4.1", 0, "be54531", False), "mygame-0.4.1")
		self.assertEqual(BUILD.game_part("mygame", "0.4.1", 3, "be54531", False), "mygame-0.4.1-3-be54531")
		self.assertEqual(BUILD.game_part("mygame", None, 0, "be54531", True), "mygame-be54531-dirty")
		self.assertEqual(BUILD.game_part("mygame", "0.4.1", 0, "be54531", True), "mygame-0.4.1-dirty")

	def test_an_exact_tag_takes_a_plus(self):
		self.assertEqual(BUILD.with_games("0.6.0", ["a-1", "b-2-dirty"]), "0.6.0+a-1.b-2-dirty")

	def test_no_game_of_its_own_changes_nothing(self):
		self.assertEqual(BUILD.with_games("0.6.0+9-main-362728a-dirty", []), "0.6.0+9-main-362728a-dirty")

	def test_the_version_is_one_word_for_a_folder_name(self):
		vVersion = BUILD.build_version()
		self.assertRegex(vVersion, r"^\d+\.\d+\.\d+[0-9A-Za-z+.\-]*$")

	def test_names_sort_by_their_numbers(self):
		vNames = ["ndk/28.2", "ndk/9.1", "ndk/27.0"]
		self.assertEqual(sorted(vNames, key=BUILD.version_key), ["ndk/9.1", "ndk/27.0", "ndk/28.2"])


class ArtPacks(unittest.TestCase):
	def test_packs_are_zipped_each_in_its_folder(self):
		with tempfile.TemporaryDirectory() as vTemp:
			vPicture = Path(vTemp) / "ann.jpg"
			vPicture.write_bytes(b"picture")
			vOut = Path(vTemp) / "out" / "mygame-arts.axpak"
			vCards = {"b": {"url": "https://art.example/b.png", "artist": None}, "a": {"file": "art/a.jpg", "artist": "Mira"}}
			ARTPACK.write(vOut, [
				(ARTPACK.manifest("one", "One", "mygame", "Private.", ["mygame"]), ARTPACK.index(vCards, missing=["c"]), {"art/a.jpg": vPicture}),
				(ARTPACK.manifest("two", "Two", "mygame", "Private."), ARTPACK.index({}), {"icons/x.svg": "<svg/>"}),
			])
			self.assertEqual([vFile.name for vFile in vOut.parent.iterdir()], ["mygame-arts.axpak"])
			with zipfile.ZipFile(vOut) as vZip:
				self.assertEqual(vZip.namelist(), ["one.arts/manifest.json", "one.arts/index.json", "one.arts/art/a.jpg",
					"two.arts/manifest.json", "two.arts/index.json", "two.arts/icons/x.svg"])
				vManifest = json.loads(vZip.read("one.arts/manifest.json"))
				self.assertEqual((vManifest["kind"], vManifest["id"], vManifest["ruleset"]), ("arts", "one", "mygame"))
				vIndex = json.loads(vZip.read("one.arts/index.json"))
				self.assertEqual(vIndex["cards"], {"a": {"file": "art/a.jpg", "artist": "Mira"}, "b": {"url": "https://art.example/b.png"}})
				self.assertEqual(vIndex["missing"], ["c"])
				self.assertEqual(vZip.getinfo("one.arts/art/a.jpg").compress_type, zipfile.ZIP_STORED)
				self.assertEqual(vZip.read("one.arts/art/a.jpg"), b"picture")


	def test_a_file_cut_short_is_not_put(self):
		with tempfile.TemporaryDirectory() as vTemp:
			vFile = Path(vTemp) / "a.webp"
			ARTPACK.put(vFile, b"whole")
			vWhole = Path.write_bytes

			def cut(path, data):
				vWhole(path, data[:3])
				raise OSError("the disk is full")
			with mock.patch.object(Path, "write_bytes", cut), self.assertRaises(OSError):
				ARTPACK.put(vFile, b"another")
			self.assertEqual(vFile.read_bytes(), b"whole")

	def test_a_picture_is_fetched_by_a_named_client_and_no_larger_than_asked(self):
		vAsked = []

		def answer(request, timeout):
			vAsked.append(request.get_header("User-agent"))
			return io.BytesIO(b"12345")
		with mock.patch.object(ARTPACK.urllib.request, "urlopen", answer):
			self.assertEqual(ARTPACK.fetch("https://art.example/a.png", "my-import/1.0", 5), b"12345")
			with self.assertRaisesRegex(OSError, "over 4 bytes"):
				ARTPACK.fetch("https://art.example/a.png", "my-import/1.0", 4)
		self.assertEqual(vAsked, ["my-import/1.0"] * 2)

	@unittest.skipUnless(importlib.util.find_spec("PIL"), "needs Pillow")
	def test_a_picture_is_made_smaller_never_larger(self):
		from PIL import Image
		vImage = Image.new("RGB", (716, 1000), (200, 30, 60))
		self.assertEqual(ARTPACK.fitted(vImage, 720).size, (516, 720))
		self.assertIs(ARTPACK.fitted(vImage, 1000), vImage)
		with Image.open(io.BytesIO(ARTPACK.webp(vImage))) as vRead:
			self.assertEqual((vRead.format, vRead.size), ("WEBP", (716, 1000)))


class BuildParts(unittest.TestCase):
	def test_backup_rules_name_the_files_and_the_skipped_parts(self):
		vLines = BUILD.backup_lines(["a.axpak"], ["cache"])
		self.assertEqual(vLines, '<exclude domain="file" path="a.axpak" />'
			'<exclude domain="file" path="decks/cache" />')
		self.assertEqual(BUILD.backup_lines([], []), "")

	def test_the_rule_files_have_the_mark_the_build_writes_on(self):
		for vName in ("backup_rules.xml", "data_extraction_rules.xml"):
			vText = (ROOT / "table" / "android" / "res" / "xml" / vName).read_text(encoding="utf-8")
			self.assertIn("<!-- packs -->", vText, vName)

	def test_manifest_sections_are_found_by_prefix(self):
		vText = "[package]\nname = \"x\"\n\n[profile.dist]\nlto = true\n\n[profile.dev]\nopt-level = 1\n[dependencies]\n"
		vFound = BUILD.manifest_sections(vText, ("[profile.",))
		self.assertEqual(list(vFound), ["[profile.dist]", "[profile.dev]"])
		self.assertEqual(vFound["[profile.dev]"], ["[profile.dev]", "opt-level = 1"])

	def test_each_program_kind_has_one_place_for_the_games(self):
		for vKind in BUILD.KINDS:
			vManifest = (ROOT / "table" / vKind / "Cargo.toml").read_text(encoding="utf-8")
			self.assertEqual(vManifest.count("arbiter-x-table-lantern.workspace = true\n"), 1, vKind)
			vListed = sum(len(BUILD.re.findall(r"arbiter_x_table::games!\([^)]*\);", p.read_text(encoding="utf-8")))
				for p in (ROOT / "table" / vKind / "src").glob("*.rs"))
			self.assertEqual(vListed, 1, vKind)

	def test_a_program_holds_the_example_when_asked(self):
		vGames = BUILD.held("desktop", only=next(g for g in BUILD.GAMES if g.ID == "lantern"))
		self.assertEqual([g.ID for g in vGames], ["lantern"])


class Art(unittest.TestCase):
	"""What a build takes as a game's art: the art pack, or the pack of addresses."""

	def build(self, temp, with_art, built=True, links=True):
		vTemp = Path(temp)
		vGame = type("Game", (), {"ID": "x", "NAME": "X", "ART": "x-arts.axpak",
			"ART_BUILT": vTemp / "built.axpak", "ART_LINKS": vTemp / "links.axpak"})()
		if built:
			vGame.ART_BUILT.write_bytes(b"art" * 10)
		if links:
			vGame.ART_LINKS.write_bytes(b"links")
		vOut = vTemp / "out"
		vOut.mkdir()
		vKept = BUILD.ARTFUL, BUILD.WITH_ART
		BUILD.ARTFUL, BUILD.WITH_ART = [vGame], with_art
		try:
			with contextlib.redirect_stdout(io.StringIO()):
				BUILD.copy_art(vOut, [vGame])
		finally:
			BUILD.ARTFUL, BUILD.WITH_ART = vKept
		vFile = vOut / "x-arts.axpak"
		return vFile.read_bytes() if vFile.is_file() else None

	def test_a_play_folder_takes_the_art_pack(self):
		with tempfile.TemporaryDirectory() as vTemp:
			self.assertEqual(self.build(vTemp, True), b"art" * 10)

	def test_a_build_to_give_away_never_takes_it(self):
		with tempfile.TemporaryDirectory() as vTemp:
			self.assertEqual(self.build(vTemp, False), b"links")
		with tempfile.TemporaryDirectory() as vTemp:
			self.assertIsNone(self.build(vTemp, False, links=False))

	def test_without_an_art_pack_the_addresses_go(self):
		with tempfile.TemporaryDirectory() as vTemp:
			self.assertEqual(self.build(vTemp, True, built=False), b"links")


class Packs(unittest.TestCase):
	"""Where a build puts the files of each game's packs."""

	def game(self, id):
		vGame = type("Game", (), {"ID": id, "NAME": id, "PACK": f"{id}.axpak", "PACKS": Path("data"),
			"BASE": ("cards", "decks"), "EXTRAS": {f"{id}-more.axpak": ("more",)}})()
		vGame.build_tools = lambda run: None
		vGame.zip_packs = lambda run, folders, out: out.write_text(" ".join(f.name for f in folders))
		return vGame

	def build(self, folder, games, held, **how):
		vKept, BUILD.PACKED = BUILD.PACKED, games
		try:
			BUILD.zip_packs(folder, held, **how)
		finally:
			BUILD.PACKED = vKept
		return {f.relative_to(folder).as_posix(): f.read_text() for f in Path(folder).rglob("*") if f.is_file()}

	def test_each_game_has_its_folder_in_a_play_folder(self):
		vOne, vTwo = self.game("one"), self.game("two")
		with tempfile.TemporaryDirectory() as vTemp:
			(Path(vTemp) / "one.axpak").write_text("from an older build")
			vBoth = self.build(vTemp, [vOne, vTwo], [vOne, vTwo], apart=True)
			self.assertEqual(vBoth, {
				"packs/one/one.axpak": "cards decks", "packs/one/one-more.axpak": "more",
				"packs/two/two.axpak": "cards decks", "packs/two/two-more.axpak": "more"})
			# A game the program no longer holds goes, folder and all.
			self.assertEqual(sorted(self.build(vTemp, [vOne, vTwo], [vTwo], apart=True)),
				["packs/two/two-more.axpak", "packs/two/two.axpak"])
			self.assertFalse((Path(vTemp) / "packs" / "one").exists())

	def test_they_are_side_by_side_on_a_phone(self):
		vOne, vTwo = self.game("one"), self.game("two")
		with tempfile.TemporaryDirectory() as vTemp:
			self.build(vTemp, [vOne, vTwo], [vOne, vTwo])
			self.assertEqual(sorted(self.build(vTemp, [vOne, vTwo], [vOne])), ["one-more.axpak", "one.axpak"])

	def test_a_page_fetches_one_file(self):
		vOne = self.game("one")
		with tempfile.TemporaryDirectory() as vTemp:
			self.assertEqual(self.build(vTemp, [vOne], [vOne], whole=True), {"one.axpak": "cards decks more"})

	def test_a_page_of_several_games_fetches_one_file_too(self):
		vOne, vTwo = self.game("one"), self.game("two")

		def zipped(run, folders, out):
			with zipfile.ZipFile(out, "w") as vZip:
				for vFolder in folders:
					vZip.writestr(f"{out.name.split('.')[0]}.{vFolder.name}/manifest.json", "{}")
		vOne.zip_packs = vTwo.zip_packs = zipped
		vKept, BUILD.PACKED = BUILD.PACKED, [vOne, vTwo]
		try:
			with tempfile.TemporaryDirectory() as vTemp:
				BUILD.zip_packs(vTemp, [vOne, vTwo], whole=True)
				self.assertEqual([f.name for f in Path(vTemp).iterdir()], [BUILD.PAGE_PACK])
				with zipfile.ZipFile(Path(vTemp) / BUILD.PAGE_PACK) as vZip:
					self.assertEqual(len(vZip.namelist()), 6)
		finally:
			BUILD.PACKED = vKept

	def test_the_example_games_packs_are_zipped_whole(self):
		vGame = next(g for g in BUILD.GAMES if g.ID == "lantern")
		with tempfile.TemporaryDirectory() as vTemp:
			BUILD.zip_packs(vTemp, [vGame])
			with zipfile.ZipFile(Path(vTemp) / vGame.PACK) as vZip:
				self.assertIn("lantern.cards/manifest.json", vZip.namelist())
				self.assertIn("lantern.cards/cards/base.json", vZip.namelist())


class Audit(unittest.TestCase):
	def test_the_workspaces_are_the_root_the_client_and_each_game_of_its_own(self):
		with tempfile.TemporaryDirectory() as vTemp:
			vRoot = Path(vTemp)
			vOwn, vMember = vRoot / "games" / "own", vRoot / "games" / "member"
			for vFolder in (vOwn, vOwn / "client", vMember, vMember / "client"):
				vFolder.mkdir(parents=True)
			(vOwn / "Cargo.toml").write_text("[workspace]\nmembers = []\n", encoding="utf-8")
			(vOwn / "client" / "Cargo.toml").write_text("[package]\n\n[workspace]\n", encoding="utf-8")
			# A member of another workspace is checked with it.
			(vMember / "client" / "Cargo.toml").write_text("[package]\nname = \"x\"\n", encoding="utf-8")
			vFound = AUDIT.workspaces(vRoot, [(vOwn, vOwn / "client"), (vMember, vMember / "client"), (vMember, None)])
			self.assertEqual(vFound, [vRoot, vRoot / "table", vOwn, vOwn / "client"])

	def test_this_checkout_starts_with_its_two_workspaces(self):
		vFound = AUDIT.here()
		self.assertEqual(vFound[:2], [ROOT, ROOT / "table"])
		for vPlace in vFound:
			self.assertTrue(AUDIT.is_workspace(vPlace), vPlace)
			self.assertTrue((vPlace / "Cargo.lock").is_file(), vPlace)


class Verify(unittest.TestCase):
	def test_test_counts_are_added_up(self):
		vOutput = "test result: ok. 12 passed; 0 failed; 1 ignored\ntest result: FAILED. 3 passed; 2 failed;\n"
		with contextlib.redirect_stdout(io.StringIO()) as vSaid:
			VERIFY.test_count(vOutput)
		self.assertEqual(vSaid.getvalue().strip(), "15 passed, 2 failed")


	def test_the_lints_of_two_workspaces_are_compared(self):
		with tempfile.TemporaryDirectory() as vTemp:
			def place(name, text):
				vFolder = Path(vTemp) / name
				vFolder.mkdir()
				(vFolder / "Cargo.toml").write_text(text, encoding="utf-8")
				return vFolder
			vLints = '[workspace.lints.clippy]\none = "warn"\ntwo = "warn"\n'
			vOne = place("one", vLints + "\n[profile.release]\nlto = true\n")
			vSame = place("same", '[workspace]\n\n[workspace.lints.clippy]\ntwo = "warn" # why\none = "warn"\n')
			vLess = place("less", '[workspace.lints.clippy]\none = "warn"\nthree = "warn"\n')
			self.assertEqual(VERIFY.same_lints([vOne, vSame]), [])
			self.assertEqual(VERIFY.same_lints([vOne, vLess]),
				[f'{vLess}: lacks workspace.lints.clippy: two = "warn"', f'{vLess}: adds workspace.lints.clippy: three = "warn"'])

	def test_the_workspaces_here_have_one_list_of_lints(self):
		self.assertEqual(VERIFY.same_lints(AUDIT.here()), [])


class Games(unittest.TestCase):
	def test_every_game_found_has_an_id_that_is_its_folder(self):
		vGames = AXGAMES.found()
		self.assertIn("lantern", [g.ID for g in vGames])
		for vGame in vGames:
			self.assertTrue((ROOT / "games" / vGame.ID / "ax_game.py").is_file(), vGame.ID)
			self.assertTrue(vGame.NAME)

	def test_a_game_with_a_client_names_its_crate(self):
		for vGame in AXGAMES.having("CLIENT"):
			vManifest = (Path(vGame.CLIENT) / "Cargo.toml").read_text(encoding="utf-8")
			self.assertIn(f'name = "{vGame.CLIENT_CRATE}"', vManifest, vGame.ID)

	def games(self, temp, files):
		"""A folder of games: by name, what the ax_game.py of each says."""
		for vName, vText in files.items():
			(Path(temp) / vName).mkdir()
			(Path(temp) / vName / "ax_game.py").write_text(vText, encoding="utf-8")
		return Path(temp)

	def test_a_game_that_does_not_load_is_named_and_left_out(self):
		with tempfile.TemporaryDirectory() as vTemp:
			vFolder = self.games(vTemp, {"bad": "import no_such_module\n", "good": 'ID, NAME = "good", "Good"\n',
				"nameless": 'ID = "nameless"\n', "wrong": "ID = \n"})
			# The module the scripts share.
			vShared = VERIFY.axgames
			vKept, vShared.GAMES = vShared.GAMES, vFolder
			try:
				with contextlib.redirect_stderr(io.StringIO()) as vSaid:
					self.assertEqual([g.ID for g in vShared.found()], ["good"])
					vShared.found()
				vLines = vSaid.getvalue().splitlines()
				self.assertEqual(len(vLines), 3, vLines)
				for vLine, vName in zip(vLines, ("bad", "nameless", "wrong")):
					self.assertIn(f"{vName}/ax_game.py", vLine)
				# What is left out is not checked: verify says so.
				with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(SystemExit):
					VERIFY.every_game_loads()
			finally:
				vShared.GAMES = vKept
				vShared.BROKEN.clear()

	def test_a_client_that_is_not_there_is_left_out(self):
		with tempfile.TemporaryDirectory() as vTemp:
			vHere = Path(vTemp) / "here"
			vHere.mkdir()
			(vHere / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
			vGame = lambda name, client: type("Game", (), {"ID": name, "NAME": name, "CLIENT": client, "CLIENT_CRATE": name})()
			vKept, BUILD.GAMES = BUILD.GAMES, [vGame("here", vHere), vGame("gone", Path(vTemp) / "gone")]
			vAsked = os.environ.pop("AX_GAME", None)
			try:
				with contextlib.redirect_stderr(io.StringIO()) as vSaid:
					self.assertEqual([g.ID for g in BUILD.held("desktop")], ["here"])
					self.assertIn("gone", vSaid.getvalue())
					os.environ["AX_GAME"] = "gone"
					with self.assertRaises(SystemExit):
						BUILD.held("desktop")
			finally:
				BUILD.GAMES = vKept
				os.environ.pop("AX_GAME", None)
				if vAsked is not None:
					os.environ["AX_GAME"] = vAsked


class Guide(unittest.TestCase):
	"""docs/kernel/BUILD_YOUR_OWN_GAME.md says what a new game copies."""

	PAGE = (ROOT / "docs" / "kernel" / "BUILD_YOUR_OWN_GAME.md").read_text(encoding="utf-8")

	def test_the_versions_it_names_are_the_ones_here(self):
		vNamed = re.findall(r'`arbiter-x-[a-z-]+ = \{ path = "(?:\.\./)+([a-z/-]+)", version = "([0-9.]+)" \}', self.PAGE)
		self.assertEqual([vFolder for vFolder, _ in vNamed], ["kernel", "table"])
		for vFolder, vVersion in vNamed:
			vManifest = (ROOT / vFolder / "Cargo.toml").read_text(encoding="utf-8")
			vHere = re.search(r'^version = "([0-9.]+)"', vManifest, re.M).group(1)
			self.assertTrue(f"{vHere}.".startswith(f"{vVersion}."), f"{vFolder}: {vVersion}, here {vHere}")

	def test_what_zips_the_packs_is_told_as_it_is_called(self):
		vTold = re.findall(r"zip_packs\(([^)]*)\)", self.PAGE)
		self.assertTrue(vTold)
		for vWords in vTold:
			self.assertEqual(vWords, "run, folders, out")


if __name__ == "__main__":
	unittest.main()
