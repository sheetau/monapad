"""Check Monapad's title bar and the three notebook layouts on an isolated desktop."""
import argparse
import ctypes
import json
from pathlib import Path
import time

import win32con as key
import win32gui

from editor import ctrl, press
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def image_pixels(image):
    if hasattr(image, "get_flattened_data"):
        return image.get_flattened_data()
    return image.getdata()  # Older Pillow versions.


def hit(hwnd, x, y, move_first=True):
    client = (int(y) & 0xffff) << 16 | (int(x) & 0xffff)
    if move_first:
        win32gui.SendMessage(hwnd, key.WM_MOUSEMOVE, 0, client)
        time.sleep(0.055)
    sx, sy = win32gui.ClientToScreen(hwnd, (int(x), int(y)))
    return win32gui.SendMessage(hwnd, key.WM_NCHITTEST, 0, ((sy & 0xffff) << 16) | (sx & 0xffff))


def click(hwnd, x, y, scale):
    point = ((round(y * scale) & 0xffff) << 16) | (round(x * scale) & 0xffff)
    win32gui.SendMessage(hwnd, key.WM_MOUSEMOVE, 0, point)
    time.sleep(0.05)
    win32gui.SendMessage(hwnd, key.WM_LBUTTONDOWN, key.MK_LBUTTON, point)
    win32gui.SendMessage(hwnd, key.WM_LBUTTONUP, 0, point)
    time.sleep(0.15)


def capture(hwnd, directory, name):
    if directory is None:
        return
    if directory.resolve() == Path(__file__).resolve().parents[2]:
        raise ValueError("Save GUI evidence under .dashboard/zed-build/, outside the repository root.")
    directory.mkdir(parents=True, exist_ok=True)
    client_frame(hwnd).save(directory / (name + ".png"))


def client_frame(hwnd):
    from PIL import Image
    left, top, right, bottom = win32gui.GetWindowRect(hwnd)
    width, height = right - left, bottom - top
    import struct
    from ctypes import wintypes
    gdi = ctypes.windll.gdi32
    gdi.CreateCompatibleDC.restype = wintypes.HDC
    gdi.CreateCompatibleBitmap.restype = wintypes.HBITMAP
    gdi.SelectObject.restype = wintypes.HGDIOBJ
    dc = wintypes.HDC(win32gui.GetWindowDC(hwnd))
    target = wintypes.HDC(gdi.CreateCompatibleDC(dc))
    bitmap = wintypes.HBITMAP(gdi.CreateCompatibleBitmap(dc, width, height))
    previous = wintypes.HGDIOBJ(gdi.SelectObject(target, bitmap))
    try:
        assert ctypes.windll.user32.PrintWindow(wintypes.HWND(hwnd), target, 2)
        gdi.SelectObject(target, previous)
        header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, width * height * 4, 0, 0, 0, 0)
        pixels = ctypes.create_string_buffer(width * height * 4)
        assert gdi.GetDIBits(target, bitmap, 0, height, pixels, header, 0) == height
        frame = Image.frombytes("RGB", (width, height), pixels.raw, "raw", "BGRX")
        client_x, client_y = win32gui.ClientToScreen(hwnd, (0, 0))
        _, _, cw, ch = win32gui.GetClientRect(hwnd)
        x, y = client_x - left, client_y - top
        return frame.crop((x, y, x + cw, y + ch))
    finally:
        gdi.SelectObject(target, previous)
        gdi.DeleteDC(target)
        win32gui.ReleaseDC(hwnd, dc.value)
        gdi.DeleteObject(bitmap)


def open_font_menu(hwnd, scale, evidence, above):
    # Capture immediately after releasing the trigger. Saving PNGs before sampling
    # would let a second frame mask an incorrectly positioned first frame.
    position = (round(488 * scale) << 16) | round(183 * scale)
    win32gui.SendMessage(hwnd, key.WM_MOUSEMOVE, 0, position)
    time.sleep(.05)
    win32gui.SendMessage(hwnd, key.WM_LBUTTONDOWN, key.MK_LBUTTON, position)
    win32gui.SendMessage(hwnd, key.WM_LBUTTONUP, 0, position)
    inside, divider = (464, 445) if above else (516, 530)
    direction = "above" if above else "below"
    def first_visible():
        frame = client_frame(hwnd)
        x = round(300 * scale)
        if frame.getpixel((x, round(inside * scale))) != (26, 26, 30):
            return False
        frame.save(evidence / f"font-first-{direction}.png")
        at = round(divider * scale)
        assert any(frame.getpixel((x, y)) == (36, 36, 41)
                   for y in range(at - 1, at + 2)), direction
        return True
    end = time.monotonic() + 2
    while time.monotonic() < end:
        if first_visible():
            return
    raise AssertionError(f"No visible {direction} font popup")


def check_frame(image_path, scale):
    from PIL import Image
    with Image.open(image_path) as im:
        def pixel(x, y):
            return im.getpixel((round(scale * x), round(scale * y)))
        # The outer inset and the gutter after the sidebar are both 5px.
        left = 5
        top = 35
        assert pixel(80, 5) == pixel(80, 30) == (26, 26, 30)
        assert pixel(80, 6) == pixel(80, 29) == (36, 36, 41)
        assert pixel(left, top) == (26, 26, 30), ("outside rounded corner", pixel(left, top))
        assert pixel(left - 1, 120) == (26, 26, 30)
        assert pixel(left, 120) == pixel(530, top) == (36, 36, 41), "Editor outline"
        assert pixel(left + 12, 120) == (18, 18, 20)
        assert pixel(530, top - 1) == (26, 26, 30), "toolbar separator"
        bottom = im.height / scale - 6
        assert pixel(left, bottom) == (26, 26, 30)
        assert pixel(left + 12, bottom) == (36, 36, 41)
        right = im.width / scale - 6
        assert pixel(right, 120) == (36, 36, 41), ("scrollbar track", pixel(right, 120))
        assert pixel(right, bottom) == (26, 26, 30), ("outer corner", pixel(right, bottom))


def run(exe, screenshots):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=60) as job:
        root = Path(tmp)
        profile = root / "profile"
        docs = [root / name for name in ("Untitled.txt", "Note.txt", "memo.txt")]
        # A marker left by the beta.31 prototype must not hide the frame.
        (profile / "config").mkdir(parents=True)
        (profile / "config/hide-editor-border").touch()
        for doc in docs:
            doc.write_text("", encoding="utf8")
        docs[1].write_text("Monapad の編集テスト\n日本語と ASCII 12345\n三行目", encoding="utf8")
        notes = root / "legacy" / "notes"
        notes.mkdir(parents=True)
        titles = ["My note", "note 2", "secret", "Memo"]
        for index, title in enumerate(titles):
            (notes / f"{index}.txt").write_text(title, encoding="utf8")
        (notes / "notes.json").write_text(json.dumps({"notes": [
            {"id": str(index), "title": title, "order": index} for index, title in enumerate(titles)
        ]}), encoding="utf8")
        _, pid = job.start(exe, docs, profile, {"MONAPAD_LEGACY_PROFILE": str(notes.parent)})
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        original = win32gui.GetWindowRect(hwnd)
        win32gui.SetWindowPos(hwnd, None, 0, 0, 200, 100, key.SWP_NOMOVE | key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        minimum = win32gui.GetClientRect(hwnd)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        assert minimum[2] >= round(400 * scale) and minimum[3] >= round(210 * scale), minimum
        win32gui.SetWindowPos(hwnd, None, 0, 0, original[2]-original[0], original[3]-original[1],
                              key.SWP_NOMOVE | key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        left, top, right, bottom = win32gui.GetWindowRect(hwnd)
        _, _, client_width, client_height = win32gui.GetClientRect(hwnd)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        win32gui.SetWindowPos(hwnd, None, 40, 50,
                              round(1116 * scale) + right - left - client_width,
                              round(668 * scale) + bottom - top - client_height,
                              key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {
            "f5": "monapad::ChooseLanguage", "f6": "monapad::ShowNotes", "f7": "monapad::HistoryBack",
            "f8": "monapad::HistoryForward", "f9": "monapad::ToggleStatusBar",
        }}]), encoding="utf8")
        time.sleep(0.6)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        width = win32gui.GetClientRect(hwnd)[2]
        for inset, expected in [(23, key.HTCLOSE), (59, key.HTMAXBUTTON), (95, key.HTMINBUTTON), (175, key.HTCAPTION)]:
            actual = hit(hwnd, width - inset * scale, 16 * scale)
            assert actual == expected, (inset, actual, expected)
        for x in (16, 60, 255, 470):
            assert hit(hwnd, x * scale, 31 * scale, False) == key.HTCAPTION, x
        # NCHITTEST precedes MOUSEMOVE during real pointer transitions.
        for y in (0, 2, 4):
            for inset, expected in [(1, key.HTCLOSE), (23, key.HTCLOSE), (59, key.HTMAXBUTTON), (95, key.HTMINBUTTON), (110, key.HTTOP)]:
                assert hit(hwnd, width - inset * scale, y * scale, False) == expected, (inset, y)
        assert hit(hwnd, 60 * scale, 4 * scale, False) == key.HTTOP
        assert hit(hwnd, 60 * scale, 6 * scale, False) == key.HTCLIENT
        assert hit(hwnd, 60 * scale, 16 * scale, False) == key.HTCLIENT
        assert hit(hwnd, width - 2 * scale, 16 * scale, False) == key.HTCLOSE
        # Hover exposes each button's actual painted background and lower corners.
        for inset in (108, 72, 36):
            left = width - round(inset * scale)
            hit(hwnd, left + round(18 * scale), round(16 * scale))
            time.sleep(.15)
            frame = client_frame(hwnd)
            bottom = round(30 * scale)
            background = frame.getpixel((left, bottom))
            hover = frame.getpixel((left + round(8 * scale), bottom - 1))
            assert hover != background
            assert frame.getpixel((left, bottom - 1)) == (background if inset == 108 else hover)
            assert frame.getpixel((left + round(36 * scale) - 1, bottom - 1)) == hover
        hit(hwnd, width - round(175 * scale), round(16 * scale))
        print("PASS: aligned Windows caption controls, rounded minimize corner and native hit targets.")
        ctrl(hwnd, "1")
        wait(lambda: docs[0].name in win32gui.GetWindowText(hwnd))
        evidence = screenshots or root
        capture(hwnd, evidence, "horizontal")
        check_frame(evidence / "horizontal.png", scale)
        hit(hwnd, 16 * scale, 16 * scale)
        time.sleep(0.85)
        capture(hwnd, evidence, "menu-tooltip")
        click(hwnd, 16, 16, scale)
        capture(hwnd, evidence, "menu")
        from PIL import Image
        with Image.open(evidence / "menu.png") as menu:
            border = (36, 36, 41)
            def menu_pixel(x, y):
                return menu.getpixel((round(x * scale), round(y * scale)))
            assert menu_pixel(8, 48) == border
            assert menu_pixel(100, 108) == border
        hit(hwnd, 100 * scale, 46 * scale)
        time.sleep(0.25)
        capture(hwnd, evidence, "file-menu")
        from tab_drag import mouse
        mouse(hwnd, key.WM_MOUSEMOVE, (round(191 * scale), round(69 * scale)))
        time.sleep(0.02)
        capture(hwnd, evidence, "submenu-grace")
        # The old popup remains long enough to cross diagonally, but only
        # the pointer row is highlighted, including near the submenu edge.
        mouse(hwnd, key.WM_MOUSEMOVE, (round(230 * scale), round(75 * scale)))
        time.sleep(0.15)
        capture(hwnd, evidence, "submenu-diagonal")
        mouse(hwnd, key.WM_MOUSEMOVE, (round(191 * scale), round(69 * scale)))
        time.sleep(0.22)
        capture(hwnd, evidence, "edit-menu")
        region = tuple(round(v * scale) for v in (240, 89, 325, 149))
        with Image.open(evidence / "file-menu.png") as file, Image.open(evidence / "submenu-grace.png") as crossing, Image.open(evidence / "edit-menu.png") as edit:
            with Image.open(evidence / "submenu-diagonal.png") as diagonal:
                assert diagonal.crop(region).tobytes() == file.crop(region).tobytes()
            x = round(146 * scale)
            assert crossing.getpixel((x, round(46 * scale))) == (26, 26, 30)
            assert crossing.getpixel((x, round(70 * scale))) == (36, 36, 41)
            assert file.crop(region).tobytes() == crossing.crop(region).tobytes()
            assert edit.crop(region).tobytes() != file.crop(region).tobytes()
            assert edit.crop(region).getextrema()[2][1] > 100, "The sibling submenu must remain open"
        hit(hwnd, 100 * scale, 46 * scale)
        time.sleep(0.25)
        click(hwnd, 265, 119, scale)
        capture(hwnd, evidence, "recent-files")
        from editor import type_text
        type_text(hwnd, docs[1].name)
        press(hwnd, key.VK_RETURN)
        wait(lambda: docs[1].name in win32gui.GetWindowText(hwnd))
        ctrl(hwnd, "1")
        language = keymap.parent / "language"
        for query, expected in [("日本語", "ja-JP"), ("English", "en-US")]:
            press(hwnd, key.VK_F5)
            type_text(hwnd, query)
            press(hwnd, key.VK_RETURN)
            wait(lambda: language.is_file() and language.read_text(encoding="utf8") == expected)
        press(hwnd, key.VK_F6)
        ctrl(hwnd, "B")
        time.sleep(0.25)
        from tab_drag import drag
        drag(hwnd, (16, 16), (78, 17))
        assert hit(hwnd, 60 * scale, 16 * scale) == key.HTCAPTION
        # Close on a leftward swipe; Windows keeps button capture beyond the client.
        drag(hwnd, (16, 16), (-47, 17))
        assert hit(hwnd, 60 * scale, 16 * scale) == key.HTCLIENT
        click(hwnd, 330, 140, scale)
        ctrl(hwnd, "E", key.VK_SHIFT, key.VK_LSHIFT)
        wait(lambda: hit(hwnd, 60 * scale, 16 * scale, False) == key.HTCAPTION)
        time.sleep(0.25)
        from PIL import Image
        hit(hwnd, 230 * scale, 140 * scale)
        capture(hwnd, evidence, "notes")
        for name, y in [("search", 47), ("settings", 71)]:
            hit(hwnd, 53 * scale, y * scale)
            capture(hwnd, evidence, f"hover-{name}")
            with Image.open(evidence / "notes.png") as idle, Image.open(evidence / f"hover-{name}.png") as hot:
                for x0, x1 in [(12, 26), (32, 90)]:
                    box = tuple(round(scale * v) for v in (x0, y - 7, x1, y + 7))
                    idle_peak = idle.crop(box).getextrema()[1][1]
                    hot_peak = hot.crop(box).getextrema()[1][1]
                    assert idle_peak > 130 and abs(hot_peak - idle_peak) <= 8, (name, x0, idle_peak, hot_peak)

        click(hwnd, 53, 71, scale)
        time.sleep(0.3)
        from PIL import ImageChops
        # Compare controls after the overlay scrollbar has faded on both frames.
        hit(hwnd, 330 * scale, 120 * scale)
        time.sleep(1.6)
        capture(hwnd, evidence, "settings")
        with Image.open(evidence / "settings.png") as image:
            def font_edge(x):
                return image.getpixel((round(x * scale), round(486 * scale)))
            assert font_edge(123) == font_edge(125) == (26, 26, 30)
            assert font_edge(124) == (36, 36, 41)
        settings = keymap.parent / "settings.json"
        # Cross the single/double-digit boundary on both controls.
        for field, x, y, steps, expected in [
            ("tab_size", 218, 440, 6, 10), ("buffer_font_size", 167, 464, 6, 9)
        ]:
            for _ in range(steps):
                click(hwnd, x, y, scale)
            wait(lambda: json.loads(settings.read_bytes()).get(field) == expected)
        hit(hwnd, 330 * scale, 120 * scale)
        time.sleep(1.6)
        capture(hwnd, evidence, "settings-number-widths")
        with Image.open(evidence / "settings.png") as before, Image.open(evidence / "settings-number-widths.png") as after:
            for x in (167, 218):
                for y in (440, 464):
                    box = tuple(round(v * scale) for v in (x - 5, y - 5, x + 5, y + 5))
                    assert not ImageChops.difference(before.crop(box), after.crop(box)).getbbox(), (x, y)
        for _ in range(6):
            click(hwnd, 218, 464, scale)
        wait(lambda: json.loads(settings.read_bytes()).get("buffer_font_size") == 15)
        # Change the UI language directly from its settings dropdown and back.
        language = keymap.parent / "language"
        for index, expected in [(1, "ja-JP"), (0, "en-US")]:
            click(hwnd, 184, 368, scale)
            capture(hwnd, evidence, f"language-dropdown-{expected}")
            press(hwnd, key.VK_HOME)
            if index:
                press(hwnd, key.VK_DOWN)
            press(hwnd, key.VK_RETURN)
            wait(lambda: language.is_file() and language.read_text(encoding="utf8") == expected)
        # Filter using the keyboard in the popover itself and commit the only match.
        from editor import type_text
        open_font_menu(hwnd, scale, evidence, above=True)
        type_text(hwnd, "Con")
        capture(hwnd, evidence, "font-prefix")
        type_text(hwnd, "solas")
        time.sleep(0.2)
        capture(hwnd, evidence, "font-search")
        # With one result the popup still ends just above the font button.
        click(hwnd, 202, 430, scale)
        wait(lambda: json.loads(settings.read_bytes()).get("buffer_font_family") == "Consolas")
        hit(hwnd, 350 * scale, 320 * scale)
        time.sleep(.2)
        capture(hwnd, evidence, "font-clicked")
        def check_slot(name, y):
            box = tuple(round(v * scale) for v in (123, y - 7, 143, y + 7))
            with Image.open(evidence / (name + ".png")) as image:
                return image.crop(box).convert("RGB").getextrema()[1][1]
        assert check_slot("font-search", 430) < 110
        assert check_slot("font-clicked", 430) > 120
        press(hwnd, key.VK_RETURN)
        settings = keymap.parent / "settings.json"
        wait(lambda: json.loads(settings.read_bytes()).get("buffer_font_family") == "Consolas")
        # Enter on reopening the font menu commits its current selection.
        click(hwnd, 183, 488, scale)
        capture(hwnd, evidence, "font-selected")
        press(hwnd, key.VK_RETURN)
        # Reopening after a resize recalculates the side for the new popup.
        left, top, right, bottom = win32gui.GetWindowRect(hwnd)
        resize_flags = key.SWP_NOMOVE | key.SWP_NOZORDER | key.SWP_NOACTIVATE
        win32gui.SetWindowPos(hwnd, None, 0, 0, right-left, bottom-top + round(300 * scale), resize_flags)
        open_font_menu(hwnd, scale, evidence, above=False)
        type_text(hwnd, "Con")
        capture(hwnd, evidence, "font-prefix-below")
        type_text(hwnd, "solas")
        capture(hwnd, evidence, "font-search-below")
        assert check_slot("font-search-below", 550) > 120
        for suffix, y in [("", 459), ("-below", 517)]:
            box = tuple(round(v * scale) for v in (123, y - 8, 140, y + 8))
            with Image.open(evidence / ("font-prefix" + suffix + ".png")) as before, \
                    Image.open(evidence / ("font-search" + suffix + ".png")) as after:
                prefix = before.crop(box)
                assert prefix.convert("L").getextrema()[1] > 95
                assert prefix.tobytes() == after.crop(box).tobytes(), suffix
        press(hwnd, key.VK_ESCAPE)
        # Both of the inherited Zed font families can actually be selected.
        for family in ["IBM Plex Sans", "Lilex"]:
            click(hwnd, 183, 488, scale)
            type_text(hwnd, family)
            press(hwnd, key.VK_RETURN)
            wait(lambda: json.loads(settings.read_bytes()).get("buffer_font_family") == family)
        win32gui.SetWindowPos(hwnd, None, 0, 0, right-left, bottom-top, resize_flags)
        time.sleep(0.20)
        assert json.loads(settings.read_bytes()).get("buffer_font_family") == "Lilex"
        click(hwnd, 183, 512, scale)
        capture(hwnd, evidence, "startup-current")
        press(hwnd, key.VK_HOME)
        press(hwnd, key.VK_DOWN)
        press(hwnd, key.VK_RETURN)
        wait(lambda: json.loads(settings.read_bytes()).get("restore_on_startup") == "last_workspace")
        click(hwnd, 183, 512, scale)
        capture(hwnd, evidence, "startup-changed")
        for name, checked, empty in [("startup-current", 538, 563), ("startup-changed", 563, 538)]:
            assert check_slot(name, checked) > 120 and check_slot(name, empty) < 110
        # Each check glyph must use the blue theme accent, including the font picker.
        def check_ink(name, y):
            with Image.open(evidence / (name + ".png")) as image:
                box = tuple(round(v * scale) for v in (123, y - 7, 143, y + 7))
                return max((color for _, color in image.crop(box).convert("RGB").getcolors()), key=sum)
        font_ink = check_ink("font-clicked", 430)
        startup_ink = check_ink("startup-current", 538)
        assert font_ink[2] - font_ink[0] > 85
        assert max(abs(a - b) for a, b in zip(font_ink, startup_ink)) <= 8
        press(hwnd, key.VK_ESCAPE)
        click(hwnd, 55, 315, scale)
        wait((keymap.parent / "show-tab-paths").is_file)
        capture(hwnd, evidence, "tab-paths")
        # Adding a directory suffix must leave the start of the basename at the same position.
        from PIL import Image, ImageChops
        with Image.open(evidence / "tab-paths.png") as paths_shown:
            if screenshots:
                with Image.open(screenshots / "settings.png") as paths_hidden:
                    name = tuple(round(v * scale) for v in (243, 11, 292, 24))
                    assert not ImageChops.difference(paths_shown.crop(name), paths_hidden.crop(name)).getbbox()
        # Hovering an inactive tab changes its ink and right-hand fade.
        # Compare the glyph origins on the title and the adjoining path.
        hit(hwnd, 490 * scale, 17 * scale)
        capture(hwnd, evidence, "tab-paths-hover")
        with Image.open(evidence / "tab-paths.png") as idle, Image.open(evidence / "tab-paths-hover.png") as hot:
            def ink_columns(image, left, right):
                return [x for x in range(round(left * scale), round(right * scale))
                        if any(max(image.getpixel((x, y))) > 80
                               for y in range(round(10 * scale), round(23 * scale)))]
            for left, right in ((460, 480), (515, 540)):
                idle_ink, hot_ink = ink_columns(idle, left, right), ink_columns(hot, left, right)
                assert idle_ink and hot_ink and abs(idle_ink[0] - hot_ink[0]) <= 1, (left, idle_ink, hot_ink)
        click(hwnd, 55, 315, scale)
        wait(lambda: not (keymap.parent / "show-tab-paths").exists())
        click(hwnd, 55, 125, scale)
        settings = keymap.parent / "settings.json"
        wait(lambda: json.loads(settings.read_bytes())["status_bar"]["experimental.show"])
        time.sleep(0.2)
        capture(hwnd, evidence, "status-bar")
        with Image.open(evidence / "status-bar.png") as status:
            x = round(630 * scale)
            boundary = status.height - round(30 * scale)
            assert status.getpixel((x, boundary - 1)) == (36, 36, 41)
            assert status.getpixel((x, boundary)) == (26, 26, 30)
        for side in ("left", "right"):
            y = status.height - round(15 * scale)
            inset = lambda dip: round(dip * scale) if side == "left" else status.width - 1 - round(dip * scale)
            hit(hwnd, inset(11), y)
            capture(hwnd, evidence, f"status-{side}-hover")
            with Image.open(evidence / f"status-{side}-hover.png") as hover:
                assert hover.getpixel((inset(4), y)) == (26, 26, 30), side
                assert hover.getpixel((inset(5), y)) != (26, 26, 30), side
                with Image.open(evidence / "status-bar.png") as idle:
                    band = (0, y - round(14 * scale), status.width, y + round(14 * scale))
                    changed = ImageChops.difference(hover.crop(band), idle.crop(band)).getbbox()
                    assert changed and abs(changed[3] - changed[1] - 20 * scale) <= 1, (side, changed)
        width, height = (size / scale for size in status.size)
        for state, next_hit in (("open", key.HTCLIENT), ("closed", key.HTCAPTION)):
            hit(hwnd, 100 * scale, 150 * scale)
            hit(hwnd, 14 * scale, (height - 15) * scale)
            time.sleep(.85)
            capture(hwnd, evidence, "side-bar-tooltip-" + state)
            click(hwnd, 14, height - 15, scale)
            wait(lambda: hit(hwnd, 60 * scale, 16 * scale, False) == next_hit)
        time.sleep(.2)
        click(hwnd, width - 124, height - 15, scale)
        wait(lambda: hit(hwnd, round(40 * scale), round(12 * scale), False) == key.HTCAPTION)
        assert hit(hwnd, round((width - 18) * scale), round(15 * scale), False) == key.HTCLOSE
        click(hwnd, 12, 12, scale)
        time.sleep(0.2)
        click(hwnd, 55, 195, scale)
        wait(lambda: json.loads(settings.read_bytes())["soft_wrap"] == "none")
        press(hwnd, key.VK_F9)
        wait(lambda: not json.loads(settings.read_bytes())["status_bar"]["experimental.show"])
        time.sleep(0.25)
        # Search stays first. The second row switches Settings and Notes, and
        # the header arrows navigate both directions without losing the page.
        click(hwnd, 53, 70, scale)
        press(hwnd, key.VK_F8)
        time.sleep(0.35)
        capture(hwnd, evidence, "settings-after-forward")
        click(hwnd, 55, 315, scale)
        wait((keymap.parent / "show-tab-paths").is_file)
        press(hwnd, key.VK_F7)
        time.sleep(0.25)
        capture(hwnd, evidence, "notes-after-back")
        ctrl(hwnd, "B")
        ctrl(hwnd, "2")
        wait(lambda: docs[1].name in win32gui.GetWindowText(hwnd))
        config = json.loads(settings.read_bytes())
        config["gutter"]["line_numbers"] = True
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(0.4)
        press(hwnd, key.VK_F9)
        ctrl(hwnd, "A")
        evidence = screenshots or root
        capture(hwnd, evidence, "editor-selection")
        from PIL import Image
        with Image.open(evidence / "editor-selection.png") as image:
            counts = image.crop((25, 40, min(560, image.width), 150)).getcolors(100000)
            selected_pixels = sum(n for n, color in counts if color == (36, 55, 72))
            assert selected_pixels > 200, selected_pixels
        print("PASS: selection uses the Monapad accent in the editor with Japanese text and line numbers.")
        print("PASS: native Notes, sidebar settings, status preference and sidebar page history.")


def sidebar_and_titles(exe, screenshots):
    from PIL import Image
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        frames = screenshots or root
        notes = profile / "Library/Notes"
        notes.mkdir(parents=True)
        long_note = notes / ("M" * 58 + ".txt")
        long_note.write_text("M" * 58, encoding="utf8")
        short = root / "other.txt"
        short.write_text("other", encoding="utf8")
        _, pid = job.start(exe, [long_note, short], profile)
        wait(lambda: windows(pid) and short.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        win32gui.SetWindowPos(hwnd, None, 30, 80, round(1000 * scale), round(540 * scale),
                              key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f6": "monapad::ToggleSidebar",
                                                     "f7": "monapad::HistoryBack",
                                                     "f8": "monapad::HistoryForward"}}]), encoding="utf8")
        time.sleep(0.45)

        def frame(name):
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as image:
                return image.convert("RGB")

        def editor_left(image):
            y = round(215 * scale)
            return next(x for x in range(image.width) if image.getpixel((x, y)) == (18, 18, 20))

        def toggle(initial):
            win32gui.PostMessage(hwnd, key.WM_KEYDOWN, key.VK_F6, 1)
            win32gui.PostMessage(hwnd, key.WM_KEYUP, key.VK_F6, 0xc0000001)
            edges = []
            deadline = time.monotonic() + 0.44
            while time.monotonic() < deadline:
                edges.append(editor_left(frame("sidebar-motion")))
            low, high = sorted([initial, edges[-1]])
            assert high - low > 150 * scale and any(low + 3 < edge < high - 3 for edge in edges), edges
            return edges[-1]

        hit(hwnd, 530 * scale, 18 * scale)
        idle = frame("long-tab")
        # The clean inactive title uses the space that will hold its close button.
        def peak(image, x0, x1, y0=10, y1=23):
            box = tuple(round(v * scale) for v in (x0, y0, x1, y1))
            return image.crop(box).getextrema()[2][1]
        assert peak(idle, 228, 236) > 65
        assert 30 < peak(idle, 245, 249) < peak(idle, 228, 236)
        hit(hwnd, 202 * scale, 17 * scale)
        frame("long-tab-hover")
        first = editor_left(idle)
        opened = toggle(first)
        frame("long-note-list")
        from tab_drag import drag
        area_y = round(210 * scale)
        for target, limit in [(360, 300), (120, 200)]:
            handle = opened - round(1 * scale)
            drag(hwnd, (handle, area_y), (round(target * scale), area_y))
            opened = editor_left(frame(f"sidebar-limit-{limit}"))
            assert abs(opened / scale - (limit + 5)) <= 1, (target, opened / scale)
        assert abs(toggle(opened) - first) <= 1
        print("PASS: sidebar width interpolates in both directions and long inactive titles use the control area and fade.")


def native_about(exe, screenshots=None):
    from editor import dialog_button
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2, timeout=20) as job:
        root = Path(tmp)
        doc = root / "about.txt"
        doc.touch()
        _, pid = job.start(exe, [doc], root / "profile")
        wait(lambda: windows(pid))
        hwnd = windows(pid)[0]
        keymap = next(root.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f6": "monapad::About"}}]), encoding="utf8")
        time.sleep(0.4)
        press(hwnd, key.VK_F6)
        wait(lambda: dialog_button(pid, "GitHub"))
        dialog = win32gui.GetAncestor(dialog_button(pid, "GitHub"), key.GA_ROOT)
        for label in ("OK", "Sheeta", "Website", "GitHub", "Discord"):
            assert dialog_button(pid, label), label
        capture(dialog, screenshots or root, "about")
        win32gui.PostMessage(dialog, key.WM_CLOSE, 0, 0)
        wait(lambda: not win32gui.IsWindow(dialog))
        assert windows(pid) == [hwnd] and win32gui.IsWindowEnabled(hwnd)
        print("PASS: About shows the notebook credits and native close returns to the same document.")


def settings_groups(exe, screenshots):
    from PIL import Image
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=40) as job:
        root = Path(tmp)
        profile = root / "profile"
        doc = root / "settings.txt"
        doc.write_bytes(b"fixture")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        cfg = next(profile.rglob("settings.json"))
        bindings = next(profile.rglob("keymap.json"))
        original_keys = bindings.read_bytes()
        def value(key):
            return json.loads(cfg.read_bytes()).get(key)
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        def resize(height):
            win32gui.SetWindowPos(hwnd, None, 40, 40, round(1000*scale), round(height*scale),
                                  key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            time.sleep(0.25)
        resize(670)
        ctrl(hwnd, 0xbc)
        time.sleep(0.4)
        click(hwnd, 218, 440, scale)
        wait(lambda: value("tab_size") == 5)
        click(hwnd, 48, 195, scale)
        wait(lambda: value("soft_wrap") == "none")
        click(hwnd, 218, 99, scale)
        wait(lambda: value("soft_wrap") == "editor_width")
        assert value("tab_size") == 5
        click(hwnd, 218, 344, scale)
        wait(lambda: value("tab_size") == 4)
        assert value("buffer_font_family") == "Iosevka"
        assert value("buffer_font_size") == 15
        data = json.loads(cfg.read_bytes())
        data.update({"theme": "Ayu Dark", "buffer_font_size": 18})
        cfg.write_text(json.dumps(data), encoding="utf8")
        time.sleep(0.55)
        click(hwnd, 218, 589, scale)
        wait(lambda: value("theme") == "Monapad Dark")
        assert value("buffer_font_size") == 18 and bindings.read_bytes() == original_keys
        # Open both native sort menus and select non-default Zed modes.
        resize(870)
        click(hwnd, 174, 684, scale)
        time.sleep(0.15)
        capture(hwnd, screenshots, "settings-sort-mode")
        press(hwnd, key.VK_DOWN)
        press(hwnd, key.VK_RETURN)
        wait(lambda: (value("project_panel") or {}).get("sort_mode") not in (None, "directories_first"))
        click(hwnd, 174, 709, scale)
        time.sleep(0.15)
        capture(hwnd, screenshots, "settings-sort-order")
        press(hwnd, key.VK_DOWN)
        press(hwnd, key.VK_RETURN)
        wait(lambda: (value("project_panel") or {}).get("sort_order") not in (None, "default"))
        click(hwnd, 218, 589, scale)
        wait(lambda: "sort_mode" not in value("project_panel") and "sort_order" not in value("project_panel"))
        resize(670)
        frames = screenshots or root
        def labels(name):
            hit(hwnd, 330 * scale, 130 * scale)
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as im:
                region = im.crop(tuple(round(v * scale) for v in (10, 120, 134, 212)))
                return region.convert("L").point(lambda ink: 255 if ink > 100 else 0)

        def same_labels(a, b):
            from PIL import ImageChops
            # Hover changes the antialiasing of a few edge pixels.
            return ImageChops.difference(a, b).histogram()[255] <= round(15 * scale**2)

        before = labels("settings-normal-height")
        with Image.open(frames / "settings-normal-height.png") as image:
            def icon_center(y):
                box = tuple(round(v * scale) for v in (204, y - 8, 230, y + 8))
                bounds = image.crop(box).convert("L").point(lambda v: 255 if v > 64 else 0).getbbox()
                assert bounds, ("missing settings icon", y)
                return (box[0] + (bounds[0] + bounds[2]) / 2) / scale
            assert abs(icon_center(99) - icon_center(147)) <= 1.5

        resize(310)
        assert same_labels(labels("settings-short-height"), before)
        x, y = win32gui.ClientToScreen(hwnd, (round(145 * scale), round(180 * scale)))
        for _ in range(32):
            win32gui.SendMessage(hwnd, key.WM_MOUSEWHEEL, (-120 & 0xffff) << 16, ((y & 0xffff)<<16)|(x & 0xffff))
        time.sleep(0.25)
        bottom = labels("settings-short-scrolled")
        assert not same_labels(bottom, before)
        from tab_drag import drag
        point = lambda x, y: (round(x * scale), round(y * scale))
        drag(hwnd, point(228, 264), point(228, 88))
        assert same_labels(labels("settings-drag-top"), before)
        drag(hwnd, point(228, 112), point(228, 296))
        assert same_labels(labels("settings-drag-bottom"), bottom)
        print("PASS: native sort menus persist and reset; group resets preserve key bindings and a short sidebar scrolls at fixed row height.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    settings_groups(args.exe, args.screenshots)
    run(args.exe, args.screenshots)
    sidebar_and_titles(args.exe, args.screenshots)
    native_about(args.exe, args.screenshots)
