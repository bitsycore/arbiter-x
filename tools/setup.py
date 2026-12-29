#!/usr/bin/env python3
"""Sets up a machine to build and play the project: checks every tool, installs what is missing
(Homebrew on macOS, apt on Debian or Ubuntu, scoop on Windows), then says what is left to do by
hand. Safe to run again: what is there is left alone. Needs Python 3.9 or later itself (macOS: 3.9.6 comes
with xcode-select --install; Debian and Ubuntu have it; Windows: scoop install python).

	python3 ax.py setup              # the engine, the CLI, the desktop client
	python3 ax.py setup --web        # and the browser build (WASI SDK, wasm-bindgen, wasm-opt)
	python3 ax.py setup --android    # and the Android build (JDK, SDK, NDK, cargo-ndk)
	python3 ax.py setup --all        # all of it
	python3 ax.py setup --check ...  # only report, install nothing

What each part needs and why: CLAUDE.md ("Setup on a new machine"), docs/table/PLATFORMS.md
(Android), table/web/README.md (browser).
"""

import argparse
import glob
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import axgames  # noqa: E402
HOME = Path.home()
# The oldest Python every script runs on (ax.py verify checks them against it).
PYTHON_MIN = (3, 9)

# Versions the builds expect.
RUST_MIN = (1, 100)
NDK_VERSION = "28.2.13676358"
ANDROID_PLATFORM = "android-36"
BUILD_TOOLS_VERSION = "36.0.0"
WASI_SDK = "33.0"

OS = {"darwin": "macos", "linux": "linux", "win32": "windows"}.get(sys.platform, "other")
ARCH = "arm64" if platform.machine().lower() in ("arm64", "aarch64") else "x86_64"
EXE = ".exe" if OS == "windows" else ""

gCheck = False
gMissing = []


# ==================
# MARK: Helpers
# ==================

def note(label, text):
	print(f"  {label:<28} {text}")


def ok(label, detail=""):
	note(label, f"ok ({detail})" if detail else "ok")


def missing(label, how):
	note(label, f"MISSING: {how}")
	gMissing.append(f"  - {label}: {how}")


def has(tool):
	return shutil.which(tool) is not None


def run(*args, quiet=False):
	"""Runs a command found on the PATH (a .cmd or .exe on Windows too); True when it succeeds."""
	vTool = shutil.which(args[0]) or args[0]
	vOut = subprocess.DEVNULL if quiet else None
	try:
		vResult = subprocess.run([vTool, *[str(a) for a in args[1:]]], cwd=ROOT, stdout=vOut, stderr=vOut)
	except OSError:
		return False
	return vResult.returncode == 0


def output(*args):
	vTool = shutil.which(args[0])
	if not vTool:
		return ""
	vResult = subprocess.run([vTool, *[str(a) for a in args[1:]]], cwd=ROOT, capture_output=True, text=True)
	return (vResult.stdout + vResult.stderr).strip() if vResult.returncode == 0 else ""


def add_path(folder):
	folder = str(folder)
	if Path(folder).is_dir() and folder not in os.environ["PATH"].split(os.pathsep):
		os.environ["PATH"] = folder + os.pathsep + os.environ["PATH"]


def install(brew_name, apt_name, scoop_name):
	"""Installs a package with the platform's package manager (names per manager), unless
	--check."""
	if gCheck:
		return False
	if OS == "macos" and has("brew"):
		return run("brew", "install", *brew_name.split())
	if OS == "linux" and has("apt-get"):
		return run("sudo", "apt-get", "install", "-y", *apt_name.split())
	if OS == "windows" and has("scoop"):
		return run("scoop", "install", *scoop_name.split())
	return False


def need(tool, label, brew_name, apt_name, scoop_name):
	"""A tool on the PATH, installed when missing."""
	if has(tool):
		ok(label)
	elif install(brew_name, apt_name, scoop_name) and has(tool):
		ok(label, "installed")
	else:
		missing(label, f"install {tool} (brew install {brew_name} / apt install {apt_name} / scoop install {scoop_name})")


def version_key(name):
	return [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", str(name))]


def newest_name(pattern):
	vFound = sorted((Path(p).name for p in glob.glob(str(pattern))), key=version_key)
	return vFound[-1] if vFound else None


def rust_targets():
	return output("rustup", "target", "list", "--installed").split()


def rust_target(target, label):
	if not gCheck:
		run("rustup", "target", "add", target, quiet=True)
	if target in rust_targets():
		ok(label)
	else:
		missing(label, f"rustup target add {target}")


# ==================
# MARK: Core
# ==================

def core():
	print("Core")
	# The package manager itself.
	if OS == "macos":
		if run("xcode-select", "-p", quiet=True):
			ok("Xcode command line tools")
		else:
			missing("Xcode command line tools", "xcode-select --install (then run this again)")
		if has("brew"):
			ok("Homebrew")
		else:
			missing("Homebrew", "https://brew.sh (then run this again)")
	elif OS == "windows":
		if has("scoop"):
			ok("scoop")
		else:
			missing("scoop", "https://scoop.sh (then run this again)")

	# Rust (rustup, a recent stable, rustfmt and clippy).
	vRustDirs = ["/opt/homebrew/opt/rustup/bin", HOME / ".cargo" / "bin",
		HOME / "scoop" / "apps" / "rustup" / "current" / ".cargo" / "bin"]
	for vDir in vRustDirs:
		add_path(vDir)
	if not has("rustup") and not gCheck:
		if OS == "macos" and has("brew"):
			run("brew", "install", "rustup")
		elif OS == "windows" and has("scoop"):
			run("scoop", "install", "rustup")
		elif has("curl"):
			subprocess.run("curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path",
				shell=True)
		for vDir in vRustDirs:
			add_path(vDir)
	if has("rustup"):
		if not gCheck and "stable" not in output("rustup", "toolchain", "list"):
			run("rustup", "default", "stable")
		# The version rust-toolchain.toml pins, with rustfmt and clippy (rustup 1.28 or later
		# installs it from the file; older ones do on first use).
		if not gCheck:
			run("rustup", "toolchain", "install", quiet=True)
		vVersion = output("rustc", "--version").split(" ")[1:2]
		vVersion = vVersion[0] if vVersion else ""
		if vVersion and tuple(int(p) for p in vVersion.split(".")[:2]) >= RUST_MIN:
			ok("Rust", vVersion)
		elif not gCheck and run("rustup", "update", "stable", quiet=True) and run("rustup", "default", "stable", quiet=True):
			ok("Rust", f"{output('rustc', '--version').split(' ')[1]}, updated")
		else:
			missing(f"Rust {RUST_MIN[0]}.{RUST_MIN[1]} or later", "rustup update stable")
		if not gCheck:
			run("rustup", "component", "add", "rustfmt", "clippy", quiet=True)
		if "clippy" in output("rustup", "component", "list", "--installed"):
			ok("rustfmt, clippy")
		else:
			missing("rustfmt, clippy", "rustup component add rustfmt clippy")
	else:
		missing("rustup", "https://rustup.rs")

	# The rest of the core: CMake and Ninja for SDL (built from source).
	if sys.version_info >= PYTHON_MIN:
		ok("Python 3", platform.python_version())
	else:
		missing(f"Python {PYTHON_MIN[0]}.{PYTHON_MIN[1]} or later (this is {platform.python_version()})",
			"brew install python, apt install python3, scoop install python")
	need("cmake", "CMake", "cmake", "cmake", "cmake")
	need("ninja", "Ninja", "ninja", "ninja-build", "ninja")
	if OS == "linux":
		# SDL's build on Linux needs the windowing and sound headers.
		if gCheck or not has("apt-get"):
			note("SDL build headers", "see https://wiki.libsdl.org/SDL3/README-linux if SDL fails to build")
		elif run("sudo", "apt-get", "install", "-y", "build-essential", "pkg-config", "patchelf", "libx11-dev",
			"libxext-dev", "libxrandr-dev", "libxcursor-dev", "libxfixes-dev", "libxi-dev", "libxss-dev",
			"libxtst-dev", "libxkbcommon-dev", "libdrm-dev", "libgbm-dev", "libgl1-mesa-dev",
			"libgles2-mesa-dev", "libegl1-mesa-dev", "libdbus-1-dev", "libibus-1.0-dev", "libudev-dev",
			"libwayland-dev", "libdecor-0-dev", "libasound2-dev", "libpulse-dev", "libpipewire-0.3-dev",
			"libfontconfig1-dev", "libfreetype-dev", quiet=True):
			ok("SDL build headers", "installed")

	# A commit identity must be set: the repository's own, else the global one.
	vEmail = output("git", "config", "user.email")
	if vEmail:
		ok("git identity", f"{output('git', 'config', 'user.name')} <{vEmail}>")
	else:
		missing("git identity", "git config user.name NAME && git config user.email EMAIL")


# ==================
# MARK: Browser
# ==================

def web():
	print("\nBrowser (table/web/README.md)")
	if has("rustup"):
		rust_target("wasm32-unknown-unknown", "wasm32 target")
	# The WASI SDK: Skia is compiled with its clang.
	vClang = f"clang{EXE}"
	vCandidates = [os.environ.get("WASI_SDK_PATH", ""), "/opt/wasi-sdk",
		*sorted(glob.glob(str(HOME / ".local" / "share" / "wasi-sdk-33*")))]
	vWasi = next((Path(c) for c in vCandidates if c and (Path(c) / "bin" / vClang).is_file()), None)
	if not vWasi and not gCheck and OS != "other":
		vName = f"wasi-sdk-{WASI_SDK}-{ARCH}-{OS}"
		vUrl = f"https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-{WASI_SDK.split('.')[0]}/{vName}.tar.gz"
		print(f"  downloading {vUrl}")
		vShare = HOME / ".local" / "share"
		vShare.mkdir(parents=True, exist_ok=True)
		try:
			with urllib.request.urlopen(vUrl) as vResponse, tarfile.open(fileobj=vResponse, mode="r|gz") as vTar:
				# The safe extraction filter: Python 3.12, 3.11.4, 3.10.12 and 3.9.17 (not macOS's 3.9.6).
				if hasattr(tarfile, "tar_filter"):
					vTar.extractall(vShare, filter="tar")
				else:
					vTar.extractall(vShare)
			vWasi = vShare / vName
		except Exception as vError:
			print(f"  download failed: {vError}")
	if vWasi and (vWasi / "bin" / vClang).is_file():
		ok("WASI SDK", vWasi)
	else:
		missing(f"WASI SDK {WASI_SDK}", "https://github.com/WebAssembly/wasi-sdk/releases, unpack into ~/.local/share")
	# wasm-bindgen-cli at the crate's version in the client's lock file.
	vLock = (ROOT / "table" / "Cargo.lock").read_text()
	vMatch = re.search(r'^name = "wasm-bindgen"\nversion = "(.*)"', vLock, re.M)
	if not vMatch:
		sys.exit("no wasm-bindgen crate in table/Cargo.lock: cannot tell which wasm-bindgen-cli to install")
	vWanted = vMatch.group(1)
	vCurrent = output("wasm-bindgen", "--version").split(" ")[1:2]
	vCurrent = vCurrent[0] if vCurrent else ""
	if vCurrent == vWanted:
		ok("wasm-bindgen-cli", vCurrent)
	elif not gCheck and has("cargo") and run("cargo", "install", "wasm-bindgen-cli", "--version", vWanted, "--locked"):
		ok("wasm-bindgen-cli", f"{vWanted}, installed")
	else:
		missing(f"wasm-bindgen-cli {vWanted}", f"cargo install wasm-bindgen-cli --version {vWanted} --locked")
	# Binaryen's wasm-opt shrinks the module (the build goes on without it, larger).
	need("wasm-opt", "Binaryen (wasm-opt)", "binaryen", "binaryen", "binaryen")


# ==================
# MARK: Android
# ==================

def javac_works():
	return has("javac") and run("javac", "-version", quiet=True)


def android():
	print("\nAndroid (docs/table/PLATFORMS.md section 5)")
	# A JDK: javac and keytool (Homebrew's OpenJDK is keg-only: its bin goes first on the PATH).
	vJdkDirs = ["/opt/homebrew/opt/openjdk/bin", "/usr/local/opt/openjdk/bin"]
	for vDir in vJdkDirs:
		add_path(vDir)
	if not javac_works():
		install("openjdk", "openjdk-21-jdk-headless", "temurin-lts-jdk")
		for vDir in vJdkDirs:
			add_path(vDir)
	if javac_works():
		ok("JDK", output("javac", "-version"))
	else:
		missing("JDK", "brew install openjdk / apt install openjdk-21-jdk-headless / scoop install temurin-lts-jdk")
	# The SDK: where Android Studio puts it, else ANDROID_HOME.
	vEnvSdk = os.environ.get("ANDROID_HOME")
	if vEnvSdk:
		vSdk = Path(vEnvSdk)
	elif OS == "macos":
		vSdk = HOME / "Library" / "Android" / "sdk"
	elif OS == "windows":
		vSdk = Path(os.environ.get("LOCALAPPDATA", HOME)) / "Android" / "Sdk"
	else:
		vSdk = HOME / "Android" / "Sdk"
	# sdkmanager: the SDK's own command line tools, else one on the PATH (installed if none).
	vName = "sdkmanager.bat" if OS == "windows" else "sdkmanager"
	vCandidates = [vSdk / "cmdline-tools" / "latest" / "bin" / vName,
		*sorted(vSdk.glob(f"cmdline-tools/*/bin/{vName}"))]
	vManager = next((str(c) for c in vCandidates if c.is_file()), None)
	if not vManager:
		if not has("sdkmanager") and not gCheck:
			if OS == "macos" and has("brew"):
				run("brew", "install", "--cask", "android-commandlinetools")
			elif OS == "linux" and has("apt-get"):
				run("sudo", "apt-get", "install", "-y", "sdkmanager")
			elif OS == "windows" and has("scoop"):
				run("scoop", "bucket", "add", "extras", quiet=True)
				run("scoop", "install", "android-clt")
		vManager = shutil.which("sdkmanager")
	if vManager and not gCheck:
		vSdk.mkdir(parents=True, exist_ok=True)
		print("  accepting the SDK licenses is yours: sdkmanager asks below if it needs to")
		subprocess.run([vManager, f"--sdk_root={vSdk}", "--licenses"])
		subprocess.run([vManager, f"--sdk_root={vSdk}", "platform-tools", f"platforms;{ANDROID_PLATFORM}",
			f"build-tools;{BUILD_TOOLS_VERSION}", f"ndk;{NDK_VERSION}"], stdout=subprocess.DEVNULL)
	if (vSdk / "platform-tools").is_dir():
		ok("Android SDK", vSdk)
	else:
		missing("Android SDK", f'Android Studio, or sdkmanager --sdk_root={vSdk} "platform-tools"')
	for vLabel, vFolder, vPackage in (("Android platform", "platforms", f"platforms;{ANDROID_PLATFORM}"),
		("Android build-tools", "build-tools", f"build-tools;{BUILD_TOOLS_VERSION}"),
		("Android NDK", "ndk", f"ndk;{NDK_VERSION}")):
		vNewest = newest_name(vSdk / vFolder / "*")
		if vNewest or (vFolder == "ndk" and os.environ.get("ANDROID_NDK_HOME")):
			ok(vLabel, vNewest or os.environ["ANDROID_NDK_HOME"])
		else:
			missing(vLabel, f'sdkmanager --sdk_root={vSdk} "{vPackage}"')
	if has("rustup"):
		rust_target("aarch64-linux-android", "Android Rust target")
	if has("cargo-ndk"):
		ok("cargo-ndk")
	elif not gCheck and has("cargo") and run("cargo", "install", "cargo-ndk", "--locked"):
		ok("cargo-ndk", "installed")
	else:
		missing("cargo-ndk", "cargo install cargo-ndk --locked")
	if not vEnvSdk and OS == "linux":
		note("ANDROID_HOME", f"build.py apk finds {vSdk} itself; set ANDROID_HOME for another place")


# ==================
# MARK: Main
# ==================

def main():
	global gCheck
	vParser = argparse.ArgumentParser(description="Checks and installs every tool the builds need.")
	vParser.add_argument("--web", action="store_true", help="and the browser build")
	vParser.add_argument("--android", action="store_true", help="and the Android build")
	vParser.add_argument("--all", action="store_true", help="all of it")
	vParser.add_argument("--check", action="store_true", help="only report, install nothing")
	vArgs = vParser.parse_args()
	gCheck = vArgs.check
	print(f"== Arbiter X setup ({OS}, {ARCH}){', check only' if gCheck else ''}\n")
	core()
	if vArgs.web or vArgs.all:
		web()
	if vArgs.android or vArgs.all:
		android()
	print()
	if gMissing:
		print("Still to do by hand:")
		print("\n".join(gMissing))
		print("\nThen run this again.")
		sys.exit(1)
	print("All set. Next:")
	if OS != "windows":
		print('  export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"   # once, in your shell profile')
	print("  python3 ax.py verify              # every check (builds everything once)")
	print("  cd table && cargo run --release -p arbiter-x-table-desktop   # the graphical client")
	if vArgs.web or vArgs.all:
		print("  python3 ax.py table web --serve     # the browser version")
	if vArgs.android or vArgs.all:
		print("  python3 ax.py table apk --install  # the phone (USB debugging on)")
	for vGame in axgames.having("SETUP_NOTE"):
		print(f"  {vGame.SETUP_NOTE}")


if __name__ == "__main__":
	main()
