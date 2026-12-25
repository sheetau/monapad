"""Check a tab tear-off and return across Windows monitors with different DPI."""
import ctypes
from ctypes import wintypes
from pathlib import Path
import sys
import tempfile
import time

from PIL import Image, ImageChops
import win32api
import win32con as key
import win32gui

from editor import ctrl, press, type_text
from shell import capture, click, client_frame, hit
from startup import wait, windows
from tab_drag import check_tab, check_tab_ghost, drag, visible_ghosts
from windows_job import DesktopJob


def monitor_scales():
    displays = []
    for monitor, _, _ in win32api.EnumDisplayMonitors():
        percent = wintypes.DWORD()
        if ctypes.windll.shcore.GetScaleFactorForMonitor(
            wintypes.HANDLE(int(monitor)), ctypes.byref(percent)
        ) == 0:
            displays.append((percent.value / 100, win32api.GetMonitorInfo(monitor)["Work"]))
    return sorted(displays)


def run(exe, frames=None):
    user32 = ctypes.windll.user32
    # All Win32 geometry below uses physical virtual-desktop coordinates.
    set_dpi_context = user32.SetThreadDpiAwarenessContext
    set_dpi_context.argtypes = [wintypes.HANDLE]
    set_dpi_context.restype = wintypes.HANDLE
    original = set_dpi_context(-4)
    assert original
    try:
        displays = monitor_scales()
        if len(displays) < 2 or displays[0][0] == displays[-1][0]:
            print("SKIP: two different monitor scale factors are required.")
            raise SystemExit(77)
        low, high = displays[0], displays[-1]
        for origin, destination in [(low, high), (high, low)]:
            with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=3, timeout=45) as job:
                transfer(exe, frames, Path(tmp), job, origin, destination)
    finally:
        set_dpi_context(original)


def transfer(exe, frames, root, job, origin, destination):
    user32 = ctypes.windll.user32
    profile = root / "profile"
    config = profile / "config"
    config.mkdir(parents=True)
    (config / "language").write_text("ja-JP", encoding="utf8")
    files = [root / title for title in ("下書き.txt", "二枚目.txt", "参考資料.txt")]
    for file in files:
        file.write_text("日本語のメモ", encoding="utf8")
    _, pid = job.start(exe, files, profile)
    wait(lambda: windows(pid) and files[-1].name in win32gui.GetWindowText(windows(pid)[0]))
    source = windows(pid)[0]
    scale, (left, top, _, _) = origin
    flags = key.SWP_NOACTIVATE | key.SWP_NOZORDER
    win32gui.ShowWindow(source, key.SW_RESTORE)
    win32gui.SetWindowPos(source, None, left + 80, top + 80, 0, 0, flags | key.SWP_NOSIZE)
    wait(lambda: user32.GetDpiForWindow(source) == round(96 * scale))
    # The OS may resize the window when the move changes its DPI. Set its test
    # size on the destination monitor after that transition.
    win32gui.SetWindowPos(source, None, 0, 0, round(720 * scale), round(450 * scale), flags | key.SWP_NOMOVE)
    time.sleep(0.25)
    edge = win32gui.GetClientRect(source)[2]
    for inset, expected in [(1, key.HTCLOSE), (55, key.HTMAXBUTTON), (94, key.HTMINBUTTON), (113, key.HTTOP)]:
        assert hit(source, edge - round(inset * scale), round(2 * scale), False) == expected, (scale, inset)
    click(source, 65, 16, scale)
    wait(lambda: files[0].name in win32gui.GetWindowText(source))
    click(source, 160, 65, scale)
    type_text(source, "編集")

    def pixels(x, y, factor):
        return round(x * factor), round(y * factor)

    target_scale, (left, top, right, bottom) = destination
    pointer = (left + (right - left) // 3, top + (bottom - top) // 3)
    start = pixels(65, 16, scale)
    hit(source, *start)
    original = client_frame(source)

    def check_detach():
        ghost, = visible_ghosts()
        check_tab_ghost(original, start, pointer, ghost)

    drag(source, start, win32gui.ScreenToClient(source, pointer), held=check_detach)
    wait(lambda: len(windows(pid)) == 2)
    detached = next(hwnd for hwnd in windows(pid) if hwnd != source)
    wait(lambda: files[0].name in win32gui.GetWindowText(detached))
    time.sleep(0.3)
    dpi = user32.GetDpiForWindow(detached)
    anchor = win32gui.ScreenToClient(detached, pointer)
    assert dpi == round(96 * target_scale), (dpi, target_scale, pointer, anchor)
    assert abs(anchor[0] / target_scale - 64) <= 12 and abs(anchor[1] / target_scale - 16) <= 10, anchor
    evidence = frames or root
    suffix = round(target_scale * 100)
    capture(detached, evidence, f"detached-{suffix}")
    with Image.open(evidence / f"detached-{suffix}.png") as image:
        # The face starts at 32 logical pixels on both monitors. An open dock
        # or a frame painted at the source DPI moves this edge.
        assert image.getpixel(pixels(30, 12, target_scale)) == (26, 26, 30)
        assert image.getpixel(pixels(35, 12, target_scale)) == (36, 36, 41)
    anchor_hit = hit(detached, *anchor)
    assert anchor_hit == key.HTCLIENT, (anchor, anchor_hit, dpi, win32gui.GetWindowRect(detached))
    cw, ch = win32gui.GetClientRect(detached)[2:]
    sw, sh = win32gui.GetClientRect(source)[2:]
    print(f"Logical client sizes: source {sw/scale:.1f} x {sh/scale:.1f}, detached "
          f"{cw/target_scale:.1f} x {ch/target_scale:.1f}", flush=True)
    assert abs(cw / target_scale - sw / scale) < 12 and abs(ch / target_scale - sh / scale) < 12
    for inset, expected in [(23, key.HTCLOSE), (59, key.HTMAXBUTTON), (95, key.HTMINBUTTON)]:
        actual = hit(detached, cw - round(inset * target_scale), round(17 * target_scale))
        assert actual == expected, (target_scale, inset, actual, expected)
    # Exercise clipping with the shorter notebook menu on both monitors.
    win32gui.SetWindowPos(detached, None, 0, 0, round(720 * target_scale), round(245 * target_scale),
                          flags | key.SWP_NOMOVE)
    time.sleep(0.15)
    click(detached, 16, 17, target_scale)
    capture(detached, evidence, f"japanese-menu-{suffix}")
    press(detached, key.VK_END)
    capture(detached, evidence, f"japanese-menu-end-{suffix}")
    press(detached, key.VK_HOME)
    capture(detached, evidence, f"japanese-menu-home-{suffix}")
    # Navigation must scroll the menu, not just move selection outside its clip.
    # Sample the middle rows, away from either selected row and the cursor.
    sample = tuple(round(v * target_scale) for v in (22, 95, 175, 161))
    def menu_rows(name, offset=0):
        with Image.open(evidence / f"{name}-{suffix}.png") as image:
            x1, y1, x2, y2 = sample
            return image.crop((x1, y1 + offset, x2, y2 + offset))
    first_rows = menu_rows("japanese-menu")
    last_rows = menu_rows("japanese-menu-end")
    assert ImageChops.difference(first_rows, last_rows).getbbox(), "End must reveal the last menu entries"
    # Home reveals the full first row. The list's four-pixel top padding may
    # sit above the viewport after scrolling back from the last entry.
    padding = round(4 * target_scale) + 1
    assert any(
        ImageChops.difference(first_rows, menu_rows("japanese-menu-home", shift)).getbbox() is None
        for shift in range(-padding, padding + 1)
    ), "Home must bring the original rows back into view"
    press(detached, key.VK_ESCAPE)

    target = win32gui.ClientToScreen(source, pixels(45, 16, scale))
    start = pixels(60, 16, target_scale)
    hit(detached, *start)
    time.sleep(0.12)
    original = client_frame(detached)

    def check_return():
        ghost, = visible_ghosts()
        check_tab_ghost(original, start, target, ghost)

    drag(detached, start, win32gui.ScreenToClient(detached, target), held=check_return)
    wait(lambda: windows(pid) == [source])
    check_tab(source, 1, files[0].name)
    ctrl(source, "S")
    wait(lambda: "編集" in files[0].read_text(encoding="utf8"))
    ctrl(source, "Z")
    ctrl(source, "S")
    wait(lambda: files[0].read_text(encoding="utf8") == "日本語のメモ")
    ctrl(source, "N")
    wait(lambda: len(windows(pid)) == 2)
    new_window = next(hwnd for hwnd in windows(pid) if hwnd != source)
    wait(lambda: user32.GetDpiForWindow(new_window) == round(96 * scale))
    print(f"PASS: {scale:.0%} to {target_scale:.0%} tear-off under the cursor, original tab on detach and return, "
          "Undo on return and keyboard-created window on the source display.")


if __name__ == "__main__":
    run(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
