"""Build Monapad inside the pinned Zed Cargo workspace on Windows."""

import argparse
import filecmp
import hashlib
import json
import re
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


REVISION = "2f808b3c2de049ecfdbad0fdb26763cebfcaa3b4"
SOURCE = Path(__file__).resolve().parent
CACHE = Path(os.environ["LOCALAPPDATA"]) / "MonapadNative"
ZED = CACHE / ("zed-" + REVISION[:7])


def prepare_patches(git):
    """Rebuild the patched subset from the pinned revision when a host patch changes."""
    patches = sorted((SOURCE / "patches").glob("*.patch"))
    marker = ZED / ".git/monapad-patches.json"
    previous = json.loads(marker.read_bytes()) if marker.exists() else {}
    digest = hashlib.sha256()
    paths = set()
    for patch in patches:
        data = patch.read_bytes()
        digest.update(patch.name.encode() + b"\0" + data)
        paths.update(re.findall(r"^\+\+\+ b/(.+)$", data.decode("utf-8").replace("\r\n", "\n"), re.MULTILINE))
    signature = digest.hexdigest()
    if previous.get("signature") == signature and all(
        (ZED / name).is_file() and hashlib.sha256((ZED / name).read_bytes()).hexdigest() == checksum
        for name, checksum in previous["files"].items()
    ):
        return
    managed = sorted(paths.union(previous.get("files", {})))
    for name in managed:
        # Entries in the cache marker are repository-relative source files.
        if Path(name).is_absolute() or not (ZED / name).resolve().is_relative_to(ZED.resolve()):
            raise SystemExit(f"Invalid patched source path: {name}")
    tracked = set(subprocess.check_output(git + ["ls-tree", "-r", "--name-only", REVISION, "--", *managed]).decode("utf-8").splitlines())
    with tempfile.TemporaryDirectory(dir=ZED.parent) as temporary:
        staging = Path(temporary)
        files = {}
        for name in managed:
            if name not in tracked:
                continue
            target = staging / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(subprocess.check_output(git + ["show", REVISION + ":" + name]))
        for patch in patches:
            subprocess.run(git + ["apply", "--unsafe-paths", "--directory=" + str(staging), patch], check=True)
        # Every patch has applied before any cache source is replaced. Preserve the
        # checkout's line endings, including when Git has autocrlf enabled on Windows.
        for name in managed:
            target = ZED / name
            before = target.read_bytes() if target.exists() else b""
            staged = staging / name
            if not staged.is_file():
                if target.is_file() and previous.get("files", {}).get(name) == hashlib.sha256(before).hexdigest():
                    target.unlink()
                continue
            after = staged.read_bytes()
            if b"\r\n" in before:
                after = after.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
            if before != after:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(after)
            if name in paths:
                files[name] = hashlib.sha256(after).hexdigest()
        marker.write_text(json.dumps({"signature": signature, "files": files}), encoding="utf8")


def prepare():
    if not (ZED / ".git").exists():
        subprocess.run(["git", "init", "-q", ZED], check=True)
    git = ["git", "-C", ZED, "-c", "core.longpaths=true"]
    head = subprocess.run(git + ["rev-parse", "--verify", "HEAD"], capture_output=True, text=True)
    if not head.stdout.strip():
        subprocess.run(git + ["fetch", "--depth=1", "https://github.com/zed-industries/zed.git", REVISION], check=True)
        subprocess.run(git + ["checkout", "--detach", REVISION], check=True)
    elif head.stdout.strip() != REVISION:
        raise SystemExit(f"Unexpected Zed revision in {ZED}. Expected {REVISION}.")
    if not filecmp.cmp(SOURCE / "Cargo.lock", ZED / "Cargo.lock", shallow=False):
        shutil.copyfile(SOURCE / "Cargo.lock", ZED / "Cargo.lock")
    prepare_patches(git)
    crate = ZED / "crates/monapad_native"
    crate.mkdir(exist_ok=True)
    files = {crate / name: SOURCE / name for name in ("Cargo.toml", "build.rs", "monapad.rc")}
    files[crate / "monapad.ico"] = SOURCE / "assets/monapad.ico"
    for directory in ("src", "locales", "assets", "grammar"):
        for src in (SOURCE / directory).rglob("*"):
            if src.is_file():
                files[crate / src.relative_to(SOURCE)] = src
    for dest, src in files.items():
        if not dest.exists() or dest.read_bytes() != src.read_bytes():
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dest)


def build_env():
    env = os.environ.copy()
    locator = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
    install = subprocess.check_output([locator, "-latest", "-products", "*", "-requires",
                                       "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                                       "-property", "installationPath"], text=True).strip()
    if not install:
        raise SystemExit("Install the Visual Studio C++ desktop build tools and Windows SDK.")
    vs = Path(install)
    cmake = vs / "Common7/IDE/CommonExtensions/Microsoft/CMake"
    env["PATH"] = os.pathsep.join(map(str, [cmake / "CMake/bin", cmake / "Ninja",
                                            vs / "VC/Tools/Llvm/x64/bin", env["PATH"]]))
    env["CARGO_NET_GIT_FETCH_WITH_CLI"] = "true"
    env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
    env.setdefault("CARGO_PROFILE_DEV_INCREMENTAL", "false")
    env.setdefault("CARGO_PROFILE_RELEASE_FAST_DEBUG", "0")
    return env


def close_development_copy(executable):
    """Ask only this build tree's exact executable to close its windows before relinking."""
    env = {**os.environ, "MONAPAD_BUILD_EXECUTABLE": str(executable.resolve())}
    script = """
        $target = $env:MONAPAD_BUILD_EXECUTABLE
        $peers = @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($target)) -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -eq $target })
        foreach ($peer in $peers) {
            $deadline = [DateTime]::UtcNow.AddSeconds(8)
            $asked = @{}
            while (!$peer.HasExited -and [DateTime]::UtcNow -lt $deadline) {
                $peer.Refresh()
                if ($peer.MainWindowHandle -ne 0 -and !$asked.ContainsKey($peer.MainWindowHandle)) {
                    $asked[$peer.MainWindowHandle] = $true
                    [void]$peer.CloseMainWindow()
                }
                [void]$peer.WaitForExit(400)
            }
            if (!$peer.HasExited) { exit 1 }
        }
        exit 0
    """
    result = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", script], env=env)
    if result.returncode:
        raise SystemExit(f"Finish the pending close dialog in {executable} to rebuild it.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test", action="store_true", help="Run native unit tests")
    parser.add_argument("--release", action="store_true", help="Build an optimized executable with embedded assets")
    parser.add_argument("--run", action="store_true", help="Build and launch Monapad from Cargo's target directory")
    args = parser.parse_args()
    if args.run and args.test:
        parser.error("--run and --test are mutually exclusive")
    if args.test:
        subprocess.run([sys.executable, SOURCE / "tests/locales.py"], check=True)
    prepare()
    env = build_env()
    profile = "release-fast" if args.release else "dev"
    command = "test" if args.test else "build"
    executable = ZED / "target" / ("release-fast" if args.release else "debug") / "monapad-native.exe"
    if not args.test and executable.exists():
        close_development_copy(executable)
    subprocess.run(["cargo", command, "--locked", "--target-dir", ZED / "target", "--profile", profile,
                    "-p", "monapad-native"], cwd=ZED, env=env, check=True)
    if args.test:
        raise SystemExit(0)
    if args.run:
        subprocess.Popen([executable], cwd=SOURCE.parent)
        raise SystemExit(0)
    if args.release:
        helper = SOURCE.parent / "output/installer-tools/retire-electron.exe"
        helper.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(executable.with_name(helper.name), helper)
        destination = SOURCE.parent / "output/Monapad/Monapad.exe"
        destination.parent.mkdir(parents=True, exist_ok=True)
        if not destination.exists() or not filecmp.cmp(executable, destination, shallow=False):
            close_development_copy(destination)
            with tempfile.TemporaryDirectory(dir=destination.parent) as staging:
                staged = Path(staging) / destination.name
                shutil.copy2(executable, staged)
                try:
                    staged.replace(destination)
                except PermissionError as error:
                    raise SystemExit(f"Close the running {destination.name} before replacing it.") from error
        executable = destination
    print(executable, flush=True)
