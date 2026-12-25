"""Verify the packaged Windows release without installing it or opening a window."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import tomllib


def digest(path, algorithm):
    with path.open("rb") as file:
        return hashlib.file_digest(file, algorithm).digest()


def run(seven_zip):
    native = Path(__file__).resolve().parents[1]
    output = native.parent / "output"
    version = tomllib.loads((native / "Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
    name = f"Monapad-Setup-{version}.exe"
    installer = output / "installer" / name
    download = installer.with_name("Monapad-Setup.exe")
    manifest = (installer.parent / "latest.yml").read_text(encoding="utf8")
    expected = digest(installer, "sha512")
    checksum = base64.b64encode(expected).decode()
    assert digest(download, "sha512") == expected, "Stable download differs from the update installer"
    assert f"  - url: {name}\n" in manifest and download.name not in manifest
    assert manifest.count(checksum) == 2 and f"size: {installer.stat().st_size}\n" in manifest
    assert f"version: {version}\n" in manifest and f"path: {name}\n" in manifest
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([seven_zip, "x", "-y", f"-o{tmp}", installer], check=True, stdout=subprocess.DEVNULL)
        extracted = Path(tmp)
        assert {p.name for p in extracted.iterdir()} == {
            "Monapad.exe", "Uninstall Monapad.exe", "licenses", "icons", "$PLUGINSDIR",
        }
        assert {p.name for p in (extracted / "$PLUGINSDIR").iterdir()} == {
            "System.dll", "nsDialogs.dll", "UserInfo.dll", "modern-wizard.bmp", "retire-electron.exe",
        }
        assert digest(extracted / "$PLUGINSDIR/retire-electron.exe", "sha256") == digest(output / "installer-tools/retire-electron.exe", "sha256")
        associations = json.loads((native / "installer/associations.json").read_bytes())
        assert {p.stem for p in (extracted / "icons").glob("*.ico")} == set(associations) | {"file"}
        assert (extracted / "icons/file.ico").read_bytes() == (native / "installer/icons/env.ico").read_bytes()
        assert digest(extracted / "Monapad.exe", "sha256") == digest(output / "Monapad/Monapad.exe", "sha256")
        for license_name in ("LICENSE-GPL", "LICENSE-APACHE", "LICENSE-DPRINT", "LICENSE-VSCODE-LOC",
                             "LICENSE-FONTS", "LICENSE-IPADIC", "LICENSE-MONAPAD-MIT"):
            assert (extracted / "licenses" / license_name).read_bytes() == (native / license_name).read_bytes()
    print(f"PASS: {name} and {download.name} match, native payload, {len(associations)} association icons, licenses and release checksum.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--seven-zip", default="7z", help="Full 7-Zip executable with the NSIS archive handler")
    run(parser.parse_args().seven_zip)
