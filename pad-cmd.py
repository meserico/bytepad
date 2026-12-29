#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import time
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MANIFEST = ROOT / "Cargo.toml"
TARGET = ROOT / "target"
ARTIFACTS = ROOT / "artifacts"
PACKAGING = ROOT / "packaging"
PLUGINS = ROOT / "plugins"

APP_NAME = "BytePad"
EXECUTABLE = "bytepad"
WASM_TARGET = "wasm32-unknown-unknown"
RELEASE_WORKFLOW = "release.yml"
CHECKSUMS = "SHA256SUMS"
SYSTEMS = {"Linux": "linux", "Darwin": "macos", "Windows": "windows"}
ARCHITECTURES = {
    "linux": {"x86_64": "x86_64-unknown-linux-gnu", "aarch64": "aarch64-unknown-linux-gnu"},
    "macos": {"arm64": "aarch64-apple-darwin", "x86_64": "x86_64-apple-darwin"},
    "windows": {"x86_64": "x86_64-pc-windows-msvc", "arm64": "aarch64-pc-windows-msvc"},
}
PACKAGE_SUFFIXES = {"linux": ".tar.gz", "macos": ".dmg", "windows": ".zip"}
RELEASE_PACKAGES = (("linux", "x86_64"), ("macos", "arm64"), ("macos", "x86_64"), ("windows", "x86_64"))


def package_name(version, system, architecture):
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

    def run(self, command, capture=False, environment=None):
        command = [str(part) for part in command]
        self.console.info(f"$ {' '.join(command)}")
        self.require(command[0])
        result = subprocess.run(command, cwd=ROOT, text=True, capture_output=capture,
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

    def plugin(self, name):
        source = PLUGINS / name
        if not (source / "plugin.toml").is_file():
            self.console.fail(f"no plugin named '{name}' in {PLUGINS.relative_to(ROOT)}")
        self.require_wasm()
        self.console.step(f"Building the plugin {name}")
        self.shell.run(["cargo", "build", "--profile", "plugin", "--target", WASM_TARGET, "-p", name])
        output = ARTIFACTS / "plugins" / name
        output.mkdir(parents=True, exist_ok=True)
        module = f"{name.replace('-', '_')}.wasm"
        shutil.copy(TARGET / WASM_TARGET / "plugin" / module, output / module)
        shutil.copy(source / "plugin.toml", output)
        self.console.info(f"{output.relative_to(ROOT)}: choose its plugin.toml in the plugin manager")

    def clean(self, everything):
        before = shutil.disk_usage(ROOT).free
        for path in [ARTIFACTS, *([] if everything else [TARGET / "debug" / "incremental", TARGET / "plugins"])]:
            shutil.rmtree(path, ignore_errors=True)
        if everything:
            self.shell.run(["cargo", "clean", "--quiet"])
        self.console.info(f"{megabytes(max(0, shutil.disk_usage(ROOT).free - before))} freed")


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
        getattr(self, f"package_{self.system}")(binary, version, staging, package)
        shutil.rmtree(staging.parent)
        self.console.info(f"{package.relative_to(ROOT)}  {megabytes(package.stat().st_size)}")
        return package

    def documents(self, folder):
        shutil.copy(ROOT / "README.md", folder)
        licenses = folder / "font-licenses"
        licenses.mkdir()
        for source in (ROOT / "crates" / "bytepad" / "assets" / "fonts").glob("*.txt"):
            shutil.copy(source, licenses)

    def package_linux(self, binary, version, staging, package):
        shutil.copy2(binary, staging / EXECUTABLE)
        for name in ("bytepad.desktop", "bytepad.svg", "install.sh"):
            shutil.copy2(PACKAGING / "linux" / name, staging)
        self.documents(staging)
        with tarfile.open(package, "w:gz") as archive:
            archive.add(staging, arcname=APP_NAME, filter=self.anonymous)

    @staticmethod
    def anonymous(entry):
        entry.uid = entry.gid = 0
        entry.uname = entry.gname = "root"
        entry.mode = 0o755 if entry.isdir() or entry.mode & 0o100 else 0o644
        return entry

    def package_windows(self, binary, version, staging, package):
        shutil.copy2(binary, staging / f"{APP_NAME}.exe")
        self.documents(staging)
        with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED) as archive:
            for path in sorted(staging.rglob("*")):
                archive.write(path, path.relative_to(staging.parent))

    def package_macos(self, binary, version, staging, package):
        contents = staging / f"{APP_NAME}.app" / "Contents"
        for folder in ("MacOS", "Resources"):
            (contents / folder).mkdir(parents=True)
        shutil.copy2(binary, contents / "MacOS" / EXECUTABLE)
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
        self.shell.run(["codesign", "--force", "--sign", "-", staging / f"{APP_NAME}.app"])
        self.documents(staging)
        (staging / "Applications").symlink_to("/Applications")
        self.shell.run(["hdiutil", "create", "-volname", APP_NAME, "-srcfolder", staging, "-format", "UDZO", "-ov", package])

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
        commands.add_parser("check", help="lint and test, exactly what CI runs")
        plugin = commands.add_parser("plugin", help="build a plugin of the plugins folder")
        plugin.add_argument("name", nargs="?", default="text-tools")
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
        return getattr(self, f"command_{arguments.command}")(arguments)

    def menu(self):
        print(f"{APP_NAME} {self.version.current()}")
        actions = [
            ("Run the app", lambda: self.cargo.run_app(False, [])),
            ("Build, debug", self.cargo.build),
            ("Build, release", lambda: self.cargo.build(release=True)),
            ("Lint and test", self.check),
            ("Package for this system", lambda: self.packager.build(self.version.current())),
            ("Change the version", self.interactive_bump),
            ("Publish the drafted GitHub release", lambda: self.release.publish(self.version.current(), None, False)),
            ("Free disk space", lambda: self.cargo.clean(False)),
            ("Quit", lambda: None),
        ]
        actions[self.console.choose("Choice", [label for label, _ in actions])][1]()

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

    def command_plugin(self, arguments):
        self.cargo.plugin(arguments.name)

    def command_clean(self, arguments):
        self.cargo.clean(arguments.all)

    def command_version(self, arguments):
        print(self.version.current())

    def command_bump(self, arguments):
        if not arguments.explicit and not arguments.part:
            return self.interactive_bump()
        self.apply_version(arguments.explicit or self.version.bumped(arguments.part), arguments.git, arguments.push)

    def command_package(self, arguments):
        self.packager.build(self.version.current(), arguments.arch)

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
