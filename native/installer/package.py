"""Stage versioned and stable Windows installers with one updater manifest."""
import argparse
import base64
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib


SOURCE = Path(__file__).resolve().parent
OUTPUT = SOURCE.parents[1] / "output"
DOWNLOAD_NAME = "Monapad-Setup.exe"


def nsis_compiler():
    available = shutil.which("makensis")
    if available:
        return Path(available)
    for variable in ("ProgramFiles(x86)", "ProgramFiles"):
        candidate = Path(os.environ[variable]) / "NSIS/makensis.exe"
        if candidate.is_file():
            return candidate
    raise SystemExit("Install NSIS 3 or pass the path to makensis.exe with --compiler.")


def compile_installer(compiler, script, binary, stage, version):
    helper = OUTPUT / "installer-tools/retire-electron.exe"
    if not helper.is_file():
        raise SystemExit("Build the release installer helper with python native/build.py --release.")
    associations = json.loads((SOURCE / "associations.json").read_bytes())
    macros = ["!macro EachAssociation ACTION"]
    macros.extend(f'  !insertmacro ${{ACTION}} "{ext}" "{label}"' for ext, label in associations.items())
    macros.append("!macroend")
    include = stage / "associations.nsh"
    include.write_text("\n".join(macros) + "\n", encoding="utf8")
    installer = stage / f"Monapad-Setup-{version}.exe"
    numeric = version.split("-", 1)[0] + ".0"
    subprocess.run([
        compiler, "/V2", f"/DVERSION={version}", f"/DVERSION_NUMERIC={numeric}",
        f"/DOUTPUT={installer}", f"/DPAYLOAD={binary}", f"/DASSOCIATIONS={include}", f"/DRETIRE_ELECTRON={helper}",
        script,
    ], check=True, cwd=SOURCE)
    return installer


def package(compiler):
    version = tomllib.loads((SOURCE.parent / "Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
    binary = OUTPUT / "Monapad/Monapad.exe"
    if not binary.is_file():
        raise SystemExit("Build the release executable with python native/build.py --release first.")
    destination = OUTPUT / "installer"
    destination.mkdir(parents=True, exist_ok=True)
    name = f"Monapad-Setup-{version}.exe"
    with tempfile.TemporaryDirectory(dir=destination) as tmp:
        stage = Path(tmp)
        installer = compile_installer(compiler, SOURCE / "monapad.nsi", binary, stage, version)
        # Compile only once. The updater validates the versioned asset name.
        download = stage / DOWNLOAD_NAME
        shutil.copyfile(installer, download)
        with installer.open("rb") as handle:
            digest = base64.b64encode(hashlib.file_digest(handle, "sha512").digest()).decode("ascii")
        date = datetime.now(timezone.utc).isoformat(timespec="seconds")
        manifest = (f"version: {version}\nfiles:\n  - url: {name}\n"
                    f"    sha512: {digest}\n    size: {installer.stat().st_size}\n"
                    f"path: {name}\nsha512: {digest}\nreleaseDate: '{date}'\n")
        metadata = stage / "latest.yml"
        metadata.write_text(manifest, encoding="utf8", newline="\n")
        installer.replace(destination / name)
        download.replace(destination / DOWNLOAD_NAME)
        metadata.replace(destination / metadata.name)
    for asset in (name, DOWNLOAD_NAME, "latest.yml"):
        print(destination / asset)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, help="Path to the NSIS 3 compiler")
    options = parser.parse_args()
    package(options.compiler or nsis_compiler())
