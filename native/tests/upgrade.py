"""Run the release NSIS sections with a private HKCU namespace and install directory."""
import argparse
import ctypes
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import sys
import tempfile
import time
import tomllib
import uuid
import winreg

import win32con
import win32gui
import win32event
import win32process

from startup import wait
from windows_job import DesktopJob, wait_for_exit


NATIVE = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("package_installer", NATIVE / "installer/package.py")
packaging = importlib.util.module_from_spec(spec)
spec.loader.exec_module(packaging)
REGISTRY = winreg.HKEY_CURRENT_USER
VIEW = winreg.KEY_WOW64_64KEY
GUID = "1c75b2f3-2d92-54b2-88c0-768f37efb734"


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").digest()


def remove_test_key(path):
    with winreg.OpenKey(REGISTRY, path, 0, winreg.KEY_READ | VIEW) as key:
        children = [winreg.EnumKey(key, i) for i in range(winreg.QueryInfoKey(key)[0])]
    for child in children:
        remove_test_key(path + "\\" + child)
    winreg.DeleteKeyEx(REGISTRY, path, VIEW)


def close_launched_editor(job):
    def editors():
        found = []
        def collect(hwnd, _):
            if win32gui.IsWindowVisible(hwnd) and win32gui.GetClassName(hwnd) == "Zed::Window":
                found.append(hwnd)
            return True
        win32gui.EnumWindows(collect, None)
        return found

    wait(editors)
    hwnd, = editors()
    win32gui.PostMessage(hwnd, win32con.WM_CLOSE, 0, 0)
    wait(lambda: job.counts()[0] == 0)


def run_wizard(setup, profile, launch, *, updating=False):
    with DesktopJob(timeout=60, windows=2) as job:
        handle, pid = job.start(setup, ["/CurrentUser"], profile)
        labels = []
        saw_checkbox = False

        def advance(hwnd, _):
            nonlocal saw_checkbox
            if (not win32gui.IsWindowVisible(hwnd) or win32gui.GetClassName(hwnd) != "#32770"
                    or win32process.GetWindowThreadProcessId(hwnd)[1] != pid):
                return True
            boxes = []
            def inspect(child, _):
                if (win32gui.IsWindowVisible(child) and win32gui.GetClassName(child) == "Button"
                        and win32gui.GetWindowText(child).replace("&", "") == "Launch Monapad"):
                    boxes.append(child)
                return True
            win32gui.EnumChildWindows(hwnd, inspect, None)
            if boxes and not saw_checkbox:
                assert not updating
                box, = boxes
                assert win32gui.SendMessage(box, win32con.BM_GETCHECK, 0, 0) == win32con.BST_CHECKED
                if not launch:
                    win32gui.SendMessage(box, win32con.BM_CLICK, 0, 0)
                saw_checkbox = True
            button = win32gui.GetDlgItem(hwnd, win32con.IDOK)
            if button and win32gui.IsWindowEnabled(button) and win32gui.IsWindowVisible(button):
                label = win32gui.GetWindowText(button)
                if label and (not labels or labels[-1] != label):
                    if updating and label.replace("&", "") in {"Close", "Finish"}:
                        return True  # The update must exit without another click.
                    # The wizard may change pages between EnumChildWindows and
                    # reading IDOK. Inspect the checkbox before pressing Finish.
                    if label.replace("&", "") == "Finish" and not saw_checkbox:
                        return True
                    labels.append(label)
                    print(f"Wizard: {label}", flush=True)
                    win32gui.PostMessage(button, win32con.BM_CLICK, 0, 0)
            return True

        while win32event.WaitForSingleObject(handle, 100) == win32con.WAIT_TIMEOUT:
            win32gui.EnumWindows(advance, None)
        assert wait_for_exit(handle) == 0 and labels, labels
        assert saw_checkbox == (not updating), labels
        if launch:
            close_launched_editor(job)
        else:
            assert job.counts()[0] == 0
        print(f"PASS: {'update' if updating else 'fresh install'} wizard, "
              f"checkbox={saw_checkbox}, launched={launch}.", flush=True)


def run(compiler, legacy_directory=None):
    binary = NATIVE.parent / "output/Monapad/Monapad.exe"
    version = tomllib.loads((NATIVE / "Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        target = root / "legacy installation"
        fresh = root / "new installation"
        if legacy_directory:
            # The fixture is optional because redistributing Electron is unnecessary.
            shutil.copytree(legacy_directory, target)
            rows = (NATIVE / "assets/legacy-1.5-files.tsv").read_text(encoding="utf8").splitlines()
            for row in rows:
                checksum, size, name = row.split("\t")
                source = target / name
                assert source.stat().st_size == int(size) and digest(source).hex() == checksum, name
        else:
            target.mkdir()
        assert not ctypes.windll.shell32.IsUserAnAdmin(), "Relaunch verification requires a standard user."
        user_file = target / "user.txt"
        user_file.write_bytes(b"preserve")
        old_runtime = target / "vk_swiftshader_icd.json"
        if not legacy_directory:
            (target / "Monapad.exe").write_bytes(b"old installed executable")
            old_runtime.write_bytes(json.dumps({"file_format_version": "1.0.0", "ICD": {
                "library_path": r".\vk_swiftshader.dll", "api_version": "1.0.5",
            }}).encode("ascii"))
        modified = target / "resources.pak"
        modified.write_bytes(b"locally modified")
        prefix = "Software\\MonapadUpgradeTest-" + uuid.uuid4().hex
        script = (NATIVE / "installer/monapad.nsi").read_text(encoding="utf8")
        script = script.replace('"Software\\', f'"{prefix}\\')
        script = script.replace("$SMPROGRAMS\\Monapad.lnk", "$INSTDIR\\test-shortcut.lnk")
        script = script.replace("SetCompressor /SOLID lzma", "SetCompress off")
        script = script.replace("EXECUTIONLEVEL Highest", "EXECUTIONLEVEL Standard")
        script = script.replace("!insertmacro MULTIUSER_PAGE_INSTALLMODE", "")
        script = "\n".join(line for line in script.splitlines() if "shell32::SHChangeNotify" not in line)
        # Redirect the first-install default away from the user's real Programs folder.
        init = "!insertmacro MULTIUSER_INIT"
        script = script.replace(init, init + '\n  ReadRegStr $0 SHCTX "${INSTALL_KEY}" "InstallLocation"'
                                f'\n  StrCmp $0 "" 0 +2\n  StrCpy $INSTDIR "{fresh}"')
        guard = (f'\n  StrCmp "$INSTDIR" "{target}" +3\n  StrCmp "$INSTDIR" "{fresh}" +2'
                 '\n  Abort "Wrong test directory"')
        for section in ['Section "Monapad"', 'Section "Uninstall"']:
            assert script.count(section) == 1
            script = script.replace(section, section + guard)
        assert "$SMPROGRAMS" not in script and "EXECUTIONLEVEL Highest" not in script
        source = root / "test.nsi"
        source.write_text(f'!cd "{NATIVE / "installer"}"\n' + script, encoding="utf8")
        setup = packaging.compile_installer(compiler, source, binary, root, version)

        install_key = prefix + "\\" + GUID
        with winreg.CreateKeyEx(REGISTRY, install_key, 0, winreg.KEY_WRITE | VIEW) as key:
            winreg.SetValueEx(key, "InstallLocation", 0, winreg.REG_SZ, str(target))
        try:
            with DesktopJob(timeout=60, windows=1) as job:
                args = ["/S", "/CurrentUser"]
                if legacy_directory:
                    # A private desktop has no Explorer. Only exercise the standard
                    # user's relaunch here, so every process stays inside the job.
                    args = ["--updated", "/S", "--force-run"]
                handle, _ = job.start(setup, args, root / "profile")
                assert wait_for_exit(handle, 50) == 0
                handle.Close()
                close_launched_editor(job)
                if legacy_directory:
                    assert all(not (target / row.split("\t")[2]).exists()
                               for row in rows if row.split("\t")[2] != modified.name)
                    print(f"PASS: Electron 1.5 silent update arguments relaunch the native editor; "
                          f"{len(rows)-1} unmodified legacy files removed, modified file retained.", flush=True)
            assert digest(target / "Monapad.exe") == digest(binary)
            assert (target / "test-shortcut.lnk").exists()
            assert not old_runtime.exists() and modified.read_bytes() == b"locally modified"
            with winreg.OpenKey(REGISTRY, prefix + r"\Classes\Monapad.txt\shell\open\command", 0,
                                winreg.KEY_READ | VIEW) as key:
                command = winreg.QueryValueEx(key, None)[0]
                assert command == f'"{target / "Monapad.exe"}" "%1"'
            fallback = prefix + r"\Classes\Applications\Monapad.exe"
            for subkey, expected in [
                (fallback + r"\shell\open\command", command),
                (fallback + r"\DefaultIcon", f'"{target / "icons/file.ico"}",0'),
                (prefix + r"\Classes\Monapad.txt\DefaultIcon", f'"{target / "icons/txt.ico"}",0'),
            ]:
                with winreg.OpenKey(REGISTRY, subkey, 0, winreg.KEY_READ | VIEW) as key:
                    assert winreg.QueryValueEx(key, None)[0] == expected
            assert digest(target / "icons/file.ico") == digest(NATIVE / "installer/icons/env.ico")
            with DesktopJob(timeout=30, windows=2) as job:
                handle, _ = job.start(target / "Uninstall Monapad.exe",
                                      ["/S", "/CurrentUser"], root / "profile")
                assert wait_for_exit(handle, 20) == 0
                # The NSIS uninstaller relaunches itself from the temporary directory.
                deadline = time.monotonic() + 15
                while job.counts()[0] and time.monotonic() < deadline:
                    time.sleep(0.1)
                assert job.counts()[0] == 0
                handle.Close()
            assert set(target.iterdir()) == {user_file, modified} and user_file.read_bytes() == b"preserve"
            try:
                with winreg.OpenKey(REGISTRY, fallback, 0, winreg.KEY_READ | VIEW):
                    raise AssertionError("Application registration survived uninstall")
            except FileNotFoundError:
                pass
            assert not fresh.exists()
            run_wizard(setup, root / "profile", launch=False)
            assert (fresh / "Monapad.exe").is_file()
            run_wizard(setup, root / "profile", launch=True, updating=True)
            with DesktopJob(timeout=45, windows=1) as job:
                previous, pid = job.start(sys.executable, ["-c", "import time; time.sleep(1)"], root / "profile")
                handle, _ = job.start(setup, ["/S", "/CurrentUser", f"/WAITPID={pid}"], root / "profile")
                assert wait_for_exit(previous) == 0 and wait_for_exit(handle, 35) == 0
                close_launched_editor(job)
            print("PASS: native silent update waits for the previous process and launches the editor.", flush=True)
            with DesktopJob(timeout=30, windows=2) as job:
                handle, _ = job.start(fresh / "Uninstall Monapad.exe",
                                      ["/S", "/CurrentUser"], root / "profile")
                assert wait_for_exit(handle, 20) == 0
                wait(lambda: job.counts()[0] == 0)
            run_wizard(setup, root / "profile", launch=True)
        finally:
            remove_test_key(prefix)
        print("PASS: isolated per-user upgrade, registered location, executable hash, association, shortcut and uninstall.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--legacy-directory", type=Path, help="Unpacked Monapad 1.5.0 release")
    args = parser.parse_args()
    run(args.compiler.resolve(), args.legacy_directory)
