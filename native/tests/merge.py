"""Merge overlapping changes into the working copy in one operation."""
import json
from pathlib import Path
import sys
import time

import win32con as key
import win32gui

from editor import ctrl, press, type_text, wait_for_editor
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def run(exe):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        file = root / "conflict.txt"
        file.write_bytes(b"first\r\noriginal")
        profile = root / "profile"
        _, pid = job.start(exe, [file], profile)
        wait(lambda: any(file.name in win32gui.GetWindowText(h) for h in windows(pid)))
        hwnd = windows(pid)[0]
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"context":"Editor", "bindings":{"f8":"monapad::MergeFromDisk"}}]), encoding="utf8")
        wait_for_editor(hwnd, root)
        ctrl(hwnd, "A")
        type_text(hwnd, "local")
        file.write_bytes(b"disk changed again")
        time.sleep(0.75)
        press(hwnd, key.VK_F8)

        time.sleep(0.3)
        assert file.read_bytes() == b"disk changed again"
        ctrl(hwnd, "S")
        wait(lambda: file.read_bytes() == b"local\r\ndisk changed again")
        ctrl(hwnd, "Z")
        ctrl(hwnd, "S")
        wait(lambda: file.read_bytes() == b"local")
        print("PASS: one Undo restores the exact pre-merge working text after Save.")
        print("PASS: overlapping edits are kept in working-copy then disk order, without a dialog. Save preserves CRLF and the unterminated last line.")


if __name__ == "__main__":
    run(Path(sys.argv[1]))
