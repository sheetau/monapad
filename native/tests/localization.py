"""Switch every supported language in one isolated window and execute a translated command."""
import ctypes
from contextlib import closing
import json
import sqlite3
from pathlib import Path
import sys
import time

import win32con as key
import win32gui

from editor import ctrl, press, type_text, wait_for_editor
from shell import capture, click, hit
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def run(exe, evidence):
    locales = Path(__file__).resolve().parents[1] / "locales"
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=60) as job:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "language").write_text("en-US", encoding="utf8")
        filename = root / "literal-{line}.txt"
        filename.write_text("first\nsecond", encoding="utf8")
        _, pid = job.start(exe, [filename], profile)
        wait(lambda: windows(pid) and filename.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        (config / "keymap.json").write_text(json.dumps([{"bindings": {"f5": "monapad::ChooseLanguage"}}]), encoding="utf8")
        time.sleep(.5)
        settings = config / "settings.json"

        def tab_size_is(expected):
            # A settings write can briefly deny access while replacing the file.
            try:
                return json.loads(settings.read_bytes()).get("tab_size") == expected
            except (PermissionError, FileNotFoundError):
                return False

        def command(text, image):
            ctrl(hwnd, "P", key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(.2)
            type_text(hwnd, text)
            time.sleep(.2)
            if evidence:
                capture(hwnd, evidence, image)
            press(hwnd, key.VK_RETURN)
        for lang, name in (("ja-JP", "日本語"), ("de-DE", "Deutsch"), ("es-ES", "Español"),
                           ("it-IT", "Italiano"), ("pt-BR", "Português"), ("zh-CN", "简体中文"), ("en-US", "English")):
            press(hwnd, key.VK_F5)
            # Let the modal take focus, then let the picker apply the typed filter.
            time.sleep(.15)
            type_text(hwnd, name)
            time.sleep(.15)
            press(hwnd, key.VK_RETURN)
            wait(lambda: (config / "language").read_text(encoding="utf8") == lang)
            labels = json.loads((locales / (lang + ".json")).read_bytes())
            before = json.loads(settings.read_bytes()).get("tab_size", 4)
            command(labels["shell.tabSize"] + " +", "palette-" + lang)
            wait(lambda: tab_size_is(before + 1))
            command(labels["shell.tabSize"] + " −", "palette-decrease-" + lang)
            wait(lambda: tab_size_is(before))
            ctrl(hwnd, "F")
            time.sleep(.2)
            if evidence:
                capture(hwnd, evidence, "find-" + lang)
            press(hwnd, key.VK_ESCAPE)
        # The new-tab tooltip follows live bindings and keeps the command caption.
        from PIL import Image, ImageChops
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        tooltips = []
        for shortcut in ("f7", "ctrl-alt-shift-f7"):
            hit(hwnd, 350 * scale, 130 * scale)
            (config / "keymap.json").write_text(json.dumps([{"bindings": {
                shortcut: "monapad::NewDefaultDocument"}}]), encoding="utf8")
            time.sleep(.35)
            hit(hwnd, 265 * scale, 16 * scale)
            time.sleep(.85)
            name = "shortcut-" + shortcut
            capture(hwnd, evidence or root, name)
            with Image.open((evidence or root) / (name + ".png")) as image:
                tooltips.append(image.convert("RGB").crop(tuple(round(v * scale) for v in (175, 30, 550, 76))))
        delta = ImageChops.difference(*tooltips).getbbox()
        assert delta and delta[2] - delta[0] > 12 * scale, delta
        # Both names for the file picker invoke its canonical action. Unpublished IDs yield no command.
        command(labels["menu.quickOpen"], "palette-alias")
        time.sleep(.25)
        type_text(hwnd, filename.name)
        press(hwnd, key.VK_RETURN)
        command("dev::OpenComponentPreview", "palette-hidden")
        command(labels["menu.find"], "palette-find")
        press(hwnd, key.VK_ESCAPE)
        command(labels["menu.replace"], "palette-replace")
        press(hwnd, key.VK_ESCAPE)
        time.sleep(.25)
        # Persisted invocations keep the same IDs across all seven display languages.
        for path in profile.rglob("db.sqlite"):
            with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
                if db.execute("SELECT 1 FROM sqlite_master WHERE name='command_invocations'").fetchone():
                    usage = dict(db.execute("SELECT command_name, count(*) FROM command_invocations GROUP BY command_name"))
                    assert usage.get("monapad: increase tab size") == 7, usage
                    assert usage.get("monapad: decrease tab size") == 7, usage
                    assert sum(n for cmd, n in usage.items() if "file finder" in cmd) == 1, usage
                    assert all("component preview" not in cmd for cmd in usage), usage
                    assert len([cmd for cmd in usage if "buffer search: deploy" in cmd]) == 2, usage
                    break
        else:
            raise AssertionError("Command history database not found")
        print("PASS: all seven languages switch live, both parameterized palette choices execute and Find opens.")


def check_layout(exe, evidence):
    from PIL import Image, ImageChops
    locales = Path(__file__).resolve().parents[1] / "locales"
    for file in sorted(locales.glob("??-??.json")):
        with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
            root = Path(tmp)
            config = root / "profile/config"
            config.mkdir(parents=True)
            (config / "language").write_text(file.stem, encoding="utf8")
            document = root / "layout.txt"
            document.write_text("layout", encoding="utf8")
            _, pid = job.start(exe, [document], config.parent)
            wait(lambda: windows(pid) and document.name in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            wait_for_editor(hwnd, root)
            scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
            win32gui.ShowWindow(hwnd, key.SW_RESTORE)
            ctrl(hwnd, 0xbc)
            def frame(name):
                folder = evidence or root
                capture(hwnd, folder, name)
                with Image.open(folder / (name + ".png")) as image:
                    return image.convert("RGB")
            samples = []
            for width in (1000, 440):
                win32gui.SetWindowPos(hwnd, None, 40, 40, round(width * scale), round(870 * scale),
                                      key.SWP_NOZORDER | key.SWP_NOACTIVATE)
                time.sleep(.45)
                hit(hwnd, 310 * scale, 100 * scale)
                time.sleep(.1)
                image = frame(f"settings-{file.stem}-{width}")
                box = tuple(round(v * scale) for v in (7, 86, 220, 690))
                samples.append(image.crop(box))
                # Row labels, selection values and arrow positions are independent of document width.
            delta = ImageChops.difference(*samples).convert("L")
            assert sum(delta.histogram()[48:]) < 40 * scale**2, file.stem
            if file.stem == "de-DE":
                hit(hwnd, 85 * scale, 512 * scale)
                time.sleep(.9)
                tooltip = frame("settings-de-DE-full-label")
                # The settings help for a clipped name must paint outside its own row.
                below = tuple(round(v * scale) for v in (10, 532, 400, 615))
                assert ImageChops.difference(image.crop(below), tooltip.crop(below)).getbbox(), file.stem
            click(hwnd, 180, 344, scale)
            time.sleep(.25)
            frame("choices-" + file.stem)
            press(hwnd, key.VK_ESCAPE)
            click(hwnd, 15, 16, scale)
            hit(hwnd, 90 * scale, 45 * scale)
            time.sleep(.35)
            frame("file-menu-" + file.stem)
    print("PASS: settings rows stay aligned at narrow and normal widths in all seven locales.")


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve()
    output = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    run(binary, output)
    check_layout(binary, output)
