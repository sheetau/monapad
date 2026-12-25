"""Run Monapad checks from any directory. Installer tests are separate."""

import argparse
import os
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / "output/Monapad/Monapad.exe"
GUI = (
    "startup", "editor", "formatting", "preview", "recovery", "reopen", "notes",
    "search", "merge", "disk_view", "keymap", "localization", "shell", "appearance",
    "gutter", "zoom", "scrollbar", "tab_drag", "display_scale",
)


def run(label, *args):
    print(f"\n== {label} ==", flush=True)
    env = {**os.environ, "PYTHONOPTIMIZE": "0", "PYTHONUTF8": "1"}
    result = subprocess.run([sys.executable, "-u", *args], cwd=ROOT, env=env)
    if label == "display_scale" and result.returncode == 77:
        return False
    if result.returncode:
        print(f"FAILED: {label} (exit {result.returncode})", file=sys.stderr)
        raise SystemExit(result.returncode)
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=("source", "gui", "full"),
                        help="source only, GUI against the existing release, or source + build + Rust + GUI")
    parser.add_argument("tests", nargs="*", help="optional gui selection: " + ", ".join(GUI))
    args = parser.parse_args()
    if args.tests and args.suite != "gui":
        parser.error("only gui accepts test names")
    unknown = sorted(set(args.tests) - set(GUI))
    if unknown:
        parser.error(f"unknown GUI tests: {', '.join(unknown)}")
    if args.suite in ("source", "full"):
        run("catalogs", "native/tests/locales.py")
        run("source", "-m", "unittest", "discover", "-s", "native/tests", "-p", "test_*.py")
    if args.suite == "full":
        run("release", "native/build.py", "--release")
        run("Rust", "native/build.py", "--release", "--test")
    if args.suite in ("gui", "full"):
        if not EXE.is_file():
            parser.error("build the executable first with python native/build.py --release")
        tests = args.tests or GUI
        skipped = []
        for name in tests:
            if not run(name, f"native/tests/{name}.py", EXE):
                skipped.append(name)
        print(f"GUI: {len(tests) - len(skipped)} passed, {len(skipped)} skipped", *skipped)


if __name__ == "__main__":
    main()
