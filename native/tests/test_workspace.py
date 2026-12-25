"""Exercise the patch workflow without downloading or building Zed."""

from pathlib import Path
import subprocess
import tempfile
import unittest

from native.zed_workspace import copy_release_executable, patch_inputs, patch_series, prepare_patches, sync_crate


def patch(before, after):
    return f"--- a/source.rs\n+++ b/source.rs\n@@ -1 +1 @@\n-{before}\n+{after}\n".encode()


class WorkspaceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.zed = self.root / "zed"
        self.patches = self.root / "patches"
        self.patches.mkdir()
        self.series = self.patches / "series"
        self.series.write_bytes(b"z.patch\na.patch\n")
        (self.patches / "z.patch").write_bytes(patch("original", "first"))
        (self.patches / "a.patch").write_bytes(patch("first", "second"))

    def test_real_series(self):
        patch_inputs(Path(__file__).resolve().parents[1] / "patches")

    def test_release_copy_closes_only_a_changed_destination(self):
        binary = self.root / "target.exe"
        output = self.root / "output/Monapad.exe"
        closed = []
        binary.write_bytes(b"first")
        copy_release_executable(binary, output, closed.append)
        self.assertEqual(output.read_bytes(), b"first")
        copy_release_executable(binary, output, closed.append)
        self.assertEqual(closed, [])
        binary.write_bytes(b"second")
        copy_release_executable(binary, output, closed.append)
        self.assertEqual(closed, [output])
        self.assertEqual(output.read_bytes(), b"second")
        self.assertEqual(list(output.parent.iterdir()), [output])

    def test_inventory(self):
        for error, series in [
            ("duplicates", b"z.patch\na.patch\nz.patch\n"),
            ("missing", b"z.patch\na.patch\nother.patch\n"),
            ("unlisted", b"z.patch\n"),
        ]:
            with self.subTest(error=error):
                self.series.write_bytes(series)
                with self.assertRaisesRegex(ValueError, error + r"=\['"):
                    patch_series(self.patches)

    def test_order_and_cache_repair(self):
        # A Git tree suffices as the pinned revision. No user identity is needed.
        subprocess.run(["git", "init", "-q", self.zed], check=True)
        git = ["git", "-C", self.zed, "-c", "core.autocrlf=false"]
        source = self.zed / "source.rs"
        source.write_bytes(b"original\n")
        subprocess.run(git + ["add", "source.rs"], check=True)
        revision = subprocess.check_output(git + ["write-tree"]).decode().strip()
        source.write_bytes(b"original\r\n")
        prepare_patches(self.zed, revision, self.patches)
        self.assertEqual(source.read_bytes(), b"second\r\n")
        source.write_bytes(b"stale\r\n")
        prepare_patches(self.zed, revision, self.patches)
        self.assertEqual(source.read_bytes(), b"second\r\n")

        marker = self.zed / ".git/monapad-patches.json"
        previous = marker.read_bytes()
        self.series.write_bytes(b"a.patch\nz.patch\n")
        with self.assertRaisesRegex(ValueError, "Cannot apply a.patch"):
            prepare_patches(self.zed, revision, self.patches)
        self.assertEqual(marker.read_bytes(), previous)
        self.assertEqual(source.read_bytes(), b"second\r\n")

        self.series.write_bytes(b"z.patch\n")
        (self.patches / "a.patch").unlink()
        prepare_patches(self.zed, revision, self.patches)
        self.assertEqual(source.read_bytes(), b"first\r\n")

    def test_obsolete_inputs_are_recoverable(self):
        (self.zed / ".git").mkdir(parents=True)
        source = self.root / "native"
        for name in ("Cargo.toml", "build.rs", "monapad.rc", "assets/monapad.ico", "src/main.rs"):
            path = source / name
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_bytes(b"current")
        crate = self.zed / "crates/monapad_native"
        stale = crate / "src/bin/old.rs"
        stale.parent.mkdir(parents=True)
        stale.write_bytes(b"obsolete")
        sync_crate(source, self.zed)
        self.assertFalse(stale.exists())
        backup, = (self.zed / ".git").glob("monapad-obsolete-*/src/bin/old.rs")
        self.assertEqual(backup.read_bytes(), b"obsolete")
        self.assertEqual((crate / "src/main.rs").read_bytes(), b"current")
