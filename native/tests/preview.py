"""Open Zed's Markdown preview in a nested split layout on the private test desktop."""
from contextlib import closing
from pathlib import Path
import ctypes
import sqlite3
import sys
import tempfile
import time

import win32con as key
import win32gui

from editor import ctrl, press
from startup import wait, windows
from windows_job import DesktopJob


def pane_count(profile, kind):
    for path in profile.rglob("db.sqlite"):
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
            if db.execute("SELECT 1 FROM sqlite_master WHERE name = 'items'").fetchone():
                return db.execute(
                    "SELECT count(DISTINCT pane_id) FROM items WHERE kind = ?", (kind,),
                ).fetchone()[0]
    return 0


def run(exe, suffix):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        profile = root / "profile"
        document = root / f"preview.{suffix}"
        document.write_text("# Preview\n\nA **paragraph**.\n", encoding="utf8")
        _, pid = job.start(exe, [document], profile)
        wait(lambda: any(document.name in win32gui.GetWindowText(h) for h in windows(pid)))
        hwnd = windows(pid)[0]
        ctrl(hwnd, 0xdc)
        wait(lambda: pane_count(profile, "Editor") == 2)
        ctrl(hwnd, "K")
        ctrl(hwnd, 0xdc)
        wait(lambda: pane_count(profile, "Editor") == 3)
        ctrl(hwnd, "K")
        press(hwnd, "V")
        wait(lambda: pane_count(profile, "MarkdownPreviewView") == 1)
        assert pane_count(profile, "Editor") == 3
        print(f"PASS ({suffix}): two nested splits preserve all three editors and open a native Markdown preview.")


def replace_note_preview(exe):
    from PIL import Image
    from shell import capture, click
    from tab_drag import mouse

    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        notes.mkdir(parents=True)
        for title in ("Preview-A", "Preview-B"):
            (notes / f"{title}.txt").write_text(title, encoding="utf8")
        steady = root / "steady.txt"
        steady.write_bytes(b"keep open")
        _, pid = job.start(exe, [steady], profile)
        wait(lambda: windows(pid) and steady.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        time.sleep(0.35)
        click(hwnd, 52, 124, scale)
        wait(lambda: "Preview-A" in win32gui.GetWindowText(hwnd))
        time.sleep(0.25)
        capture(hwnd, root, "first")
        with Image.open(root / "first.png") as first:
            y = round(8 * scale)
            active = [x for x in range(round(235 * scale), first.width - round(110 * scale))
                      if first.getpixel((x, y)) == (36, 36, 41)]
            assert len(active) > round(75 * scale), active
            # The previous and replacement titles can appear on adjacent frames.
            # Any third image (a sliding title or changing tab width) is a regression.
            box = (active[0] - 2, round(5 * scale), active[-1] + 3, round(29 * scale))
            original = first.crop(box).tobytes()
        point = (round(52 * scale), round(149 * scale))
        mouse(hwnd, key.WM_MOUSEMOVE, point)
        mouse(hwnd, key.WM_LBUTTONDOWN, point, key.MK_LBUTTON)
        mouse(hwnd, key.WM_LBUTTONUP, point)
        samples = []
        for frame in range(6):
            capture(hwnd, root, f"replacement-{frame}")
            with Image.open(root / f"replacement-{frame}.png") as replacement:
                samples.append(replacement.crop(box).tobytes())
            time.sleep(0.025)
        wait(lambda: "Preview-B" in win32gui.GetWindowText(hwnd))
        time.sleep(0.22)
        capture(hwnd, root, "settled")
        with Image.open(root / "settled.png") as settled:
            final = settled.crop(box).tobytes()
        assert final != original and final in samples
        for frame, sample in enumerate(samples):
            assert sample in (original, final), f"Preview tab moved in frame {frame}"
        assert pane_count(profile, "Editor") == 1
        print("PASS: replacing a Note preview preserves the painted tab position across frames.")


if __name__ == "__main__":
    replace_note_preview(Path(sys.argv[1]))
    for suffix in ("md", "monapad"):
        run(Path(sys.argv[1]), suffix)
