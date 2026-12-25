"""Check painted scrollbar, marker and minimap positions in both editor layouts."""

import ctypes
import json
from pathlib import Path
import sys
import time

import win32con as key
import win32gui

from editor import ctrl, press
from shell import client_frame
from startup import wait, windows
from tab_drag import mouse
from windows_job import DesktopJob, TemporaryProfileDirectory


PAPER = (18, 18, 20)
THUMB = (33, 34, 38)
CURSOR = (161, 164, 171)


def check_markers(hwnd, x, bottom):
    # The same word occurs on rows 0, 50 and 99. Opening Find changes the
    # viewport height, so each set of markers needs its own measured scale.
    press(hwnd, key.VK_END, key.VK_SHIFT, key.VK_LSHIFT)
    for command, color in [("selection", (86, 156, 214)), ("find", (139, 91, 21))]:
        if command == "find":
            ctrl(hwnd, "F")

        # Zed computes the selection and search marks in a background task.
        rail = []

        def painted():
            frame = client_frame(hwnd)
            rail[:] = [frame.getpixel((x, y)) for y in range(bottom)]
            return color in rail and CURSOR in rail

        wait(painted)
        top = rail.index(CURSOR)
        travel = bottom - rail.index(PAPER, rail.index(THUMB, top))
        marks = [y for y in range(top + 1, bottom) if rail[y] == color and rail[y - 1] != color]
        assert len(marks) == 2, (color, marks)
        for row, y in zip((50, 99), marks):
            assert abs(y - (top + travel * row / 99)) <= 1, (row, y, top, travel)
    press(hwnd, key.VK_ESCAPE)


def check_document(hwnd, count, focused, scale):
    def px(value):
        return round(value * scale)

    if focused:
        press(hwnd, key.VK_F8)
    time.sleep(.3)
    ctrl(hwnd, key.VK_HOME)
    time.sleep(.25)
    frame = client_frame(hwnd)
    x = frame.width - px(8 if focused else 13)
    top = px(25 if focused else 36)
    bottom = frame.height - px(0 if focused else 6)
    rail = [frame.getpixel((x, y)) for y in range(top, bottom)]
    assert CURSOR in rail[:px(2)], (count, focused, rail[:4])
    if not count:
        assert set(rail) == {CURSOR, THUMB}, (focused, set(rail))
    else:
        height = rail.index(PAPER)
        assert set(rail[:height]) == {CURSOR, THUMB}
        assert set(rail[height:]) == {PAPER}
        if count == 100:
            check_markers(hwnd, x, bottom)
        mini_x = frame.width - px(33)
        if count == 1500:
            assert frame.getpixel((mini_x, top + px(6))) == THUMB
            assert frame.getpixel((mini_x, bottom - px(6))) == PAPER

        ctrl(hwnd, key.VK_END)
        # Ctrl+End reveals the last line. Scroll the remaining page to the limit.
        point = win32gui.ClientToScreen(hwnd, (px(350), px(140)))
        mouse(hwnd, key.WM_MOUSEWHEEL, point, (-30000 & 0xffff) << 16)
        time.sleep(.35)
        end = client_frame(hwnd)
        rail = [end.getpixel((x, y)) for y in range(top, bottom)]
        assert rail[-1] == THUMB, (count, focused, rail[-1])
        assert abs(len(rail) - rail.index(CURSOR) - height) <= 1, (count, focused, height)
        if count == 1500:
            assert end.getpixel((mini_x, top + px(6))) == PAPER
            assert end.getpixel((mini_x, bottom - px(6))) == THUMB

            # Drag the minimum-size thumb back without moving the caret.
            start = (x, bottom - px(8))
            mouse(hwnd, key.WM_MOUSEMOVE, start)
            time.sleep(.08)
            mouse(hwnd, key.WM_LBUTTONDOWN, start, key.MK_LBUTTON)
            mouse(hwnd, key.WM_MOUSEMOVE, (x, top), key.MK_LBUTTON)
            mouse(hwnd, key.WM_LBUTTONUP, (x, top))
            mouse(hwnd, key.WM_MOUSEMOVE, (px(350), px(140)))
            wait(lambda: client_frame(hwnd).getpixel((x, top + px(6))) == THUMB)
    if focused:
        press(hwnd, key.VK_F9)
        time.sleep(.25)


def run(exe):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=45) as job:
        root = Path(tmp)
        profile = root / "profile"
        documents = {n: root / f"rows-{n}.txt" for n in (0, 8, 100, 1500)}
        for n, path in documents.items():
            lines = ("needle" if row in (0, 50, 99) else str(row) for row in range(n))
            path.write_text("\n".join(lines), encoding="utf8")
        _, pid = job.start(exe, list(documents.values()), profile)
        wait(lambda: windows(pid) and documents[1500].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        win32gui.SetWindowPos(hwnd, None, 0, 0, round(900 * scale), round(510 * scale),
                              key.SWP_NOMOVE | key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        keymap = next(profile.rglob("keymap.json"))
        bindings = {"f8": "workspace::ZoomIn", "f9": "workspace::ZoomOut"}
        keymap.write_text(json.dumps([{"bindings": bindings}]), encoding="utf8")
        settings = next(profile.rglob("settings.json"))
        config = json.loads(settings.read_bytes())
        config.update(minimap={"show": "always", "thumb": "always", "thumb_border": "none"},
                      scrollbar={"cursors": True, "selected_text": True, "search_results": True})
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(.6)
        for index, (count, path) in enumerate(documents.items(), 1):
            ctrl(hwnd, str(index))
            wait(lambda: path.name in win32gui.GetWindowText(hwnd))
            for focused in (False, True):
                check_document(hwnd, count, focused, scale)
        print("PASS: full empty track, both endpoints, cursor, selection, Find and minimap in normal and focused panes.")


if __name__ == "__main__":
    run(Path(sys.argv[1]))
