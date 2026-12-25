"""Find a closed Note, an external file and an unsaved draft through the default shortcut."""
import ctypes
import json
from pathlib import Path
import sys
import tempfile

from PIL import Image
import win32con as key
import win32gui

from editor import ctrl, press, type_text, wait_for_editor
from shell import capture, click, image_pixels
from startup import wait, windows
from windows_job import DesktopJob


def run(exe):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        profile = root / "profile"
        legacy = root / "legacy"
        (legacy / "notes").mkdir(parents=True)
        (legacy / "notes/old.txt").write_bytes(b"closed-note-phrase")
        external = root / "outside.txt"
        external.write_bytes(b"external-file-phrase")
        _, pid = job.start(exe, [external], profile, {"MONAPAD_LEGACY_PROFILE": str(legacy)})
        wait(lambda: windows(pid) and external.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        def contains_color(box, color, minimum):
            capture(hwnd, root, "search-state")
            with Image.open(root / "search-state.png") as image:
                region = image.crop(tuple(round(v * scale) for v in box))
                return any(rgb == color and count >= minimum for count, rgb in region.getcolors(100000))

        wait_for_editor(hwnd, root)
        ctrl(hwnd, "T")
        wait(lambda: win32gui.GetWindowText(hwnd) == "Monapad")
        type_text(hwnd, "unsaved-draft-phrase")
        for phrase, title in [("closed-note-phrase", "closed-note-phrase"),
                              ("external-file-phrase", external.name), ("unsaved-draft-phrase", "Monapad")]:
            if title == "closed-note-phrase":
                ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
                wait(lambda: contains_color((221, 156, 225, 171), (26, 26, 30), 20))
                click(hwnd, 53, 47, scale)
            else:
                ctrl(hwnd, "F", key.VK_SHIFT, key.VK_LSHIFT)
            wait(lambda: contains_color((304, 38, 382, 42), (36, 36, 41), 40))
            ctrl(hwnd, "A")
            type_text(hwnd, phrase)
            press(hwnd, key.VK_RETURN)
            # Wait for Zed to paint a result before dispatching Open Excerpts.
            wait(lambda: contains_color((248, 121, 531, 240), (125, 108, 72), 70))
            press(hwnd, key.VK_ESCAPE)
            press(hwnd, key.VK_RETURN, key.VK_MENU, key.VK_LMENU)
            def opened_result():
                current = win32gui.GetWindowText(hwnd)
                return current == title if title == "Monapad" else title in current

            try:
                wait(opened_result)
            except AssertionError as error:
                raise AssertionError(f"Opening {phrase!r} left {win32gui.GetWindowText(hwnd)!r} active") from error
        ctrl(hwnd, "S", key.VK_MENU, key.VK_LMENU)
        notes = profile / "Library/Notes"
        wait(lambda: len(list(notes.glob("*.txt"))) == 2)
        copy, = set(notes.glob("*.txt")) - {notes / "old.txt"}
        wait(lambda: copy.exists() and copy.read_bytes() == b"unsaved-draft-phrase")
        assert external.read_bytes() == b"external-file-phrase"
    print("PASS: global search opens a closed Note, an external file tab and the original unsaved draft.")


def note_result_title(exe, frames=None):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        profile = root / "profile"
        notes = profile / "Library/Notes"
        notes.mkdir(parents=True)
        doc = root / "Shared title.txt"
        doc.write_text("needleFile", encoding="utf8")
        note = notes / "9f8b728c-ce51-42f8-b445-8b78e9412a98.txt"
        note.write_text(doc.name + "\nneedleNote", encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        titles = []
        icons = []
        for query in ("needleNote", "needleFile"):
            ctrl(hwnd, "F", key.VK_SHIFT, key.VK_LSHIFT)
            ctrl(hwnd, "A")
            type_text(hwnd, query)
            press(hwnd, key.VK_RETURN)

            def rendered():
                evidence = frames or root
                capture(hwnd, evidence, query)
                with Image.open(evidence / (query + ".png")) as image:
                    def crop(box):
                        return image.crop(tuple(round(v * scale) for v in box))
                    if not any(rgb == (125, 108, 72) and n > 30 for n, rgb in
                               crop((32, 128, 240, 215)).getcolors(100000)):
                        return False
                    label = crop((102, 93, 196, 115)).convert("L")
                    if label.getextrema()[1] < 100:
                        return False
                    icons.append(crop((75, 93, 101, 115)).tobytes())
                    titles.append(label.tobytes())
                    return True
            wait(rendered)
            press(hwnd, key.VK_ESCAPE)
            press(hwnd, key.VK_RETURN, key.VK_MENU, key.VK_LMENU)
            wait(lambda: doc.name in win32gui.GetWindowText(hwnd))
        assert icons[0] != icons[1], "Notes and plain text files have distinct header icons"
        assert titles[0] == titles[1], "Note and external document have the same display title"
        assert note.read_text(encoding="utf8") == doc.name + "\nneedleNote"
        print("PASS: project search shows the Note title and keeps its backing filename intact.")


def expand_excerpt(exe, frames=None):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        frames = frames or root
        doc = root / "excerpt.txt"
        lines = [f"surrounding line {i}" for i in range(80)]
        lines[40] = "needleForExpansion"
        doc.write_text("\n".join(lines), encoding="utf8")
        _, pid = job.start(exe, [doc], root / "profile")
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        ctrl(hwnd, "F", key.VK_SHIFT, key.VK_LSHIFT)
        type_text(hwnd, lines[40])
        press(hwnd, key.VK_RETURN)

        def frame(name):
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as im:
                return im.convert("RGB")

        def highlight_top(im):
            box = (round(35 * scale), round(100 * scale), round(370 * scale), round(650 * scale))
            pixels = im.crop(box)
            for y in range(pixels.height):
                if (125, 108, 72) in [color for _, color in pixels.crop((0, y, pixels.width, y+1)).getcolors(pixels.width)]:
                    return box[1] + y
            return None

        wait(lambda: highlight_top(frame("excerpt-before")) is not None)
        im = frame("excerpt-before")
        initial_y = highlight_top(im)
        # Find the Expand Up glyph in the first excerpt row below its filename.
        box = tuple(round(v * scale) for v in (10, 123, 30, 156))
        ink = im.crop(box).convert("L").point(lambda value: 255 if value >= 42 else 0).getbbox()
        assert ink, "Missing expand icon"
        left, top, right, bottom = ink
        assert right - left >= round(7 * scale) and bottom - top >= round(10 * scale), ink
        click(hwnd, (box[0] + (left+right)/2)/scale, (box[1] + (top+bottom)/2)/scale, scale)
        wait(lambda: (highlight_top(frame("excerpt-expanded")) or 0) > initial_y + 10 * scale)
        print("PASS: the painted excerpt arrow has a readable glyph and clicking it reveals more source lines.")


def file_type_icons(exe):
    from PIL import ImageChops
    from shell import client_frame
    from windows_job import TemporaryProfileDirectory, wait_for_exit

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        doc = root / "Header.md"
        doc.write_text("needle", encoding="utf8")
        (config / "keymap.json").write_text(json.dumps([{
            "bindings": {"f7": "monapad::ToggleFileIcons"},
        }]), encoding="utf8")
        handle, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96

        def region(box):
            return client_frame(hwnd).crop(tuple(round(v * scale) for v in box))

        def toggle(enabled):
            press(hwnd, key.VK_F7)
            wait(lambda: json.loads((config / "settings.json").read_bytes())
                 .get("tabs", {}).get("file_icons") is enabled)

        ctrl(hwnd, "T")
        wait(lambda: doc.name not in win32gui.GetWindowText(hwnd))
        # The document to the left has a file icon. Compare only the new tab.
        untitled = (245, 8, 355, 25)
        draft = region(untitled)
        toggle(False)
        assert draft.tobytes() == region(untitled).tobytes()
        toggle(True)
        ctrl(hwnd, "W")
        wait(lambda: doc.name in win32gui.GetWindowText(hwnd))
        tab = (36, 9, 54, 25)
        enabled = region(tab)
        toggle(False)
        wait(lambda: ImageChops.difference(enabled, region(tab)).getbbox())
        ctrl(hwnd, "F", key.VK_SHIFT, key.VK_LSHIFT)
        type_text(hwnd, "needle")
        press(hwnd, key.VK_RETURN)
        wait(lambda: (125, 108, 72) in image_pixels(region((32, 125, 170, 198))))
        header = (73, 93, 103, 114)
        disabled = region(header)
        magnifier = (251, 8, 275, 25)
        search_icon = region(magnifier)
        toggle(True)
        wait(lambda: ImageChops.difference(disabled, region(header)).getbbox())
        assert region(magnifier).tobytes() == search_icon.tobytes()
        ctrl(hwnd, "1")
        wait(lambda: doc.name in win32gui.GetWindowText(hwnd))
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, " local change")
        ctrl(hwnd, "D", key.VK_MENU, key.VK_LMENU)
        wait(lambda: ImageChops.difference(enabled, region(tab)).getbbox())
        diff_icon = region(tab)
        toggle(False)
        assert region(tab).tobytes() == diff_icon.tobytes()
        doc.write_bytes(b"external edit")
        wait(lambda: ImageChops.difference(diff_icon, region(tab)).getbbox())
        warning_icon = region(tab)
        toggle(True)
        assert region(tab).tobytes() == warning_icon.tobytes()
        win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
        assert wait_for_exit(handle) == 0
    print("PASS: default file icons toggle in source tabs and result headers; search, comparison and warning icons take precedence.")



def recover_excerpt_only_edit(exe):
    from shell import client_frame
    from windows_job import TemporaryProfileDirectory, wait_for_exit

    with TemporaryProfileDirectory() as tmp:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "only-source.txt"
        doc.write_bytes(b"uniqueExcerpt")
        with DesktopJob(windows=2) as job:
            handle, pid = job.start(exe, [doc], profile)
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            wait_for_editor(hwnd, root)
            scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
            ctrl(hwnd, "F", key.VK_SHIFT, key.VK_LSHIFT)
            type_text(hwnd, "uniqueExcerpt")
            press(hwnd, key.VK_RETURN)

            def match_position():
                im = client_frame(hwnd)
                x0, y0, x1, y1 = [round(v * scale) for v in (32, 126, 520, 230)]
                pixels = im.crop((x0, y0, x1, y1))
                for y in range(pixels.height):
                    row = [x for x in range(pixels.width) if pixels.getpixel((x, y)) == (125, 108, 72)]
                    if len(row) > 16:
                        return (x0 + row[len(row) // 2]) / scale, (y0 + y + 3) / scale

            wait(match_position)
            ctrl(hwnd, "1")
            wait(lambda: doc.name in win32gui.GetWindowText(hwnd))
            ctrl(hwnd, "W")
            wait(match_position)
            click(hwnd, *match_position(), scale)
            press(hwnd, key.VK_END)
            type_text(hwnd, " edited inside search")
            win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
            assert wait_for_exit(handle) == 0
        assert doc.read_bytes() == b"uniqueExcerpt"
        with DesktopJob(windows=1) as job:
            handle, pid = job.start(exe, [], profile)
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            wait_for_editor(hwnd, root)
            ctrl(hwnd, "S")
            wait(lambda: doc.read_bytes() == b"uniqueExcerpt edited inside search")
            win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
            assert wait_for_exit(handle) == 0
    print("PASS: edits made only in a search excerpt reopen as a document and reach disk on explicit Save.")



def close_with_shared_results(exe):
    from editor import dialog_button
    from shell import client_frame
    from windows_job import TemporaryProfileDirectory, wait_for_exit

    for mode in ("last_session", "last_workspace", "empty_tab"):
        with TemporaryProfileDirectory() as tmp:
            root = Path(tmp)
            profile = root / "profile"
            config = profile / "config"
            config.mkdir(parents=True)
            (config / "settings.json").write_text(json.dumps({
                "restore_on_startup": mode, "session": {"restore_unsaved_buffers": True},
                "ensure_final_newline_on_save": False,
            }), encoding="utf8")
            doc = root / "source.txt"
            doc.write_bytes(b"needle")
            with DesktopJob(windows=2) as job:
                handle, pid = job.start(exe, [doc], profile)
                wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
                hwnd = windows(pid)[0]
                wait_for_editor(hwnd, root)
                ctrl(hwnd, key.VK_END)
                type_text(hwnd, " changed")
                ctrl(hwnd, "F", key.VK_SHIFT, key.VK_LSHIFT)
                type_text(hwnd, "needle")
                press(hwnd, key.VK_RETURN)
                scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96

                def has_excerpt():
                    im = client_frame(hwnd)
                    area = im.crop(tuple(round(v * scale) for v in (32, 125, 420, 240)))
                    return any(color == (125, 108, 72) and count > 25
                               for count, color in area.getcolors(area.width * area.height))

                wait(has_excerpt)
                win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
                if mode == "empty_tab":
                    wait(lambda: dialog_button(pid, "Cancel"))
                    win32gui.PostMessage(dialog_button(pid, "Cancel"), key.BM_CLICK, 0, 0)
                    wait(lambda: not dialog_button(pid, "Cancel"))
                    assert windows(pid) == [hwnd]
                    win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
                    wait(lambda: dialog_button(pid, "Don't Save"))
                    win32gui.PostMessage(dialog_button(pid, "Don't Save"), key.BM_CLICK, 0, 0)
                    assert wait_for_exit(handle) == 0
                    continue
                assert wait_for_exit(handle) == 0
            assert doc.read_bytes() == b"needle"
            with DesktopJob(windows=1) as job:
                handle, pid = job.start(exe, [], profile)
                wait(lambda: windows(pid))
                hwnd = windows(pid)[0]
                wait_for_editor(hwnd, root)
                ctrl(hwnd, "1")
                wait(lambda: doc.name in win32gui.GetWindowText(hwnd))
                ctrl(hwnd, "S")
                wait(lambda: doc.read_bytes() == b"needle changed")
                win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
                assert wait_for_exit(handle) == 0
    print("PASS: closing search results checkpoints the source and preserves its disk baseline in both restore modes; empty startup prompts.")


if __name__ == "__main__":
    file_type_icons(Path(sys.argv[1]))
    recover_excerpt_only_edit(Path(sys.argv[1]))
    close_with_shared_results(Path(sys.argv[1]))
    run(Path(sys.argv[1]))
    note_result_title(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    expand_excerpt(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
