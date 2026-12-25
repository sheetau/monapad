"""Build Monapad inside the pinned Zed Cargo workspace on Windows."""

import argparse
import filecmp
import os
from pathlib import Path
import shutil
import subprocess
import sys

from zed_workspace import prepare_patches, sync_crate


REVISION = "2f808b3c2de049ecfdbad0fdb26763cebfcaa3b4"
SOURCE = Path(__file__).resolve().parent
CACHE = Path(os.environ["LOCALAPPDATA"]) / "MonapadNative"
ZED = CACHE / ("zed-" + REVISION[:7])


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
    prepare_patches(ZED, REVISION, SOURCE / "patches")
    sync_crate(SOURCE, ZED)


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
