"""Migrate an Electron session and recover it again after an interrupted native run."""
from contextlib import closing
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import time

import win32con as key
import win32gui

from editor import ctrl, press, type_text, wait_for_editor
from startup import wait, windows
from windows_job import DesktopJob


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False), encoding="utf8")


def create_fixture(legacy, document, baseline, working):
    notes = legacy / "notes"
    (notes / "Meeting.txt").mkdir(parents=True)
    (notes / "one.txt").write_bytes("手書きの本文".encode())
    (notes / "Meeting.txt/orphan.txt").write_bytes("\n予定\n続き".encode())
    write_json(notes / "notes.json", {"notes": [{"id": "one", "title": "Meeting", "pinned": True}]})
    trash = legacy / "autosave" / "trash-current"
    trash.mkdir(parents=True)
    (trash / "discarded.txt").write_bytes(b"recoverable")
    write_json(trash / "discarded.json", {"name": "Discarded", "kind": "draft"})

    session = legacy / "session"
    blobs = session / "content"
    blobs.mkdir(parents=True)
    (blobs / "working.txt").write_bytes(working.encode())
    (blobs / "baseline.txt").write_bytes(baseline.encode())
    tab = {
        "id": "tab-1", "kind": "file", "path": str(document), "name": document.name,
        "dirty": True, "contentRef": "content/working.txt", "baselineRef": "content/baseline.txt",
        "contentHash": sha256(working.encode()).hexdigest(), "baselineKnown": True,
        "fileBaselineHash": sha256(baseline.encode()).hexdigest(),
        "hasBom": True, "fileBaselineHasBom": True, "eol": "\r\n",
    }
    caret = {"lineNumber": 2, "column": 2}
    tab.update(pinned=True, wordWrap=False, fontSize=17,
               viewState={"cursorState": [{"position": caret, "selectionStart": caret}]})
    sibling = document.with_name("second.txt")
    sibling.write_bytes(b"second pane")
    (blobs / "draft.txt").write_bytes(b"unsaved draft")
    (blobs / "missing.txt").write_bytes(b"working copy with missing original")
    manifest = {"schemaVersion": 1, "revision": 1, "windows": [{
        "id": "main", "activeTabId": "tab-1",
        "editorLayout": {"primaryTabId": "tab-1", "split": {"tabId": "tab-2", "side": "right"},
                         "ratios": {"left": 0.7, "top": 0.5}},
        "tabs": [tab, {"id": "tab-2", "kind": "file", "path": str(sibling)},
                 {"id": "tab-3", "kind": "draft", "dirty": True, "contentRef": "content/draft.txt"},
                 {"id": "tab-4", "kind": "file", "dirty": True, "path": str(document.with_name("lost.txt")),
                  "name": "lost.txt", "contentRef": "content/missing.txt"}],
    }]}
    write_json(session / "manifest-1.json", manifest)
    corrupt = deepcopy(manifest)
    corrupt["revision"] = 2
    corrupt["windows"][0]["tabs"][0]["contentHash"] = "0" * 64
    write_json(session / "manifest-2.json", corrupt)


def checkpoint(profile, name, baseline, marker):
    for path in profile.rglob("db.sqlite"):
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
            if db.execute("SELECT 1 FROM sqlite_master WHERE name='editors'").fetchone():
                rows = db.execute("SELECT buffer_path, saved_baseline, contents FROM editors")
                return any(p and Path(p).name == name and b == baseline and marker in (c or "")
                           for p, b, c in rows)
    return False


def snapshot(directory):
    return {p.relative_to(directory): p.read_bytes() for p in directory.rglob("*") if p.is_file()}


def has_split_and_draft(profile):
    for path in profile.rglob("db.sqlite"):
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
            if not db.execute("SELECT 1 FROM sqlite_master WHERE name='editors'").fetchone():
                continue
            split = db.execute("SELECT 1 FROM panes GROUP BY workspace_id "
                               "HAVING count(*) = 2 AND sum(pinned_count) = 1").fetchone()
            draft = db.execute("SELECT 1 FROM editors WHERE buffer_path IS NULL AND contents = ?",
                               ("unsaved draft",)).fetchone()
            missing = db.execute("SELECT 1 FROM editors WHERE buffer_path IS NULL AND contents = ?",
                                 ("working copy with missing original",)).fetchone()
            proportions = [json.loads(value) for (value,) in db.execute(
                "SELECT flexes FROM pane_groups WHERE flexes IS NOT NULL")]
            overrides = [json.loads(value) for (value,) in db.execute(
                "SELECT view_options FROM editors WHERE view_options IS NOT NULL")]
            imported_zoom = any(isinstance(view, dict) and view.get("wrap") == "none"
                                and abs(view["zoom"] * 15 - 17) < 0.01 for view in overrides)
            if (split and draft and missing and imported_zoom
                    and any(len(f) == 2 and abs(f[0] / sum(f) - 0.7) < 0.001 for f in proportions)):
                return True
    return False


def run(exe):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        legacy, profile, document = root / "legacy", root / "profile", root / "original.txt"
        baseline = "first\r\nshared\r\nlast"
        working = baseline.replace("first", "local")
        disk = b"\xef\xbb\xbf" + baseline.replace("last", "external").encode()
        document.write_bytes(disk)
        create_fixture(legacy, document, baseline, working)
        sources = snapshot(legacy)
        library = profile / "Library"
        with DesktopJob(windows=1) as job:
            _, pid = job.start(exe, [], profile, {"MONAPAD_LEGACY_PROFILE": str(legacy)})
            wait(lambda: (library / "imported-windows.json").is_file())
            assert (library / "Notes/one.txt").read_text(encoding="utf8") == "手書きの本文"
            assert (library / "legacy-notes.json").read_bytes() == (legacy / "notes/notes.json").read_bytes()
            assert (library / "Notes/Meeting.txt/orphan.txt").is_file()
            assert (library / "Recovery/trash-current/Discarded.txt").read_bytes() == b"recoverable"
            assert json.loads((library / "legacy-session.json").read_bytes())["revision"] == 1
            assert document.read_bytes() == disk and snapshot(legacy) == sources
            wait(lambda: windows(pid) and document.name in win32gui.GetWindowText(windows(pid)[0]))
            hwnd = windows(pid)[0]
            wait_for_editor(hwnd, root)
            type_text(hwnd, "席")
            wait(lambda: checkpoint(profile, document.name, baseline.replace("\r\n", "\n"), "s席hared"))
            ctrl(hwnd, "Z")
            wait(lambda: checkpoint(profile, document.name, baseline.replace("\r\n", "\n"), "shared"))
            ctrl(hwnd, key.VK_HOME)
            type_text(hwnd, "追記")
            wait(lambda: checkpoint(profile, document.name, baseline.replace("\r\n", "\n"), "追記")
                 and checkpoint(profile, document.name, baseline.replace("\r\n", "\n"), "local"))
            wait(lambda: has_split_and_draft(profile))
        print("PASS: legacy import, corrupt revision fallback, Notes name collision, trash and dirty checkpoint.")
        print("PASS: legacy split, pinned tab, active tab and untitled draft restored in native panes.")
        # The job has terminated the first instance, just as an interrupted editor would exit.
        document.write_bytes(disk + b" again")
        with DesktopJob(windows=1) as job:
            _, pid = job.start(exe, [], profile)
            wait(lambda: any(document.name in win32gui.GetWindowText(h) for h in windows(pid)))
            hwnd = windows(pid)[0]
            # Restoration sets the window title before focusing the restored pane.
            time.sleep(0.35)
            ctrl(hwnd, key.VK_HOME)
            type_text(hwnd, "再開")
            wait(lambda: checkpoint(profile, document.name, baseline.replace("\r\n", "\n"), "再開"))
            assert document.read_bytes() == disk + b" again"
            assert snapshot(legacy) == sources
            ctrl(hwnd, "P", key.VK_SHIFT, key.VK_LSHIFT)
            time.sleep(0.2)
            type_text(hwnd, "Merge Changes")
            press(hwnd, key.VK_RETURN)
            new_baseline = (disk + b" again").decode("utf-8-sig").replace("\r\n", "\n")
            wait(lambda: checkpoint(profile, document.name, new_baseline, "external again"))
            assert document.read_bytes() == disk + b" again"
            ctrl(hwnd, "S")
            wait(lambda: "local" in document.read_text(encoding="utf-8-sig"))
            result = document.read_bytes()
            assert result.startswith(b"\xef\xbb\xbf") and b"\r\n" in result
            assert b"external again" in result and "追記".encode() in result
        print("PASS: native crash recovery retains the saved baseline and leaves external bytes intact.")
        print("PASS: three-way merge after restart includes both edits and writes disk only on Save.")


def recovery_history(exe):
    with tempfile.TemporaryDirectory() as tmp, DesktopJob(windows=1, timeout=35) as job:
        root = Path(tmp)
        profile = root / "profile"
        library = profile / "Library"
        (library / "Notes").mkdir(parents=True)
        backup = library / "Recovery/Discarded/Needle.txt"
        backup.parent.mkdir(parents=True)
        backup.write_bytes(b"private recovery")
        ordinary = root / "NeedleOriginal.txt"
        ordinary.write_bytes(b"ordinary")
        history = library / "recent-documents.json"
        write_json(history, [str(backup), str(ordinary)])
        seed = root / "seed.txt"
        seed.write_bytes(b"seed")
        # An older session may even have the recovery source open in another tab.
        _, pid = job.start(exe, [backup, seed], profile)
        wait(lambda: windows(pid) and seed.name in win32gui.GetWindowText(windows(pid)[0]))
        hwnd = windows(pid)[0]
        wait_for_editor(hwnd, root)
        wait(lambda: str(seed) in json.loads(history.read_bytes()))
        assert str(backup) not in json.loads(history.read_bytes())
        ctrl(hwnd, "P")
        time.sleep(.3)
        type_text(hwnd, "Needle")
        time.sleep(.25)
        press(hwnd, key.VK_RETURN)
        wait(lambda: ordinary.name in win32gui.GetWindowText(hwnd))
        assert backup.read_bytes() == b"private recovery"
        print("PASS: Ctrl+P skips recovery sources in existing history and open tabs, "
              "and still finds ordinary documents.")


if __name__ == "__main__":
    recovery_history(Path(sys.argv[1]))
    run(Path(sys.argv[1]))
