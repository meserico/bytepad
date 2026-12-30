#!/usr/bin/env python3
import argparse
import datetime
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MANIFEST = ROOT / "Cargo.toml"
TARGET = Path(os.environ.get("PAD_TARGET", ROOT / "target"))
ARTIFACTS = ROOT / "artifacts"
PACKAGING = ROOT / "packaging"
PLUGINS = ROOT / "plugins"

APP_NAME = "BytePad"
EXECUTABLE = "bytepad"
APP_ID = "com.meserico.bytepad"
REPOSITORY = "meserico/bytepad"
WASM_TARGET = "wasm32-unknown-unknown"
RELEASE_WORKFLOW = "release.yml"
SITE_WORKFLOW = "pages.yml"
CHECKSUMS = "SHA256SUMS"
SYSTEMS = {"Linux": "linux", "Darwin": "macos", "Windows": "windows"}
ARCHITECTURES = {
    "linux": {"x86_64": "x86_64-unknown-linux-gnu", "aarch64": "aarch64-unknown-linux-gnu"},
    "macos": {"arm64": "aarch64-apple-darwin", "x86_64": "x86_64-apple-darwin"},
    "windows": {"x86_64": "x86_64-pc-windows-msvc", "arm64": "aarch64-pc-windows-msvc"},
}
PACKAGE_SUFFIXES = {"macos": ".dmg", "windows": "-setup.exe"}
RELEASE_PACKAGES = (("linux", "x86_64"), ("linux", "aarch64"), ("macos", "arm64"), ("macos", "x86_64"), ("windows", "x86_64"))


def package_name(version, system, architecture):
    if system == "linux":
        return f"{APP_NAME}-{version}-{architecture}.AppImage"
    return f"{APP_NAME}-{version}-{system}-{architecture}{PACKAGE_SUFFIXES[system]}"


def megabytes(size):
    return f"{size / 1_048_576:.1f} MB"


class Console:
    automatic = False

    def step(self, message):
        print(f"\n\033[1;34m==>\033[0m {message}", flush=True)

    def info(self, message):
        print(f"    {message}", flush=True)

    def fail(self, message):
        print(f"\n\033[1;31mError:\033[0m {message}", file=sys.stderr)
        sys.exit(1)

    def ask(self, prompt):
        return input(f"{prompt}: ").strip()

    def confirm(self, prompt, default=True):
        if self.automatic:
            self.info(f"{prompt} yes")
            return True
        answer = input(f"{prompt} [{'Y/n' if default else 'y/N'}]: ").strip().lower()
        return default if not answer else answer in ("y", "yes")

    def choose(self, prompt, options):
        for index, option in enumerate(options, start=1):
            print(f"  {index:>2}) {option}")
        while True:
            answer = input(f"{prompt} [1-{len(options)}]: ").strip()
            if answer.isdigit() and 1 <= int(answer) <= len(options):
                return int(answer) - 1


class Shell:
    def __init__(self, console):
        self.console = console

    def run(self, command, capture=False, environment=None, cwd=ROOT):
        command = [str(part) for part in command]
        self.console.info(f"$ {' '.join(command)}")
        self.require(command[0])
        result = subprocess.run(command, cwd=cwd, text=True, capture_output=capture,
                                env={**os.environ, **(environment or {})})
        if result.returncode != 0:
            if capture:
                sys.stderr.write(result.stdout + result.stderr)
            self.console.fail(f"command exited with code {result.returncode}")
        return result.stdout if capture else ""

    def succeeds(self, command):
        return subprocess.run([str(part) for part in command], cwd=ROOT, capture_output=True).returncode == 0

    def require(self, tool):
        if shutil.which(tool) is None:
            self.console.fail(f"'{tool}' is not installed or not on PATH")


class ProjectVersion:
    PATTERN = re.compile(r'(\[workspace\.package\]\s*\nversion = ")([^"]+)(")')

    def __init__(self, shell, console):
        self.shell = shell
        self.console = console

    def current(self):
        match = self.PATTERN.search(MANIFEST.read_text(encoding="utf-8"))
        if match is None:
            self.console.fail(f"no workspace version in {MANIFEST.name}")
        return match.group(2)

    def bumped(self, part):
        major, minor, patch = (int(piece) for piece in self.current().split("-")[0].split("."))
        return {"major": f"{major + 1}.0.0", "minor": f"{major}.{minor + 1}.0", "patch": f"{major}.{minor}.{patch + 1}"}[part]

    def write(self, version):
        if not re.fullmatch(r"\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?", version):
            self.console.fail(f"invalid version: {version}")
        text = MANIFEST.read_text(encoding="utf-8")
        MANIFEST.write_text(self.PATTERN.sub(rf"\g<1>{version}\g<3>", text, count=1), encoding="utf-8", newline="\n")
        self.shell.run(["cargo", "update", "--workspace", "--offline", "--quiet"])


class Cargo:
    def __init__(self, shell, console):
        self.shell = shell
        self.console = console

    def run_app(self, release, arguments):
        os.environ["BYTEPAD_PLUGINS"] = str(self.plugins())
        command = ["cargo", "run", "-p", EXECUTABLE, *(["--release"] if release else []), "--", *arguments]
        return subprocess.call(command, cwd=ROOT)

    def build(self, release=False, target=None):
        self.console.step(f"Building {APP_NAME} ({'release' if release else 'debug'}{', ' + target if target else ''})")
        command = ["cargo", "build", "-p", EXECUTABLE]
        command += ["--release"] if release else []
        command += ["--target", target] if target else []
        self.shell.run(command)
        suffix = ".exe" if platform.system() == "Windows" else ""
        folder = TARGET / target if target else TARGET
        binary = folder / ("release" if release else "debug") / f"{EXECUTABLE}{suffix}"
        self.console.info(f"{binary.relative_to(ROOT)}  {megabytes(binary.stat().st_size)}")
        return binary

    def require_wasm(self):
        if shutil.which("rustup") and WASM_TARGET not in self.shell.run(["rustup", "target", "list", "--installed"], capture=True):
            self.add_target(WASM_TARGET)

    def add_target(self, target):
        if shutil.which("rustup"):
            self.shell.run(["rustup", "target", "add", target])

    def test(self, package=None, pattern=None):
        self.require_wasm()
        self.console.step("Running the tests")
        command = ["cargo", "test", *(["-p", package] if package else ["--workspace"])]
        self.shell.run(command + ([pattern] if pattern else []))

    def lint(self):
        self.console.step("Checking the format and the lints")
        self.shell.run(["cargo", "fmt", "--all", "--check"])
        self.shell.run(["cargo", "clippy", "--workspace", "--all-targets"])

    def format(self):
        self.shell.run(["cargo", "fmt", "--all"])

    def plugins(self):
        self.require_wasm()
        names = sorted(path.parent.name for path in PLUGINS.glob("*/plugin.toml"))
        self.console.step(f"Building {len(names)} plugins")
        command = ["cargo", "build", "--quiet", "--profile", "plugin", "--target", WASM_TARGET, "--target-dir", TARGET / "plugins"]
        self.shell.run(command + [part for name in names for part in ("-p", name)])
        folder = TARGET / "bundled-plugins"
        shutil.rmtree(folder, ignore_errors=True)
        for name in names:
            (folder / name).mkdir(parents=True)
            shutil.copy(PLUGINS / name / "plugin.toml", folder / name)
            module = f"{name.replace('-', '_')}.wasm"
            shutil.copy(TARGET / "plugins" / WASM_TARGET / "plugin" / module, folder / name)
        shutil.copytree(PLUGINS / "locales", folder / "locales")
        size = sum(path.stat().st_size for path in folder.rglob("*") if path.is_file())
        self.console.info(f"{folder.relative_to(ROOT)}  {megabytes(size)}")
        return folder

    def clean(self, everything):
        before = shutil.disk_usage(ROOT).free
        for path in [ARTIFACTS, *([] if everything else [TARGET / "debug" / "incremental"])]:
            shutil.rmtree(path, ignore_errors=True)
        if everything:
            self.shell.run(["cargo", "clean", "--quiet"])
        self.console.info(f"{megabytes(max(0, shutil.disk_usage(ROOT).free - before))} freed")


class AppleSigning:
    IDENTITY = re.compile(r'"(Developer ID Application: [^"]+ \(([A-Z0-9]{10})\))"')
    AD_HOC = "-"

    def __init__(self, shell, console):
        self.shell = shell
        self.console = console
        self.required = os.environ.get("CI") == "true"
        self.identity, self.team = self.find_identity()

    def find_identity(self):
        listing = self.shell.run(["security", "find-identity", "-v", "-p", "codesigning"], capture=True)
        found = sorted(set(self.IDENTITY.findall(listing)))
        wanted = os.environ.get("BYTEPAD_TEAM_ID")
        if wanted:
            found = [entry for entry in found if entry[1] == wanted]
        if len(found) > 1:
            self.console.fail("several Developer ID certificates in the keychain: choose one with BYTEPAD_TEAM_ID")
        if found:
            return found[0]
        if self.required or wanted:
            self.console.fail("no Developer ID Application certificate in the keychain")
        self.console.info("no Developer ID certificate: the app is signed for this Mac only")
        return self.AD_HOC, None

    def sign_app(self, app):
        timestamp = "--timestamp" if self.team else "--timestamp=none"
        self.shell.run(["codesign", "--force", timestamp, "--options", "runtime", "--sign", self.identity, app])
        self.shell.run(["codesign", "--verify", "--deep", "--strict", app])

    def finish(self, package):
        if self.team is None:
            return
        self.shell.run(["codesign", "--force", "--timestamp", "--sign", self.identity, package])
        account, password = os.environ.get("APPLE_ID"), os.environ.get("APPLE_PASSWORD")
        if account and password:
            self.notarize(package, ["--apple-id", account, "--password", password, "--team-id", self.team])
        elif self.required:
            self.console.fail("APPLE_ID or APPLE_PASSWORD is empty")
        else:
            self.console.info("APPLE_ID and APPLE_PASSWORD are not set: the package is not notarized")

    def notarize(self, package, credentials):
        self.console.step(f"Notarizing {package.name}")
        result = self.notary("submit", package, "--wait", "--timeout", "45m", "--output-format", "json", *credentials)
        try:
            answer = json.loads(result.stdout)
        except json.JSONDecodeError:
            self.console.fail(f"notarytool failed: {(result.stderr or result.stdout).strip()}")
        if answer.get("status") != "Accepted":
            details = self.notary("log", answer["id"], *credentials).stdout if "id" in answer else ""
            self.console.fail(f"notarization {answer.get('status', 'failed')}: {answer.get('message', '')}\n{details}")
        self.shell.run(["xcrun", "stapler", "staple", package])

    @staticmethod
    def notary(*arguments):
        return subprocess.run(["xcrun", "notarytool", *map(str, arguments)], capture_output=True, text=True)


class Packager:
    def __init__(self, shell, console, cargo):
        self.shell = shell
        self.console = console
        self.cargo = cargo
        self.system = SYSTEMS.get(platform.system())

    def native_architecture(self):
        machine = platform.machine().lower()
        if machine in ("amd64", "x86_64"):
            return "x86_64"
        return "aarch64" if self.system == "linux" else "arm64"

    def build(self, version, architecture=None):
        if self.system is None:
            self.console.fail(f"packages cannot be built on {platform.system()}")
        architecture = architecture or self.native_architecture()
        target = ARCHITECTURES[self.system].get(architecture)
        if target is None:
            self.console.fail(f"unknown architecture: {architecture} (use {', '.join(ARCHITECTURES[self.system])})")
        native = architecture == self.native_architecture()
        if not native:
            self.cargo.add_target(target)
        binary = self.cargo.build(release=True, target=None if native else target)
        staging = ARTIFACTS / "staging" / f"{self.system}-{architecture}" / APP_NAME
        shutil.rmtree(staging.parent, ignore_errors=True)
        staging.mkdir(parents=True)
        package = ARTIFACTS / package_name(version, self.system, architecture)
        package.unlink(missing_ok=True)
        self.console.step(f"Packaging {package.name}")
        self.plugins = self.cargo.plugins()
        getattr(self, f"package_{self.system}")(binary, version, staging, package)
        shutil.rmtree(staging.parent)
        self.console.info(f"{package.relative_to(ROOT)}  {megabytes(package.stat().st_size)}")
        return package

    def documents(self, folder):
        shutil.copy(ROOT / "README.md", folder)
        shutil.copy(ROOT / "LICENSE", folder / "LICENSE.txt")
        licenses = folder / "font-licenses"
        licenses.mkdir()
        for source in (ROOT / "crates" / "bytepad" / "assets" / "fonts").glob("*.txt"):
            shutil.copy(source, licenses)

    def package_linux(self, binary, version, staging, package):
        shutil.copytree(self.plugins, staging / "usr" / "share" / EXECUTABLE / "plugins")
        AppImage(self.shell, self.console).build(binary, version, staging, package)

    def package_windows(self, binary, version, staging, package):
        shutil.copy2(binary, staging / f"{APP_NAME}.exe")
        self.documents(staging)
        shutil.copytree(self.plugins, staging / "plugins")
        self.installer(version, staging, package)

    def installer(self, version, files, package):
        found = shutil.which("makensis") or Path(os.environ.get("ProgramFiles(x86)", "")) / "NSIS" / "makensis.exe"
        if not Path(found).is_file():
            self.console.fail("makensis is not installed: run 'choco install nsis'")
        self.shell.run([found, "-V2", "-INPUTCHARSET", "UTF8", f"-DVERSION={version}", f"-DNUMERIC={version.split('-')[0]}",
                        f"-DSRCDIR={files}", f"-DOUTFILE={package}", f"-DICON={PACKAGING / 'icon.ico'}",
                        PACKAGING / "windows" / "bytepad.nsi"])

    def test_installer(self, package):
        folder = Path(os.environ["ProgramFiles"]) / APP_NAME
        if folder.exists():
            self.console.fail(f"{folder} exists: uninstall {APP_NAME} first")
        program = folder / f"{APP_NAME}.exe"
        self.shell.run([package, "/S"])
        self.shell.run([program, "--version"])
        self.test_window(program)
        self.shell.run([folder / "Uninstall.exe", "/S"])
        for _ in range(30):
            if not folder.exists():
                break
            time.sleep(1)
        if folder.exists():
            self.console.fail(f"{folder} was not removed")
        self.console.info("installed, started and uninstalled")

    def test_window(self, program):
        process = subprocess.Popen([program])
        try:
            query = f"(Get-Process -Id {process.pid}).MainWindowTitle"
            for _ in range(30):
                time.sleep(1)
                if process.poll() is not None:
                    self.console.fail(f"{APP_NAME} ended with code {process.returncode} instead of opening its window")
                if APP_NAME in self.shell.run(["powershell", "-NoProfile", "-Command", query], capture=True):
                    self.console.info("the window opens")
                    return
            self.console.fail(f"{APP_NAME} did not open its window")
        finally:
            process.kill()
            process.wait()

    def package_macos(self, binary, version, staging, package):
        contents = staging / f"{APP_NAME}.app" / "Contents"
        for folder in ("MacOS", "Resources"):
            (contents / folder).mkdir(parents=True)
        shutil.copy2(binary, contents / "MacOS" / EXECUTABLE)
        shutil.copytree(self.plugins, contents / "Resources" / "plugins")
        info = (PACKAGING / "macos" / "Info.plist").read_text(encoding="utf-8")
        (contents / "Info.plist").write_text(info.replace("@VERSION@", version), encoding="utf-8")
        iconset = staging.parent / f"{APP_NAME}.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                name = f"icon_{size}x{size}{'@2x' if scale == 2 else ''}.png"
                pixels = str(size * scale)
                self.shell.run(["sips", "-z", pixels, pixels, PACKAGING / "icon.png", "--out", iconset / name], capture=True)
        self.shell.run(["iconutil", "-c", "icns", iconset, "-o", contents / "Resources" / f"{APP_NAME}.icns"])
        signing = AppleSigning(self.shell, self.console)
        signing.sign_app(staging / f"{APP_NAME}.app")
        self.documents(staging)
        (staging / "Applications").symlink_to("/Applications")
        self.shell.run(["hdiutil", "create", "-volname", APP_NAME, "-srcfolder", staging, "-format", "UDZO", "-ov", package])
        signing.finish(package)

    def test_disk_image(self, package):
        signed = os.environ.get("CI") == "true"
        if signed:
            self.shell.run(["xcrun", "stapler", "validate", package])
        with tempfile.TemporaryDirectory() as folder:
            volume, app = Path(folder) / "volume", Path(folder) / f"{APP_NAME}.app"
            self.shell.run(["hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", volume, package])
            try:
                self.shell.run(["ditto", volume / app.name, app])
            finally:
                self.shell.run(["hdiutil", "detach", "-force", volume])
            if signed:
                self.shell.run(["codesign", "--verify", "--deep", "--strict", "--check-notarization", "-R=notarized", app])
            program = app / "Contents" / "MacOS" / EXECUTABLE
            self.shell.run([program, "--version"])
            window = subprocess.Popen([program])
            time.sleep(10)
            if window.poll() is not None:
                self.console.fail(f"{APP_NAME} closed by itself with code {window.returncode}")
            self.shell.succeeds(["screencapture", "-x", ARTIFACTS / "smoke-test.png"])
            window.terminate()
            window.wait()
        self.console.info("mounted, copied and started; artifacts/smoke-test.png shows the screen")

    def checksums(self):
        packages = sorted(path for path in ARTIFACTS.glob(f"{APP_NAME}-*") if path.is_file())
        if not packages:
            self.console.fail(f"no packages in {ARTIFACTS.relative_to(ROOT)}")
        lines = []
        for path in packages:
            with path.open("rb") as handle:
                lines.append(f"{hashlib.file_digest(handle, 'sha256').hexdigest()}  {path.name}\n")
        (ARTIFACTS / CHECKSUMS).write_text("".join(lines), encoding="utf-8", newline="\n")
        self.console.info("".join(lines).strip().replace("\n", "\n    "))


class AppImage:
    SOURCES = PACKAGING / "linux"
    TOOL = "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-{arch}.AppImage"
    TOOL_SHA256 = {
        "x86_64": "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0",
        "aarch64": "f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158",
    }
    RUNTIME_LIBRARIES = ("libXcursor.so.1", "libXi.so.6", "libXrandr.so.2",
                         "libXrender.so.1", "libwayland-cursor.so.0", "libwayland-egl.so.1")
    KEYBOARD_LIBRARIES = ("libxkbcommon.so.0", "libxkbcommon-x11.so.0")
    SYSTEM_LIBRARIES = re.compile(
        r"^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|util|stdc\+\+|gcc_s|GL|EGL|GLX|GLdispatch|OpenGL|drm|gbm|X11|X11-xcb|xcb"
        r"|wayland-client|fontconfig|freetype|harfbuzz|expat|uuid|z))\.so")
    APP_RUN = f"""#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
found=$(PATH="$PATH:/sbin:/usr/sbin" ldconfig -p 2>/dev/null | grep -E '64' | grep -oE 'libxkbcommon(-x11)?\\.so\\.0' | sort -u | wc -l)
if [ "$found" -ne 2 ]; then
    export BYTEPAD_HOST_LIBRARY_PATH="${{LD_LIBRARY_PATH:-}}"
    export LD_LIBRARY_PATH="$here/usr/lib/keyboard${{LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}}"
fi
exec "$here/usr/bin/{EXECUTABLE}" "$@"
"""

    def __init__(self, shell, console):
        self.shell = shell
        self.console = console

    @staticmethod
    def install(source, target, mode=0o644):
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
        target.chmod(mode)

    def find_library(self, name):
        listing = self.shell.run([shutil.which("ldconfig") or "/sbin/ldconfig", "-p"], capture=True)
        wanted = {"x86_64": "x86-64", "aarch64": "AArch64"}[platform.machine()]
        for line in listing.splitlines():
            fields = line.split()
            if fields and fields[0] == name and wanted in line:
                return Path(fields[-1]).resolve()
        self.console.fail(f"{name} is not installed on this machine")

    def bundle_libraries(self, names, folder):
        def needed(path):
            return self.shell.run(["patchelf", "--print-needed", path], capture=True).split()

        queue = list(names)
        while queue:
            name = queue.pop()
            target = folder / name
            if self.SYSTEM_LIBRARIES.match(name) or target.exists():
                continue
            self.install(self.find_library(name), target)
            self.shell.run(["patchelf", "--set-rpath", "$ORIGIN", target])
            queue += needed(target)

    def tool(self, architecture):
        path = TARGET / f"appimagetool-1.9.1-{architecture}"
        if not path.exists():
            self.console.info("Downloading appimagetool")
            with urllib.request.urlopen(self.TOOL.format(arch=architecture)) as response:
                path.write_bytes(response.read())
        if hashlib.sha256(path.read_bytes()).hexdigest() != self.TOOL_SHA256[architecture]:
            path.unlink()
            self.console.fail("appimagetool has an unexpected checksum")
        path.chmod(0o755)
        return path

    def build(self, binary, version, app, package):
        architecture = platform.machine()
        share = app / "usr" / "share"
        program = app / "usr" / "bin" / EXECUTABLE
        self.install(binary, program, 0o755)
        self.bundle_libraries(self.RUNTIME_LIBRARIES, app / "usr" / "lib")
        self.bundle_libraries(self.KEYBOARD_LIBRARIES, app / "usr" / "lib" / "keyboard")
        self.shell.run(["patchelf", "--set-rpath", "$ORIGIN/../lib", program])
        desktop = self.SOURCES / f"{APP_ID}.desktop"
        for target in (app, share / "applications"):
            self.install(desktop, target / desktop.name)
        metainfo = share / "metainfo" / f"{APP_ID}.appdata.xml"
        metainfo.parent.mkdir(parents=True)
        text = (self.SOURCES / f"{APP_ID}.metainfo.xml").read_text(encoding="utf-8")
        text = text.replace("@VERSION@", version).replace("@DATE@", datetime.date.today().isoformat())
        metainfo.write_text(text, encoding="utf-8")
        icons = share / "icons" / "hicolor"
        for icon in sorted((self.SOURCES / "icons").glob("*.png")):
            self.install(icon, icons / f"{icon.stem}x{icon.stem}" / "apps" / f"{APP_ID}.png")
        self.install(self.SOURCES / f"{APP_ID}.svg", icons / "scalable" / "apps" / f"{APP_ID}.svg")
        for name in (f"{APP_ID}.png", ".DirIcon"):
            self.install(self.SOURCES / "icons" / "256.png", app / name)
        self.install(ROOT / "LICENSE", share / "doc" / EXECUTABLE / "LICENSE")
        for source in (ROOT / "crates" / "bytepad" / "assets" / "fonts").glob("*.txt"):
            self.install(source, share / "doc" / EXECUTABLE / source.name)
        (app / "AppRun").write_text(self.APP_RUN, encoding="utf-8")
        (app / "AppRun").chmod(0o755)
        self.shell.run(["desktop-file-validate", desktop])
        self.shell.run(["appstreamcli", "validate", "--no-net", metainfo])
        owner, name = REPOSITORY.split("/")
        update = f"gh-releases-zsync|{owner}|{name}|latest|{APP_NAME}-*-{architecture}.AppImage.zsync"
        self.shell.require("zsyncmake")
        self.shell.run([self.tool(architecture), "--no-appstream", "-u", update, app, package], cwd=ARTIFACTS,
                       environment={"ARCH": architecture, "APPIMAGE_EXTRACT_AND_RUN": "1"})
        if not package.with_name(f"{package.name}.zsync").is_file():
            self.console.fail(f"{package.name}.zsync was not written")


class Container:
    def __init__(self, shell, console):
        self.shell = shell
        self.console = console
        self.engine = next((name for name in ("podman", "docker") if shutil.which(name)), None)

    def run(self, purpose, options, command):
        if self.engine is None:
            self.console.fail("podman or docker is needed")
        image = f"{EXECUTABLE}-{purpose}"
        recipe = PACKAGING / "linux" / f"{purpose}.Containerfile"
        self.console.step(f"Preparing the {purpose} container")
        self.shell.run([self.engine, "build", "-q", "-t", image, "-f", recipe, PACKAGING / "linux"])
        user = ["--user", f"{os.getuid()}:{os.getgid()}"] if self.engine == "docker" else []
        self.shell.run([self.engine, "run", "--rm", "--security-opt", "label=disable", *user, *options, image, *command])

    def package(self):
        cache = TARGET / "container"
        (cache / "registry").mkdir(parents=True, exist_ok=True)
        self.run("build", ["-v", f"{ROOT}:{ROOT}", "-w", ROOT, "-v", f"{cache / 'registry'}:/cargo/registry",
                           "-e", f"PAD_TARGET={cache}", "-e", f"CARGO_TARGET_DIR={cache}"],
                 ["python3", ROOT / "pad-cmd.py", "package", "--native"])

    def smoke_test(self, package):
        self.run("test", ["--network", "none", "-v", f"{package}:/app.AppImage:ro", "-v", f"{ARTIFACTS}:/out",
                          "-v", f"{PACKAGING / 'linux' / 'smoke-test.sh'}:/smoke-test.sh:ro"], ["bash", "/smoke-test.sh"])
        self.console.info("artifacts/smoke-test.png shows the window")


class Git:
    RELEASE_BRANCH = "main"

    def __init__(self, shell, console):
        self.shell = shell
        self.console = console

    def require_release_branch(self):
        branch = self.shell.run(["git", "rev-parse", "--abbrev-ref", "HEAD"], capture=True).strip()
        if branch != self.RELEASE_BRANCH:
            self.console.fail(f"releases are made from '{self.RELEASE_BRANCH}', but the current branch is '{branch}': "
                              f"run 'git switch {self.RELEASE_BRANCH} && git pull' first")

    def require_new_tag(self, version):
        tag = f"v{version}"
        local = self.shell.succeeds(["git", "rev-parse", "-q", "--verify", f"refs/tags/{tag}"])
        if local or self.shell.run(["git", "ls-remote", "--tags", "origin", f"refs/tags/{tag}"], capture=True).strip():
            self.console.fail(f"tag {tag} already exists")

    def commit_and_tag(self, version, push, everything):
        self.shell.run(["git", "add", "--all"] if everything else ["git", "add", "Cargo.toml", "Cargo.lock"])
        if not self.shell.succeeds(["git", "diff", "--cached", "--quiet"]):
            self.shell.run(["git", "commit", "-m", f"Version {version}"])
        self.shell.run(["git", "tag", "-a", f"v{version}", "-m", f"{APP_NAME} {version}"])
        if push:
            self.shell.run(["git", "push", "--atomic", "origin", self.RELEASE_BRANCH, f"v{version}"])


class GitHubRelease:
    def __init__(self, shell, console):
        self.shell = shell
        self.console = console

    def query(self, *command):
        return json.loads(self.shell.run(["gh", *command], capture=True) or "null")

    def wait_for_packages(self, tag):
        for _ in range(12):
            runs = self.query("run", "list", "--workflow", RELEASE_WORKFLOW, "--branch", tag, "--limit", "1",
                              "--json", "databaseId,status,conclusion")
            if runs:
                break
            time.sleep(5)
        else:
            self.console.fail(f"no {RELEASE_WORKFLOW} run for {tag}: create it with 'pad-cmd.py bump … --push'")
        run = runs[0]
        if run["status"] != "completed":
            self.console.step(f"Waiting for the packages of {tag}")
            self.shell.run(["gh", "run", "watch", run["databaseId"], "--exit-status", "--interval", "15"])
        elif run["conclusion"] != "success":
            self.console.fail(f"the packages of {tag} failed: gh run view {run['databaseId']} --log-failed")

    def publish(self, version, notes_file, prerelease):
        tag = f"v{version}"
        self.wait_for_packages(tag)
        release = self.query("release", "view", tag, "--json", "isDraft,assets,url")
        if not release["isDraft"]:
            self.console.fail(f"release {tag} is already public: {release['url']}")
        assets = {asset["name"]: asset["size"] for asset in release["assets"]}
        expected = [package_name(version, *package) for package in RELEASE_PACKAGES] + [CHECKSUMS]
        expected += [f"{name}.zsync" for name in expected if name.endswith(".AppImage")]
        missing = [name for name in expected if name not in assets]
        if missing:
            self.console.fail(f"the draft release misses {', '.join(missing)}")
        self.console.step(f"Release {APP_NAME} {version}")
        for name, size in assets.items():
            self.console.info(f"{name}  {megabytes(size)}")
        if not self.console.confirm("Publish this release on GitHub?", False):
            self.console.fail("release cancelled, the draft is unchanged")
        command = ["gh", "release", "edit", tag, "--draft=false"]
        command += ["--notes-file", notes_file] if notes_file else []
        command += ["--prerelease"] if prerelease else []
        self.shell.run(command)
        self.shell.run(["gh", "workflow", "run", SITE_WORKFLOW, "--ref", Git.RELEASE_BRANCH])
        self.console.step(f"Released {tag}")


class PadCommand:
    def __init__(self):
        self.console = Console()
        self.shell = Shell(self.console)
        self.version = ProjectVersion(self.shell, self.console)
        self.cargo = Cargo(self.shell, self.console)
        self.packager = Packager(self.shell, self.console, self.cargo)
        self.git = Git(self.shell, self.console)
        self.release = GitHubRelease(self.shell, self.console)

    def parser(self):
        parser = argparse.ArgumentParser(prog="pad-cmd.py", description=f"Build, test, package and release {APP_NAME}")
        commands = parser.add_subparsers(dest="command")
        run = commands.add_parser("run", help="build and start the app")
        run.add_argument("--release", action="store_true")
        run.add_argument("arguments", nargs=argparse.REMAINDER, help="arguments for the app")
        build = commands.add_parser("build", help="build the app (debug by default)")
        build.add_argument("--release", action="store_true")
        test = commands.add_parser("test", help="run the tests")
        test.add_argument("pattern", nargs="?", help="only the tests whose name contains this text")
        test.add_argument("-p", "--package", help="only one crate")
        commands.add_parser("lint", help="check the format and run clippy")
        commands.add_parser("format", help="format the code")
        commands.add_parser("check", help="format, lints and tests")
        commands.add_parser("plugins", help="build the plugins shipped with the app")
        commands.add_parser("site", help="build the website in site/_site")
        clean = commands.add_parser("clean", help="free disk space: packages and incremental files")
        clean.add_argument("--all", action="store_true", help="the whole build folder too")
        commands.add_parser("version", help="show the current version")
        bump = commands.add_parser("bump", help="change the version")
        bump.add_argument("part", choices=["major", "minor", "patch"], nargs="?")
        bump.add_argument("--set", dest="explicit", help="set an explicit version, e.g. 1.2.0")
        bump.add_argument("--git", action="store_true", help="commit and tag the new version")
        bump.add_argument("--push", action="store_true",
                          help="commit every pending change with the new version, tag it and push both "
                               "(GitHub then builds the packages and drafts the release)")
        package = commands.add_parser("package", help="build the package for this system")
        package.add_argument("--arch", help="architecture (default: this machine)")
        package.add_argument("--native", action="store_true",
                             help="on Linux, build on this system instead of in the Ubuntu 22.04 container")
        smoke = commands.add_parser("smoke-test", help="try the built package: AppImage in a container without network, silent Windows installation, or app from the macOS image")
        smoke.add_argument("--arch", help="architecture of the package (default: this machine)")
        commands.add_parser("checksums", help=f"write {CHECKSUMS} for the built packages")
        release = commands.add_parser("release", help="wait for the packages of the current version and publish the drafted release")
        release.add_argument("--notes", dest="notes_file", help="release notes file (default: generated from commits)")
        release.add_argument("--prerelease", action="store_true")
        release.add_argument("--force", action="store_true", help="answer yes to every confirmation")
        return parser

    def run(self, argv):
        arguments = self.parser().parse_args(argv)
        if arguments.command is None:
            return self.menu()
        self.console.automatic = getattr(arguments, "force", False)
        return getattr(self, f"command_{arguments.command.replace('-', '_')}")(arguments)

    def menu(self):
        print(f"{APP_NAME} {self.version.current()}")
        actions = [
            ("Run the app", lambda: self.cargo.run_app(False, [])),
            ("Build, debug", self.cargo.build),
            ("Build, release", lambda: self.cargo.build(release=True)),
            ("Lint and test", self.check),
            ("Package for this system", lambda: self.package(None, False)),
            ("Change the version", self.interactive_bump),
            ("Publish the drafted GitHub release", lambda: self.release.publish(self.version.current(), None, False)),
            ("Free disk space", lambda: self.cargo.clean(False)),
            ("Quit", lambda: None),
        ]
        actions[self.console.choose("Choice", [label for label, _ in actions])][1]()

    def package(self, architecture, native):
        if self.packager.system != "linux" or native:
            return self.packager.build(self.version.current(), architecture)
        if architecture not in (None, self.packager.native_architecture()):
            self.console.fail("an AppImage is built on a machine of its own architecture")
        Container(self.shell, self.console).package()

    def check(self):
        self.cargo.lint()
        self.cargo.test()

    def interactive_bump(self):
        parts = ["patch", "minor", "major"]
        options = [f"{part} → {self.version.bumped(part)}" for part in parts] + ["explicit version"]
        index = self.console.choose(f"Current version {self.version.current()}", options)
        target = self.version.bumped(parts[index]) if index < len(parts) else self.console.ask("New version")
        actions = ["only change the files", "commit and tag", "commit everything, tag and push (starts the release build)"]
        mode = self.console.choose("Git", actions)
        self.apply_version(target, tag=mode >= 1, push=mode == 2)

    def apply_version(self, target, tag, push):
        if tag or push:
            self.git.require_release_branch()
            self.git.require_new_tag(target)
        self.version.write(target)
        self.console.step(f"Version {target}")
        if tag or push:
            self.git.commit_and_tag(target, push, everything=push)
        if push:
            self.console.info("GitHub is building the packages: run 'pad-cmd.py release' to publish them")

    def command_run(self, arguments):
        rest = arguments.arguments
        return self.cargo.run_app(arguments.release, rest[1:] if rest[:1] == ["--"] else rest)

    def command_build(self, arguments):
        self.cargo.build(arguments.release)

    def command_test(self, arguments):
        self.cargo.test(arguments.package, arguments.pattern)

    def command_lint(self, arguments):
        self.cargo.lint()

    def command_format(self, arguments):
        self.cargo.format()

    def command_check(self, arguments):
        self.check()

    def command_plugins(self, arguments):
        self.cargo.plugins()

    def command_site(self, arguments):
        self.shell.run([sys.executable, ROOT / "site" / "build.py"])

    def command_clean(self, arguments):
        self.cargo.clean(arguments.all)

    def command_version(self, arguments):
        print(self.version.current())

    def command_bump(self, arguments):
        if not arguments.explicit and not arguments.part:
            return self.interactive_bump()
        self.apply_version(arguments.explicit or self.version.bumped(arguments.part), arguments.git, arguments.push)

    def command_package(self, arguments):
        self.package(arguments.arch, arguments.native)

    def command_smoke_test(self, arguments):
        architecture = arguments.arch or self.packager.native_architecture()
        package = ARTIFACTS / package_name(self.version.current(), self.packager.system, architecture)
        if not package.is_file():
            self.console.fail(f"{package.relative_to(ROOT)} is missing: build it with 'pad-cmd.py package'")
        if self.packager.system == "linux":
            Container(self.shell, self.console).smoke_test(package)
        elif self.packager.system == "windows":
            self.packager.test_installer(package)
        else:
            self.packager.test_disk_image(package)

    def command_checksums(self, arguments):
        self.packager.checksums()

    def command_release(self, arguments):
        self.release.publish(self.version.current(), arguments.notes_file, arguments.prerelease)


if __name__ == "__main__":
    try:
        sys.exit(PadCommand().run(sys.argv[1:]) or 0)
    except (KeyboardInterrupt, EOFError):
        print("\nInterrupted.")
        sys.exit(130)
