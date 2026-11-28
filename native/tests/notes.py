"""Exercise the native Notes panel and live keymap on an isolated desktop."""
import json
from pathlib import Path
import sys
import tempfile
import time
from uuid import UUID

import win32con as key
import win32gui
import win32process

from editor import ctrl, press, type_text
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def save_dialog(pid):
    found = []
    def visit(hwnd, _):
        if (win32process.GetWindowThreadProcessId(hwnd)[1] == pid and win32gui.IsWindowVisible(hwnd)
                and win32gui.GetClassName(hwnd) == "#32770"):
            found.append(hwnd)
    win32gui.EnumWindows(visit, None)
    return next(iter(found), None)


def draft_contains(profile, text):
    import sqlite3
    from contextlib import closing
    for db_path in profile.rglob("db.sqlite"):
        with closing(sqlite3.connect(db_path.as_uri() + "?mode=ro", uri=True)) as db:
            if db.execute("SELECT 1 FROM sqlite_master WHERE name='editors'").fetchone():
                if db.execute("SELECT 1 FROM editors WHERE buffer_path IS NULL AND contents=?", (text,)).fetchone():
                    return True
    return False


def run(exe, screenshots=None):
    with TemporaryProfileDirectory() as tmp:
        root = Path(tmp)
        legacy = root / "legacy"
        notes = legacy / "notes"
        notes.mkdir(parents=True)
        rows = []
        for i, title in enumerate(["Beta", "Alpha", "Gamma"]):
            (notes / f"{i}.txt").write_text(title, encoding="utf8")
            rows.append({"id": str(i), "title": title, "order": i, "pinned": False})
        (notes / "notes.json").write_text(json.dumps({"notes": rows}), encoding="utf8")
        profile = root / "profile"
        beta = profile / "Library/Notes/0.txt"
        with DesktopJob(windows=1) as job:
            _, pid = job.start(exe, [], profile, {"MONAPAD_LEGACY_PROFILE": str(legacy)})
            wait(lambda: windows(pid) and beta.is_file())
            job.start(exe, [beta], profile)
            wait(lambda: "Beta" in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(0.35)
            # Alpha sorts before Beta even though its backing filename is 1.txt.
            from shell import click
            import ctypes
            scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
            click(hwnd, 54, 124, scale)
            wait(lambda: "Alpha" in win32gui.GetWindowText(hwnd))
            # Resolve an unopened note by its displayed title, not its numeric source filename.
            click(hwnd, 450, 135, scale)
            ctrl(hwnd, "P")
            time.sleep(0.3)
            type_text(hwnd, "Gamma")
            time.sleep(0.3)
            if screenshots is not None:
                from shell import capture
                capture(hwnd, screenshots, "note-finder")
            press(hwnd, key.VK_RETURN)
            wait(lambda: "Gamma" in win32gui.GetWindowText(hwnd))
        # Carry in an external file from a previous session; only durable history knows it.
        previous = root / "Earlier meeting.txt"
        previous.write_text("Previous session", encoding="utf8")
        history = profile / "Library/recent-documents.json"
        history.write_text(json.dumps([str(previous), *json.loads(history.read_bytes())]), encoding="utf8")


        with DesktopJob(windows=1) as job:
            _, pid = job.start(exe, [beta], profile)
            wait(lambda: windows(pid) and "Beta" in win32gui.GetWindowText(windows(pid)[0]))
            keymap = next(profile.rglob("keymap.json"))
            bindings = {
                "f6": "monapad::OpenRecentFile",
                "f7": "monapad::ToggleSyntaxColors",
                "f8": "monapad::NewNote",
                "f9": "monapad::ToggleTabPaths",
            }
            keymap.write_text(json.dumps([{"context": "Editor", "bindings": bindings}]), encoding="utf8")
            time.sleep(0.6)
            hwnd = windows(pid)[0]
            press(hwnd, key.VK_F6)
            time.sleep(0.2)
            type_text(hwnd, "Earlier meeting")
            time.sleep(0.25)
            press(hwnd, key.VK_RETURN)
            wait(lambda: previous.name in win32gui.GetWindowText(hwnd))
            ctrl(hwnd, "W")
            wait(lambda: "Beta" in win32gui.GetWindowText(hwnd))
            for shortcut, flag in [(key.VK_F7, "hide-syntax-colors"), (key.VK_F9, "show-tab-paths")]:
                marker = keymap.parent / flag
                press(windows(pid)[0], shortcut)
                wait(marker.is_file)
                press(windows(pid)[0], shortcut)
                wait(lambda: not marker.exists())
            press(windows(pid)[0], key.VK_F8)
            time.sleep(0.2)
            type_text(windows(pid)[0], "From keymap")
            wait(lambda: len(list(beta.parent.glob("*.txt"))) == 4)
        with DesktopJob(windows=1) as job:
            _, pid = job.start(exe, [beta], profile)
            wait(lambda: windows(pid) and "Beta" in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            keymap = next(profile.rglob("keymap.json"))
            keymap.write_text(json.dumps([{"bindings": {
                "f5": "monapad::DuplicateNote", "f6": "monapad::ConvertNoteToUntitled"
            }}]), encoding="utf8")
            time.sleep(0.45)
            ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(0.25)
            originals = set(beta.parent.glob("*.txt"))
            press(hwnd, key.VK_F5)
            wait(lambda: set(beta.parent.glob("*.txt")) - originals)
            duplicate, = set(beta.parent.glob("*.txt")) - originals
            assert UUID(duplicate.stem).version == 4
            wait(lambda: "Beta" in win32gui.GetWindowText(hwnd))
            assert duplicate.read_bytes() == beta.read_bytes()
            ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(0.25)
            press(hwnd, key.VK_F6)
            try:
                wait(lambda: not duplicate.exists() and draft_contains(profile, "Beta"))
            except AssertionError:
                print("Conversion state", duplicate.exists(), win32gui.GetWindowText(hwnd), flush=True)
                raise
            assert beta.read_bytes() == b"Beta"
        source = beta.parent / "Convert me.txt"
        target = root / "Converted.txt"
        source.write_text("日本語のノート", encoding="utf8")
        with DesktopJob(windows=2) as job:
            _, pid = job.start(exe, [source], profile)
            wait(lambda: windows(pid) and "日本語のノート" in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            keymap = next(profile.rglob("keymap.json"))
            keymap.write_text(json.dumps([{"bindings": {"f7": "monapad::ConvertNoteToFile"}}]), encoding="utf8")
            time.sleep(0.4)
            def convert():
                ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
                time.sleep(0.25)
                press(hwnd, key.VK_F7)
                wait(lambda: save_dialog(pid))
                return save_dialog(pid)

            dialog = convert()
            win32gui.PostMessage(dialog, key.WM_COMMAND, key.IDCANCEL, 0)
            wait(lambda: not save_dialog(pid))
            assert source.exists() and not target.exists()
            dialog = convert()
            fields = []
            def edit_field(child, _):
                if win32gui.GetClassName(child) == "Edit" and win32gui.IsWindowVisible(child):
                    fields.append(child)
            win32gui.EnumChildWindows(dialog, edit_field, None)
            name_field = next((field for field in fields if win32gui.GetClassName(win32gui.GetParent(field)) == "ComboBox"), None)
            assert name_field, [(win32gui.GetDlgCtrlID(f), win32gui.GetClassName(win32gui.GetParent(f))) for f in fields]
            win32gui.SendMessage(name_field, key.WM_SETTEXT, 0, str(target))
            win32gui.PostMessage(dialog, key.WM_COMMAND, key.IDOK, 0)
            wait(lambda: target.exists() and not source.exists())
            assert target.read_text(encoding="utf8") == "日本語のノート"
        print("PASS: cancelling Save As retains the Note and a successful conversion preserves its text.")
        print("PASS: duplicate and convert keep the original note and persist the new draft.")
        print("PASS: Notes sort by visible title. The finder opens a closed note by title and an external file from durable history; restart and live keymap verified.")


def notebook_controls(exe, output=None):
    import ctypes
    from PIL import Image
    from shell import capture, click
    from preview import pane_count
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        evidence = output or root
        doc = root / "Original.txt"
        doc.write_text("find me", encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        win32gui.SetWindowPos(hwnd, None, 40, 40, round(1100*scale), round(650*scale),
                              key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f6": "monapad::ShowNotes",
            "f7": "monapad::NewNote", "f8": "workspace::ZoomIn",
            "f9": "monapad::ToggleStatusBar", "f10": "monapad::ToggleTabPaths"}}]), encoding="utf8")
        time.sleep(0.4)
        press(hwnd, key.VK_F9)
        press(hwnd, key.VK_F7)
        time.sleep(0.4)
        capture(hwnd, evidence, "new-note-before-typing")
        with Image.open(evidence / "new-note-before-typing.png") as im:
            box = tuple(round(v*scale) for v in (250, 7, 457, 26))
            blue = sum(n for n, (r,g,b) in im.crop(box).getcolors(10000) if b > r+45 and g > r+20)
            assert blue > 8, ("unsaved note title",blue)
        type_text(hwnd, "Notebook sample")
        library = profile / "Library/Notes"
        wait(lambda: list(library.glob("*.txt")))
        saved, = library.glob("*.txt")
        assert UUID(saved.stem).version == 4
        wait(lambda: saved.is_file() and "Notebook sample" in win32gui.GetWindowText(hwnd))
        time.sleep(0.2)
        press(hwnd, key.VK_F8)
        time.sleep(.25)
        def zoom_title(name):
            capture(hwnd, evidence, name)
            with Image.open(evidence / (name + ".png")) as image:
                box = tuple(round(v * scale) for v in (20, 1, image.width / scale - 108, 23))
                return image.convert("RGB").crop(box)
        title_only = zoom_title("zoom-note")
        # The note title uses the inactive accent, halfway between the controls.
        accent = sum(count for count, (r, g, b) in title_only.getcolors(10000)
                     if b > r + 20 and g > r + 8)
        assert accent > 8
        press(hwnd, key.VK_F10)
        wait(lambda: (keymap.parent / "show-tab-paths").is_file())
        with_path = zoom_title("zoom-note-path")
        from PIL import ImageChops
        changed = ImageChops.difference(title_only, with_path).getbbox()
        assert changed is None, changed
        ink = ImageChops.difference(title_only, Image.new("RGB", title_only.size, title_only.getpixel((0, 5)))).getbbox()
        assert ink and abs(ink[0] + ink[2] - title_only.width) < 6 * scale, ink
        press(hwnd, key.VK_F10)
        wait(lambda: not (keymap.parent / "show-tab-paths").is_file())
        assert zoom_title("zoom-note-path-hidden").tobytes() == title_only.tobytes()
        click(hwnd, 12, 12, scale)
        capture(hwnd, evidence, "saved-note-status")
        # The tab's trailing slot stays identical while a managed Note is dirty;
        # the status bar continues to expose its pending save.
        title = win32gui.GetWindowText(hwnd)
        ctrl(hwnd, key.VK_END)
        press(hwnd, key.VK_RETURN)
        type_text(hwnd, "second line")
        capture(hwnd, evidence, "note-dirty-status")
        wait(lambda: "second line" in saved.read_text(encoding="utf8"))
        with Image.open(evidence / "saved-note-status.png") as clean, Image.open(evidence / "note-dirty-status.png") as dirty:
            box = tuple(round(v*scale) for v in (440,5,469,29))
            assert clean.crop(box).tobytes() == dirty.crop(box).tobytes()
            status = (0, clean.height - round(30 * scale), round(530*scale), clean.height)
            assert clean.crop(status).tobytes() != dirty.crop(status).tobytes()
        assert win32gui.GetWindowText(hwnd) == title
        ctrl(hwnd, "A")
        type_text(hwnd, "Notebook sample")
        wait(lambda: saved.read_text(encoding="utf8") == "Notebook sample")

        # The status bar preview button opens the same native view without a key binding.
        height = win32gui.GetClientRect(hwnd)[3] / scale
        click(hwnd, 42, height - 15, scale)
        type_text(hwnd, "Notebook")
        capture(hwnd, evidence, "note-buffer-search")
        press(hwnd, key.VK_ESCAPE)
        click(hwnd, 86, height - 15, scale)
        press(hwnd, key.VK_HOME)
        press(hwnd, key.VK_RETURN)
        type_text(hwnd, "Replacement")
        wait(lambda: saved.read_text(encoding="utf8") == "Replacement")
        capture(hwnd, evidence, "edited-note-tab")
        title_box = tuple(round(v * scale) for v in (258, 9, 366, 25))
        with Image.open(evidence / "saved-note-status.png") as original, Image.open(evidence / "edited-note-tab.png") as updated:
            assert original.crop(title_box).tobytes() != updated.crop(title_box).tobytes()
        assert list(library.glob("*.txt")) == [saved]
        click(hwnd, 64, height - 15, scale)
        wait(lambda: pane_count(profile, "MarkdownPreviewView") == 1)
        press(hwnd, key.VK_F6)
        time.sleep(0.3)
        click(hwnd, 194, 99, scale)
        type_text(hwnd, "Created from header")
        press(hwnd, key.VK_RETURN)
        wait(lambda: (profile / "Library/Notes/Created from header").is_dir())
        print("PASS: unsaved Note accent, autosave, status preview and header folder creation.")

def tree_titles_and_moves(exe, screenshots=None):
    from PIL import Image
    from shell import capture, click
    from tab_drag import drag
    import ctypes
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        folder = notes / "Folder"
        folder.mkdir(parents=True)
        note = notes / "Stable.txt"
        note.write_text("A", encoding="utf8")
        ordinary = root / "Ordinary.txt"
        ordinary.write_text("ordinary", encoding="utf8")
        _, pid = job.start(exe, [ordinary], profile)
        wait(lambda: windows(pid) and ordinary.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        time.sleep(0.45)
        frames = screenshots or root

        def row_pixels(name):
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as im:
                box = tuple(round(v * scale) for v in (36, 141, 175, 158))
                return im.crop(box).convert("L").point(lambda p: 255 if p > 71 else 0)

        before = row_pixels("closed-short-title")
        assert before.getbbox() and before.getbbox()[2] < round(18 * scale), before.getbbox()
        prefix = "External title for this note " * 5
        note.write_text(prefix + "end A", encoding="utf8")
        wait(lambda: (row_pixels("closed-external-title").getbbox() or (0,0,0,0))[2] > 90 * scale)
        from shell import hit
        hit(hwnd, 50 * scale, 149 * scale)
        time.sleep(0.12)
        capture(hwnd, frames, "note-row-hover")
        time.sleep(1)
        capture(hwnd, frames, "note-title-tooltip")
        from PIL import ImageChops
        with Image.open(frames / "note-row-hover.png") as hover, Image.open(frames / "note-title-tooltip.png") as tip:
            assert hover.getpixel((0, round(149 * scale))) == (26, 26, 30)
            assert hover.getpixel((round(7 * scale), round(149 * scale))) == (32, 32, 37)
            assert hover.getpixel((round(234 * scale), round(149 * scale))) == (26, 26, 30)
            box = tuple(round(v * scale) for v in (48, 153, 360, 255))
            assert ImageChops.difference(hover.crop(box), tip.crop(box)).getbbox(), "Hover must disclose the note title"
        # Both names have the same first 140 characters. Only a full-title
        # tooltip can show this edit while the ellipsized tree row stays still.
        hit(hwnd, 320 * scale, 130 * scale)
        note.write_text(prefix + "end WWW", encoding="utf8")
        time.sleep(0.45)
        hit(hwnd, 50 * scale, 149 * scale)
        time.sleep(0.85)
        capture(hwnd, frames, "note-title-tooltip-edited")
        with Image.open(frames / "note-title-tooltip.png") as first_tip, Image.open(frames / "note-title-tooltip-edited.png") as last_tip:
            box = tuple(round(v * scale) for v in (48, 158, 420, 360))
            assert ImageChops.difference(first_tip.crop(box), last_tip.crop(box)).getbbox()
        click(hwnd, 53, 149, scale)
        wait(lambda: "end WWW" in win32gui.GetWindowText(hwnd))
        click(hwnd, 450, 145, scale)
        ctrl(hwnd, "A")
        type_text(hwnd, "B")
        wait(lambda: (box := row_pixels("edited-note-title").getbbox()) and box[2] < 18 * scale)
        wait(lambda: note.read_bytes() == b"B")
        wait(lambda: win32gui.GetWindowText(hwnd).startswith("B "))
        with Image.open(frames / "edited-note-title.png") as active:
            for x in (7, 220):
                assert active.getpixel((round(x * scale), round(149 * scale))) == (36, 36, 41)
        # File actions use the stable path even when the rendered title differs.
        drag(hwnd, (round(30 * scale), round(149 * scale)), (round(48 * scale), round(124 * scale)),
             held=lambda: capture(hwnd, frames, "note-drop-target"))
        with Image.open(frames / "edited-note-title.png") as row, Image.open(frames / "note-drop-target.png") as held:
            def glyph_mask(frame, span, background):
                left, right = span
                box = tuple(round(v * scale) for v in (left, 137, right, 158))
                ink = frame.crop(box).convert("L")
                # Compare glyph coverage independently of the two different backgrounds.
                base = Image.new("RGB", (1, 1), background).convert("L").getpixel((0, 0))
                threshold = (base + ink.getextrema()[1]) / 2
                mask = ink.point(lambda p: 255 if p > threshold else 0)
                assert mask.getbbox()
                return mask.crop(mask.getbbox())
            with Image.open(frames / "note-row-hover.png") as hover:
                hover_color = hover.getpixel((round(7 * scale), round(149 * scale)))
            selected_color = row.getpixel((round(220 * scale), round(149 * scale)))
            # The chip crosses the selected row and the panel below it.
            for y in (148, 160):
                assert held.getpixel((round(84 * scale), round(y * scale))) == hover_color
            for row_span, chip_span in [((10, 30), (65, 85)), ((30, 46), (85, 100))]:
                expected = glyph_mask(row, row_span, selected_color)
                actual = glyph_mask(held, chip_span, hover_color)
                assert actual.size == expected.size and actual.tobytes() == expected.tobytes()
        moved = folder / note.name
        wait(lambda: moved.exists() and not note.exists())
        assert moved.read_bytes() == b"B"
        print("PASS: closed and edited titles follow contents; native tree drag moves the file into its folder.")


def removal_title(exe):
    import ctypes
    import shutil
    from windows_job import wait_for_exit
    from editor import dialog_button, wait_for_editor

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        notes.mkdir(parents=True)
        note = notes / "7db74131-e560-4154-aedd-0ad4a9425581.txt"
        note.write_text("\ufeff\nReadable title\nBody", encoding="utf8")
        external = root / "outside.txt"
        external.write_text("external", encoding="utf8")
        handle, pid = job.start(exe, [external], profile)
        wait(lambda: windows(pid) and external.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        time.sleep(0.4)
        # Right-click selects the closed note in the tree without opening it.
        x, y = (round(v * scale) for v in (48, 123))
        pos = x | (y << 16)
        for trash in (True, False):
            win32gui.SendMessage(hwnd, key.WM_RBUTTONDOWN, key.MK_RBUTTON, pos)
            win32gui.SendMessage(hwnd, key.WM_RBUTTONUP, 0, pos)
            press(hwnd, key.VK_END)
            if trash:
                press(hwnd, key.VK_UP)
            press(hwnd, key.VK_RETURN)
            wait(lambda: save_dialog(pid))
            dialog = save_dialog(pid)
            # TaskDialog exposes its instruction through UI Automation, not WM_GETTEXT.
            script = """
Add-Type -AssemblyName UIAutomationClient
$root = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]::new([long]$env:TEST_DIALOG))
$nodes = $root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
[IO.File]::WriteAllLines($env:TEST_TEXT, [string[]]($nodes | ForEach-Object { $_.Current.Name }))
"""
            output = root / "dialog.txt"
            reader, _ = job.start(shutil.which("powershell.exe"),
                                  ["-NoProfile", "-NonInteractive", "-Command", script], profile,
                                  {"TEST_DIALOG": str(dialog), "TEST_TEXT": str(output)})
            assert wait_for_exit(reader) == 0
            message = output.read_text(encoding="utf-8-sig")
            assert "Readable title" in message and note.name not in message, message
            assert ("Move to Trash" if trash else "Delete") in message.splitlines(), message
            win32gui.PostMessage(dialog_button(pid, "Cancel"), key.BM_CLICK, 0, 0)
            wait(lambda: not save_dialog(pid))
            assert note.is_file()
        win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
        assert wait_for_exit(handle) == 0
        print("PASS: trash and permanent-delete prompts name the unopened note by its first line.")


def context_menu_and_rename(exe, screenshots=None):
    import ctypes
    from itertools import groupby
    from PIL import Image
    from shell import capture, click
    from tab_drag import drag
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        folder = notes / "Folder"
        folder.mkdir(parents=True)
        note = notes / "opaque.txt"
        note.write_text("Readable name", encoding="utf8")
        external = root / "outside.txt"
        external.write_text("external", encoding="utf8")
        _, pid = job.start(exe, [external], profile)
        wait(lambda: windows(pid) and external.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        keys = next(profile.rglob("keymap.json"))
        keys.write_text(json.dumps([{"bindings": {"f2": "project_panel::Rename"}}]), encoding="utf8")
        frames = screenshots or root
        point = lambda x, y: (round(x * scale), round(y * scale))
        def menu(height, name):
            win32gui.SetWindowPos(hwnd, None, 20, 20, *point(1030,height), key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            time.sleep(0.4)
            x, y = point(60,147)
            pos = x | (y << 16)
            win32gui.SendMessage(hwnd, key.WM_MOUSEMOVE, 0, pos)
            win32gui.SendMessage(hwnd, key.WM_RBUTTONDOWN, key.MK_RBUTTON, pos)
            win32gui.SendMessage(hwnd, key.WM_RBUTTONUP, 0, pos)
            time.sleep(0.25)
            capture(hwnd, frames, name)
        def thumb(name):
            with Image.open(frames / (name + ".png")) as image:
                x = round(302 * scale)
                rows = range(round(96 * scale), image.height)
                sample = round(297 * scale)
                def thumb_ink(y):
                    return image.getpixel((x, y))[0] > image.getpixel((sample, y))[0]
                return max((list(group) for ink, group in groupby(rows, thumb_ink) if ink), key=len)
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        menu(850, "notes-context")
        with Image.open(frames / "notes-context.png") as im:
            def color(x,y):
                return im.getpixel(point(x,y))
            lines = [y for y in range(160, 630) if all(color(x,y) == (36,36,41)
                     and color(x,y-1) == color(x,y+1) == (26,26,30) for x in (70,165,295))]
            assert len(lines) >= 3, ("menu separators", lines)
        press(hwnd, key.VK_ESCAPE)
        menu(410, "notes-menu-top")
        upper = thumb("notes-menu-top")
        wheel = win32gui.ClientToScreen(hwnd, point(155,200))
        for _ in range(18):
            win32gui.SendMessage(hwnd, key.WM_MOUSEWHEEL, (-120 & 65535) << 16, ((wheel[1] & 65535) << 16) | (wheel[0] & 65535))
        time.sleep(0.15)
        capture(hwnd, frames, "notes-menu-bottom")
        lower = thumb("notes-menu-bottom")
        assert lower[0] > upper[0] + 40 * scale
        drag(hwnd, (round(302*scale), (lower[0]+lower[-1])//2), (round(302*scale), upper[0]))
        # Move off the thumb so its normal ink can be sampled.
        from shell import hit
        hit(hwnd,*point(155,200))
        capture(hwnd, frames, "notes-menu-drag-top")
        assert abs(thumb("notes-menu-drag-top")[0] - upper[0]) <= 2 * scale
        press(hwnd, key.VK_ESCAPE)
        click(hwnd, 42, 147, scale)
        press(hwnd, key.VK_F2)
        type_text(hwnd, "changed")
        press(hwnd, key.VK_RETURN)
        assert note.is_file() and list(notes.glob("*.txt")) == [note]
        click(hwnd, 42, 123, scale)
        press(hwnd, key.VK_F2)
        capture(hwnd, frames, "folder-rename-input")
        ctrl(hwnd, "A")
        type_text(hwnd, "Renamed")
        press(hwnd, key.VK_RETURN)
        wait(lambda: (notes / "Renamed").is_dir())
        print("PASS: native context menu dividers, wheel and thumb; protected filenames and editable folder names.")


def save_before_timer(exe):
    from windows_job import wait_for_exit
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        external = root / "ordinary.txt"
        external.write_text("ordinary", encoding="utf8")
        handle, pid = job.start(exe, [external], profile)
        wait(lambda: windows(pid) and external.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        keys = next(profile.rglob("keymap.json"))
        keys.write_text(json.dumps([{"bindings": {"f7": "monapad::NewNote", "f8": "pane::CloseItemsToTheRight"}}]), encoding="utf8")
        time.sleep(0.4)
        library = profile / "Library/Notes"
        def new_note():
            title = win32gui.GetWindowText(hwnd)
            press(hwnd, key.VK_F7)
            wait(lambda: win32gui.GetWindowText(hwnd) != title)
        def stored(text):
            return [p for p in library.glob("*.txt") if p.read_text(encoding="utf8") == text]
        new_note()
        type_text(hwnd, "  ")
        ctrl(hwnd, "S")
        ctrl(hwnd, "W")
        wait(lambda: external.name in win32gui.GetWindowText(hwnd))
        assert not list(library.glob("*.txt"))
        new_note()
        type_text(hwnd, "manual")
        ctrl(hwnd, "S")
        wait(lambda: stored("manual"))
        assert not save_dialog(pid)
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, " and close")
        ctrl(hwnd, "W")
        wait(lambda: stored("manual and close") and external.name in win32gui.GetWindowText(hwnd))
        new_note()
        type_text(hwnd, "tab close")
        ctrl(hwnd, "W")
        wait(lambda: stored("tab close") and external.name in win32gui.GetWindowText(hwnd))
        for title in ("batch one", "batch two"):
            new_note()
            type_text(hwnd, title)
            ctrl(hwnd, "1")
            wait(lambda: external.name in win32gui.GetWindowText(hwnd))
        press(hwnd, key.VK_F8)
        wait(lambda: stored("batch one") and stored("batch two"))
        assert not save_dialog(pid)
        new_note()
        type_text(hwnd, "window close")
        win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
        wait_for_exit(handle, 6)
        assert stored("window close") and len(list(library.glob("*.txt"))) == 5
        print("PASS: first save, tab close and window close persist Notes before the timer; blank Notes create no file.")


def row_states(exe, frames=None):
    import ctypes
    from PIL import Image
    from editor import wait_for_editor
    from shell import capture, click, hit
    from tab_drag import drag

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        notes.mkdir(parents=True)
        for name in ("Alpha", "Bravo", "Charlie"):
            (notes / (name + ".txt")).write_text(name, encoding="utf8")
        docs = [root / "First.txt", root / "Second.txt"]
        for doc in docs:
            doc.write_text(doc.stem, encoding="utf8")
        _, pid = job.start(exe, docs, profile)
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        point = lambda x, y: (round(x * scale), round(y * scale))
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        win32gui.SetWindowPos(hwnd, None, 40, 40, *point(1116, 668), key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        wait_for_editor(hwnd, root)
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        time.sleep(.5)
        evidence = frames or root

        def states(name, pointer):
            hit(hwnd, *point(*pointer))
            capture(hwnd, evidence, name)
            with Image.open(evidence / (name + ".png")) as image:
                return tuple(image.getpixel(point(x, y)) for x, y in
                             [(400, 18), (600, 18), (190, 124), (190, 148), (190, 172)])

        idle, active, *rows = states("states-idle", (800, 250))
        assert rows == [idle] * 3 and active != idle, (idle, active, rows)
        hover = states("states-tab-hover", (400, 18))[0]
        assert all(a < h < b for a, h, b in zip(idle, hover, active)), (idle, hover, active)
        assert states("states-tab-active-hover", (600, 18))[1] == active
        assert states("states-note-hover", (80, 124))[2:] == (hover, idle, idle)
        click(hwnd, 60, 124, scale)
        assert states("states-note-active", (800, 250))[2:] == (active, idle, idle)
        assert states("states-note-active-hover", (80, 124))[2:] == (active, idle, idle)
        def outlines(name):
            with Image.open(evidence / (name + ".png")) as image:
                return tuple(image.getpixel(point(5, y)) == (86, 156, 214) for y in (124, 148, 172))

        assert outlines("states-note-active") == (True, False, False)
        for keycode, name, expected_outline in [(key.VK_DOWN, "focus-down", (False, True, False)),
                                                (key.VK_UP, "focus-up", (True, False, False))]:
            press(hwnd, keycode)
            assert states(name, (800, 250))[2:] == (active, idle, idle)
            assert outlines(name) == expected_outline
        for cancel, source_y, expected in [(False, 148, (idle, active, idle)),
                                           (True, 172, (idle, idle, active))]:
            frame = "states-drag-" + ("cancel" if cancel else "release")
            drag(hwnd, point(75, source_y), point(93, source_y), cancel=cancel,
                 held=lambda: capture(hwnd, evidence, frame + "-held"))
            assert outlines(frame + "-held") == (False, False, False)
            actual = states(frame, (800, 250))[2:]
            assert actual == expected, (actual, expected)
            assert outlines(frame) == (False, False, False)
        press(hwnd, key.VK_UP)
        assert states("focus-after-drag", (800, 250))[2:] == (idle, idle, active)
        assert outlines("focus-after-drag") == (False, True, False)
        assert len(list(notes.glob("*.txt"))) == 3
        print("PASS: Notes arrow keys move the outline independently; dragging selects the row without an outline.")


def subtree_drop(exe, frames=None):
    import ctypes
    from PIL import Image
    from shell import capture, click
    from tab_drag import drag
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        inner = notes / "Outer/Inner"
        inner.mkdir(parents=True)
        for path in (inner / "one.txt", inner / "two.txt", inner.parent / "peer.txt", notes / "source.txt"):
            path.write_text(path.stem, encoding="utf8")
        doc = root / "external.txt"
        doc.write_text("external", encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        time.sleep(0.5)
        click(hwnd, 58, 124, scale)
        click(hwnd, 64, 148, scale)
        evidence = frames or root
        capture(hwnd, evidence, "drop-before")
        point = lambda x, y: (round(x * scale), round(y * scale))
        drag(hwnd, point(52, 244), point(65, 148), held=lambda: capture(hwnd, evidence, "drop-subtree"))
        wait(lambda: (inner / "source.txt").is_file())
        with Image.open(evidence / "drop-before.png") as before, Image.open(evidence / "drop-subtree.png") as after:
            # Both descendants carry one tint all the way across their common edge.
            for y in (169, 181, 182, 183, 184, 195):
                assert before.getpixel(point(205, y)) != after.getpixel(point(205, y)), y
                assert before.getpixel(point(7, y)) == after.getpixel(point(7, y)), y
            assert before.getpixel(point(205, 220)) == after.getpixel(point(205, 220))
        print("PASS: one inset subtree highlight covers the nested folder and both children; drop uses that folder.")


def scroll_tree(exe, screenshots=None):
    import ctypes
    from PIL import Image
    from shell import capture, hit
    from tab_drag import drag
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        notes.mkdir(parents=True)
        for i in range(40):
            (notes / f"{i:02}.txt").write_text(f"Row {i:02} " + "I" * (i % 9), encoding="utf8")
        doc = root / "outside.txt"
        doc.write_text("external", encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        point = lambda x, y: (round(x * scale), round(y * scale))
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        win32gui.SetWindowPos(hwnd, None, 40, 40, *point(1000, 400), key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        time.sleep(0.55)
        frames = screenshots or root
        def visible(name):
            hit(hwnd, *point(300, 70))
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as image:
                def band(left, top, right, bottom):
                    region = image.crop(tuple(round(v * scale) for v in (left, top, right, bottom)))
                    return region.convert("L").point(lambda p: 255 if p > 71 else 0).tobytes()
                return band(11, 112, 170, 160), band(11, 35, 215, 109)
        first, header = visible("tree-top")
        wheel = win32gui.ClientToScreen(hwnd, point(100, 175))
        position = ((wheel[1] & 0xffff) << 16) | (wheel[0] & 0xffff)
        for _ in range(48):
            win32gui.SendMessage(hwnd, key.WM_MOUSEWHEEL, (-120 & 0xffff) << 16, position)
        time.sleep(0.22)
        last, after = visible("tree-bottom")
        assert first != last and header == after
        height = win32gui.GetClientRect(hwnd)[3] / scale
        drag(hwnd, point(228, height - 28), point(228, 111))
        assert visible("tree-drag-top") == (first, header)
        drag(hwnd, point(228, 130), point(228, height - 6))
        assert visible("tree-drag-bottom") == (last, header)
        print("PASS: Notes scrollbar drags to both wheel endpoints while the header stays fixed.")


if __name__ == "__main__":
    removal_title(Path(sys.argv[1]))
    row_states(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    tree_titles_and_moves(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    context_menu_and_rename(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    subtree_drop(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    save_before_timer(Path(sys.argv[1]))
    scroll_tree(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    run(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    notebook_controls(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
