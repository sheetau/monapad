"""Verify that comparisons keep their source tab and use normal session recovery."""
from contextlib import closing
import ctypes
import json
from pathlib import Path
import sys
import sqlite3
import tempfile
import time

from PIL import Image
import win32con as key
import win32gui

from editor import ctrl, dialog_button, press, type_text, wait_for_editor
from recovery import checkpoint
from shell import capture, click, hit, image_pixels
from startup import wait, windows
from windows_job import DesktopJob, wait_for_exit


DIFF_BORDER_Y = 35 + 44  # Tab strip and comparison toolbar.


def glyph_color(image, x, y, scale):
    box = tuple(round(v * scale) for v in (x - 7, y - 7, x + 8, y + 8))
    return max(image_pixels(image.crop(box).convert("RGB")), key=sum)


def assert_warning(image, x, y, scale):
    r, g, b = glyph_color(image, x, y, scale)
    assert r > 200 and g > 165 and b < 85, (r, g, b)


def run(exe, frames):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "language").write_text("en-US", encoding="utf8")
        doc = root / "working.txt"
        before = "# Title\nline removed before markers\n-# commentary\nordinary paragraph\n> quotation\nlast"
        after = "# Title\n-# commentary\nordinary paragraph\n> quotation\nlast"
        doc.write_text(before, encoding="utf8", newline="\n")
        with DesktopJob(windows=2, timeout=45) as job:
            handle, pid = job.start(exe, [doc], profile)
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            wait_for_editor(hwnd, root)
            ctrl(hwnd, key.VK_HOME)
            press(hwnd, key.VK_DOWN)
            press(hwnd, key.VK_HOME)
            press(hwnd, key.VK_DOWN, key.VK_SHIFT, key.VK_LSHIFT)
            press(hwnd, key.VK_DELETE)
            ctrl(hwnd, key.VK_HOME)
            ctrl(hwnd, "D", key.VK_MENU, key.VK_LMENU)
            time.sleep(.65)
            evidence = frames or root
            scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
            def shows_diff():
                capture(hwnd, evidence, "diff-toolbar")
                with Image.open(evidence / "diff-toolbar.png") as image:
                    # The diff toolbar's bottom border spans the text viewport.
                    return image.getpixel((image.width // 3, round(DIFF_BORDER_Y * scale))) == (36, 36, 41)

            wait(shows_diff)
            capture(hwnd, evidence, "single-tab-file-diff")
            with Image.open(evidence / "single-tab-file-diff.png") as image:
                # Compare the outside ink edges of the two toolbar groups. The
                # button hitboxes have the same inset; the glyph contours vary by a pixel.
                strip = image.crop((0, round(47*scale), image.width, round(65*scale))).convert("L")
                ink_bounds = strip.point(lambda lum: 255 if lum > 90 else 0).getbbox()
                assert ink_bounds and abs(ink_bounds[0] - (image.width-ink_bounds[2])) <= 3*scale, ink_bounds
                # Both sides share display rows across a deletion. The comment must be muted
                # and the following ordinary paragraph must retain its normal foreground.
                for origin in (0, image.width // 2):
                    def brightest(x1, y1, x2, y2):
                        box = (origin+round(x1*scale), round(y1*scale),
                               origin+round(x2*scale), round(y2*scale))
                        return image.crop(box).convert("L").getextrema()[1]
                    assert 65 < brightest(51, 143, 130, 165) < 110
                    assert brightest(51, 167, 150, 189) > 135
            # The leading diff button exits. An ordinary dirty tab has no diff button.
            click(hwnd, 43, 17, scale)
            wait(lambda: not shows_diff())
            click(hwnd, 43, 17, scale)
            assert not shows_diff()
            ctrl(hwnd, "D", key.VK_MENU, key.VK_LMENU)
            wait(shows_diff)
            # Closing the last window from the diff must checkpoint the underlying
            # editor even if the latest background backup has not completed yet.
            win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
            assert wait_for_exit(handle) == 0
        assert doc.read_text(encoding="utf8") == before
        assert checkpoint(profile, doc.name, before, "ordinary paragraph")
        with DesktopJob(windows=2, timeout=45) as job:
            _, pid = job.start(exe, [], profile)
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            wait_for_editor(hwnd, root)
            ctrl(hwnd, "S")
            wait(lambda: doc.read_text(encoding="utf8") == after)
            # A second disk edit must not be overwritten by canceling Reload.
            ctrl(hwnd, key.VK_END)
            type_text(hwnd, " local")
            doc.write_text("new disk revision", encoding="utf8")
            time.sleep(.5)
            # The warning icon remains reachable when the status bar is hidden.
            click(hwnd, 43, 17, scale)
            capture(hwnd, evidence, "tab-warning-menu")
            capture(hwnd, evidence, "selected-tab-warning")
            with Image.open(evidence / "selected-tab-warning.png") as image:
                assert_warning(image, 43, 17, scale)
            click(hwnd, 85, 44, scale)
            wait(shows_diff)
            capture(hwnd, frames, "external-change-actions")
            client_width = win32gui.GetClientRect(hwnd)[2] / scale

            def click_reload():
                click(hwnd, client_width - 48, 56, scale)

            click_reload()
            wait(lambda: dialog_button(pid, "Cancel"))
            win32gui.PostMessage(dialog_button(pid, "Cancel"), key.BM_CLICK, 0, 0)
            wait(lambda: not dialog_button(pid, "Cancel"))
            assert doc.read_bytes() == b"new disk revision"
            click_reload()
            wait(lambda: dialog_button(pid, "Reload from disk"))
            win32gui.PostMessage(dialog_button(pid, "Reload from disk"), key.BM_CLICK, 0, 0)
            wait(lambda: not dialog_button(pid, "Reload from disk"))
            time.sleep(.3)
            ctrl(hwnd, "D", key.VK_MENU, key.VK_LMENU)
            ctrl(hwnd, key.VK_END)
            type_text(hwnd, "!")
            ctrl(hwnd, "S")
            wait(lambda: doc.read_bytes() == b"new disk revision!")
        print("PASS: closing the last window in diff mode retains the working copy and saved baseline; reload supports Cancel and replaces only the working copy.")


def external_convergence(exe):
    import os
    from shell import client_frame
    from windows_job import TemporaryProfileDirectory

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2, timeout=50) as job:
        root = Path(tmp)
        doc = root / "revision.txt"
        bom = b"\xef\xbb\xbf"
        base = bom + b"head\r\nbase"
        working = base + b"-local"
        doc.write_bytes(base)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "language").write_text("en-US", encoding="utf8")
        (config / "settings.json").write_text(json.dumps({
            "theme": "Monapad Dark", "status_bar": {"experimental.show": True},
            "ensure_final_newline_on_save": False,
        }), encoding="utf8")
        handle, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        hit(hwnd, round(500 * scale), round(200 * scale))

        tab_box = tuple(round(v * scale) for v in (30, 8, 248, 26))
        def tab():
            return client_frame(hwnd).crop(tab_box)

        def warned():
            r, g, b = glyph_color(client_frame(hwnd), 43, 17, scale)
            return r > 200 and g > 165 and b < 85

        time.sleep(.25)
        clean = tab().tobytes()
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "-local")
        wait(lambda: tab().tobytes() != clean)
        dirty = tab().tobytes()
        assert not warned()
        doc.write_bytes(bom + b"head\r\nthird")
        wait(warned)
        status_y = win32gui.GetClientRect(hwnd)[3] / scale - 15
        assert_warning(client_frame(hwnd), 163, status_y, scale)
        # Undo can return to the old baseline while disk still holds a third version.
        ctrl(hwnd, "Z")
        time.sleep(.35)
        assert warned()
        ctrl(hwnd, "Z", key.VK_SHIFT, key.VK_LSHIFT)
        doc.write_bytes(base)
        wait(lambda: tab().tobytes() == dirty)
        assert doc.read_bytes() == base

        doc.write_bytes(working.replace(b"\r\n", b"\n"))
        wait(warned)
        for mismatched in (working[len(bom):], working + b"\r\n", working + b" "):
            doc.write_bytes(mismatched)
            time.sleep(.35)
            assert warned() and doc.read_bytes() == mismatched
        doc.write_bytes(working)
        stamp = doc.stat().st_mtime_ns
        wait(lambda: tab().tobytes() == clean)
        assert doc.stat().st_mtime_ns == stamp

        # Undo/redo must still refer to the original editing transaction.
        ctrl(hwnd, "Z")
        wait(lambda: tab().tobytes() == dirty)
        ctrl(hwnd, "Z", key.VK_SHIFT, key.VK_LSHIFT)
        wait(lambda: tab().tobytes() == clean)
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "-new")
        doc.write_bytes(working + b"-new!")
        wait(warned)
        type_text(hwnd, "!")
        wait(lambda: tab().tobytes() == clean)

        type_text(hwnd, "1")
        # An atomic replacement can carry an earlier timestamp than our baseline.
        replacement = root / "replacement.txt"
        replacement.write_bytes(working + b"-new!2")
        old = doc.stat().st_mtime_ns - 10_000_000_000
        os.utime(replacement, ns=(old, old))
        def replace_file():
            try:
                os.replace(replacement, doc)
                return True
            except PermissionError as error:
                if error.winerror not in (5, 32):
                    raise
                return False
        wait(replace_file)
        wait(warned)
        ctrl(hwnd, "S")
        wait(lambda: dialog_button(pid, "Overwrite"))
        win32gui.PostMessage(dialog_button(pid, "Cancel"), key.BM_CLICK, 0, 0)
        wait(lambda: not dialog_button(pid, "Cancel"))
        assert doc.read_bytes() == working + b"-new!2"
        doc.unlink()
        time.sleep(.3)
        assert warned() and not doc.exists()
        doc.write_bytes(working + b"-new!1")
        wait(lambda: tab().tobytes() == clean)
        moved = root / "moved.txt"
        doc.rename(moved)
        wait(warned)
        assert moved.read_bytes() == working + b"-new!1"
        doc.write_bytes(b"recreated")
        wait(lambda: tab().tobytes() == clean)
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "!")
        ctrl(hwnd, "S")
        wait(lambda: doc.read_bytes() == b"recreated!")
        wait(lambda: tab().tobytes() == clean)
        type_text(hwnd, "?")
        wait(lambda: tab().tobytes() == dirty)

        def sample_without_warning():
            frame = client_frame(hwnd)
            r, g, b = glyph_color(frame, 163, status_y, scale)
            assert not (r > 200 and g > 165 and b < 85), "status warning flashed"
            return frame.crop(tab_box).tobytes()

        # Sample throughout both transitions, including the dirty dot at the end of the tab.
        doc.write_bytes(b"recreated!")
        until = time.monotonic() + .65
        while time.monotonic() < until:
            assert sample_without_warning() == dirty, "warning flashed when disk matched the saved revision"
            time.sleep(.008)
        doc.write_bytes(b"recreated!?")
        until = time.monotonic() + 6
        while True:
            frame = sample_without_warning()
            assert frame in (dirty, clean), "warning flashed when disk matched the working copy"
            if frame == clean:
                break
            assert time.monotonic() < until, "working copy did not become clean"
            time.sleep(.008)
        win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
        assert wait_for_exit(handle) == 0
        assert moved.read_bytes() == working + b"-new!1"
        print("PASS: disk and editor convergence clear both indicators without a write; Undo, BOM, EOL, older replacements and deletion stay distinct.")


def deleted_document(exe):
    from shell import client_frame
    from windows_job import TemporaryProfileDirectory

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2, timeout=45) as job:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "language").write_text("en-US", encoding="utf8")
        (config / "settings.json").write_text(json.dumps({
            "theme": "Monapad Dark", "ensure_final_newline_on_save": False,
        }), encoding="utf8")
        doc = root / "missing.txt"
        base = b"\xef\xbb\xbfone\r\ntwo"
        doc.write_bytes(base)
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96

        def missing():
            # The filename itself is amber only while the file is absent.
            box = tuple(round(v * scale) for v in (58, 9, 130, 25))
            return sum(1 for r, g, b in image_pixels(client_frame(hwnd).crop(box))
                       if r > 180 and g > 135 and b < 100) > 5

        doc.unlink()
        wait(missing)
        ctrl(hwnd, "S")
        wait(lambda: doc.exists() and doc.read_bytes() == base and not missing())
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, "-edited")
        moved = root / "elsewhere.txt"
        doc.rename(moved)
        wait(missing)
        click(hwnd, 43, 17, scale)
        click(hwnd, 85, 44, scale)
        wait(lambda: doc.exists() and doc.read_bytes() == base + b"-edited" and not missing())
        assert moved.read_bytes() == base
        ctrl(hwnd, "A")
        press(hwnd, key.VK_DELETE)
        doc.unlink()
        wait(missing)
        doc.write_bytes(base + b"-external")
        wait(lambda: not missing())
        ctrl(hwnd, "S")
        wait(lambda: dialog_button(pid, "Overwrite"))
        win32gui.PostMessage(dialog_button(pid, "Cancel"), key.BM_CLICK, 0, 0)
        wait(lambda: not dialog_button(pid, "Cancel"))
        assert doc.read_bytes() == base + b"-external"
        doc.write_bytes(base + b"-edited")
        time.sleep(.5)
        type_text(hwnd, "replacement")
        ctrl(hwnd, "S")
        wait(lambda: doc.read_bytes() == b"\xef\xbb\xbfreplacement")
        print("PASS: deleted originals and renamed dirty files recreate at the original path. "
              "Empty edits survive deletion, conflict cancellation and restoration of the saved version.")


def comparison_menus(exe, frames):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=2) as job:
        root = Path(tmp)
        evidence = frames or root
        config = root / "profile/config"
        config.mkdir(parents=True)
        (config / "language").write_text("en-US", encoding="utf8")
        (config / "settings.json").write_text(json.dumps({
            "theme": "Monapad Dark", "status_bar": {"experimental.show": True}
        }), encoding="utf8")
        first, second = root / "first.md", root / "second.md"
        first.write_bytes(b"first on disk")
        second.write_bytes(b"second on disk")
        _, pid = job.start(exe, [first, second], config.parent)
        wait(lambda: windows(pid) and second.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        height = win32gui.GetClientRect(hwnd)[3] / scale

        def frame(name):
            capture(hwnd, evidence, name)
            with Image.open(evidence / (name + ".png")) as image:
                return image.convert("RGB")

        def comparing():
            image = frame("status-toggle")
            return image.getpixel((image.width // 3, round(DIFF_BORDER_Y * scale))) == (36, 36, 41)

        ctrl(hwnd, "1")
        ctrl(hwnd, key.VK_END)
        type_text(hwnd, " local")
        first.write_bytes(b"externally changed")
        ctrl(hwnd, "2")
        time.sleep(.4)
        # Opening the warning on an inactive tab selects the actual document.
        click(hwnd, 43, 17, scale)
        wait(lambda: first.name in win32gui.GetWindowText(hwnd))
        click(hwnd, 85, 44, scale)
        wait(comparing)
        status_y = height - 15
        image = frame("status-comparison-warning")
        assert_warning(image, 43, 17, scale)
        assert_warning(image, 163, status_y, scale)
        hit(hwnd, round(138 * scale), round(status_y * scale))
        for surface in (image, frame("status-comparison-hover")):
            r, g, b = glyph_color(surface, 138, status_y, scale)
            assert b > g + 25 and g > r + 25, (r, g, b)
        # The status bar keeps an active Diff toggle immediately before the warning.
        click(hwnd, 163, height - 15, scale)
        assert_warning(frame("status-warning-menu"), 163, status_y, scale)
        press(hwnd, key.VK_RETURN)
        wait(lambda: not comparing())
        hit(hwnd, round(138 * scale), round(status_y * scale))
        r, g, b = glyph_color(frame("status-comparison-off-hover"), 138, status_y, scale)
        assert min(r, g, b) > 140 and max(r, g, b) - min(r, g, b) < 18, (r, g, b)
        ctrl(hwnd, "2")
        point = (round(17 * scale) << 16) | round(100 * scale)
        def context_menu():
            win32gui.SendMessage(hwnd, key.WM_RBUTTONDOWN, key.MK_RBUTTON, point)
            win32gui.SendMessage(hwnd, key.WM_RBUTTONUP, 0, point)
            time.sleep(.2)
            assert second.name in win32gui.GetWindowText(hwnd)

        context_menu()
        frame("file-tab-context")
        press(hwnd, key.VK_ESCAPE)
        assert second.name in win32gui.GetWindowText(hwnd)
        context_menu()
        click(hwnd, 160, 254, scale)  # Merge the inactive first tab.
        wait(lambda: checkpoint(config.parent, first.name, "externally changed", "first on disk local"))
        assert second.name in win32gui.GetWindowText(hwnd)
        assert first.read_bytes() == b"externally changed"
        context_menu()
        click(hwnd, 160, 231, scale)  # Viewing the result opens the clicked document.
        wait(comparing)
        assert first.name in win32gui.GetWindowText(hwnd)
        ctrl(hwnd, "D", key.VK_MENU, key.VK_LMENU)
        wait(lambda: not comparing())
        ctrl(hwnd, "S")
        wait(lambda: first.read_bytes().splitlines() == [b"first on disk local", b"externally changed"])
        assert second.read_bytes() == b"second on disk"
        print("PASS: inactive-tab and status warning menus target the right document, and the tab context menu toggles comparison.")


def compressed_tab(exe, frames):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1) as job:
        root = Path(tmp)
        docs = [root / f"document-{i}.md" for i in range(12)]
        for doc in docs:
            doc.write_bytes(b"saved")
        _, pid = job.start(exe, docs, root / "profile")
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        ctrl(hwnd, "1")
        wait(lambda: docs[0].name in win32gui.GetWindowText(hwnd))
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        evidence = frames or root

        def resize(width):
            win32gui.ShowWindow(hwnd, key.SW_RESTORE)
            win32gui.SetWindowPos(hwnd, None, 30, 80, round(width * scale), round(480 * scale),
                                  key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            time.sleep(.4)

        def frame(name):
            capture(hwnd, evidence, name)
            with Image.open(evidence / (name + ".png")) as image:
                return image.convert("RGB")

        def ink(image, left, right):
            return image.crop(tuple(round(v * scale) for v in (left, 11, right, 24))).convert("L")

        resize(710)
        normal = frame("narrow-file-tab")
        ctrl(hwnd, "D", key.VK_MENU, key.VK_LMENU)
        time.sleep(.4)
        narrow = frame("narrow-diff-tab")
        # At this width the leading icon is clipped and faded. The close glyph
        # must occupy precisely the same pixels as in the ordinary tab.
        end = next(x for x in range(41, 130) if normal.getpixel((round(x * scale), round(17 * scale))) == (26, 26, 30))
        assert ink(narrow, end - 18, end - 5).tobytes() == ink(normal, end - 18, end - 5).tobytes()
        assert ink(normal, end - 18, end - 5).getextrema()[1] > 90
        resize(830)
        fading = frame("gradient-diff-tab")
        resize(1200)
        wide = frame("wide-diff-tab")
        # Two columns from the same horizontal stroke, before and inside the fade.
        # Uniform icon opacity followed by a hard clip would yield equal intensities.
        def peak(image, x):
            return ink(image, x, x + 1).getextrema()[1]
        assert abs(peak(wide, 40) - peak(wide, 45)) < 4
        assert peak(fading, 40) > peak(fading, 45) + 6, (peak(fading, 40), peak(fading, 45))
        assert ink(narrow, 34, end - 21).getextrema()[1] < ink(wide, 34, 53).getextrema()[1]
        print("PASS: narrowing a comparison tab fades the leading glyph and preserves the ordinary close button position.")


def disabled_restore(exe):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=2) as job:
        root = Path(tmp)
        config = root / "profile/config"
        config.mkdir(parents=True)
        (config / "settings.json").write_text('{"restore_on_startup":"empty_tab"}', encoding="utf8")
        doc = root / "check.txt"
        doc.write_bytes(b"saved document")
        _, pid = job.start(exe, [doc], config.parent)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        type_text(hwnd, "dirty")
        win32gui.PostMessage(hwnd, key.WM_CLOSE, 0, 0)
        wait(lambda: dialog_button(pid, "Cancel"))
        win32gui.PostMessage(dialog_button(pid, "Cancel"), key.BM_CLICK, 0, 0)
        wait(lambda: not dialog_button(pid, "Cancel"))
        assert doc.read_bytes() == b"saved document" and windows(pid) == [hwnd]
        print("PASS: disabling restoration prompts for unsaved changes and Cancel preserves the window.")


def last_workspace(exe):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        settings = {
            "restore_on_startup": "last_workspace",
            "session": {"restore_unsaved_buffers": True},
            "ensure_final_newline_on_save": False,
        }
        (config / "settings.json").write_text(json.dumps(settings), encoding="utf8")
        doc = root / "two-windows.txt"
        doc.write_bytes(b"on disk")
        with DesktopJob(windows=3) as job:
            handle, pid = job.start(exe, [doc], profile)
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            first = windows(pid)[0]
            wait_for_editor(first, root)
            ctrl(first, key.VK_END)
            type_text(first, " edited")
            ctrl(first, "N")
            wait(lambda: len(windows(pid)) == 2)
            second = next(hwnd for hwnd in windows(pid) if hwnd != first)
            win32gui.PostMessage(first, key.WM_CLOSE, 0, 0)
            wait(lambda: dialog_button(pid, "Cancel"))
            win32gui.PostMessage(dialog_button(pid, "Cancel"), key.BM_CLICK, 0, 0)
            wait(lambda: not dialog_button(pid, "Cancel"))
            win32gui.PostMessage(second, key.WM_CLOSE, 0, 0)
            wait(lambda: windows(pid) == [first])
            win32gui.PostMessage(first, key.WM_CLOSE, 0, 0)
            assert wait_for_exit(handle) == 0
        assert doc.read_bytes() == b"on disk"
        with DesktopJob(windows=1) as job:
            _, pid = job.start(exe, [], profile)
            wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            wait_for_editor(hwnd, root)
            ctrl(hwnd, "S")
            wait(lambda: doc.read_bytes() == b"on disk edited")
        print("PASS: an earlier window asks before closing; the last workspace restores unsaved text after a normal exit.")


def last_front_window(exe):
    from windows_job import TemporaryProfileDirectory

    with TemporaryProfileDirectory() as tmp:
        root = Path(tmp)
        profile = root / "profile"
        config = profile / "config"
        config.mkdir(parents=True)
        (config / "settings.json").write_text(json.dumps({
            "restore_on_startup": "last_workspace",
            "session": {"restore_unsaved_buffers": True},
        }), encoding="utf8")
        docs = [root / "front.txt", root / "other.txt"]
        for doc in docs:
            doc.write_bytes(b"saved")
        library = profile / "Library"
        library.mkdir()
        (library / "open-once.json").write_text(json.dumps([[str(d)] for d in docs]), encoding="utf8")
        with DesktopJob(windows=2) as job:
            _, pid = job.start(exe, [], profile)
            wait(lambda: len(windows(pid)) == 2 and all(
                any(doc.name in win32gui.GetWindowText(h) for h in windows(pid)) for doc in docs))
            first = next(h for h in windows(pid) if docs[0].name in win32gui.GetWindowText(h))
            win32gui.SetWindowPos(first, key.HWND_TOP, 0, 0, 0, 0,
                                  key.SWP_NOMOVE | key.SWP_NOSIZE | key.SWP_NOACTIVATE)
            def front_recorded():
                with closing(sqlite3.connect(next(profile.rglob("db.sqlite")))) as db:
                    order = db.execute("SELECT value FROM kv_store WHERE key='session_window_stack'").fetchone()
                    row = db.execute("""SELECT w.window_id FROM workspaces w JOIN editors e USING(workspace_id)
                                        WHERE e.buffer_path = ?""", (str(docs[0]),)).fetchone()
                    return order and row and len(json.loads(order[0])) == 2 and json.loads(order[0])[0] == row[0]
            wait(front_recorded)
        with DesktopJob(windows=1) as job:
            handle, pid = job.start(exe, [], profile)
            wait(lambda: windows(pid) and docs[0].name in win32gui.GetWindowText(windows(pid)[0]))
            win32gui.PostMessage(windows(pid)[0], key.WM_CLOSE, 0, 0)
            assert wait_for_exit(handle) == 0
        print("PASS: last-window mode restores the frontmost of two windows after interruption.")



def independent_windows(exe):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        profile = root / "profile"
        library = profile / "Library"
        (library / "Notes").mkdir(parents=True)
        docs = [root / "first.txt", root / "second.txt"]
        for doc in docs:
            doc.write_text(doc.stem, encoding="utf8")
        (library / "open-once.json").write_text(
            json.dumps([[str(doc)] for doc in docs]), encoding="utf8"
        )

        def find_window(pid, doc):
            return next((hwnd for hwnd in windows(pid) if doc.name in win32gui.GetWindowText(hwnd)), None)

        with DesktopJob(windows=2) as job:
            _, pid = job.start(exe, [], profile)
            wait(lambda: all(find_window(pid, doc) for doc in docs))
            for doc in docs:
                hwnd = find_window(pid, doc)
                wait_for_editor(hwnd, root)
                ctrl(hwnd, key.VK_END)
                type_text(hwnd, " unsaved")
            # Wait for both background writes: buffer contents and the window's tab list.
            def windows_checkpointed():
                with closing(sqlite3.connect(next(profile.rglob("db.sqlite")))) as db:
                    rows = db.execute("""
                        SELECT w.window_id, e.buffer_path, e.contents
                        FROM editors e JOIN items i USING (workspace_id, item_id)
                        JOIN workspaces w USING (workspace_id)
                        WHERE w.session_id IS NOT NULL AND i.active
                    """).fetchall()
                return (len({window_id for window_id, _, _ in rows}) == 2
                        and {(path, text) for _, path, text in rows}
                        == {(str(doc), doc.stem + " unsaved") for doc in docs})

            wait(windows_checkpointed)

        with DesktopJob(windows=2) as job:
            _, pid = job.start(exe, [], profile)
            wait(lambda: all(find_window(pid, doc) for doc in docs))
            for doc in docs:
                assert doc.read_text(encoding="utf8") == doc.stem
                hwnd = find_window(pid, doc)
                wait_for_editor(hwnd, root)
                ctrl(hwnd, "S")
                wait(lambda: doc.read_text(encoding="utf8") == doc.stem + " unsaved")
        print("PASS: two windows sharing Notes recover their own files and independent unsaved edits.")


if __name__ == "__main__":
    deleted_document(Path(sys.argv[1]))
    external_convergence(Path(sys.argv[1]))
    run(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    comparison_menus(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    compressed_tab(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    disabled_restore(Path(sys.argv[1]))
    last_workspace(Path(sys.argv[1]))
    last_front_window(Path(sys.argv[1]))
    independent_windows(Path(sys.argv[1]))
