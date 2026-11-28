"""Verify the tab sequence after reopening closed files on a private desktop."""
from pathlib import Path
import sys

import win32con as key
import win32gui

from editor import ctrl, wait_for_editor
from startup import wait, windows
from tab_drag import check_tab
from windows_job import DesktopJob, TemporaryProfileDirectory


def run(exe):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=45) as job:
        root = Path(tmp)
        files = [root / f"{name}.txt" for name in ("Alpha", "Bravo", "Charlie", "Delta", "Echo")]
        for file in files:
            file.write_text(file.stem, encoding="utf8")
        _, pid = job.start(exe, files, root / "profile")
        wait(lambda: windows(pid) and files[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)

        def close(index, file):
            check_tab(hwnd, index, file.name)
            ctrl(hwnd, "W")
            wait(lambda: file.name not in win32gui.GetWindowText(hwnd))

        def reopen(file):
            ctrl(hwnd, "T", key.VK_SHIFT, key.VK_LSHIFT)
            wait(lambda: file.name in win32gui.GetWindowText(hwnd))

        close(2, files[1])
        close(3, files[3])
        check_tab(hwnd, 1, files[0].name)
        reopen(files[3])
        check_tab(hwnd, 3, files[3].name)
        check_tab(hwnd, 4, files[4].name)
        reopen(files[1])
        for index, file in enumerate(files, 1):
            check_tab(hwnd, index, file.name)

        close(1, files[0])
        check_tab(hwnd, 4, files[4].name)
        reopen(files[0])
        check_tab(hwnd, 1, files[0].name)
        close(5, files[4])
        check_tab(hwnd, 1, files[0].name)
        reopen(files[4])
        check_tab(hwnd, 5, files[4].name)
        print("PASS: first, middle and last tab positions and reverse-order reopening after changing active tabs.")


if __name__ == "__main__":
    run(Path(sys.argv[1]))
