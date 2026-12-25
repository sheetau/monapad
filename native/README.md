# Monapad for Windows

Monapad 2.0.0 is a native Rust and GPUI text editor. Additional files passed to the application open in tabs in the running instance for that profile. Ctrl+N opens a new window. Ctrl+Alt+N moves the active tab and its undo history to another window.

Open Keyboard shortcuts from the main menu or command palette, or press Ctrl+K followed by Ctrl+S. Search for a command or record keystrokes to find its bindings. Use the pencil to change a shortcut, or Edit in JSON to open the underlying keymap.

## Build

From the repository root run `python native/build.py --release`. The Windows executable is written to `output/Monapad/Monapad.exe`. The build requires Python 3.11 or later, Git, Rust for x64 MSVC, Visual Studio C++ desktop tools with CMake and a Windows SDK. The first build downloads the [pinned Zed workspace](https://github.com/zed-industries/zed/tree/2f808b3c2de049ecfdbad0fdb26763cebfcaa3b4) and Rust dependencies into the build cache. The native crate links Zed's GPL editor under GPL-3.0-or-later.

See the [translation guide](locales/README.md) for catalog keys, terminology sources and UI checks.

## Verification

Run from the repository root on Windows. The GUI tests require pywin32 and Pillow.

```powershell
python native/build.py --release --test
python native/tests/locales.py
python native/tests/localization.py output/Monapad/Monapad.exe
python native/tests/startup.py output/Monapad/Monapad.exe
python native/tests/editor.py output/Monapad/Monapad.exe
python native/tests/formatting.py output/Monapad/Monapad.exe
python native/tests/recovery.py output/Monapad/Monapad.exe
python native/tests/notes.py output/Monapad/Monapad.exe
python native/tests/search.py output/Monapad/Monapad.exe
python native/tests/preview.py output/Monapad/Monapad.exe
python native/tests/shell.py output/Monapad/Monapad.exe
python native/tests/appearance.py output/Monapad/Monapad.exe
python native/tests/gutter.py output/Monapad/Monapad.exe
python native/tests/keymap.py output/Monapad/Monapad.exe
python native/tests/reopen.py output/Monapad/Monapad.exe
python native/tests/zoom.py output/Monapad/Monapad.exe
python native/tests/tab_drag.py output/Monapad/Monapad.exe
python native/tests/display_scale.py output/Monapad/Monapad.exe
python native/tests/merge.py output/Monapad/Monapad.exe
python native/tests/disk_view.py output/Monapad/Monapad.exe
```

The display-scale test exercises a tab transfer between two monitors with different Windows scale factors when available. The GUI tests use temporary profiles and private, noninteractive desktops. The runner silences Monapad’s system bell and native dialog notifications for its child processes. A Job Object bounds the test processes and their memory. A watchdog stops the job if the editor exceeds the expected window count or the test deadline. Startup checks cover internal options, simultaneous launches and forwarding. Recovery checks open synthetic legacy data, interrupt the native editor, alter the disk file and verify that both sides of the next three-way merge survive.

## Installer

For a first-time installation, the final page offers **Launch Monapad**, selected by default. Updating an existing installation starts the new editor automatically when setup completes.

With NSIS 3 on PATH, run `python native/installer/package.py`. Use `--compiler <makensis.exe>` to select a specific compiler. The build produces the installer and update manifest in `output/installer/`. Check the packaged payload with `python native/tests/package.py --seven-zip <7z.exe>`. Run `python native/tests/upgrade.py <makensis.exe>` to exercise installation, upgrade and uninstall under a temporary directory and registry key. Pass `--legacy-directory <unpacked-1.5.0>` to verify the complete legacy payload and the silent update-and-relaunch path.

## Editing and recovery

Ctrl+T creates a tab in Monapad language mode. Unsaved tabs suggest a .txt filename. Save As starts in the most recent ordinary document folder, or the Windows Documents folder on first use. Managed Notes save in the Notes library. Markdown files use their own syntax colors and formatter. Ctrl+O opens a file. Ctrl+S saves it. Ctrl+\ splits the pane to the right. The top-left Monapad menu opens Notes, settings, sharing and disk comparison. Theme selection and Japanese word segmentation are in Settings. F1 opens the localized Monapad command palette.

Use **Edit → Format document** (Shift+Alt+F) to format a Markdown file or Monapad note. Both languages use the embedded dprint Markdown formatter for lists, tables and inline text. In Monapad, each outline level keeps its indentation, including tabs. Subtext after `-#` supports inline Markdown. Formatting keeps fenced code and both two-space and backslash hard breaks. Monapad outlines keep their original final newline. Settings has a separate format-on-save switch for each language. Both start off. Managed Notes are formatted on an explicit save when enabled. Background saves preserve the text as typed.

Ctrl+Shift+V opens the native Markdown preview for Markdown files and Monapad notes. Ctrl+K followed by V opens it in a split. The status bar offers the same preview with the eye button and Alt-click. Use the magnifier there to find text in the current editor, or Search in the sidebar to search tabs and Notes.

Use Ctrl+Alt+D to compare a saved file with disk in its current tab. The comparison toolbar offers Reload from disk and Merge Changes. Reload asks before replacing unsaved edits. Merge combines the changes in the working copy. For an overlap it keeps the working text first, followed by the disk text. Ctrl+S writes the result to disk. During comparison, the icon on the left of the tab returns to the editor. An external change replaces that icon with a warning menu for comparison, merge and reload. The file tab context menu offers the same commands. The status bar keeps its comparison toggle and shows the warning next to the path.

If the working copy and the file on disk converge after an external change, Monapad clears the warning and unsaved indicator without writing the file. If disk returns to the last saved revision while local edits remain, only the warning clears. The comparison uses the buffer encoding, BOM, line endings and final newline. Ordinary edits and Undo use Zed’s change tracking.

On Windows, a document opened as a single file follows its original path. If the file is moved or deleted, the tab title changes to the warning color and the editor keeps the text. Press Ctrl+S to recreate the file at its original path, or choose Save As from the warning icon to save elsewhere. If a file returns at that path, Monapad checks it against the working copy and the last saved version. A conflicting revision still requires a decision before overwriting.

Drag the menu button right to open the sidebar or left to close it. Drag a tab to an editor edge to split the pane, to another window to insert it, or outside the window to detach it. Outside its tab strip, a translucent copy of the tab follows the pointer. An arrow with a dotted rectangle indicates a move into an existing pane or window. A plus on the rectangle indicates that releasing the tab opens it in a new window. A prohibited cursor indicates that dropping there is unavailable. Ctrl+mouse wheel and Ctrl+plus/minus zoom the current editor. Ctrl+0 restores 100%. The font size in Settings applies across editors. Zoom In on the status bar expands the current pane, including its search or comparison toolbar. The title bar places Zoom Out on the left, followed by the active document title and its optional tab path. The window controls stay on the right, above the toolbar. Zoom Out restores the layout.

Settings → Display → File type icons controls file icons in document tabs and file headers in search results and bookmarks. It defaults to on. A disk warning or comparison takes the tab icon's place while active.

Settings offers three startup modes. All windows restores the previous session. Last window restores one window. Empty window starts fresh and asks about unsaved changes when closing. A window closed separately while others remain prompts for changes that would otherwise be lost. A search or bookmark excerpt uses the source document's save and recovery behavior. If the only edit is in an excerpt, its source opens as a document on restoration.

On first launch the installed application imports legacy Notes, recoverable text and the last valid 1.x session into `%APPDATA%\monapad\native\Library`. The import also reads supported preferences, recent files, pinned tabs and split positions. The source profile stays available to the earlier application. Under `Library`, new Notes use UUID filenames. Import preserves the original note IDs and folders. Existing native notes retain their paths. The first nonblank line supplies the displayed title, including the tooltip in the Notes list. Recovery contains imported working copies and backups when available. Explicitly discarded unsaved drafts are stored under `Recovery/Discarded`. Ctrl+Shift+T reopens the last closed item in the active pane. Session restoration asks before opening each additional group of three windows. The application enforces a ceiling of twelve live windows per profile.

Ctrl+P excludes files inside the profile’s `Library/Recovery` folder. Ctrl+Shift+T restores a discarded draft as an unsaved tab at its previous position. Ctrl+S then asks where to save it. The original recovery copy remains in `Recovery/Discarded` across restarts. Use the Recovery folder command to inspect these files.

The backup icon reports the session copy of unsaved edits. Its tooltip reports the current state. The icon fades to a new color only after the state settles.

### Development session

Run `python native/build.py --release --run` from the repository root to build and open the optimized editor directly from Cargo's cache. Development, standalone and installed copies share settings, Notes and sessions in `%APPDATA%/monapad/native`. Opening a file from any of them forwards it to the copy already running with that profile. A build closes an open copy at the exact executable path it needs to replace. Tests use a separate disposable profile and a bounded private desktop.
