"""Raster and native hit-test checks for notebook themes and nested pane headers."""
import ctypes
import json
from pathlib import Path
import sys
import time

from PIL import Image
import win32con as key
import win32gui

from editor import ctrl, press
from preview import pane_count
from shell import capture, click, hit
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def reference_font(profile):
    # Syntax pixel samples use 16px text. Font defaults are exercised in shell.py.
    settings = next(profile.rglob("settings.json"))
    values = json.loads(settings.read_bytes())
    values["buffer_font_size"] = 16
    settings.write_text(json.dumps(values), encoding="utf8")
    time.sleep(0.4)


def run(exe, output=None):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=55) as job:
        root = Path(tmp)
        profile = root / "profile"
        frames = output or root
        note = root / "Palette.txt"
        note.write_text("# Heading One\n## Heading Two\n### Heading Three\n-# Subtext note\n"
                        "> Quoted text\n- Bullet\n1. Number\nText `Inline code`\n"
                        "```\nCode body\n```\n```js\nconst word = 'Monapad';\n```\n"
                        "```sql\nSELECT 'Monapad';\n```", encoding="utf8")
        _, pid = job.start(exe, [note], profile)
        wait(lambda: windows(pid) and note.name in win32gui.GetWindowText(windows(pid)[0]))
        reference_font(profile)
        hwnd = windows(pid)[0]
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        left, top, right, bottom = win32gui.GetWindowRect(hwnd)
        _, _, cw, ch = win32gui.GetClientRect(hwnd)
        win32gui.SetWindowPos(hwnd, None, 30, 80, round(1116 * scale) + right-left-cw,
                              round(668 * scale) + bottom-top-ch, key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f6": "monapad::ToggleSyntaxColors",
                                                    "f7": "theme_selector::Toggle"}}]), encoding="utf8")
        time.sleep(0.4)

        def frame(name):
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as image:
                return image.convert("RGB")

        def color_count(image, box, color):
            pixels = image.crop(tuple(round(v * scale) for v in box))
            return sum(n for n, rgb in pixels.getcolors(1000000) if rgb == color)

        def at(image, x, y):
            return image.getpixel((round(x * scale), round(y * scale)))

        def palette(name, heading, inline):
            image = frame(name)
            assert color_count(image, (40, 50, 260, 77), heading) > 4, name
            assert color_count(image, (40, 223, 300, 263), inline) > 4, name
            return image

        hit(hwnd, 550 * scale, 18 * scale)
        dark = palette("syntax-dark", (86, 156, 214), (207, 93, 110))
        def first_ink(x1, x2):
            for y in range(round(35 * scale), round(88 * scale)):
                for x in range(round(x1 * scale), round(x2 * scale)):
                    red, _, blue = dark.getpixel((x, y))
                    if blue - red > 24:
                        return y / scale
            raise AssertionError("Missing syntax ink")
        assert first_ink(1033, 1084) < 42, "The minimap must start at the top of the frame"
        assert 50 <= first_ink(69, 200) < 61, "The document has a 15px top margin"
        paper, active = (18, 18, 20), (22, 22, 24)
        assert at(dark, 350, 40) == paper and at(dark, 350, 55) == active
        # Native grammars load asynchronously when their first tagged block appears.
        def painted_fences():
            image = frame("syntax-dark")
            string = (206, 145, 120)
            return (color_count(image, (48, 361, 260, 389), string) > 3
                    and color_count(image, (48, 439, 260, 467), string) > 3)
        wait(painted_fences)
        marker = dark.crop(tuple(round(v * scale) for v in (48, 78, 64, 100)))
        assert marker.getextrema()[1][1] in range(52, 68), "Second heading marker must fade into the paper."
        hit(hwnd, 16 * scale, 17 * scale)
        hover = frame("menu-hover")
        assert at(dark, 15, 14) == (86, 91, 102)
        assert at(hover, 15, 14) == (86, 156, 214)
        assert at(hover, 8, 10) == at(dark, 8, 10)
        assert at(hover, 9, 14) != at(hover, 15, 14)  # antialiased stroke cap
        hit(hwnd, 550 * scale, 18 * scale)
        press(hwnd, key.VK_F6)
        wait((keymap.parent / "hide-syntax-colors").is_file)
        time.sleep(0.2)
        plain = frame("syntax-off")
        assert color_count(plain, (40, 50, 260, 77), (86, 156, 214)) == 0
        press(hwnd, key.VK_F6)
        wait(lambda: not (keymap.parent / "hide-syntax-colors").exists())
        settings = keymap.parent / "settings.json"
        config = json.loads(settings.read_bytes())
        press(hwnd, key.VK_F7)
        time.sleep(.25)
        frame("bundled-theme-list")
        press(hwnd, key.VK_ESCAPE)
        themes = profile / "config/themes"
        assert list(themes.iterdir()) == []
        assets = Path(__file__).resolve().parents[1] / "assets/themes"
        presets = sorted(assets.glob("monapad-*.json"))
        assert len(presets) == 5
        for preset in presets:
            theme = json.loads(preset.read_bytes())["themes"][0]
            config["theme"] = theme["name"]
            settings.write_text(json.dumps(config), encoding="utf8")
            rgb = bytes.fromhex(theme["style"]["editor.background"][1:])
            wait(lambda: at(frame(preset.stem), 350, 40) == tuple(rgb))
        config["theme"] = "Monapad Ayu"
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(0.45)
        palette("syntax-ayu", (230, 180, 80), (242, 150, 104))
        custom = themes / "Custom notebook.css"
        custom.write_text(":root { --heading1: #ed8923; --inlineCode: #629ac6; }", encoding="utf8")
        config["theme"] = "Custom notebook"
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(0.55)
        palette("syntax-custom", (237, 137, 35), (98, 154, 198))
        custom.write_text(":root { --heading1: #64b93d; --inlineCode: #629ac6; }", encoding="utf8")
        time.sleep(0.55)
        palette("syntax-custom-edit", (100, 185, 61), (98, 154, 198))
        native_theme = themes / "Notebook Night.json"
        example = json.loads((assets / "monapad-dark.json").read_bytes())
        example["name"] = "Notebook"
        example["themes"][0]["name"] = "Notebook Night"
        def set_background(color):
            example["themes"][0]["style"]["editor.background"] = color
            native_theme.write_text(json.dumps(example), encoding="utf8")
        set_background("#19486b")
        config["theme"] = "Notebook Night"
        settings.write_text(json.dumps(config), encoding="utf8")
        wait(lambda: at(frame("json-theme"), 350, 40) == (25, 72, 107))
        set_background("#4a2431")
        wait(lambda: at(frame("json-theme-edited"), 350, 40) == (74, 36, 49))
        config["theme"] = "One Dark"
        settings.write_text(json.dumps(config), encoding="utf8")
        wait(lambda: at(frame("removed-theme-fallback"), 350, 40) == paper)
        config["theme"] = "Monapad Dark"
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(0.4)
        click(hwnd, 240, 60, scale)
        ctrl(hwnd, 0xdc)
        wait(lambda: pane_count(profile, "Editor") == 2)
        ctrl(hwnd, "K")
        ctrl(hwnd, 0xdc)
        wait(lambda: pane_count(profile, "Editor") == 3)
        time.sleep(0.3)
        nested = frame("three-panes")
        paper, panel = (18, 18, 20), (26, 26, 30)
        for x, y in [(4, 250), (558, 250), (900, 334), (1111, 250)]:
            assert at(nested, x, y) == panel, (x, y, at(nested, x, y))
        for x, y in [(25, 410), (700, 310), (700, 640)]:
            assert at(nested, x, y) == paper, (x, y, at(nested, x, y))
        # Cached, unfocused panes must retain their native caption hitboxes.
        for active_x in (180, 750):
            click(hwnd, active_x, 175, scale)
            for x in (420, 900):
                assert hit(hwnd, x * scale, 17 * scale, move_first=False) == key.HTCAPTION, x
        assert at(nested, 300, 45) != at(nested, 2, 45), "current line merges with frame"
        win32gui.ShowWindow(hwnd, key.SW_MAXIMIZE)
        time.sleep(0.3)
        assert hit(hwnd, 400 * scale, 0, move_first=False) == key.HTCAPTION
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        time.sleep(0.3)
        assert hit(hwnd, 1092 * scale, 17 * scale) == key.HTCLOSE
        assert hit(hwnd, 1092 * scale, 348 * scale) != key.HTCLOSE
        assert at(nested, 15, 14) == (86, 91, 102)
        keymap.write_text(json.dumps([{"bindings": {"f7": "monapad::ShowNotes"}}]), encoding="utf8")
        time.sleep(0.4)
        press(hwnd, key.VK_F7)
        time.sleep(0.4)
        sidebar = frame("three-panes-sidebar")
        for x, y in ((15, 31), (250, 31), (920, 31)):
            assert hit(hwnd, x * scale, y * scale, False) == key.HTCAPTION, (x, y)
        assert at(sidebar, 15, 14) == (86, 91, 102)
        assert hit(hwnd, 1092 * scale, 17 * scale) == key.HTCLOSE
        keymap.write_text(json.dumps([{"bindings": {"f8": "workspace::ZoomIn"}}]), encoding="utf8")
        click(hwnd, 750, 190, scale)
        time.sleep(0.4)
        ctrl(hwnd, "F")
        time.sleep(.2)
        frame("search-before-zoom")
        press(hwnd, key.VK_F8)
        time.sleep(0.3)
        zoomed = frame("pane-zoom")
        for x, y in [(2, 300), (550, 300), (650, 642)]:
            assert at(zoomed, x, y) == paper, (x, y, at(zoomed, x, y))
        # The title bar keeps its own row above search, even after the old
        # introductory timeout and with the pointer inside the document.
        hit(hwnd, 550 * scale, 220 * scale)
        time.sleep(1.25)
        search = frame("search-while-zoomed")
        width = win32gui.GetClientRect(hwnd)[2] / scale
        assert hit(hwnd, 400 * scale, 15 * scale, False) == key.HTCAPTION
        assert at(search, 400, 0) == paper and at(search, 400, 23) == paper
        assert hit(hwnd, 40 * scale, 12 * scale, False) == key.HTCAPTION
        assert hit(hwnd, 12 * scale, 12 * scale, False) == key.HTCLIENT
        for offset, expected in ((18, key.HTCLOSE), (54, key.HTMAXBUTTON), (90, key.HTMINBUTTON)):
            assert hit(hwnd, (width - offset) * scale, 15 * scale, False) == expected
            middle = round((width - offset) * scale)
            rows = [y for y in range(round(24 * scale))
                    if any(min(search.getpixel((x, y))) > 80
                           for x in range(middle - round(8 * scale), middle + round(8 * scale)))]
            assert rows and abs((rows[0] + rows[-1]) / 2 - (round(24 * scale) - 1) / 2) <= .5, rows
        hit(hwnd, 10 * scale, 13 * scale)
        time.sleep(.12)
        hovered = frame("zoom-out-hover")
        box = (0, round(4 * scale), round(20 * scale), round(21 * scale))
        normal_icon = search.crop(box)
        hover_icon = hovered.crop(box)
        assert sum(high for _, high in hover_icon.getextrema()) > sum(high for _, high in normal_icon.getextrema())
        assert at(hovered, 2, 12) == at(search, 2, 12) == paper
        # Directly below Close is the search bar's own Close button.
        assert hit(hwnd, (width - 18) * scale, 46 * scale) == key.HTCLIENT
        click(hwnd, width - 18, 46, scale)
        body = frame("zoomed-search-dismissed")
        def strip(image, y1, y2):
            box = tuple(round(v * scale) for v in (6, y1, width - 6, y2))
            return image.crop(box).tobytes()
        assert strip(search, 1, 23) == strip(body, 1, 23)
        assert strip(search, 31, 72) != strip(body, 31, 72)
        # At minimum width both actions stay accessible with search open.
        ctrl(hwnd, "F")
        win32gui.SetWindowPos(hwnd, None, 30, 80, round(440 * scale), round(540 * scale),
                              key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        time.sleep(.25)
        width = win32gui.GetClientRect(hwnd)[2] / scale
        frame("narrow-zoom-titlebar")
        assert hit(hwnd, (width - 18) * scale, 15 * scale) == key.HTCLOSE
        assert hit(hwnd, 12 * scale, 15 * scale) == key.HTCLIENT
        click(hwnd, 12, 15, scale)
        time.sleep(0.25)
        restored = frame("pane-zoom-restored")
        assert at(restored, 2, 300) == panel
        # Multiple nested panes must never move the native caption past the edge,
        # even when the open sidebar leaves less space than the button group.
        for width in (720, 440):
            win32gui.SetWindowPos(hwnd, None, 30, 80, round(width * scale), round(540 * scale),
                                  key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            time.sleep(0.25)
            cw = win32gui.GetClientRect(hwnd)[2]
            frame(f"nested-sidebar-{width}")
            for offset, expected in [(24, key.HTCLOSE), (60, key.HTMAXBUTTON), (96, key.HTMINBUTTON)]:
                actual = hit(hwnd, cw - offset * scale, 17 * scale, move_first=False)
                assert actual == expected, (width, offset, actual)
        print("PASS: live syntax/theme changes, hamburger ink and caps, nested pane gutters and single caption group.")


def folding(exe):
    # Place a marker on the next displayed row after folding. Its saved byte
    # position proves precisely which lines the real editor collapsed.
    from editor import type_text
    lines = ["#　表題", "本文", "  ## 子", "  内容", "# 次", "予定", "  配下", "次項",
             "　```unknown", "# literal", "　```", "末尾"]
    original = "\n".join(lines)
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=45) as job:
        root = Path(tmp)
        profile = root / "profile"
        cases = [(0, 4), (2, 4), (5, 7), (8, 11)]
        docs = [root / f"folds-{i}.txt" for i in range(len(cases))]
        for doc in docs:
            doc.write_text(original, encoding="utf8")
        _, pid = job.start(exe, docs, profile)
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f5": "editor::Fold", "f6": "editor::UnfoldAll"}}]), encoding="utf8")
        settings = keymap.parent / "settings.json"
        config = json.loads(settings.read_bytes())
        config["tab_size"] = 2
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(0.6)
        for i, (source_row, expected_row) in enumerate(cases):
            doc = docs[i]
            ctrl(hwnd, str(i + 1))
            wait(lambda: doc.name in win32gui.GetWindowText(hwnd))
            ctrl(hwnd, key.VK_HOME)
            for _ in range(source_row):
                press(hwnd, key.VK_DOWN)
            press(hwnd, key.VK_F5)
            press(hwnd, key.VK_DOWN)
            press(hwnd, key.VK_HOME)
            type_text(hwnd, "!")
            ctrl(hwnd, "S")
            wait(lambda: "!" in doc.read_text(encoding="utf8"))
            marked = doc.read_text(encoding="utf8").splitlines()
            assert marked[expected_row].lstrip().startswith("!"), (source_row, expected_row, marked)
        print("PASS: actual editor folds full-width headings, nested sections, configured indents and fenced code.")


def markdown_palette_and_hover(exe, output=None):
    import win32api
    import win32process
    from editor import user32
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "palette.md"
        doc.write_text("https://example.org\n\n# Heading\n\n-# Plain text\n\n> Quotation\n\n"
                       "*Emphasis* and **strong** and `code`"
                       "\n\n[link](https://example.org)\n\n<img src=\"alt\">\n", encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        reference_font(profile)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        settings = next(profile.rglob("settings.json"))
        config = json.loads(settings.read_bytes())
        config["theme"] = "Monapad Ayu"
        settings.write_text(json.dumps(config), encoding="utf8")
        folder = output or root
        def body(name):
            capture(hwnd, folder, name)
            with Image.open(folder / (name + ".png")) as image:
                box = tuple(round(v * scale) for v in (46, 46, 420, 450))
                return image.convert("RGB").crop(box)
        def has_colors():
            colors = body("markdown-ayu").getcolors(1000000)
            rgb = {color for count, color in colors if count > 3}
            return all(tuple(bytes.fromhex(value)) in rgb
                       for value in ("aad94c", "95e6cb", "f07178", "f29668", "39bae6", "d95757"))
        wait(has_colors)
        themes = settings.parent / "themes"
        themes.mkdir(exist_ok=True)
        custom = themes / "Link checks.json"
        theme = {"name": "Link checks", "appearance": "dark", "style": {"text.accent": "#1ff4a0", "editor.background": "#221933"}}
        def write_theme():
            custom.write_text(json.dumps({"name": "Test", "author": "Test", "themes": [theme]}), encoding="utf8")
        write_theme()
        config["theme"] = theme["name"]
        settings.write_text(json.dumps(config), encoding="utf8")

        def check_hover(color):
            time.sleep(.55)
            click(hwnd, 350, 125, scale)
            tid = win32process.GetWindowThreadProcessId(hwnd)[0]
            caller = win32api.GetCurrentThreadId()
            assert user32.AttachThreadInput(caller, tid, True)
            previous = (ctypes.c_ubyte * 256)()
            user32.GetKeyboardState(previous)
            pressed = type(previous)()
            pressed[key.VK_CONTROL] = pressed[key.VK_LCONTROL] = 128
            try:
                assert user32.SetKeyboardState(pressed)
                point = round(61 * scale) << 16 | round(98 * scale)
                win32gui.SendMessage(hwnd, key.WM_MOUSEMOVE, key.MK_CONTROL, point)
                def colored_link():
                    first_line = body("hover-" + color).crop((0, 0, round(235 * scale), round(26 * scale)))
                    return sum(count for count, pixel in first_line.getcolors(100000)
                               if pixel == tuple(bytes.fromhex(color))) > 5
                wait(colored_link)
            finally:
                user32.SetKeyboardState(previous)
                user32.AttachThreadInput(caller, tid, False)
        check_hover("1ff4a0")
        theme["style"]["link_text.hover"] = "#f24fa1"
        write_theme()
        check_hover("f24fa1")
        print("PASS: Markdown uses the Ayu palette and Ctrl+hover follows the theme accent or explicit override.")


def selection_and_search(exe, output=None):
    from editor import type_text, wait_for_editor
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=55) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "Selection.txt"
        doc.write_text("# Sample\n-# Sample\n> Sample\n" + "row\n" * 52 + "Sample\n" + "row\n" * 60, encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        reference_font(profile)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        settings = next(profile.rglob("settings.json"))
        config = json.loads(settings.read_bytes())
        config.update(scrollbar={"cursors": True, "selected_text": True, "search_results": True},
                      minimap={"show": "never"})
        folder = output or root

        def frame(name):
            capture(hwnd, folder, name)
            with Image.open(folder / (name + ".png")) as image:
                return image.convert("RGB")

        def region(image, box):
            return image.crop(tuple(round(v * scale) for v in box))

        def rgb(value):
            return tuple(bytes.fromhex(value[1:7]))

        def overlay(bg, value):
            alpha = int(value[7:9], 16) / 255
            return tuple(round(a * (1-alpha) + b * alpha) for a, b in zip(bg, rgb(value)))

        def contains(image, value, count=4):
            return any(n >= count and max(abs(a-b) for a,b in zip(pixel, value)) <= 1
                       for n, pixel in image.getcolors(1000000))

        assets = Path(__file__).resolve().parents[1] / "assets/themes"
        for preset in sorted(assets.glob("monapad-*.json")):
            theme = json.loads(preset.read_bytes())["themes"][0]
            config["theme"] = theme["name"]
            settings.write_text(json.dumps(config), encoding="utf8")
            ctrl(hwnd, key.VK_HOME)
            style = theme["style"]
            paper = rgb(style["editor.background"])
            line = overlay(paper, style["editor.active_line.background"])
            wait(lambda: contains(region(frame("line-" + preset.stem), (350, 50, 400, 65)), line, 20))
            for _ in range(2):
                press(hwnd, key.VK_RIGHT)
            press(hwnd, key.VK_END, key.VK_SHIFT, key.VK_LSHIFT)
            def highlighted():
                image = frame("selection-" + preset.stem)
                word = region(image, (66, 50, 114, 72))
                match = region(image, (73, 78, 121, 98))
                rail = image.crop((image.width - round(14 * scale), round(36 * scale),
                                   image.width - round(11 * scale), image.height - round(12 * scale)))
                marker = overlay(rgb(style["text.accent"]), style["scrollbar.thumb.background"])
                return (contains(rail, marker)
                        and contains(word, rgb(style["syntax"]["title.markup.h1"]["color"]))
                        and contains(match, rgb(style["syntax"]["comment.note"]["color"]))
                        and contains(match, overlay(paper, style["editor.document_highlight.bracket_background"]), 80))
            wait(highlighted)
        config["theme"] = "Monapad Dark"
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(.4)
        ctrl(hwnd, "F")
        def search_ink():
            image = frame("search-syntax")
            return (contains(region(image, (65, 94, 120, 117)), (86, 156, 214))
                    and contains(region(image, (73, 120, 123, 143)), (86, 91, 102)))
        wait(search_ink)
        press(hwnd, key.VK_ESCAPE)
        ctrl(hwnd, "F", key.VK_SHIFT, key.VK_LSHIFT)
        time.sleep(.2)
        ctrl(hwnd, "A")
        type_text(hwnd, "Sample")
        press(hwnd, key.VK_RETURN)
        def project_ink():
            image = frame("project-search-syntax")
            results = region(image, (42, 115, 410, 550))
            # Zed shows a full-width cursor mark here. A search-hit stripe would
            # paint a different color in the center of the thumb.
            center = image.width - round(13 * scale)
            edge = image.width - round(9 * scale)
            rows = range(round(115 * scale), image.height - round(12 * scale))
            return (contains(results, (86, 91, 102)) and contains(results, (86, 156, 214))
                    and contains(results, (72, 51, 21), 50)
                    and all(image.getpixel((center, y)) == image.getpixel((edge, y)) for y in rows))
        wait(project_ink)
        print("PASS: all five themes retain syntax ink on selected text and matching words; file and project search retain heading and subtext ink.")


def marker_opacity(exe, output=None):
    from editor import wait_for_editor

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "Markers.txt"
        doc.write_text("plain text\n## Sample\n## Sample\n" + "row\n" * 230, encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        reference_font(profile)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        frames = output or root

        def frame(name):
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as image:
                return image.convert("RGB")

        # The default thumb remains painted after Zed's auto-hide delay.
        time.sleep(2.2)
        image = frame("idle-scrollbar")
        x = image.width - round(10 * scale)
        assert image.getpixel((x, round(80 * scale))) != image.getpixel((x, round(550 * scale)))

        ctrl(hwnd, key.VK_HOME)
        press(hwnd, key.VK_DOWN)
        press(hwnd, key.VK_HOME)
        press(hwnd, key.VK_END, key.VK_SHIFT, key.VK_LSHIFT)

        def check_markers(name, rows):
            image = frame(name)
            backgrounds = []
            for y in rows:
                box = tuple(round(v * scale) for v in (50, y + 2, 65, y + 20))
                colors = image.crop(box).getcolors(10000)
                background = max(colors)[1]
                backgrounds.append(background)
                # Dark's level-two heading ink is #a0bfd9. A fully covered
                # marker pixel uses one quarter of this ink over its own row.
                expected = tuple(round(bg * .75 + fg * .25)
                                 for bg, fg in zip(background, (160, 191, 217)))
                if not any(n >= 3 and max(abs(a-b) for a, b in zip(rgb, expected)) <= 2
                           for n, rgb in colors):
                    return False
            return backgrounds[0] != backgrounds[1]

        wait(lambda: check_markers("selected-markers", (75, 102)))
        ctrl(hwnd, "F")
        wait(lambda: check_markers("found-markers", (121, 147)))
        print("PASS: idle scrollbar stays visible and prefix glyphs blend over selection, occurrences and search hits.")


def adjacent_markers(exe, output=None):
    for extension in ("md", "monapad"):
        with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=20) as job:
            root = Path(tmp)
            doc = root / f"adjacent.{extension}"
            doc.write_text("plain before\n-# Subtext\nplain between\n> Quote\nplain after\n# Heading\nend", encoding="utf8")
            _, pid = job.start(exe, [doc], root / "profile")
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            reference_font(root / "profile")
            hwnd = windows(pid)[0]
            scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
            frames = output or root
            def matches():
                capture(hwnd, frames, doc.stem + "-" + extension)
                with Image.open(frames / f"{doc.stem}-{extension}.png") as image:
                    def peak(x1, x2, y):
                        box = tuple(round(v * scale) for v in (x1, y + 15, x2, y + 33))
                        return tuple(hi for _, hi in image.crop(box).getextrema())
                    if extension == "md":
                        # CommonMark treats "-# Subtext" as ordinary paragraph text.
                        return (peak(64, 143, 60) == (182, 185, 191)
                                and peak(48, 57, 164) == (86, 156, 214))
                    return (peak(64, 143, 60) == (86, 91, 102)
                            and max(peak(48, 57, 60)) < 45
                            and max(peak(48, 57, 112)) < 70
                            and peak(65, 145, 112)[2] >= 185
                            and peak(48, 125, 138) == (182, 185, 191)
                            and max(peak(48, 57, 164)) < 75)
            wait(matches)
            assert doc.read_text(encoding="utf8").count("\n\n") == 0
            print(f"PASS: {extension} uses the expected syntax for adjacent lines.")


def heading_level(exe, output=None):
    from editor import type_text
    for suffix in ("md", "monapad"):
        with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
            root = Path(tmp)
            profile = root / "profile"
            doc = root / f"levels.{suffix}"
            doc.write_text("# Root\nintro\n## Child\nhidden\n## Next\nvisible\n\n-# Subtext note\n", encoding="utf8")
            _, pid = job.start(exe, [doc], profile)
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            reference_font(profile)
            hwnd = windows(pid)[0]
            keymap = next(profile.rglob("keymap.json"))
            keymap.write_text(json.dumps([{"bindings": {"f7": "editor::FoldAtLevel_2"}}]), encoding="utf8")
            time.sleep(0.7)
            scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
            frames = output or root
            capture(hwnd, frames, f"heading-level-{suffix}")
            with Image.open(frames / f"heading-level-{suffix}.png") as image:
                # First-character columns contain the faint marker, so read the label itself.
                box = tuple(round(v * scale) for v in (80, 231, 145, 253))
                maxima = image.crop(box).getextrema()
                expected = (182, 185, 191) if suffix == "md" else (86, 91, 102)
                assert all(abs(high - value) < 9 for (_, high), value in zip(maxima, expected)), (suffix, maxima)
            click(hwnd, 125, 61, scale)
            ctrl(hwnd, key.VK_HOME)
            press(hwnd, key.VK_F7)
            # The fold updates the display map on a later frame. Navigate only
            # after the subtext has moved off its original display row.
            def folded():
                capture(hwnd, root, "after-level-fold")
                with Image.open(root / "after-level-fold.png") as image:
                    return image.crop(box).convert("L").getextrema()[1] < 50
            wait(folded)
            for _ in range(3):
                press(hwnd, key.VK_DOWN)
            press(hwnd, key.VK_HOME)
            type_text(hwnd, "!")
            ctrl(hwnd, "S")
            wait(lambda: "!" in doc.read_text(encoding="utf8"))
            assert "!## Next" in doc.read_text(encoding="utf8"), doc.read_text(encoding="utf8")
            print(f"PASS: level-two fold keeps the next {suffix} heading visible.")

def palette_and_padding(exe, output=None):
    from editor import type_text, wait_for_editor
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=45) as job:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "language").write_text("ja-JP", encoding="utf8")
        doc = root / "rows.txt"
        doc.write_text("\n".join(f"document row {n}" for n in range(100)), encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        settings = config / "settings.json"
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96

        def command(query):
            ctrl(hwnd, "P", key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(0.25)
            type_text(hwnd, query)
            time.sleep(0.25)
            capture(hwnd, output, "command-palette")
            press(hwnd, key.VK_RETURN)

        command("タブ幅 +")
        wait(lambda: json.loads(settings.read_bytes()).get("tab_size") == 5)
        command("分類")
        time.sleep(0.25)
        type_text(hwnd, "混在")
        press(hwnd, key.VK_RETURN)
        wait(lambda: json.loads(settings.read_bytes()).get("project_panel", {}).get("sort_mode") == "mixed")
        command("行番号")
        wait(lambda: json.loads(settings.read_bytes())["gutter"]["line_numbers"])
        time.sleep(0.25)
        # A click at the bottom of the first painted row would hit the second
        # without the matching offset in Zed's pointer-to-buffer mapping.
        click(hwnd, 260, 68, scale)
        type_text(hwnd, "!")
        ctrl(hwnd, "S")
        wait(lambda: doc.read_text(encoding="utf8").splitlines()[0] == "document row 0!")
        ctrl(hwnd, "F")
        time.sleep(0.25)
        capture(hwnd, output, "padded-document-search")
        press(hwnd, key.VK_ESCAPE)
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "!")
        ctrl(hwnd, "S")
        wait(lambda: doc.read_text(encoding="utf8").endswith("document row 99!"))
        ctrl(hwnd, key.VK_HOME)
        ctrl(hwnd, "D", key.VK_MENU, key.VK_LMENU)
        time.sleep(0.5)
        capture(hwnd, output, "padded-file-diff")
        print("PASS: Japanese palette changes tab width, sort mode and line numbers; first-row click and last-row edit reach the correct bytes.")


def old_profile(exe):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=25) as job:
        profile = Path(tmp) / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        settings = config / "settings.json"
        settings.write_text(json.dumps({"theme": "VS Code · Old theme", "buffer_font_size": 19}), encoding="utf8")
        marker = config / "vertical-tabs"
        marker.touch()
        _, pid = job.start(exe, [], profile)
        wait(lambda: windows(pid))
        def migrated():
            try:
                return json.loads(settings.read_bytes()).get("theme") == "Monapad Dark"
            except (PermissionError, FileNotFoundError, json.JSONDecodeError):
                return False
        wait(migrated)
        assert json.loads(settings.read_bytes())["buffer_font_size"] == 19
        assert not marker.exists()
        print("PASS: existing profile retires old theme and vertical layout, preserving editor preferences.")

def share_layout(exe, output=None):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "URL.txt"
        doc.write_text("https://example.org/monapad", encoding="utf8")
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "keymap.json").write_text(json.dumps([{"bindings": {"f6": "monapad::ShareNote"}}]), encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        from editor import wait_for_editor
        wait_for_editor(hwnd, root)
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        left, top, right, bottom = win32gui.GetWindowRect(hwnd)
        _, _, cw, ch = win32gui.GetClientRect(hwnd)
        frames = output or root

        def qr_bounds(name):
            # Recognize all three QR finder patterns using the theme's two exact colors.
            import itertools
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as image:
                ink, paper = (182, 185, 191), (26, 26, 30)
                pixels = image.load()
                finders = set()
                for y in range(image.height):
                    x = 0
                    for color, run in itertools.groupby(pixels[i, y] for i in range(image.width)):
                        length = sum(1 for _ in run)
                        unit, remainder = divmod(length, 7)
                        if color == ink and unit and not remainder and y + length < image.height:
                            sample = lambda i, j: pixels[x + i * unit + unit // 2, y + j * unit + unit // 2]
                            if all(sample(i, j) == (paper if max(abs(i-3), abs(j-3)) == 2 else ink)
                                   for j in range(7) for i in range(7)):
                                finders.add((x, y, unit))
                        x += length
                for x, y, unit in sorted(finders):
                    for right, top, size in finders:
                        if top == y and size == unit and right > x and (x, y + right - x, unit) in finders:
                            return x, y, right + 7 * unit, y + right - x + 7 * unit
                return None

        for width, height in [(1116, 668), (440, 280), (400, 210)]:
            win32gui.SetWindowPos(hwnd, None, 30, 30, round(width * scale) + right - left - cw,
                                  round(height * scale) + bottom - top - ch, key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            if width == 1116:
                press(hwnd, key.VK_F6)
            qr = None
            def painted():
                nonlocal qr
                qr = qr_bounds(f"share-{width}")
                return qr is not None
            wait(painted)
            x1, y1, x2, y2 = qr
            assert abs((x2 - x1) - (y2 - y1)) <= 1 and x2 - x1 >= 60 * scale, (width, qr)
            assert x1 > 0 and y1 > 0 and x2 < width * scale and y2 < height * scale, (width, qr)
        press(hwnd, key.VK_ESCAPE)
        wait(lambda: qr_bounds("share-closed") is None)
        # A plain test note exercises the countdown and the reserve width for Regenerate.
        from editor import type_text
        from PIL import ImageChops
        win32gui.SetWindowPos(hwnd, None, 30, 30, round(1000 * scale) + right - left - cw,
                              round(660 * scale) + bottom - top - ch, key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        click(hwnd, 420, 140, scale)
        ctrl(hwnd, "A")
        type_text(hwnd, "Temporary share layout fixture")
        press(hwnd, key.VK_F6)
        time.sleep(0.4)
        assert qr_bounds("share-countdown")
        time.sleep(1.2)
        capture(hwnd, frames, "share-countdown-tick")
        with Image.open(frames / "share-countdown.png") as first, Image.open(frames / "share-countdown-tick.png") as later:
            box = (round(330*scale), round(400*scale), round(670*scale), round(540*scale))
            changed = ImageChops.difference(first.crop(box), later.crop(box)).getbbox()
            assert changed and changed[2] - changed[0] < round(32 * scale), changed
        press(hwnd, key.VK_ESCAPE)
        print("PASS: centered, theme-colored QR at normal and minimum sizes; countdown ticks without moving the controls.")


def focus_column(exe, evidence):
    from editor import type_text
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "column.txt"
        doc.write_text("\n".join(["M" * 140] * 120), encoding="utf8")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f8": "workspace::ZoomIn"}}]), encoding="utf8")
        time.sleep(.5)
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        press(hwnd, key.VK_F8)
        positions = []
        for width in (1080, 1240, 620):
            win32gui.SetWindowPos(hwnd, None, 40, 50, round(width * scale), round(560 * scale),
                                  key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            time.sleep(.4)
            name = "zoom-column-" + str(width)
            capture(hwnd, evidence or root, name)
            with Image.open((evidence or root) / (name + ".png")) as image:
                frame = image.convert("RGB")
            # At scroll origin the first glyph follows the 25px header and 50px inset.
            first_y = next(y / scale for y in range(round(25 * scale), round(120 * scale))
                           if any(max(frame.getpixel((x, y))) > 95
                                  for x in range(round(65 * scale), frame.width - round(120 * scale), 2)))
            assert 74 <= first_y < 101, (width, first_y)
            # Identify body glyphs and their first/last column across several lines.
            y1, y2 = (round(value * scale) for value in (90, 150))
            rail = frame.width - round(100 * scale)
            xs = [x / scale for x in range(rail)
                  if any(max(frame.getpixel((x, y))) > 95 for y in range(y1, y2))]
            assert xs and xs[-1] - xs[0] < 701, (width, xs[:1], xs[-1:])
            positions.append((xs[0], xs[-1]))
        a, b, small = positions
        shift = b[0] - a[0]
        assert 68 < shift < 83 and abs(b[1] - a[1] - shift) < 3, positions
        assert small[0] < a[0] - 110, positions
        click(hwnd, 160, 100, scale)
        type_text(hwnd, "CHECK")
        ctrl(hwnd, "S")
        wait(lambda: "CHECK" in doc.read_text(encoding="utf8"))
        ctrl(hwnd, "A")
        screen = win32gui.ClientToScreen(hwnd, (round(150 * scale), round(180 * scale)))
        lparam = (screen[1] & 0xffff) << 16 | (screen[0] & 0xffff)
        for _ in range(4):
            win32gui.SendMessage(hwnd, key.WM_MOUSEWHEEL, (-120 & 0xffff) << 16, lparam)
        time.sleep(.3)
        capture(hwnd, evidence or root, "zoom-fixed-fade")
        with Image.open((evidence or root) / "zoom-fixed-fade.png") as image:
            # A selected block supplies a continuous background as it scrolls under the edges.
            def blue(y):
                band = image.crop((round(120 * scale), y, round(260 * scale), y + 1))
                return sorted(band.getchannel("B").tobytes())[3 * band.width // 4]
            top = round(24 * scale)
            bottom = image.height - 1
            assert blue(top + round(14 * scale)) > blue(top) + 15
            assert blue(bottom - round(14 * scale)) > blue(bottom) + 15
        print("PASS: zoom centers a bounded writing column, reflows at narrow widths, and accepts editing.")


if __name__ == "__main__":
    exe = Path(sys.argv[1])
    output = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    run(exe, output)
    focus_column(exe, output)
    palette_and_padding(exe, output)
    folding(exe)
    heading_level(exe, output)
    markdown_palette_and_hover(exe, output)
    selection_and_search(exe, output)
    marker_opacity(exe, output)
    adjacent_markers(exe, output)
    old_profile(exe)
    share_layout(exe, output)
