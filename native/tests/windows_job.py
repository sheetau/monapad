"""Run a desktop smoke test inside a bounded Windows Job Object (requires pywin32)."""
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time
import uuid

import win32api
import win32con
import win32event
import win32gui
import win32job
import win32process
import win32service


class TemporaryProfileDirectory(tempfile.TemporaryDirectory):
    """Allow Windows to release transient file mappings after the test job exits."""

    def cleanup(self):
        deadline = time.monotonic() + 3
        while True:
            try:
                super().cleanup()
                return
            except PermissionError as error:
                if error.winerror != 32 or time.monotonic() >= deadline:
                    raise
                time.sleep(0.05)


class DesktopJob:
    def __init__(self, *, timeout=45, windows=4):
        if not 0 < timeout <= 60 or not 1 <= windows <= 4:
            raise ValueError("A desktop test requires a deadline of at most 60 seconds and 1–4 windows")
        self.name = "MonapadTest-" + uuid.uuid4().hex
        self.job = win32job.CreateJobObject(None, self.name)
        limits = win32job.QueryInformationJobObject(self.job, win32job.JobObjectExtendedLimitInformation)
        basic = limits["BasicLimitInformation"]
        basic["LimitFlags"] = (win32job.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                               | win32job.JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                               | win32job.JOB_OBJECT_LIMIT_JOB_MEMORY)
        basic["ActiveProcessLimit"] = 6
        limits["JobMemoryLimit"] = 1024 ** 3
        win32job.SetInformationJobObject(self.job, win32job.JobObjectExtendedLimitInformation, limits)
        win32job.SetInformationJobObject(
            self.job, win32job.JobObjectBasicUIRestrictions,
            {"UIRestrictionsClass": win32job.JOB_OBJECT_UILIMIT_DESKTOP},
        )
        self.deadline = time.monotonic() + timeout
        self.window_limit = windows
        self.processes = []
        self.stopped = threading.Event()
        self.monitor_ready = threading.Event()
        self.failure = None
        self.watchdog = threading.Thread(target=self._monitor, daemon=True)

    def __enter__(self):
        self.original_desktop = win32service.GetThreadDesktop(win32api.GetCurrentThreadId())
        self.desktop = win32service.CreateDesktop(self.name, 0, win32con.GENERIC_ALL, None)
        # Only attach the test thread. Never switch the user's input desktop.
        self.desktop.SetThreadDesktop()
        self.watchdog.start()
        if not self.monitor_ready.wait(3) or self.failure:
            self.__exit__(None, None, None)
            raise RuntimeError("The private desktop monitor did not start")
        return self

    def __exit__(self, *_):
        self.stopped.set()
        self.watchdog.join()
        win32job.TerminateJobObject(self.job, 1)
        deadline = time.monotonic() + 5
        while self.counts()[0] and time.monotonic() < deadline:
            time.sleep(0.02)
        for handle in self.processes:
            win32event.WaitForSingleObject(handle, 3000)
            handle.Close()
        self.job.Close()
        try:
            self.original_desktop.SetThreadDesktop()
        finally:
            # GetThreadDesktop returns a borrowed handle. PyHDESK would close it
            # when the next test starts and the previous job is collected.
            self.original_desktop.Detach()
        self.desktop.CloseDesktop()
        if self.failure:
            raise RuntimeError(self.failure)

    def start(self, exe, args, profile, extra_env=None, *, default_profile=False):
        if self.failure:
            raise RuntimeError(self.failure)
        if not self.watchdog.is_alive() or time.monotonic() >= self.deadline:
            raise RuntimeError("The desktop test watchdog must be running before launch")
        exe = str(Path(exe).resolve())
        env = {**os.environ, "MONAPAD_PROFILE": str(profile), **(extra_env or {})}
        env["MONAPAD_SILENT_TEST_DESKTOP"] = "1"
        if default_profile:
            # Exercise default routing against disposable application data on this desktop.
            env.pop("MONAPAD_PROFILE")
            env.pop("MONAPAD_LEGACY_PROFILE", None)
            env["APPDATA"] = str(Path(profile).resolve())
        startup = win32process.STARTUPINFO()
        startup.lpDesktop = self.name
        proc, thread, pid, _ = win32process.CreateProcess(
            exe, subprocess.list2cmdline([exe, *map(str, args)]), None, None, False,
            win32process.CREATE_SUSPENDED | win32process.CREATE_NO_WINDOW,
            env, str(Path(exe).parent), startup)
        try:
            win32job.AssignProcessToJobObject(self.job, proc)
            win32process.ResumeThread(thread)
        except BaseException:
            win32process.TerminateProcess(proc, 1)
            proc.Close()
            raise
        finally:
            thread.Close()
        self.processes.append(win32api.DuplicateHandle(win32api.GetCurrentProcess(), proc, win32api.GetCurrentProcess(), 0, False, win32con.DUPLICATE_SAME_ACCESS))
        return proc, pid

    def counts(self):
        data = win32job.QueryInformationJobObject(self.job, win32job.JobObjectBasicAccountingInformation)
        return data["ActiveProcesses"], data["TotalProcesses"]

    def _monitor(self):
        try:
            self.desktop.SetThreadDesktop()
        except Exception as error:
            self.failure = f"Could not monitor the test desktop: {error}"
            win32job.TerminateJobObject(self.job, 1)
            self.monitor_ready.set()
            return
        self.monitor_ready.set()
        while not self.stopped.wait(0.15):
            # The desktop is unique to this test. Count native dialogs and helper
            # windows too, including windows belonging to short-lived children.
            job_windows = []
            def inspect(hwnd, _):
                if not win32gui.IsWindowVisible(hwnd):
                    return
                kind = win32gui.GetClassName(hwnd)
                if kind in {"UAC_InputIndicatorOverlayWnd", "UAC Input Indicator"}:
                    return  # Windows IME decorations attached to the input thread.
                pid = win32process.GetWindowThreadProcessId(hwnd)[1]
                try:
                    handle = win32api.OpenProcess(win32con.PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
                except OSError:
                    return
                try:
                    if win32job.IsProcessInJob(handle, self.job):
                        job_windows.append(kind)
                finally:
                    handle.Close()
            try:
                win32gui.EnumWindows(inspect, None)
                if time.monotonic() < self.deadline and len(job_windows) <= self.window_limit and self.counts()[1] <= 16:
                    continue
                self.failure = f"Desktop test exceeded its time, window or process limit. Windows: {job_windows[:6]}"
            except Exception as error:
                self.failure = f"Desktop test watchdog failed: {error}"
            win32job.TerminateJobObject(self.job, 1)
            return


def wait_for_exit(handle, seconds=5):
    if win32event.WaitForSingleObject(handle, int(seconds * 1000)) != win32con.WAIT_OBJECT_0:
        raise RuntimeError("Process did not exit within its test deadline")
    return win32process.GetExitCodeProcess(handle)
