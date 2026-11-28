"""Check gutter columns, row coordinates and Focus shortcuts on the private desktop."""
import ctypes
import json
from pathlib import Path
import sys
import time

from PIL import Image, ImageChops
import win32con as key
import win32gui

from editor import ctrl, press, type_text, wait_for_editor
from shell import capture, click, hit
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def run(exe, evidence):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=55) as job:
        root = Path(tmp)
        profile = root / "profile"
        folder = evidence or root
        (profile / "config").mkdir(parents=True)
        (profile / "config/language").write_text("en-US", encoding="utf8")
        files = []
        for count in (9, 10, 999, 1000):
            path = root / f"rows-{count}.txt"
            lines = ["111111", "  child", "111111", "M" * 50, "M" * 33]
            path.write_text("\n".join(lines + ["111111"] * (count - len(lines))), encoding="utf8")
            files.append(path)
        _, pid = job.start(exe, files, profile)
        wait(lambda: windows(pid) and files[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        win32gui.SetWindowPos(hwnd, None, 40, 50, round(640 * scale), round(560 * scale),
                              key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        config = next(profile.rglob("settings.json"))
        settings = json.loads(config.read_bytes())
        settings["soft_wrap"] = "editor_width"
        settings["buffer_font_size"] = 16
        settings["buffer_font_family"] = "Consolas"
        settings.setdefault("gutter", {}).update(line_numbers=True, bookmarks=True, folds=True)
        config.write_text(json.dumps(settings), encoding="utf8")
        time.sleep(.45)

        def frame(name):
            capture(hwnd, folder, name)
            with Image.open(folder / (name + ".png")) as im:
                return im.convert("RGB")

        def toggle_focus():
            press(hwnd, key.VK_ESCAPE, key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(.25)

        def columns(im, top):
            # A foldable first line has a number, a chevron, then six identical
            # digits. Group painted glyphs across letter spacing at any DPI.
            y0, y1 = round(top * scale), round((top + 25) * scale)
            groups = []
            for x in range(round(175 * scale)):
                if not any(max(im.getpixel((x, y))) > 45 for y in range(y0, y1)):
                    continue
                if not groups or x - groups[-1][1] > 5 * scale:
                    groups.append([x, x])
                else:
                    groups[-1][1] = x
            assert len(groups) == 3, (top, groups)
            number, fold, body = groups

            def rows(left, right):
                return [y for y in range(y0, y1) if any(
                    max(im.getpixel((x, y))) > 45 for x in range(left, right + 1))]

            # Ignore the caret at the beginning of the body.
            gutter_rows = rows(*number)
            body_rows = rows(body[0] + round(12 * scale), body[1])
            assert abs(gutter_rows[0] - body_rows[0]) <= 1, (gutter_rows, body_rows)
            assert abs(gutter_rows[-1] - body_rows[-1]) <= 1
            return [sum(number) / (2 * scale), sum(fold) / (2 * scale), body[0] / scale]

        measured = []
        for index, path in enumerate(files, 1):
            ctrl(hwnd, str(index))
            wait(lambda: path.name in win32gui.GetWindowText(hwnd))
            time.sleep(.25)
            hit(hwnd, 250 * scale, 180 * scale)
            normal = columns(frame(f"normal-{path.stem}"), 49)
            toggle_focus()
            focused = columns(frame(f"focus-{path.stem}"), 74)
            assert all(abs(n - f - 5) <= 2 for n, f in zip(normal, focused))
            measured.append(focused)
            toggle_focus()
        for old, new in zip(measured, measured[1:]):
            advances = [b - a for a, b in zip(old, new)]
            assert all(7 <= delta <= 11 for delta in advances), advances
        # Only the fourth and fifth lines extend through this sample band. At a
        # wrap boundary the wider number column pushes the fifth line down.
        def long_line_gap():
            im = frame("wrap-probe")
            bands = []
            for y in range(round(100 * scale), round(230 * scale)):
                if any(max(im.getpixel((x, y))) > 100
                       for x in range(round(310 * scale), round(330 * scale))):
                    if not bands or y > bands[-1][-1] + 1:
                        bands.append([])
                    bands[-1].append(y)
            assert len(bands) == 2, [(b[0], b[-1]) for b in bands]
            return (bands[1][0] - bands[0][0]) / scale

        for width in range(590, 701, 10):
            win32gui.SetWindowPos(hwnd, None, 40, 50, round(width * scale), round(560 * scale),
                                  key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            gaps = []
            for i in (1, 4):
                ctrl(hwnd, str(i))
                wait(lambda: files[i - 1].name in win32gui.GetWindowText(hwnd))
                time.sleep(.15)
                gaps.append(long_line_gap())
            if gaps[1] - gaps[0] > 15:
                break
        else:
            raise AssertionError("the wider gutter did not move the wrap boundary")
        win32gui.SetWindowPos(hwnd, None, 40, 50, round(640 * scale), round(560 * scale),
                              key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        toggle_focus()
        ctrl(hwnd, key.VK_END)
        time.sleep(.25)
        scrolled = frame("focus-scrolled-to-end")
        number, fold, body = measured[-1]

        def ink_bands(left, right):
            bands = []
            for y in range(round(110 * scale), round(340 * scale)):
                if not any(max(scrolled.getpixel((x, y))) > 45
                           for x in range(round(left * scale), round(right * scale))):
                    continue
                if not bands or y != bands[-1][-1] + 1:
                    bands.append([])
                bands[-1].append(y)
            return [(band[0], band[-1]) for band in bands]

        numbers = ink_bands(number - 4, number + 5)
        text_rows = ink_bands(body + 12, body + 45)
        assert len(numbers) == len(text_rows) and len(numbers) >= 3, (numbers, text_rows)
        assert all(abs(n - t) <= 1 for a, b in zip(numbers, text_rows) for n, t in zip(a, b))
        ctrl(hwnd, key.VK_HOME)
        time.sleep(.25)
        hit(hwnd, 10 * scale, 87 * scale)
        time.sleep(.4)
        click(hwnd, 10, 87, scale)
        hit(hwnd, 400 * scale, 220 * scale)
        time.sleep(.3)
        marked = frame("bookmark-set")
        marker = [(x / scale, y / scale)
                  for x in range(round(24 * scale)) for y in range(round(74 * scale), round(100 * scale))
                  if marked.getpixel((x, y))[2] > marked.getpixel((x, y))[0] + 80]
        assert marker
        marker_center = (min(x for x, _ in marker) + max(x for x, _ in marker)) / 2
        number, fold, body = measured[-1]
        # The fold glyph and the bookmark sit in equal-width columns. The last
        # number's outer ink should have the same clearance from each column.
        bands = []
        for y in range(round(30 * scale), scrolled.height):
            xs = [x / scale for x in range(round(21 * scale), round((fold - 9) * scale))
                  if max(scrolled.getpixel((x, y))) > 55]
            if xs:
                if not bands or y > bands[-1][-1][0] + 1:
                    bands.append([])
                bands[-1].append((y, min(xs), max(xs)))
        last = bands[-1]
        number_left = min(row[1] for row in last)
        number_right = max(row[2] for row in last)
        assert abs((number_left - marker_center) - (fold - number_right)) <= 2, (
            marker_center, number_left, number_right, fold)

        # The whole button fills its column. Toggle near each edge; the compact
        # icon of the previous layout did not accept both of these clicks.
        for x, shown in ((2, False), (2 * marker_center - 2, True)):
            hit(hwnd, x * scale, 87 * scale)
            time.sleep(.3)
            click(hwnd, x, 87, scale)
            hit(hwnd, 400 * scale, 220 * scale)
            time.sleep(.2)
            im = frame("bookmark-edge-" + str(shown))
            blue = im.crop((0, round(74 * scale), round(21 * scale), round(100 * scale)))
            ink = ImageChops.subtract(blue.getchannel("B"), blue.getchannel("R"))
            assert (ink.getextrema()[1] > 80) == shown, (x, shown)
        assert marker_center < number < fold < body
        click(hwnd, fold, 87, scale)
        time.sleep(.25)
        click(hwnd, 180, 114, scale)
        press(hwnd, key.VK_HOME)
        type_text(hwnd, "!")
        ctrl(hwnd, "S")
        wait(lambda: files[-1].read_text(encoding="utf8").splitlines()[2].startswith("!"))
        # A thousand-line file shrunk to nine lines must release the extra digit columns.
        ctrl(hwnd, "A")
        type_text(hwnd, "111111")
        for line in ["  child"] + ["111111"] * 7:
            press(hwnd, key.VK_RETURN)
            type_text(hwnd, line)
        ctrl(hwnd, key.VK_HOME)
        click(hwnd, 10, 87, scale)
        hit(hwnd, 400 * scale, 220 * scale)
        time.sleep(.3)
        shrink = frame("after-shrinking")
        # Bookmarks may be removed by the replacement, so compare only the text origin.
        row = shrink.crop(tuple(round(v * scale) for v in (50, 80, 150, 94))).convert("L")
        ink = row.point(lambda value: 255 if value > 100 else 0).getbbox()
        assert ink and abs(50 + ink[0] / scale - measured[0][2]) < 3, (ink, measured[0])
        print("PASS: 1-4 digit gutters, aligned rows, independent bookmark and fold targets, shrink reflow.")

        def exit_tooltip(name):
            hit(hwnd, 200 * scale, 120 * scale)
            hit(hwnd, 12 * scale, 12 * scale)
            time.sleep(.85)
            return frame(name).crop(tuple(round(v * scale) for v in (0, 26, 290, 66)))

        def palette_command(name):
            hit(hwnd, 200 * scale, 120 * scale)
            ctrl(hwnd, "P", key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(.2)
            type_text(hwnd, name)
            time.sleep(.2)
            frame("palette-" + name.replace(" ", "-"))
            press(hwnd, key.VK_RETURN)
            time.sleep(.3)

        default = exit_tooltip("exit-focus-default")
        # At this locale the title starts with E and the shortcut with S. The
        # capitals should share a baseline and have a compact gap between words.
        ink_columns = [x for x in range(round(26 * scale), round(200 * scale))
                       if any(max(default.getpixel((x, y))) > 60
                              for y in range(round(3 * scale), round(22 * scale)))]
        breaks = [(a, b) for a, b in zip(ink_columns, ink_columns[1:]) if b - a > 5 * scale]
        split = max(breaks, key=lambda pair: pair[1] - pair[0])
        assert 5 <= (split[1] - split[0] - 1) / scale <= 11, split

        def capital_rows(x0):
            return [y for y in range(round(3 * scale), round(22 * scale))
                    if any(max(default.getpixel((x, y))) > 65
                           for x in range(x0, x0 + round(5 * scale)))]

        title_rows, key_rows = capital_rows(ink_columns[0]), capital_rows(split[1])
        assert abs(title_rows[0] - key_rows[0]) <= 1 and abs(title_rows[-1] - key_rows[-1]) <= 1
        keymap = config.parent / "keymap.json"
        keymap.write_text(json.dumps([{"bindings": {"f7": "workspace::ToggleZoom"}}]), encoding="utf8")
        time.sleep(.4)
        rebound = exit_tooltip("exit-focus-f7")
        delta = ImageChops.difference(default, rebound).getbbox()
        assert delta and delta[2] - delta[0] > 10 * scale, delta
        press(hwnd, key.VK_F7)
        ctrl(hwnd, "1")
        time.sleep(.3)
        hit(hwnd, 200 * scale, 120 * scale)
        columns(frame("rebound-returned-to-editor"), 49)
        palette_command("Focus")
        columns(frame("palette-entered-focus"), 74)
        keymap.write_text(json.dumps([{"bindings": {
            "f7": "workspace::ToggleZoom", "ctrl-alt-f8": "workspace::ZoomOut"
        }}]), encoding="utf8")
        time.sleep(.4)
        directional = exit_tooltip("exit-focus-directional")
        delta = ImageChops.difference(directional, rebound).getbbox()
        assert delta and delta[2] - delta[0] > 10 * scale, delta
        palette_command("Exit Focus")
        columns(frame("palette-returned-to-editor"), 49)
        settings.setdefault("status_bar", {})["experimental.show"] = True
        config.write_text(json.dumps(settings), encoding="utf8")
        time.sleep(.4)
        width, height = frame("status-with-focus").size

        def focus_tooltip(name, bindings):
            hit(hwnd, 200 * scale, 120 * scale)
            keymap.write_text(json.dumps([{"bindings": bindings}]), encoding="utf8")
            time.sleep(.4)
            hit(hwnd, width - 124 * scale, height - 15 * scale)
            time.sleep(.85)
            return frame(name).crop((round(width / 2), height - round(95 * scale),
                                     width, height - round(28 * scale)))

        default = focus_tooltip("enter-focus-default", {})
        directional = focus_tooltip("enter-focus-directional", {"ctrl-alt-f9": "workspace::ZoomIn"})
        delta = ImageChops.difference(default, directional).getbbox()
        assert delta and delta[2] - delta[0] > 10 * scale, delta
        print("PASS: Focus and Exit Focus palette actions, default, rebound and directional shortcut hints.")


if __name__ == "__main__":
    run(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
