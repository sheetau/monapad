"""Exercise the installed native editor through its Windows keyboard interface."""
import ctypes
from pathlib import Path
import sys
import struct
import time

import win32api
import win32con as key
import win32gui
import win32process

from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory, wait_for_exit

user32 = ctypes.windll.user32


def press(hwnd, virtual_key, *modifiers):
    target = win32process.GetWindowThreadProcessId(hwnd)[0]
    caller = win32api.GetCurrentThreadId()
    win32gui.PeekMessage(None, 0, 0, key.PM_NOREMOVE)
    assert user32.AttachThreadInput(caller, target, True)
    state = (ctypes.c_ubyte * 256)()
    user32.GetKeyboardState(state)
    # Set only the requested modifiers on this private desktop.
    pressed = type(state)()
    for modifier in modifiers:
        pressed[modifier] = 128
    try:
        assert user32.SetKeyboardState(pressed)
        code = ord(virtual_key) if isinstance(virtual_key, str) else virtual_key
        scan = win32api.MapVirtualKey(code, 0) << 16
        win32gui.PostMessage(hwnd, key.WM_KEYDOWN, code, scan | 1)
        time.sleep(0.07)
        win32gui.PostMessage(hwnd, key.WM_KEYUP, code, scan | 0xc0000001)
        time.sleep(0.04)
    finally:
        user32.SetKeyboardState(state)
        user32.AttachThreadInput(caller, target, False)


def ctrl(hwnd, virtual_key, *others):
    press(hwnd, virtual_key, key.VK_CONTROL, key.VK_LCONTROL, *others)


def type_text(hwnd, text):
    for (unit,) in struct.iter_unpack("<H", text.encode("utf-16-le")):
        win32gui.SendMessage(hwnd, key.WM_CHAR, unit, 1)
    time.sleep(0.15)

def dialog_button(pid, label):
    buttons = []

    def find_button(hwnd, _):
        if win32gui.GetClassName(hwnd) == "Button" and win32gui.GetWindowText(hwnd) == label:
            buttons.append(hwnd)
        return True

    def find_dialog(hwnd, _):
        if (win32process.GetWindowThreadProcessId(hwnd)[1] == pid
                and win32gui.GetClassName(hwnd) == "#32770" and win32gui.IsWindowVisible(hwnd)):
            win32gui.EnumChildWindows(hwnd, find_button, None)
        return True

    win32gui.EnumWindows(find_dialog, None)
    return next(iter(buttons), None)


def wait_for_editor(hwnd, folder):
    # Titles are assigned before the document accepts keyboard input.
    from PIL import Image
    from shell import capture
    scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96

    def painted():
        capture(hwnd, folder, "first-editor-frame")
        with Image.open(folder / "first-editor-frame.png") as image:
            box = tuple(round(v * scale) for v in (48, 53, 130, 74))
            return image.crop(box).convert("L").getextrema()[1] > 100

    wait(painted)


def run(exe):
    from notes import draft_contains, save_dialog
    from shell import hit

    with TemporaryProfileDirectory() as tmp, DesktopJob(timeout=50, windows=3) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "document.txt"
        original = b"\xef\xbb\xbf" + "first\r\nsecond  ".encode()
        doc.write_bytes(original)
        handle, pid = job.start(exe, [doc], profile)
        wait(lambda: any(doc.name in win32gui.GetWindowText(h) for h in windows(pid)))
        first = windows(pid)[0]
        wait_for_editor(first, root)
        # Simulate the native caption move loop on the private desktop. Do not
        # click in the editor again before typing at the original caret.
        scale = user32.GetDpiForWindow(first) / 96
        x = win32gui.GetClientRect(first)[2] - round(175 * scale)
        y = round(16 * scale)
        assert hit(first, x, y) == key.HTCAPTION
        sx, sy = win32gui.ClientToScreen(first, (x, y))
        point = win32api.MAKELONG(sx, sy)
        win32gui.PostMessage(first, key.WM_NCLBUTTONDOWN, key.HTCAPTION, point)
        time.sleep(.1)
        win32gui.PostMessage(first, key.WM_MOUSEMOVE, key.MK_LBUTTON, win32api.MAKELONG(x + 30, y + 20))
        win32gui.PostMessage(first, key.WM_LBUTTONUP, 0, win32api.MAKELONG(x + 30, y + 20))
        time.sleep(.15)
        type_text(first, "編集")
        ctrl(first, "S")
        edited = original[:3] + "編集".encode() + original[3:]
        wait(lambda: doc.read_bytes() == edited)
        print("PASS: caption drag retains editor focus. BOM, CRLF, trailing spaces and EOF survive Save.", flush=True)
        # Split copies the view of the same Zed buffer. Verify edits and Undo across the split.
        ctrl(first, 0xdc)
        time.sleep(0.25)
        type_text(first, "X")
        ctrl(first, "S")
        wait(lambda: doc.read_bytes() != edited)
        ctrl(first, "Z")
        ctrl(first, "S")
        wait(lambda: doc.read_bytes() == edited)
        print("PASS: split buffer edit and undo.", flush=True)
        ctrl(first, "N", key.VK_MENU, key.VK_LMENU)
        wait(lambda: len(windows(pid)) == 2)
        second = next(h for h in windows(pid) if h != first)
        type_text(second, "Y")
        ctrl(second, "S")
        wait(lambda: b"Y" in doc.read_bytes())
        ctrl(second, "Z")
        ctrl(second, "S")
        wait(lambda: doc.read_bytes() == edited)
        print("PASS: tab transfer, edit, save and undo in a second native window.", flush=True)
        ctrl(second, "T", key.VK_MENU, key.VK_LMENU)
        notes = profile / "Library" / "Notes"
        time.sleep(0.2)
        assert not list(notes.glob("*.txt"))
        type_text(second, "日本語のノート")
        wait(lambda: list(notes.glob("*.txt")))
        named, = notes.glob("*.txt")
        wait(lambda: named.exists() and named.read_text(encoding="utf8") == "日本語のノート")
        print("PASS: native Notes creation and automatic save.", flush=True)
        ctrl(second, "T")
        time.sleep(0.2)
        type_text(second, "下書き")
        ctrl(second, "S", key.VK_MENU, key.VK_LMENU)
        wait(lambda: len(list(notes.glob("*.txt"))) == 2)
        converted, = set(notes.glob("*.txt")) - {named}
        wait(lambda: converted.is_file() and converted.read_text(encoding="utf8") == "下書き")
        wait(lambda: "下書き" in win32gui.GetWindowText(second))
        ctrl(second, key.VK_END)
        type_text(second, "からノートへ")
        wait(lambda: converted.read_text(encoding="utf8") == "下書きからノートへ")
        print("PASS: Save As Note keeps the draft open for subsequent autosave.", flush=True)
        ctrl(second, "T")
        time.sleep(0.2)
        type_text(second, "破棄した下書き")
        ctrl(second, "W")
        wait(lambda: dialog_button(pid, "Don't Save"))
        win32gui.PostMessage(dialog_button(pid, "Don't Save"), key.BM_CLICK, 0, 0)
        discarded = profile / "Library/Recovery/Discarded/破棄した下書き.txt"
        wait(lambda: discarded.exists() and discarded.read_text(encoding="utf8") == "破棄した下書き")
        print("PASS: closing a dirty draft through the native discard dialog keeps a recovery copy.", flush=True)
        wait(lambda: not dialog_button(pid, "Don't Save"))
        ctrl(second, "P")
        time.sleep(.25)
        type_text(second, discarded.stem)
        time.sleep(.25)
        press(second, key.VK_RETURN)
        time.sleep(.25)
        assert discarded.name not in win32gui.GetWindowText(second)
        press(second, key.VK_ESCAPE)
        ctrl(second, "T", key.VK_SHIFT, key.VK_LSHIFT)
        wait(lambda: win32gui.GetWindowText(second) == "Monapad")
        ctrl(second, "Z")  # The restored text itself is not an undoable insertion.
        ctrl(second, key.VK_END)
        type_text(second, "再開")
        wait(lambda: draft_contains(profile, "破棄した下書き再開"))
        ctrl(second, "S")
        wait(lambda: save_dialog(pid))
        win32gui.PostMessage(save_dialog(pid), key.WM_COMMAND, key.IDCANCEL, 0)
        wait(lambda: not save_dialog(pid))
        assert discarded.read_text(encoding="utf8") == "破棄した下書き"
        print("PASS: Ctrl+P excludes discards. Reopen creates an independent untitled draft.", flush=True)
        ctrl(second, "Z")
        ctrl(second, "W")
        wait(lambda: dialog_button(pid, "Don't Save"))
        win32gui.PostMessage(dialog_button(pid, "Don't Save"), key.BM_CLICK, 0, 0)
        wait(lambda: not dialog_button(pid, "Don't Save"))
        assert job.counts()[0] == 1
        win32gui.PostMessage(second, key.WM_CLOSE, 0, 0)
        wait(lambda: len(windows(pid)) == 1)
        win32gui.PostMessage(first, key.WM_CLOSE, 0, 0)
        assert wait_for_exit(handle) == 0
        print("PASS: clean close, no child GUI process.", flush=True)


def backup_feedback(exe):
    import json
    from recovery import checkpoint
    from shell import client_frame

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "settings.json").write_text(json.dumps({
            "theme": "Monapad Dark", "status_bar": {"experimental.show": True},
        }), encoding="utf8")
        doc = root / "status.txt"
        doc.write_bytes(b"base")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = user32.GetDpiForWindow(hwnd) / 96

        def green():
            image = client_frame(hwnd)
            strip = image.crop((0, image.height - round(28 * scale), image.width * 2 // 3, image.height))
            return max(g - r for _, (r, g, b) in strip.getcolors(100000))

        assert green() < 30
        ctrl(hwnd, key.VK_END)
        win32gui.SendMessage(hwnd, key.WM_CHAR, ord("!"), 1)
        levels = []
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            levels.append(green())
            if levels[-1] > 75:
                break
            time.sleep(.01)
        assert levels[-1] > 75 and any(30 < value < 75 for value in levels), levels
        time.sleep(.25)
        for ch in "typing":
            win32gui.SendMessage(hwnd, key.WM_CHAR, ord(ch), 1)
            for _ in range(4):
                time.sleep(.025)
                assert green() > 75, "backup indicator flashed while typing"
        wait(lambda: checkpoint(profile, doc.name, "base", "base!typing"))
        assert doc.read_bytes() == b"base"
        print("PASS: backup feedback fades in and stays steady during typing. Session contents are current.")


def context_menu_positions(exe):
    import json
    from shell import click, client_frame

    with TemporaryProfileDirectory() as tmp, DesktopJob(timeout=55, windows=1) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "Context.txt"
        original = ("日本語の本文\n\n" + "wrapped text " * 28 + "\n") * 30
        doc.write_text(original, encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = user32.GetDpiForWindow(hwnd) / 96
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f7": "editor::OpenContextMenu",
                                                   "f8": "workspace::ZoomIn"}}]), encoding="utf8")
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        win32gui.SetWindowPos(hwnd, None, 40, 40, round(900 * scale), round(520 * scale),
                              key.SWP_NOACTIVATE | key.SWP_NOZORDER)
        time.sleep(.35)

        def painted(box):
            im = client_frame(hwnd)
            area = im.crop(tuple(round(v * scale) for v in box))
            return any(c == (26, 26, 30) and n > 2200 * scale ** 2
                       for n, c in area.getcolors(area.width * area.height))

        def menu(x, y, dismiss=True):
            pos = round(x * scale) | (round(y * scale) << 16)
            win32gui.SendMessage(hwnd, key.WM_MOUSEMOVE, 0, pos)
            time.sleep(.06)
            win32gui.SendMessage(hwnd, key.WM_RBUTTONDOWN, key.MK_RBUTTON, pos)
            win32gui.SendMessage(hwnd, key.WM_RBUTTONUP, 0, pos)
            box = (x + 14, y + 8, x + 145, y + 90)
            wait(lambda: painted(box))
            if dismiss:
                press(hwnd, key.VK_ESCAPE)
                wait(lambda: not painted(box))

        menu(65, 58)
        ctrl(hwnd, "T")
        wait(lambda: win32gui.GetWindowText(hwnd) == "Monapad")
        menu(210, 155)  # Below the last row of a completely empty draft.
        for _ in range(10):
            type_text(hwnd, "日本語 " + "long row " * 22)
            for _ in range(3):
                press(hwnd, key.VK_RETURN)
        ctrl(hwnd, key.VK_END)
        time.sleep(.25)
        for x, y in [(72, 58), (240, 105), (390, 186)]:
            menu(x, y)
        press(hwnd, key.VK_F8)
        time.sleep(.35)
        menu(270, 95)
        menu(370, 180)
        press(hwnd, key.VK_F7)
        wait(lambda: painted((140, 44, 740, 410)))
        press(hwnd, key.VK_ESCAPE)
        ctrl(hwnd, "1")
        wait(lambda: doc.name in win32gui.GetWindowText(hwnd))
        ctrl(hwnd, key.VK_END)
        time.sleep(.25)
        menu(290, 120, dismiss=False)
        click(hwnd, 348, 261, scale)  # Select All in the menu, then edit that selection.
        type_text(hwnd, "replacement")
        ctrl(hwnd, "S")
        wait(lambda: doc.read_text(encoding="utf8") == "replacement")
        ctrl(hwnd, "Z")
        ctrl(hwnd, "S")
        wait(lambda: doc.read_text(encoding="utf8") == original)
        print("PASS: anchored edit menus work in empty and scrolled drafts, focused mode and saved files; Select All and Undo target the document.")


def save_outside_notes(exe):
    from notes import save_dialog
    import json
    import subprocess
    # Query the localized shell name in a separate process. Initializing shell COM
    # on the GUI test thread would prevent it from attaching to its private desktop.
    lookup = ("from win32com.shell import shell, shellcon; import json; "
              "p=shell.SHGetFolderPath(0,shellcon.CSIDL_PERSONAL,None,0); "
              "print(json.dumps([p,shell.SHGetFileInfo(p,0,shellcon.SHGFI_DISPLAYNAME)[1][3]]))")
    location, display_name = json.loads(subprocess.check_output([sys.executable, "-c", lookup]))
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2, timeout=50) as job:
        root = Path(tmp)
        profile = root / "profile"
        folder = profile / "Library/Notes/nested"
        folder.mkdir(parents=True)
        note = folder / "managed.txt"
        note.write_text("Managed note", encoding="utf8")
        _, pid = job.start(exe, [note], profile)
        wait(lambda: windows(pid) and "Managed note" in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)

        def new_draft(name):
            ctrl(hwnd, "T")
            wait(lambda: win32gui.GetWindowText(hwnd) == "Monapad")
            type_text(hwnd, name)
            ctrl(hwnd, "S")

        documents = Path(location)
        external = root / "external"
        external.mkdir()
        for expected in (documents, external):
            if expected == external:
                source = external / "file.txt"
                source.write_text("External file", encoding="utf8")
                job.start(exe, [source], profile)
                wait(lambda: source.name in win32gui.GetWindowText(hwnd))
                job.start(exe, [note], profile)
                wait(lambda: "Managed note" in win32gui.GetWindowText(hwnd))
            new_draft("Scratch")
            wait(lambda: save_dialog(pid))
            dialog = save_dialog(pid)
            # Windows can show the known folder's localized display name in its address bar.
            def points_to_expected():
                labels = []
                def visit(child, _):
                    if win32gui.GetClassName(child) == "ToolbarWindow32":
                        value = ctypes.create_unicode_buffer(2048)
                        user32.SendMessageW(child, key.WM_GETTEXT, len(value), ctypes.byref(value))
                        labels.append(value.value)
                win32gui.EnumChildWindows(dialog, visit, None)
                return any(label.endswith(str(expected)) or
                           (expected == documents and label.endswith(display_name)) for label in labels)
            wait(points_to_expected)
            win32gui.PostMessage(dialog, key.WM_COMMAND, key.IDCANCEL, 0)
            wait(lambda: not save_dialog(pid))

        settings = next(profile.rglob("settings.json"))
        config = json.loads(settings.read_bytes())
        config["use_system_path_prompts"] = False
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(.4)
        job.start(exe, [note], profile)
        wait(lambda: "Managed note" in win32gui.GetWindowText(hwnd))
        new_draft("PickerCheck")
        time.sleep(.4)
        press(hwnd, key.VK_RETURN)
        target = external / "PickerCheck.txt"
        wait(lambda: target.exists())
        assert target.read_text(encoding="utf8") == "PickerCheck"
        assert list(folder.iterdir()) == [note]
        print("PASS: normal saves after a Note start in Documents or the previous external folder, including the in-app picker.")


def untitled_language(exe):
    from notes import save_dialog
    from contextlib import closing
    import sqlite3

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2) as job:
        root = Path(tmp)
        profile = root / "profile"
        seed = root / "seed.txt"
        seed.write_text("seed", encoding="utf8")
        _, pid = job.start(exe, [seed], profile)
        wait(lambda: windows(pid) and seed.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        ctrl(hwnd, "T")
        wait(lambda: seed.name not in win32gui.GetWindowText(hwnd))
        text = "# Draft with **many Markdown words**, [a link](https://example.org) and inline code."
        type_text(hwnd, text)

        def stored_language():
            for path in profile.rglob("db.sqlite"):
                with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
                    if db.execute("SELECT 1 FROM sqlite_master WHERE name='editors'").fetchone():
                        row = db.execute("SELECT language FROM editors WHERE contents=?", (text,)).fetchone()
                        if row:
                            return row[0]

        wait(lambda: stored_language() == "Monapad")
        ctrl(hwnd, "S")
        wait(lambda: save_dialog(pid))
        dialog = save_dialog(pid)
        fields = []
        def collect(child, _):
            if win32gui.GetClassName(child) == "Edit" and win32gui.IsWindowVisible(child):
                fields.append(child)
        win32gui.EnumChildWindows(dialog, collect, None)
        field = next(f for f in fields if win32gui.GetClassName(win32gui.GetParent(f)) == "ComboBox")
        value = ctypes.create_unicode_buffer(1024)
        user32.SendMessageW(field, key.WM_GETTEXT, len(value), ctypes.byref(value))
        assert value.value.endswith(".txt"), value.value
        target = root / "draft.md"
        win32gui.SendMessage(field, key.WM_SETTEXT, 0, str(target))
        win32gui.PostMessage(dialog, key.WM_COMMAND, key.IDOK, 0)
        wait(lambda: target.exists() and target.name in win32gui.GetWindowText(hwnd))
        assert target.read_text(encoding="utf8") == text
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "!")
        text += "!"
        wait(lambda: stored_language() == "Markdown")
        print("PASS: a new tab retains Monapad, suggests .txt and switches to Markdown when saved as .md.")


if __name__ == "__main__":
    backup_feedback(Path(sys.argv[1]))
    context_menu_positions(Path(sys.argv[1]))
    save_outside_notes(Path(sys.argv[1]))
    untitled_language(Path(sys.argv[1]))
    run(Path(sys.argv[1]))
