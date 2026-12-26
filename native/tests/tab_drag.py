"""Exercise title-bar, sidebar and cross-window tab drags with addressed Win32 messages."""
import json
from pathlib import Path
import sys
import time

import win32con as key
import win32gui

from editor import ctrl, press, type_text, wait_for_editor
from startup import wait, windows
from windows_job import DesktopJob, TemporaryProfileDirectory


def mouse(hwnd, message, point, state=0):
    x, y = point
    win32gui.SendMessage(hwnd, message, state, ((y & 0xffff) << 16) | (x & 0xffff))


def drag(hwnd, start, end, cancel=False, held=None):
    from shell import hit
    assert hit(hwnd, *start, move_first=False) == key.HTCLIENT, start
    mouse(hwnd, key.WM_MOUSEMOVE, start)
    time.sleep(0.08)
    mouse(hwnd, key.WM_LBUTTONDOWN, start, key.MK_LBUTTON)
    for i in range(1, 17):
        pos = tuple(round(a + (b - a) * i / 16) for a, b in zip(start, end))
        mouse(hwnd, key.WM_MOUSEMOVE, pos, key.MK_LBUTTON)
        time.sleep(0.035)
    if held:
        held()
    if cancel:
        press(hwnd, key.VK_ESCAPE)
    mouse(hwnd, key.WM_LBUTTONUP, end)
    time.sleep(0.22)


def place(hwnd, left, top):
    win32gui.ShowWindow(hwnd, key.SW_RESTORE)
    win32gui.SetWindowPos(hwnd, None, left, top, 720, 450, key.SWP_NOZORDER | key.SWP_NOACTIVATE)
    time.sleep(0.25)


def visible_ghosts():
    ghosts = []
    def collect(hwnd, _):
        if win32gui.IsWindowVisible(hwnd) and win32gui.GetClassName(hwnd) == "Monapad.TabDragFeedback":
            ghosts.append(hwnd)
    win32gui.EnumWindows(collect, None)
    return ghosts


def check_tab_ghost(source_frame, start, pointer, hwnd):
    from PIL import ImageChops
    from shell import client_frame

    left, top, _, _ = win32gui.GetWindowRect(hwnd)
    # Project the popup back onto the source using the original pointer grip.
    x = start[0] + left - pointer[0]
    y = start[1] + top - pointer[1]
    ghost = client_frame(hwnd)
    box = (x, y, x + ghost.width, y + ghost.height)
    expected = source_frame.crop(box)
    selected = (36, 36, 41)
    # The popup must cover the whole tab face, including both rounded ends.
    mid = y + ghost.height // 2
    assert source_frame.getpixel((x, mid)) == source_frame.getpixel((box[2] - 1, mid)) == selected, box
    assert source_frame.getpixel((x - 1, mid)) != selected and source_frame.getpixel((box[2], mid)) != selected, box
    # The layered surface stores premultiplied pixels at Windows drag-image opacity. The
    # central band contains the original text, icons and background.
    radius = round(5 * ghost.height / 24)
    band = (radius, 0, ghost.width - radius, ghost.height)
    dimmed = expected.point(lambda channel: (channel * 191 + 127) // 255)
    assert ImageChops.difference(dimmed.crop(band), ghost.crop(band)).getbbox() is None, box
    # PrintWindow flattens onto black. The native mask test checks alpha separately.
    for corner in [(0, 0), (0, ghost.height - 1), (ghost.width - 1, 0), (ghost.width - 1, ghost.height - 1)]:
        assert ghost.getpixel(corner) == (0, 0, 0), corner


def drag_cursor(hwnd):
    import win32api
    import win32process
    # Read the cursor from the application input queue on this private desktop.
    caller = win32api.GetCurrentThreadId()
    owner = win32process.GetWindowThreadProcessId(hwnd)[0]
    win32process.AttachThreadInput(caller, owner, True)
    try:
        return win32gui.GetCursor()
    finally:
        win32process.AttachThreadInput(caller, owner, False)


def cursor_resource(hwnd):
    import ctypes
    from ctypes import wintypes

    class IconInfo(ctypes.Structure):
        _fields_ = [("size", wintypes.DWORD), ("icon", wintypes.BOOL),
                    ("x", wintypes.DWORD), ("y", wintypes.DWORD),
                    ("mask", wintypes.HBITMAP), ("color", wintypes.HBITMAP),
                    ("resource", wintypes.WORD), ("module", wintypes.WCHAR * 260),
                    ("name", wintypes.WCHAR * 260)]

    handle = drag_cursor(hwnd)
    if not handle:
        return None  # GPUI can hide the pointer after keyboard input.
    info = IconInfo()
    info.size = ctypes.sizeof(info)
    assert ctypes.windll.user32.GetIconInfoExW(wintypes.HANDLE(handle), ctypes.byref(info))
    try:
        return Path(info.module).name.lower(), info.resource
    finally:
        for bitmap in (info.mask, info.color):
            if bitmap:
                win32gui.DeleteObject(bitmap)


def check_drop_cursor(hwnd, destination=None, *, new_window=False):
    expected = ("ole32.dll", 3 if new_window else 2)
    actual = cursor_resource(hwnd)
    assert actual == expected, ("captured source", actual)
    # Query the window under the pointer while the source retains mouse capture.
    hwnd = destination or hwnd
    win32gui.SendMessage(hwnd, key.WM_SETCURSOR, hwnd, key.HTCLIENT | (key.WM_MOUSEMOVE << 16))
    actual = cursor_resource(hwnd)
    assert actual == expected, ("WM_SETCURSOR", actual)


def check_tab(hwnd, index, name):
    ctrl(hwnd, str(index))
    try:
        wait(lambda: name in win32gui.GetWindowText(hwnd))
    except AssertionError as error:
        raise AssertionError(f"Tab {index}: expected {name!r}, saw {win32gui.GetWindowText(hwnd)!r}") from error


def run(exe, screenshots=None):
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=3, timeout=55) as job:
        root = Path(tmp)
        docs = [root / name for name in ("Alpha.txt", "Beta.txt", "Gamma.txt")]
        for doc in docs:
            doc.write_bytes(doc.stem.encode())
        profile = root / "profile"
        _, pid = job.start(exe, docs, profile)
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        first = windows(pid)[0]
        place(first, 30, 80)
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f5": "pane::TogglePinTab", "f6": "monapad::ShowNotes"}}]), encoding="utf8")
        time.sleep(0.5)
        win32gui.SetWindowPos(first, None, 30, 80, 440, 450, key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        time.sleep(0.2)
        mouse(first, key.WM_MOUSEMOVE, (120, 16))
        mouse(first, key.WM_LBUTTONDOWN, (120, 16), key.MK_LBUTTON)
        wait(lambda: "Beta.txt" in win32gui.GetWindowText(first))
        mouse(first, key.WM_LBUTTONUP, (120, 16))
        place(first, 30, 80)
        check_tab(first, 1, "Alpha.txt")
        mouse(first, key.WM_LBUTTONDOWN, (75, 16), key.MK_LBUTTON)
        mouse(first, key.WM_LBUTTONUP, (75, 16))
        for point in [(420, 16), (680, 16), (805, 85)]:
            mouse(first, key.WM_MOUSEMOVE, point)
        check_tab(first, 1, "Alpha.txt")
        assert windows(pid) == [first]
        from PIL import Image
        from shell import capture, click
        evidence = screenshots or root

        press(first, key.VK_F5)
        def over_pinned_slot():
            capture(first, evidence, "over-pinned")
            with Image.open(evidence / "over-pinned.png") as im:
                assert im.getpixel((60, 10)) == (36, 36, 41)
        drag(first, (221, 16), (49, 16), held=over_pinned_slot)
        check_tab(first, 1, "Alpha.txt")
        def pinned_at_end():
            capture(first, evidence, "pin-at-end")
            with Image.open(evidence / "pin-at-end.png") as im:
                assert im.getpixel((430, 10)) == (36, 36, 41)
        drag(first, (75, 16), (465, 16), cancel=True, held=pinned_at_end)
        from shell import client_frame, hit
        hit(first, 75, 16)
        original = client_frame(first)
        prohibited = win32gui.LoadCursor(0, key.IDC_NO)

        def forbidden_feedback():
            ghost, = visible_ghosts()
            capture(ghost, evidence, "pinned-forbidden")
            check_tab_ghost(original, (75, 16), win32gui.ClientToScreen(first, (805, 85)), ghost)
            assert drag_cursor(first) == prohibited

        drag(first, (75, 16), (805, 85), cancel=True, held=forbidden_feedback)
        assert drag_cursor(first) != prohibited
        assert windows(pid) == [first]
        # The pin takes the regular close control's place on the trailing edge.
        capture(first, evidence, "pinned-tab")
        with Image.open(evidence / "pinned-tab.png") as im:
            right = max(x for x in range(32, 210) if im.getpixel((x, 10)) == (36, 36, 41))
        click(first, right - 10, 17, 1)

        def check_held_tab():
            capture(first, evidence, "held-tab")
            with Image.open(evidence / "held-tab.png") as im:
                # The actual 159px tab face follows the 69px pointer displacement.
                assert im.getpixel((45, 9)) == (26, 26, 30)
                assert im.getpixel((240, 9)) == (36, 36, 41)
                for x in range(32, 512):
                    assert not all(im.getpixel((x, y)) == (182, 185, 191) for y in range(8, 27)), x

        drag(first, (75, 16), (144, 16), cancel=True, held=check_held_tab)
        drag(first, (75, 16), (415, 16), cancel=True)
        check_tab(first, 1, "Alpha.txt")
        print("PASS: compressed tabs select on mouse down, respect pins and restore order on Escape.", flush=True)
        drag(first, (75, 16), (415, 16))
        check_tab(first, 1, "Beta.txt")
        check_tab(first, 3, "Alpha.txt")
        print("PASS: horizontal drag reorders at the crossed midpoint.", flush=True)
        drag(first, (75, 16), (415, 16))
        check_tab(first, 3, "Beta.txt")
        check_tab(first, 2, "Alpha.txt")
        type_text(first, "Edited ")
        def capture_ghost(name="detach-ghost"):
            ghosts = visible_ghosts()
            assert len(ghosts) == 1, ghosts
            assert win32gui.GetWindowLong(ghosts[0], key.GWL_EXSTYLE) & key.WS_EX_NOACTIVATE
            capture(ghosts[0], evidence, name)
            return ghosts[0]

        hit(first, 220, 16)
        original = client_frame(first)

        def check_detach():
            ghost = capture_ghost()
            check_tab_ghost(original, (220, 16), win32gui.ClientToScreen(first, (805, 85)), ghost)
            check_drop_cursor(first, new_window=True)

        drag(first, (220, 16), (805, 85), held=check_detach)
        wait(lambda: len(windows(pid)) == 2)
        wait(lambda: not visible_ghosts())
        second = next(h for h in windows(pid) if h != first)
        wait(lambda: "Alpha.txt" in win32gui.GetWindowText(second))
        place(second, 780, 80)
        ctrl(second, "S")
        wait(lambda: docs[0].read_bytes() == b"Edited Alpha")
        press(second, key.VK_F6)
        # Opening Notes moves the detached tab. Wait for its native hit region
        # before positioning the overlapping windows for the return drag.
        from shell import hit
        wait(lambda: hit(second, 277, 16, move_first=False) == key.HTCLIENT)
        if screenshots:
            from shell import capture
            capture(first, screenshots, "source")
            capture(second, screenshots, "detached")
        # Drop onto a foreground window at a point also inside the captured source.
        place(second, 20, 80)
        win32gui.SetWindowPos(first, key.HWND_TOPMOST, 410, 153, 0, 0,
                              key.SWP_NOACTIVATE | key.SWP_NOSIZE)
        drop_point = win32gui.ClientToScreen(first, (49, 16))
        assert win32gui.WindowFromPoint(drop_point) == first
        assert win32gui.WindowFromPoint(win32gui.ClientToScreen(second, (277, 16))) == second
        target = win32gui.ScreenToClient(second, drop_point)
        sw, sh = win32gui.GetClientRect(second)[2:]
        assert 0 < target[0] < sw and 0 < target[1] < sh
        from shell import capture
        from PIL import Image, ImageChops
        evidence = screenshots or root
        capture(first, evidence, "before-insert")

        hit(second, 277, 16)
        original = client_frame(second)
        outside = (300, sh + 40)

        def check_last_tab():
            ghost = capture_ghost("last-tab-forbidden")
            check_tab_ghost(original, (277, 16), win32gui.ClientToScreen(second, outside), ghost)
            assert drag_cursor(second) == prohibited

        drag(second, (277, 16), outside, held=check_last_tab)
        assert set(windows(pid)) == {first, second} and not visible_ghosts()
        assert "Alpha.txt" in win32gui.GetWindowText(second)
        assert drag_cursor(second) != prohibited

        def check_indicator():
            check_drop_cursor(second, destination=first)
            # The last tab cannot detach here but it can move back over the other window.
            mouse(second, key.WM_MOUSEMOVE, outside, key.MK_LBUTTON)
            wait(lambda: drag_cursor(second) == prohibited)
            mouse(second, key.WM_MOUSEMOVE, target, key.MK_LBUTTON)
            wait(lambda: cursor_resource(second) == ("ole32.dll", 2))
            ghost = capture_ghost("transfer-ghost")
            check_tab_ghost(original, (277, 16), drop_point, ghost)
            capture(first, evidence, "insertion")
            with Image.open(evidence / "before-insert.png") as before, Image.open(evidence / "insertion.png") as during:
                # A narrow vertical line appears beside the first unpinned tab.
                delta = ImageChops.difference(before, during).crop((24, 5, 54, 30))
                box = delta.getbbox()
                assert box and box[3] - box[1] >= 14, box
                body = (80, 70, 300, 180)
                assert before.crop(body).tobytes() == during.crop(body).tobytes(), "External drop painted a split target"
        drag(second, (277, 16), target, held=check_indicator)
        try:
            wait(lambda: "Alpha.txt" in win32gui.GetWindowText(first))
        except AssertionError:
            print([(win32gui.GetWindowText(h),win32gui.GetWindowRect(h)) for h in windows(pid)], flush=True)
            if (profile / "crash.log").exists():
                print((profile / "crash.log").read_text(encoding="utf8"), flush=True)
            raise
        check_tab(first, 1, "Alpha.txt")
        ctrl(first, "Z")
        ctrl(first, "S")
        wait(lambda: docs[0].read_bytes() == b"Alpha")
        wait(lambda: windows(pid) == [first] and not visible_ghosts())
        win32gui.SendMessage(first, key.WM_SETCURSOR, first, key.HTCLIENT | (key.WM_MOUSEMOVE << 16))
        assert cursor_resource(first) != ("ole32.dll", 2)
        from preview import pane_count
        width, height = win32gui.GetClientRect(first)[2:]
        split_point = (width - 20, height // 2)
        original = client_frame(first)

        def split_feedback():
            check_drop_cursor(first)
            ghost = capture_ghost("split-insertion-ghost")
            check_tab_ghost(original, (58, 16), win32gui.ClientToScreen(first, split_point), ghost)
            capture(first, evidence, "split-before-release")
            with Image.open(evidence / "split-before-release.png") as im:
                # The lifted active face has already left the source strip.
                assert im.getpixel((56, 10)) != (36, 36, 41)

        drag(first, (58, 16), split_point, held=split_feedback)
        wait(lambda: pane_count(profile, "Editor") == 2)
        time.sleep(0.25)
        capture(first, evidence, "split-drag-start")
        # The right pane has Alpha, the left has Beta and Gamma. Insert Gamma before Alpha.
        drag(first, (65, 16), (width // 2 + 10, 16))
        check_tab(first, 1, "Gamma.txt")
        check_tab(first, 2, "Alpha.txt")
        assert pane_count(profile, "Editor") == 2
        capture(first, evidence, "split-drag-end")
        assert windows(pid) == [first]
        print("PASS: dropping on the editor edge splits the pane inside the source window.")
        print("PASS: one tear-off, exact drop into an existing window, buffer and Undo preserved.")


def external_split(exe):
    """A captured drag paints the receiving pane and transfers the live editor."""
    from preview import pane_count
    from shell import click, client_frame

    # Two editor windows and the single drag feedback popup.
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=3, timeout=40) as job:
        root = Path(tmp)
        profile = root / "profile"
        moved, stayed = root / "moved.txt", root / "stayed.txt"
        moved.write_bytes(b"moved")
        stayed.write_bytes(b"stayed")
        _, pid = job.start(exe, [moved, stayed], profile)
        wait(lambda: windows(pid) and stayed.name in win32gui.GetWindowText(windows(pid)[0]))
        dest = windows(pid)[0]
        place(dest, 30, 80)
        wait_for_editor(dest, root)
        check_tab(dest, 1, moved.name)
        type_text(dest, "Edit ")
        drag(dest, (75, 16), (805, 85))
        wait(lambda: len(windows(pid)) == 2)
        source = next(h for h in windows(pid) if h != dest)
        place(source, 780, 80)
        wait(lambda: moved.name in win32gui.GetWindowText(source))
        width, height = win32gui.GetClientRect(dest)[2:]
        samples = [(width * x // 4, height * y // 4) for y in (1, 3) for x in (1, 3)]
        before = client_frame(dest)

        def highlight():
            frame = client_frame(dest)
            return [n for n, p in enumerate(samples) if frame.getpixel(p) != before.getpixel(p)]

        def over(point, quadrants, cancel=True, via=()):
            target = win32gui.ScreenToClient(source, win32gui.ClientToScreen(dest, point))

            def held():
                check_drop_cursor(source, destination=dest)
                for x, expected in via:
                    screen = win32gui.ClientToScreen(dest, (x, point[1]))
                    mouse(source, key.WM_MOUSEMOVE, win32gui.ScreenToClient(source, screen), key.MK_LBUTTON)
                    wait(lambda: highlight() == expected, seconds=2)
                mouse(source, key.WM_MOUSEMOVE, target, key.MK_LBUTTON)
                wait(lambda: highlight() == quadrants, seconds=2)

            drag(source, (75, 16), target, cancel=cancel, held=held)
            if cancel:
                wait(lambda: not highlight() and not visible_ghosts())
                assert set(windows(pid)) == {source, dest}

        over((20, height // 2), [0, 2])
        over((width // 2, 50), [0, 1])
        over((width // 2, height - 20), [2, 3])
        over((width - 20, height // 2), [1, 3])
        # Cross the central area without releasing. Both halves are well
        # outside the edge bands, where the native pane chooses a direction.
        over((width // 3, height // 2), [0, 2], cancel=False,
             via=[(2 * width // 3, [1, 3]), (width // 3, [0, 2]), (width // 2, [1, 3])])
        wait(lambda: windows(pid) == [dest] and not visible_ghosts())
        wait(lambda: pane_count(profile, "Editor") == 2)
        click(dest, 3 * width // 4, height // 2, 1)
        wait(lambda: stayed.name in win32gui.GetWindowText(dest))
        click(dest, width // 4, height // 2, 1)
        wait(lambda: moved.name in win32gui.GetWindowText(dest))
        assert moved.read_bytes() == b"moved"
        ctrl(dest, "S")
        wait(lambda: moved.read_bytes() == b"Edit moved")
        ctrl(dest, "Z")
        ctrl(dest, "S")
        wait(lambda: moved.read_bytes() == b"moved")
        assert stayed.read_bytes() == b"stayed"
        print("PASS: cross-window split previews, Escape, left split, source closure, Save and Undo.")


def control_edge(hwnd, left, right):
    from shell import hit
    # Closing and reordering can temporarily put draggable gaps inside the strip.
    # Find the rightmost control (+), then resolve its edge to a physical pixel.
    for x in range(right, left - 1, -8):
        if hit(hwnd, x, 17, move_first=False) == key.HTCLIENT:
            # The strip may advance a frame between the coarse and fine probes.
            for edge in range(x + 1, right + 1):
                if hit(hwnd, edge, 17, move_first=False) == key.HTCAPTION:
                    return edge
    raise AssertionError(("No tab control in pane header", left, right))


def tab_animation(exe):
    import ctypes
    from shell import client_frame, hit
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=18) as job:
        root = Path(tmp)
        doc, profile = root / "Animation.txt", root / "profile"
        doc.write_bytes(b"first")
        _, pid = job.start(exe, [doc], profile)
        wait(lambda: windows(pid) and doc.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        place(hwnd, 30, 80)
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f8": "monapad::NewDefaultDocument",
                                                     "f9": "pane::CloseActiveItem"}}]), encoding="utf8")
        time.sleep(0.4)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        row_y = round(17 * scale)

        def selected_edges(center):
            frame = client_frame(hwnd)
            y = round(10 * scale)
            fill = frame.getpixel((center, y))
            radius = round(120 * scale)
            ink = [x for x in range(center - radius, center + radius) if frame.getpixel((x, y)) == fill]
            return min(ink), max(ink) + 1

        def strip_end():
            return control_edge(hwnd, 200, 570)

        def transition(virtual_key, first_right):
            before = strip_end()
            win32gui.PostMessage(hwnd, key.WM_KEYDOWN, virtual_key, 1)
            win32gui.PostMessage(hwnd, key.WM_KEYUP, virtual_key, 0xc0000001)
            samples = []
            deadline = time.monotonic() + 0.42
            while time.monotonic() < deadline:
                # The existing face ends at the same physical pixel throughout the animation.
                assert hit(hwnd, first_right - 1, row_y, move_first=False) == key.HTCLIENT
                assert hit(hwnd, first_right, row_y, move_first=False) == key.HTCAPTION
                samples.append(strip_end())
                time.sleep(0.009)
            after = samples[-1]
            low, high = sorted((before, after))
            assert high - low > 100 and any(low + 3 < x < high - 3 for x in samples), (before, samples)
            return before, after

        dragged_limit = []
        def single_tab_at_edge():
            dragged_limit.append(strip_end())
            from PIL import Image
            from shell import capture
            capture(hwnd, root, "single-drag")
            with Image.open(root / "single-drag.png") as frame:
                assert frame.getpixel((460, 10)) == (36, 36, 41)
        drag(hwnd, (75, 16), (win32gui.GetClientRect(hwnd)[2] - 236, 16), cancel=True, held=single_tab_at_edge)
        # The add button follows the sparse tab only up to the strip's width
        # limit. The reserved caption area lies beyond that limit.
        def caption_space_is_clear():
            from PIL import Image
            from shell import capture
            capture(hwnd, root, "drag-at-limit")
            with Image.open(root / "drag-at-limit.png") as im:
                region = im.crop((im.width - 185, 7, im.width - 130, 27))
                assert region.getcolors(1000) == [(region.width * region.height, (26, 26, 30))]
        drag(hwnd, (75, 16), (win32gui.GetClientRect(hwnd)[2] - 236, 16), cancel=True, held=caption_space_is_clear)
        center = round(141 * scale)
        left, right = selected_edges(center)
        one, two = transition(key.VK_F8, right)
        assert two > one
        second_left, second_right = selected_edges(center + two - one)
        assert second_right - second_left == right - left
        ctrl(hwnd, "1")
        wait(lambda: doc.name in win32gui.GetWindowText(hwnd) and selected_edges(center) == (left, right))
        ctrl(hwnd, "2")
        wait(lambda: doc.name not in win32gui.GetWindowText(hwnd))
        assert transition(key.VK_F9, right) == (two, one)
        assert selected_edges(center) == (left, right)
        # Clicking + on a sparse strip grows the strip on each addition.
        for _ in range(2):
            before = strip_end()
            point = (before - 12, 17)
            mouse(hwnd, key.WM_MOUSEMOVE, point)
            mouse(hwnd, key.WM_LBUTTONDOWN, point, key.MK_LBUTTON)
            mouse(hwnd, key.WM_LBUTTONUP, point)
            time.sleep(.25)
            assert strip_end() > before, (before, strip_end())
        full_edge = strip_end()
        assert dragged_limit == [full_edge], (dragged_limit, full_edge)
        win32gui.PostMessage(hwnd, key.WM_KEYDOWN, key.VK_F8, 1)
        win32gui.PostMessage(hwnd, key.WM_KEYUP, key.VK_F8, 0xc0000001)
        deadline = time.monotonic() + 0.32
        while time.monotonic() < deadline:
            assert strip_end() == full_edge, "The add button moved while the strip was full"
            time.sleep(0.006)
        print("PASS: creation and close interpolate; adding to a full strip leaves the add button fixed.")


def maximized_tab_edge(exe):
    import ctypes
    from itertools import groupby
    from preview import pane_count
    from shell import client_frame, hit

    # The tab drag feedback is a second, non-activating native window.
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2, timeout=30) as job:
        root = Path(tmp)
        docs = [root / name for name in ("Alpha.txt", "Beta.txt", "Gamma.txt")]
        for doc in docs:
            doc.write_bytes(b"top edge")
        profile = root / "profile"
        _, pid = job.start(exe, docs, profile)
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        place(hwnd, 30, 80)
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        pt = lambda x, y: (round(x * scale), round(y * scale))
        native_hit = lambda x, y: hit(hwnd, *pt(x, y), move_first=False)
        assert native_hit(75, 0) == key.HTTOP
        win32gui.ShowWindow(hwnd, key.SW_MAXIMIZE)
        wait(lambda: win32gui.GetWindowPlacement(hwnd)[1] == key.SW_SHOWMAXIMIZED)
        wait(lambda: native_hit(75, 0) == key.HTCLIENT)
        # Maximizing changes the available width; measure the settled tab faces.
        time.sleep(.35)
        width_px = win32gui.GetClientRect(hwnd)[2]
        width = width_px / scale
        row = round(17 * scale)
        faces = []
        for target, run in groupby(range(round(31 * scale), width_px),
                                   lambda x: hit(hwnd, x, row, move_first=False)):
            if target == key.HTCLIENT:
                xs = list(run)
                faces.append((xs[0], xs[-1] + 1))
                if len(faces) == 3:
                    break
        assert len(faces) == 3
        for y in range(round(6 * scale)):
            for left, right in faces:
                for x in (left, (left + right) // 2, right - 1):
                    assert hit(hwnd, x, y, move_first=False) == key.HTCLIENT, (x, y)
                assert hit(hwnd, right, y, move_first=False) == key.HTCAPTION, (faces, right, y)
            assert hit(hwnd, width_px - round(160 * scale), y, False) == key.HTCAPTION
            assert hit(hwnd, width_px - round(23 * scale), y, False) == key.HTCLOSE

        def tab_pixels():
            return client_frame(hwnd).crop((faces[0][0], round(6 * scale),
                                            faces[0][1], round(30 * scale))).tobytes()

        hit(hwnd, *pt(400, 180))
        idle = tab_pixels()
        hit(hwnd, *pt(75, 17))
        wait(lambda: tab_pixels() != idle)
        hovered = tab_pixels()
        hit(hwnd, *pt(75, 0))
        assert tab_pixels() == hovered
        menu_box = (*pt(90, 50), *pt(165, 90))
        def menu_pixels():
            return client_frame(hwnd).crop(menu_box).tobytes()
        closed = menu_pixels()
        mouse(hwnd, key.WM_RBUTTONDOWN, pt(75, 0), key.MK_RBUTTON)
        mouse(hwnd, key.WM_RBUTTONUP, pt(75, 0))
        wait(lambda: menu_pixels() != closed)
        press(hwnd, key.VK_ESCAPE)
        wait(lambda: menu_pixels() == closed)

        # The blank area above the close button belongs to the tab.
        above_close = (faces[0][1] - round(12 * scale), 0)
        hit(hwnd, *above_close)
        mouse(hwnd, key.WM_LBUTTONDOWN, above_close, key.MK_LBUTTON)
        mouse(hwnd, key.WM_LBUTTONUP, above_close)
        wait(lambda: docs[0].name in win32gui.GetWindowText(hwnd))
        second_center = sum(faces[1]) // 2
        drag(hwnd, pt(75, 0), (second_center, 0))
        check_tab(hwnd, 2, docs[0].name)
        assert win32gui.GetWindowPlacement(hwnd)[1] == key.SW_SHOWMAXIMIZED

        start, end = (second_center, 0), (second_center, round(96 * scale))
        hit(hwnd, *start)
        original = client_frame(hwnd)
        def ghost_at_edge():
            ghost, = visible_ghosts()
            check_tab_ghost(original, start, win32gui.ClientToScreen(hwnd, end), ghost)
        drag(hwnd, start, end, cancel=True, held=ghost_at_edge)

        ctrl(hwnd, 0xdc)
        wait(lambda: pane_count(profile, "Editor") == 2)
        wait(lambda: native_hit(width / 2 + 70, 0) == key.HTCLIENT)
        assert native_hit(75, 0) == key.HTCLIENT
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        wait(lambda: native_hit(75, 0) == key.HTTOP)
        print("PASS: maximized top-edge tabs hover, select, reorder and drag with their painted grip; split panes, caption gaps and restored resizing retain their targets.")


def close_widths(exe):
    from shell import hit
    from preview import pane_count
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=30) as job:
        root = Path(tmp)
        profile = root / "profile"
        docs = [root / f"Tab-{i}.txt" for i in range(6)]
        for doc in docs:
            doc.write_bytes(b"")
        _, pid = job.start(exe, docs, profile)
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        place(hwnd, 30, 80)
        win32gui.SetWindowPos(hwnd, None, 30, 80, 1116, 490, key.SWP_NOZORDER | key.SWP_NOACTIVATE)
        ctrl(hwnd, 0xdc)
        wait(lambda: pane_count(profile, "Editor") == 2)
        time.sleep(0.35)
        width = win32gui.GetClientRect(hwnd)[2]

        def close_middle_at(x, fixed_edge=None):
            point = (x, 17)
            mouse(hwnd, key.WM_MOUSEMOVE, point)
            time.sleep(0.09)
            mouse(hwnd, key.WM_MBUTTONDOWN, point, key.MK_MBUTTON)
            mouse(hwnd, key.WM_MBUTTONUP, point)
            if fixed_edge is not None:
                deadline = time.monotonic() + 0.22
                while time.monotonic() < deadline:
                    assert left_end() == fixed_edge, (fixed_edge, left_end())
                    time.sleep(0.006)
            time.sleep(0.3)

        split = width // 2
        left_end = lambda: control_edge(hwnd, 120, split - 12)
        right_end = lambda: control_edge(hwnd, split + 40, width - 136)
        before, other = left_end(), right_end()
        close_middle_at(before - 43, before)  # trailing tab, immediately before the add button
        assert abs(left_end() - before) <= 2, (before, left_end())
        assert right_end() == other, (other, right_end())
        close_middle_at(145)  # an interior tab keeps the other tab buttons the same width
        assert left_end() < before - 35, (before, left_end())
        assert right_end() == other, (other, right_end())
        held = left_end()
        # The hover rectangle includes both the + button and 15px below the row.
        mouse(hwnd, key.WM_MOUSEMOVE, (held - 12, 36))
        time.sleep(.25)
        assert left_end() == held
        point = (held - 12, 17)
        mouse(hwnd, key.WM_MOUSEMOVE, point)
        mouse(hwnd, key.WM_LBUTTONDOWN, point, key.MK_LBUTTON)
        mouse(hwnd, key.WM_LBUTTONUP, point)
        time.sleep(.25)
        assert left_end() == held
        mouse(hwnd, key.WM_MOUSEMOVE, (held + 2, 36))
        samples = []
        deadline = time.monotonic() + 0.3
        while time.monotonic() < deadline:
            samples.append(left_end())
            time.sleep(0.008)
        assert any(held + 2 < width < before - 2 for width in samples), (held, before, samples)
        assert abs(samples[-1] - before) <= 2, (before, samples)
        print("PASS: trailing and interior closes hold the strip and tab widths separately in their own pane.")


def drag_boundaries(exe):
    from shell import hit
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2, timeout=25) as job:
        root = Path(tmp)
        docs = [root / f"{name}.txt" for name in ("Keep", "Detach")]
        for doc in docs:
            doc.write_text(doc.stem, encoding="utf8")
        _, pid = job.start(exe, docs, root / "profile")
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        place(hwnd, 30, 80)
        # The strip starts after the menu at 31px. Its width limit leaves
        # 230px of this client width for the rest of the title bar.
        edge = win32gui.GetClientRect(hwnd)[2] - 230 - 28 + 31
        from PIL import Image
        from shell import capture
        def body_pixel(name):
            capture(hwnd, root, name)
            with Image.open(root / (name + ".png")) as frame:
                return frame.getpixel((180, 78))
        normal_body = body_pixel("idle")
        def local():
            assert cursor_resource(hwnd) not in (("ole32.dll", 2), ("ole32.dll", 3))
            assert not visible_ghosts()
            assert body_pixel("inside-band") == normal_body, "split overlay inside the tab strip tolerance"
        def outside(new_window=False):
            wait(lambda: len(visible_ghosts()) == 1)
            check_drop_cursor(hwnd, new_window=new_window)
        drag(hwnd, (75, 17), (100, 42), cancel=True, held=local)
        def rejoin():
            # Sample the add button at the trailing edge: the detached face
            # vacates its slot and the sibling moves into the gap over 200 ms.
            def strip_end():
                return control_edge(hwnd, 130, edge + 44)
            full = strip_end()
            mouse(hwnd, key.WM_MOUSEMOVE, (100, 75), key.MK_LBUTTON)
            samples = []
            deadline = time.monotonic() + 0.30
            while time.monotonic() < deadline:
                samples.append(strip_end())
                time.sleep(0.007)
            outside()
            assert full - samples[-1] > 180 and any(samples[-1] + 2 < x < full - 2 for x in samples), (full, samples)
            mouse(hwnd, key.WM_MOUSEMOVE, (edge - 1, 42), key.MK_LBUTTON)
            time.sleep(0.08)
            local()
            capture(hwnd, root, "rejoined")
            time.sleep(0.25)
            capture(hwnd, root, "settled")
            with Image.open(root / "rejoined.png") as early, Image.open(root / "settled.png") as late:
                # The dragged face and add button both fit; neither oscillates as the other tab moves.
                for frame in (early, late):
                    assert frame.getpixel((edge - 32, 10)) == (36, 36, 41)
                    assert frame.getpixel((edge + 1, 17)) == (26, 26, 30)
                assert early.crop((edge-26, 5, edge+2, 29)).tobytes() == late.crop((edge-26, 5, edge+2, 29)).tobytes()
        mouse(hwnd, key.WM_MOUSEMOVE, (75, 17))
        mouse(hwnd, key.WM_LBUTTONDOWN, (75, 17), key.MK_LBUTTON)
        mouse(hwnd, key.WM_MOUSEMOVE, (94, 17), key.MK_LBUTTON)
        rejoin()
        press(hwnd, key.VK_ESCAPE)
        mouse(hwnd, key.WM_LBUTTONUP, (edge - 1, 42))
        # Escape animates the displaced face back. Its empty slot is draggable
        # window chrome until the face has returned under the next press.
        wait(lambda: hit(hwnd, 75, 17, move_first=False) == key.HTCLIENT)
        drag(hwnd, (75, 17), (100, 47), cancel=True, held=outside)
        assert cursor_resource(hwnd) not in (("ole32.dll", 2), ("ole32.dll", 3))
        drag(hwnd, (75, 17), (edge - 3, 17), cancel=True, held=local)
        drag(hwnd, (75, 17), (edge + 3, 17), held=lambda: outside(new_window=True))
        wait(lambda: len(windows(pid)) == 2)
        print("PASS: 15px below-strip tolerance, immediate detach at the right limit, exactly one new window.")

def unavailable_surfaces(exe):
    from shell import hit
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=3, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        docs = [root / f"{name}.txt" for name in ("First", "Second", "Third")]
        for doc in docs:
            doc.write_bytes(doc.stem.encode())
        _, pid = job.start(exe, docs, profile)
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        source = windows(pid)[0]
        place(source, 30, 80)
        keymap = next(profile.rglob("keymap.json"))
        keymap.write_text(json.dumps([{"bindings": {"f6": "monapad::ShowNotes"}}]), encoding="utf8")
        settings = keymap.parent / "settings.json"
        config = json.loads(settings.read_text(encoding="utf8")) if settings.exists() else {}
        config.setdefault("status_bar", {})["experimental.show"] = True
        settings.write_text(json.dumps(config), encoding="utf8")
        time.sleep(0.5)
        drag(source, (75, 16), (805, 85), held=lambda: check_drop_cursor(source, new_window=True))
        wait(lambda: len(windows(pid)) == 2)
        dest = next(h for h in windows(pid) if h != source)
        place(dest, 300, 110)
        press(dest, key.VK_F6)
        wait(lambda: hit(dest, 277, 16, move_first=False) == key.HTCLIENT)
        time.sleep(0.3)
        prohibited = win32gui.LoadCursor(0, key.IDC_NO)

        def reject(owner, under, start, end):
            point = win32gui.ClientToScreen(under, end)
            assert win32gui.WindowFromPoint(point) == under, (owner, under, end)

            def second_slot():
                return hit(owner, 340, 17, move_first=False)

            if owner == source:
                wait(lambda: second_slot() == key.HTCLIENT)

            def check():
                actual = drag_cursor(owner)
                assert actual == prohibited, (start, end, cursor_resource(owner))
                win32gui.SendMessage(under, key.WM_SETCURSOR, under, key.HTCLIENT | (key.WM_MOUSEMOVE << 16))
                assert drag_cursor(owner) == prohibited, end
                if owner == source:
                    # While the ghost is held, only one of the two tabs remains.
                    wait(lambda: second_slot() == key.HTCAPTION, seconds=2)
                    assert len(visible_ghosts()) == 1

            drag(owner, start, win32gui.ScreenToClient(owner, point), held=check)
            if owner == source:
                wait(lambda: second_slot() == key.HTCLIENT)
            assert set(windows(pid)) == {source, dest} and not visible_ghosts()
            assert docs[0].name in win32gui.GetWindowText(dest)
            check_tab(source, 1, docs[1].name)
            check_tab(source, 2, docs[2].name)

        # The destination stays topmost where the two workspaces overlap.
        win32gui.SetWindowPos(dest, key.HWND_TOPMOST, 0, 0, 0, 0,
                              key.SWP_NOACTIVATE | key.SWP_NOMOVE | key.SWP_NOSIZE)
        w, h = win32gui.GetClientRect(dest)[2:]
        for pt in [(70, 150), (w - 90, h - 15)]:
            reject(dest, dest, (277, 16), pt)
            reject(source, dest, (75, 16), pt)
        # The center of the current editor also has no move destination.
        reject(source, source, (75, 16), (240, 210))
        print("PASS: sidebar and status bar reject local and cross-window drops; the source editor center rejects a no-op.")

def interrupted_tab_motion(exe, screenshots=None):
    from editor import dialog_button
    from shell import capture, hit
    from PIL import Image, ImageChops
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=2, timeout=28) as job:
        root = Path(tmp)
        frames = screenshots or root
        paths = [root / (name + ".txt") for name in ("First", "Middle", "Last")]
        for path in paths:
            path.write_bytes(b"original")
        _, pid = job.start(exe, paths, root / "profile")
        wait(lambda: windows(pid) and paths[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        place(hwnd, 30, 80)

        def frame(name):
            capture(hwnd, frames, name)
            with Image.open(frames / (name + ".png")) as image:
                return image.convert("RGB")

        def leave_after_reorder():
            time.sleep(0.22)
            before = frame("reorder-before-leaving")
            mouse(hwnd, key.WM_MOUSEMOVE, (411, 78), key.MK_LBUTTON)
            wait(lambda: len(visible_ghosts()) == 1)
            after = frame("reorder-after-leaving")
            # The middle tab is already in the first slot. It must stay there
            # as its width grows when the dragged tab leaves the window header.
            box = (39, 10, 116, 23)
            assert max(before.crop(box).getextrema()[2]) > 75
            assert not ImageChops.difference(before.crop(box), after.crop(box)).getbbox()

        def rapid_reentry():
            for edge in (452, 48, 448, 46):
                mouse(hwnd, key.WM_MOUSEMOVE, (edge, 71), key.MK_LBUTTON)
                time.sleep(0.015)
                mouse(hwnd, key.WM_MOUSEMOVE, (edge, 16), key.MK_LBUTTON)
                mouse(hwnd, key.WM_MOUSEMOVE, (edge + 2, 16), key.MK_LBUTTON)
                time.sleep(0.024)
                im = frame(f"rapid-reentry-{edge}")
                assert im.getpixel((edge + 2, 10)) == (36, 36, 41), (edge, "tab left pointer")
                region = im.crop((im.width - 180, 8, im.width - 135, 24))
                assert region.getcolors(1000) == [(region.width * region.height, (26, 26, 30))]
        drag(hwnd, (75, 17), (260, 17), cancel=True, held=rapid_reentry)
        drag(hwnd, (75, 17), (411, 17), cancel=True, held=leave_after_reorder)
        check_tab(hwnd, 2, "Middle.txt")
        type_text(hwnd, "dirty ")
        hit(hwnd, 240, 17)
        before = frame("dirty-before-close")
        mouse(hwnd, key.WM_MBUTTONDOWN, (240, 17), key.MK_MBUTTON)
        mouse(hwnd, key.WM_MBUTTONUP, (240, 17))
        wait(lambda: dialog_button(pid, "Don't Save"))
        time.sleep(0.24)
        pending = frame("dirty-close-pending")
        # Compare the start of the following title, clear of the pointer and
        # selection. No neighbouring tab may move before the owner decides.
        box = (329, 10, 377, 23)
        assert not ImageChops.difference(before.crop(box), pending.crop(box)).getbbox()
        dialog = win32gui.GetAncestor(dialog_button(pid, "Don't Save"), key.GA_ROOT)
        win32gui.PostMessage(dialog, key.WM_CLOSE, 0, 0)
        wait(lambda: not win32gui.IsWindow(dialog))
        check_tab(hwnd, 2, "Middle.txt")
        assert paths[1].read_bytes() == b"original"
        print("PASS: detaching continues from the reordered frame; pending and canceled closes preserve every slot.")

def compact_close_buttons(exe, screenshots=None):
    """A compressed inactive tab's trailing edge must remain a drag target."""
    import ctypes
    from PIL import Image
    from shell import capture, click, hit

    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1, timeout=40) as job:
        root = Path(tmp)
        evidence = screenshots or root
        docs = [root / str(i) for i in range(1, 9)]
        # Keep the single-character title outside the pixels used to detect the close glyph.
        config = root / "profile/config"
        config.mkdir(parents=True)
        (config / "settings.json").write_text(json.dumps({"tabs": {"file_icons": False}}), encoding="utf8")
        for doc in docs:
            doc.write_text("document", encoding="utf8")
        _, pid = job.start(exe, docs, root / "profile")
        wait(lambda: windows(pid) and docs[-1].name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        scale = ctypes.windll.user32.GetDpiForWindow(hwnd) / 96
        pt = lambda x, y: (round(x * scale), round(y * scale))
        win32gui.ShowWindow(hwnd, key.SW_RESTORE)
        wait_for_editor(hwnd, root)
        for width, compact in [(570, True), (810, False)]:
            win32gui.SetWindowPos(hwnd, None, 40, 40, *pt(width, 500), key.SWP_NOZORDER | key.SWP_NOACTIVATE)
            check_tab(hwnd, 2, docs[1].name)
            hit(hwnd, *pt(360, 250))
            time.sleep(.3)
            capture(hwnd, evidence, "compact-active")
            with Image.open(evidence / "compact-active.png") as frame:
                xs = [x for x in range(pt(30, 0)[0], pt(280, 0)[0]) if frame.getpixel((x, pt(0, 9)[1])) == (36, 36, 41)]
            left, right = min(xs) / scale, max(xs) / scale
            # The second tab has a two-pixel gap after its painted face.
            slot_width = right - left + 1 / scale + 2
            assert (slot_width <= 60) == compact, (width, slot_width)
            x = right - 10

            def glyph(name):
                capture(hwnd, evidence, name)
                with Image.open(evidence / (name + ".png")) as frame:
                    colors = list(frame.crop((*pt(x-6, 11), *pt(x+6, 23))).convert("RGB").getcolors())
                return [(r,g,b) for _,(r,g,b) in colors if max(r,g,b) > 100]

            assert glyph("compact-active-close")
            check_tab(hwnd, 1, docs[0].name)
            hit(hwnd, *pt(x, 17))
            time.sleep(.2)
            assert bool(glyph("compact-hover" if compact else "wide-hover")) != compact
            if compact:
                # Start on the exact position that closes an active tab.
                drag(hwnd, pt(x, 17), pt(left - (right-left)*.6, 17))
                check_tab(hwnd, 1, docs[1].name)
                type_text(hwnd, "dirty")
                check_tab(hwnd, 2, docs[0].name)
                hit(hwnd, *pt(x - (right-left), 17))
                time.sleep(.15)
                x -= right-left
                colors = glyph("compact-dirty-hover")
                assert colors and all(b > r for r,g,b in colors), colors
                drag(hwnd, pt(x, 17), pt(right + (right-left)*.1, 17))
                check_tab(hwnd, 2, docs[1].name)
                ctrl(hwnd, "S")
            else:
                click(hwnd, x, 17, scale)
                check_tab(hwnd, 2, docs[2].name)
        print("PASS: compact hover preserves the drag target and unsaved dot; wide hover still closes.")

if __name__ == "__main__":
    external_split(Path(sys.argv[1]))
    compact_close_buttons(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    run(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    tab_animation(Path(sys.argv[1]))
    close_widths(Path(sys.argv[1]))
    drag_boundaries(Path(sys.argv[1]))
    unavailable_surfaces(Path(sys.argv[1]))
    interrupted_tab_motion(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    maximized_tab_edge(Path(sys.argv[1]))
