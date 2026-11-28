"""Regression test for startup recursion and simultaneous launches on Windows."""
import argparse
import json
from pathlib import Path
import sys
import time
import win32con
import win32gui
import win32process
import win32service

from windows_job import DesktopJob, TemporaryProfileDirectory, wait_for_exit


def windows(pid):
    found = []
    def visit(hwnd, _):
        if (win32process.GetWindowThreadProcessId(hwnd)[1] == pid
                and win32gui.IsWindowVisible(hwnd) and win32gui.GetClassName(hwnd) == "Zed::Window"):
            found.append(hwnd)
    win32gui.EnumWindows(visit, None)
    return found


def wait(check, seconds=6):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.05)
    raise AssertionError("Startup state did not converge")


def verify_watchdog(profile, script, timeout):
    try:
        with DesktopJob(timeout=timeout, windows=1) as job:
            handle, _ = job.start(sys.executable, ["-c", script], profile)
            try:
                assert wait_for_exit(handle, seconds=5) == 1
                assert job.counts()[0] == 0
            finally:
                handle.Close()
    except RuntimeError as error:
        if not str(error).startswith("Desktop test exceeded its time, window or process limit."):
            raise
    else:
        raise AssertionError("The watchdog did not enforce its limit")


def run(exe):
    with TemporaryProfileDirectory() as tmp:
        verify_watchdog(Path(tmp), "import time; time.sleep(30)", 2)
        # Exactly two inert top-level windows on the private desktop. The watchdog
        # must stop them well before its deadline, regardless of window class.
        verify_watchdog(Path(tmp), """
import time
import win32con
import win32gui
for index in range(2):
    win32gui.CreateWindow('Static', str(index), win32con.WS_POPUP | win32con.WS_VISIBLE,
                          0, 0, 16, 16, 0, 0, 0, None)
time.sleep(30)
""", 15)
    with TemporaryProfileDirectory() as tmp, DesktopJob(windows=1) as job:
        profile = Path(tmp) / "profile"
        for args, success in [(["--printenv"], True), (["--printenv", "oops"], False), (["--unknown"], False)]:
            handle, _ = job.start(exe, args, profile)
            assert (wait_for_exit(handle) == 0) == success
            assert not profile.exists()
            handle.Close()
        file = Path(tmp) / "初稿.txt"
        file.write_text("入力", encoding="utf8")
        _, pid = job.start(exe, [], profile)
        # Race a second invocation against profile lock acquisition and database startup.
        wait(lambda: (profile / "instance.lock").exists())
        second, _ = job.start(exe, [file], profile)
        assert wait_for_exit(second) == 0
        wait(lambda: any(file.name in win32gui.GetWindowText(w) for w in windows(pid)))
        thread, _ = win32process.GetWindowThreadProcessId(windows(pid)[0])
        desktop = win32service.GetThreadDesktop(thread)
        try:
            assert win32service.GetUserObjectInformation(desktop, win32con.UOI_NAME) == job.name
        finally:
            desktop.Detach()
        before = job.counts()
        time.sleep(2)
        assert before == job.counts() == (1, 5), job.counts()
        for args in ([], [file]):
            handle, _ = job.start(exe, args, profile)
            assert wait_for_exit(handle) == 0
            handle.Close()
        time.sleep(1)
        assert len(windows(pid)) == 1 and job.counts() == (1, 7), job.counts()
        print("PASS: isolated desktop, watchdog deadline, internal and unknown options, launch forwarding, one GUI, zero child processes.")


def check_profile_routing(exe):
    import shutil
    with TemporaryProfileDirectory() as temp:
        root = Path(temp)
        installed = root / "programs" / "Monapad.exe"
        installed.parent.mkdir()
        shutil.copy2(exe, installed)
        installed.with_name("Uninstall Monapad.exe").touch()
        for name, owner, opener in (("installed", installed, exe), ("development", exe, installed)):
            appdata = root / name
            profile = appdata / "monapad/native"
            config = profile / "config"
            config.mkdir(parents=True)
            (config / "settings.json").write_text('{"auto_update": false, "theme": "Monapad Onyx"}', encoding="utf8")
            legacy = profile.parent / "notes/routing.txt"
            legacy.parent.mkdir()
            legacy.write_bytes(b"shared note")
            with DesktopJob(windows=1) as job:
                _, first = job.start(owner, [], appdata, default_profile=True)
                wait(lambda: windows(first))
                note = profile / "Library/Notes" / legacy.name
                assert note.read_bytes() == legacy.read_bytes()
                endpoint = (profile / "instance.json").read_bytes()
                handle, _ = job.start(opener, [note], appdata, default_profile=True)
                assert wait_for_exit(handle) == 0
                handle.Close()
                wait(lambda: any("shared note" in win32gui.GetWindowText(w) or note.name in win32gui.GetWindowText(w)
                                 for w in windows(first)))
                assert job.counts()[0] == 1 and (profile / "instance.json").read_bytes() == endpoint
                assert json.loads((config / "settings.json").read_bytes())["theme"] == "Monapad Onyx"
                assert list((config / "themes").iterdir()) == []
                assert not (appdata / "MonapadDevelopment").exists()
        print("PASS: either build can own the shared profile, import Notes and receive files from the other build.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    exe = parser.parse_args().exe
    run(exe)
    check_profile_routing(exe)
