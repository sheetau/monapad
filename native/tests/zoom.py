"""Check view-local keyboard and wheel zoom against the painted editor text."""
import ctypes
import json
from pathlib import Path
import sys
import tempfile
import time

from PIL import Image
import win32api
import win32con as key
import win32gui
import win32process

from editor import ctrl, user32
from shell import capture
from startup import wait, windows
from windows_job import DesktopJob


def control_wheel(hwnd, direction):
    point = win32gui.ClientToScreen(hwnd, (180, 110))
    target = win32process.GetWindowThreadProcessId(hwnd)[0]
    caller = win32api.GetCurrentThreadId()
    win32gui.PeekMessage(None, 0, 0, key.PM_NOREMOVE)
    assert user32.AttachThreadInput(caller, target, True)
    state = (ctypes.c_ubyte * 256)()
    user32.GetKeyboardState(state)
    down = type(state).from_buffer_copy(state)
    down[key.VK_CONTROL] = down[key.VK_LCONTROL] = 128
    try:
        user32.SetKeyboardState(down)
        win32gui.SendMessage(hwnd, key.WM_MOUSEWHEEL, ((120 * direction & 0xffff) << 16) | key.MK_CONTROL,
                             (point[1] & 0xffff) << 16 | (point[0] & 0xffff))
    finally:
        user32.SetKeyboardState(state)
        user32.AttachThreadInput(caller, target, False)


def glyph_run_width(hwnd, folder):
    time.sleep(0.2)
    capture(hwnd, folder, "zoom")
    with Image.open(folder / "zoom.png") as image:
        # The fixture has one line of wide glyphs; exclude the caret, title and minimap.
        region = image.crop((75, 35, min(580, image.width - 90), 115)).convert("L")
        box = region.point(lambda value: 255 if value >= 120 else 0).getbbox()
        assert box, "Missing editor text"
        return box[2]


def run(exe):
    with tempfile.TemporaryDirectory() as temp, DesktopJob(windows=1, timeout=50) as job:
        root = Path(temp)
        profile = root / "profile"
        docs = [root / "first.txt", root / "second.txt"]
        for path in docs:
            path.write_text("MMMMMMMMMMMMMMMMMMMMMMMM", encoding="utf8")
        _, pid = job.start(exe, docs, profile)
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        # The native title is assigned before the initial editor frame is ready for input.
        initial = glyph_run_width(hwnd, root)
        ctrl(hwnd, "1")
        wait(lambda: docs[0].name in win32gui.GetWindowText(hwnd))
        normal = glyph_run_width(hwnd, root)
        assert abs(normal - initial) <= 2
        for _ in range(4):
            ctrl(hwnd, 0xbb)
        large = glyph_run_width(hwnd, root)
        assert large > normal + 35, (normal, large)
        ctrl(hwnd, "2")
        wait(lambda: docs[1].name in win32gui.GetWindowText(hwnd))
        assert abs(glyph_run_width(hwnd, root) - normal) <= 2
        for _ in range(3):
            control_wheel(hwnd, -1)
        small = glyph_run_width(hwnd, root)
        assert small < normal - 25, (normal, small)
        ctrl(hwnd, "1")
        assert abs(glyph_run_width(hwnd, root) - large) <= 2
        ctrl(hwnd, "0")
        assert abs(glyph_run_width(hwnd, root) - normal) <= 2
        ctrl(hwnd, "2")
        assert abs(glyph_run_width(hwnd, root) - small) <= 2
        # A base-size preference edit scales both views but preserves their individual ratio.
        path = next(profile.rglob("settings.json"))
        settings = json.loads(path.read_bytes())
        settings["buffer_font_size"] = 24
        path.write_text(json.dumps(settings), encoding="utf8")
        time.sleep(0.6)
        scaled = glyph_run_width(hwnd, root)
        ctrl(hwnd, "1")
        base = glyph_run_width(hwnd, root)
        assert small < scaled < base and base > normal + 20, (small, scaled, base)
        print("PASS: per-view keyboard/wheel zoom, reset, tab switches and base font changes.", normal, large, small, scaled, base)


if __name__ == "__main__":
    run(Path(sys.argv[1]))
