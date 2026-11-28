"""Exercise the shortcut editor and its live keymap on a disposable Windows desktop."""
import ctypes
import json
from pathlib import Path
import sys
import time

from PIL import Image, ImageChops
import win32con as key
import win32gui

from editor import ctrl, press, type_text, wait_for_editor
from shell import capture, click
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def run(executable, evidence=None):
    with TemporaryProfileDirectory() as tmp:
        root = Path(tmp)
        config = root / "profile/config"
        config.mkdir(parents=True)
        keymap = config / "keymap.json"
        keymap.write_text(json.dumps([{"bindings": {"f8": "keymap_editor::DeleteBinding"}}]), encoding="utf8")
        sample = root / "sample.txt"
        sample.write_text("first line\nsecond line", encoding="utf8")
        folder = evidence or root

        def bindings():
            return {k: v for group in json.loads(keymap.read_bytes()) for k, v in group["bindings"].items()}

        for restart in (False, True):
            language = "ja-JP" if restart else "en-US"
            (config / "language").write_text(language, encoding="utf8")
            catalog = Path(__file__).resolve().parents[1] / "locales" / (language + ".json")
            labels = json.loads(catalog.read_bytes())
            bookmark = labels["keys.editor"] + ": " + labels["keys.bookmark"]
            with DesktopJob(windows=1, timeout=48) as job:
                _, pid = job.start(executable, [sample], config.parent)
                wait(lambda: windows(pid))
                hwnd = windows(pid)[0]
                wait_for_editor(hwnd, root)
                scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
                win32gui.ShowWindow(hwnd, key.SW_RESTORE)
                win32gui.SetWindowPos(hwnd, None, 50, 50, round(1000 * scale), round(680 * scale),
                                      key.SWP_NOZORDER | key.SWP_NOACTIVATE)
                if restart:
                    ctrl(hwnd, "K")
                    ctrl(hwnd, "S")
                else:
                    click(hwnd, 16, 16, scale)
                    time.sleep(.25)
                    capture(hwnd, folder, "keymap-menu")
                    click(hwnd, 70, 247, scale)
                time.sleep(.8)

                def search(query, name):
                    click(hwnd, 160, 55, scale)
                    ctrl(hwnd, "A")
                    type_text(hwnd, query)
                    time.sleep(.35)
                    capture(hwnd, folder, name)
                    with Image.open(folder / (name + ".png")) as image:
                        cell = image.convert("L").crop(tuple(round(v * scale) for v in (48, 112, 225, 135)))
                    return cell.point(lambda v: 255 if v > 75 else 0).getbbox()

                def record(vk):
                    click(hwnd, 115, 120, scale)
                    press(hwnd, key.VK_RETURN)
                    time.sleep(.3)
                    click(hwnd, 728, 166, scale)
                    time.sleep(.2)
                    press(hwnd, vk)
                    for _ in range(3):
                        press(hwnd, key.VK_ESCAPE)
                    time.sleep(.35)
                    ctrl(hwnd, key.VK_RETURN)
                    time.sleep(.35)

                if restart:
                    assert bindings().get("f7") == "editor::ToggleBookmark"
                    assert search(bookmark, "keymap-restored")
                    click(hwnd, 115, 121, scale)
                    press(hwnd, key.VK_F8)
                    wait(lambda: "f7" not in bindings())
                    assert search(labels["shell.search"] + ": " + labels["menu.replace"], "keymap-replace")
                    record(key.VK_F6)
                    wait(lambda: isinstance(bindings().get("f6"), list))
                    action, args = bindings()["f6"]
                    assert action == "buffer_search::Deploy" and args["replace_enabled"]
                    # The toolbar offers the entire published catalog, independently
                    # of the current table filter and selection.
                    click(hwnd, 916, 56, scale)
                    time.sleep(.25)
                    type_text(hwnd, labels["keys.switchTab"].replace("{number}", "3"))
                    time.sleep(.25)
                    capture(hwnd, folder, "keymap-add-picker")
                    press(hwnd, key.VK_RETURN)
                    time.sleep(.35)
                    capture(hwnd, folder, "keymap-add-modal")
                    # The create dialog adds a heading above the recorder.
                    click(hwnd, 728, 188, scale)
                    press(hwnd, key.VK_F14)
                    capture(hwnd, folder, "keymap-add-recording")
                    for _ in range(3):
                        press(hwnd, key.VK_ESCAPE)
                    time.sleep(.35)
                    capture(hwnd, folder, "keymap-add-recorded")
                    ctrl(hwnd, key.VK_RETURN)
                    wait(lambda: bindings().get("f14") == ["pane::ActivateItem", 2])
                    ctrl(hwnd, "E")
                    wait(lambda: "keymap.json" in win32gui.GetWindowText(hwnd))
                    continue

                assert search(bookmark, "keymap-from-menu")
                ctrl(hwnd, "1")
                wait(lambda: sample.name in win32gui.GetWindowText(hwnd))
                ctrl(hwnd, "P", key.VK_SHIFT, key.VK_LSHIFT)
                type_text(hwnd, labels["menu.keymap"])
                time.sleep(.25)
                capture(hwnd, folder, "keymap-palette")
                press(hwnd, key.VK_RETURN)
                time.sleep(.3)
                assert not search("dev::OpenComponentPreview", "keymap-hidden")
                assert search(bookmark, "keymap-bookmark")
                record(key.VK_F9)
                wait(lambda: bindings().get("f9") == "editor::ToggleBookmark")
                time.sleep(.4)
                capture(hwnd, folder, "keymap-assigned")
                record(key.VK_F7)
                wait(lambda: bindings().get("f7") == "editor::ToggleBookmark" and "f9" not in bindings())
                # Exercise the new mapping in the document as well as in the table.
                settings = config / "settings.json"
                prefs = json.loads(settings.read_bytes())
                prefs.setdefault("gutter", {}).update(bookmarks=True, line_numbers=True)
                settings.write_text(json.dumps(prefs), encoding="utf8")
                ctrl(hwnd, "1")
                wait(lambda: sample.name in win32gui.GetWindowText(hwnd))
                click(hwnd, 140, 59, scale)
                time.sleep(.3)
                def blue_marker(name):
                    capture(hwnd, folder, name)
                    with Image.open(folder / (name + ".png")) as image:
                        area = image.convert("RGB").crop(tuple(round(v * scale) for v in (5, 47, 33, 76)))
                    blue = ImageChops.subtract(area.getchannel("B"), area.getchannel("R"))
                    return sum(blue.histogram()[76:])
                before = blue_marker("keymap-document-before")
                press(hwnd, key.VK_F7)
                wait(lambda: blue_marker("keymap-document-after") > before + 5)

        print("PASS: public command search, shortcut recording, rebind, live execution, restart, removal and JSON editor.")


if __name__ == "__main__":
    run(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
