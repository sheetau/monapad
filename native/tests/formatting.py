"""Exercise Zed formatting and independent save settings on a private desktop."""
import json
from pathlib import Path
import sys
import tempfile
import time

import win32con as key
import win32gui

from editor import ctrl, press, type_text
from startup import wait, windows
from windows_job import DesktopJob


def run(exe):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=40) as job:
        root = Path(tmp)
        profile = root / "profile"
        md = root / "sample.md"
        note = root / "sample.monapad"
        breaks = b"first  \r\nsecond\\\r\nthird\r\n\r\n"
        md.write_bytes(b"#   Heading\r\n\r\n" + breaks + b"Body")
        original = breaks + b"*   one\r\n*   two\r\n\t##   notebook\r\n\t-#   note\r\n~~~\r\n#   literal\r\n~~~"
        normalized = original.replace(b"*   ", b"- ").replace(b"##   notebook", b"## notebook").replace(b"-#   note", b"-# note").replace(b"\r\n\t-# note\r\n", b"\r\n\r\n\t-# note\r\n\r\n")
        note.write_bytes(original)
        _, pid = job.start(exe, [md, note], profile)
        wait(lambda: windows(pid) and note.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {
            "f5": "editor::Format",
            "f6": "monapad::ToggleMonapadFormatOnSave",
            "f7": "monapad::ToggleMarkdownFormatOnSave"
        }}]), encoding="utf8")
        settings = keymap.parent / "settings.json"

        def toggle(binding, language, expected):
            press(hwnd, binding)
            wait(lambda: json.loads(settings.read_bytes())["languages"].get(language, {}).get("format_on_save") == expected)
            time.sleep(0.25)

        time.sleep(0.45)
        press(hwnd, key.VK_F5)
        time.sleep(0.35)
        ctrl(hwnd, "S")
        wait(lambda: note.read_bytes() == normalized)
        ctrl(hwnd, "Z")
        ctrl(hwnd, "S")
        wait(lambda: note.read_bytes() == original)
        toggle(key.VK_F6, "Monapad", "on")
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "!")
        ctrl(hwnd, "S")
        wait(lambda: note.read_bytes() == normalized + b"!")
        ctrl(hwnd, "1")
        wait(lambda: md.name in win32gui.GetWindowText(hwnd))
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "!")
        ctrl(hwnd, "S")
        wait(lambda: md.read_bytes() == b"#   Heading\r\n\r\n" + breaks + b"Body!")
        press(hwnd, key.VK_F5)
        time.sleep(0.3)
        ctrl(hwnd, "S")
        wait(lambda: md.read_bytes() == b"# Heading\r\n\r\n" + breaks + b"Body!\r\n")
        ctrl(hwnd, "Z")
        ctrl(hwnd, "S")
        wait(lambda: md.read_bytes().startswith(b"#   Heading"))
        toggle(key.VK_F7, "Markdown", "on")
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "?")
        ctrl(hwnd, "S")
        wait(lambda: md.read_bytes() == b"# Heading\r\n\r\n" + breaks + b"Body!?\r\n")
        # The first and subsequent timer saves of managed Notes have their own entry paths.
        ctrl(hwnd, "T", key.VK_MENU, key.VK_LMENU)
        type_text(hwnd, "Autosave format")
        press(hwnd, key.VK_RETURN)
        type_text(hwnd, "##   first")
        library = profile / "Library/Notes"
        wait(lambda: list(library.glob("*.txt")))
        managed, = library.glob("*.txt")
        wait(lambda: managed.is_file() and b"##   first" in managed.read_bytes())
        ctrl(hwnd, key.VK_END)
        press(hwnd, key.VK_RETURN)
        type_text(hwnd, "-#   second")
        wait(lambda: b"-#   second" in managed.read_bytes())
        press(hwnd, key.VK_RETURN)
        type_text(hwnd, "> printed")
        press(hwnd, key.VK_RETURN)
        type_text(hwnd, "path\\ ")
        expected = b"Autosave format\n##   first\n-#   second\n> printed\npath\\ "
        normalized_note = b"Autosave format\n\n## first\n\n-# second\n\n> printed\n\npath\\ "
        def stored():
            return managed.read_bytes().replace(b"\r\n", b"\n")
        try:
            wait(lambda: stored() == expected)
        except AssertionError as error:
            raise AssertionError((stored(), expected)) from error
        ctrl(hwnd, "S")
        wait(lambda: stored() == normalized_note)
        ctrl(hwnd, "S")
        time.sleep(0.3)
        assert stored() == normalized_note
        print("PASS: Notes keep typed text on timer saves and Enter; explicit save formats subtext and quotes and preserves trailing backslashes. Manual format, Undo, language settings and CRLF verified.")


if __name__ == "__main__":
    run(Path(sys.argv[1]))
