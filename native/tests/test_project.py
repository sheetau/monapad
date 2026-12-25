"""Fast checks for inputs shared by separate build and verification steps."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import re
import tempfile
import tomllib
import unittest
from unittest.mock import patch
from urllib.parse import unquote, urlsplit

from native.check import GUI, main
from native.installer import package


NATIVE = Path(__file__).resolve().parents[1]
ROOT = NATIVE.parent


class ProjectTests(unittest.TestCase):
    def test_gui_inventory(self):
        separate = {"windows_job", "locales", "package", "upgrade"}
        scripts = {p.stem for p in (NATIVE / "tests").glob("*.py") if not p.name.startswith("test_")}
        self.assertCountEqual(GUI, scripts - separate)

    @patch("native.check.EXE", Path(__file__))
    @patch("native.check.subprocess.run")
    def test_gui_stops_on_failure(self, run):
        run.return_value.returncode = 1
        args = ["check.py", "gui", "startup", "editor"]
        with patch("sys.argv", args), redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit) as error:
                main()
        self.assertEqual(error.exception.code, 1)
        run.assert_called_once()

    @patch("native.check.EXE", Path(__file__))
    @patch("native.check.subprocess.run")
    def test_display_skip_is_separate(self, run):
        run.return_value.returncode = 77
        with patch("sys.argv", ["check.py", "gui", "display_scale"]), redirect_stdout(io.StringIO()) as log:
            main()
        self.assertIn("0 passed, 1 skipped display_scale", log.getvalue())

    def test_version_in_lockfile(self):
        with (NATIVE / "Cargo.toml").open("rb") as file:
            package = tomllib.load(file)["package"]
        with (NATIVE / "Cargo.lock").open("rb") as file:
            packages = tomllib.load(file)["package"]
        versions = [item["version"] for item in packages if item["name"] == package["name"]]
        self.assertEqual(versions, [package["version"]])

    def test_installer_icons(self):
        installer = NATIVE / "installer"
        associations = json.loads((installer / "associations.json").read_bytes())
        icons = {p.stem for p in (installer / "icons").glob("*.ico")}
        self.assertEqual(icons, set(associations) | {"file"})

    def test_release_downloads(self):
        readme = (ROOT / "README.md").read_text(encoding="utf8")
        self.assertIn("https://github.com/sheetau/monapad/releases/latest/download/Monapad-Setup.exe", readme)

        # Exercise the real staging logic in CI without requiring NSIS or a Windows build.
        def compile_once(compiler, script, binary, stage, version):
            installer = stage / f"Monapad-Setup-{version}.exe"
            installer.write_bytes(b"fixture installer")
            return installer

        with tempfile.TemporaryDirectory() as tmp, patch.object(package, "OUTPUT", Path(tmp)):
            binary = Path(tmp) / "Monapad/Monapad.exe"
            binary.parent.mkdir()
            binary.touch()
            with patch.object(package, "compile_installer", side_effect=compile_once) as compiler:
                with redirect_stdout(io.StringIO()):
                    package.package("makensis")
                compiler.assert_called_once()
            output = Path(tmp) / "installer"
            versioned, = output.glob("Monapad-Setup-*.exe")
            self.assertEqual((output / "Monapad-Setup.exe").read_bytes(), versioned.read_bytes())
            manifest = (output / "latest.yml").read_text(encoding="utf8")
            self.assertIn(f"path: {versioned.name}\n", manifest)
            self.assertNotIn("Monapad-Setup.exe", manifest)

    def test_document_paths(self):
        guides = ("README.md", "CONTRIBUTING.md", "PRIVACY.md", "native/README.md",
                  "native/locales/README.md", "docs/ARCHITECTURE.md", "docs/DEVELOPMENT.md")
        for name in guides:
            guide = ROOT / name
            text = guide.read_text(encoding="utf8")
            for link in re.findall(r'(?:\]\(|(?:href|src)=")([^)"\s]+)', text):
                url = urlsplit(link)
                if url.scheme or url.netloc:
                    continue
                with self.subTest(guide=name, link=link):
                    path = (guide.parent / unquote(url.path)).resolve() if url.path else guide
                    self.assertTrue(path.is_relative_to(ROOT) and path.exists(), path)
                    if url.fragment and path.suffix == ".md":
                        headings = re.findall(r"^#+ (.+)$", path.read_text(encoding="utf8"), re.M)
                        anchors = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
                        self.assertIn(unquote(url.fragment), anchors)
