# Developing Monapad

Start with the [behavior and ownership guide](ARCHITECTURE.md). Run the
commands below from the repository root. Use UTF-8 without a BOM for new text
files. Preserve existing line endings, Markdown hard breaks and patch context.

## Fast checks

```powershell
python native/check.py source
```

Python 3.11+ and Git suffice. This checks catalog keys and placeholders,
the patch inventory and cache behavior, local documentation paths, test
registration, installer icons and the package version in the lockfile.
The [CI workflow](../.github/workflows/checks.yml) runs this same command on
Linux. It uses a small temporary Git tree for patch tests. Applying the real
series to Zed and exercising Windows behavior require the native build.

## Windows build

Install Rust through rustup with the x64 MSVC target, Visual Studio C++ desktop
tools including CMake and a Windows SDK. Install pywin32 and Pillow in the
Python environment used for GUI tests.

```powershell
python native/build.py --release
python native/build.py --release --test
python native/check.py gui startup editor
```

The first command builds the optimized application in
`output/Monapad/Monapad.exe` and the helper in `output/installer-tools/`.
Save any open work in the development copy first. The builder may request
that the exact executable it replaces close. The second command runs the Rust
tests and catalog check. It does not refresh the executable used by GUI tests.

For a complete application check use `python native/check.py full`. It runs
the source checks, release build, Rust tests and all GUI scripts in sequence.
The first failure stops the run. Packaging and upgrade have separate steps.

## Working with the Zed checkout

[build.py](../native/build.py) pins the upstream Git revision. The first build
fetches Zed and dependencies. The checkout in
`%LOCALAPPDATA%\MonapadNative\zed-<short-revision>` supplies the Rust toolchain
selection and Cargo workspace. Cargo uses [the committed lockfile](../native/Cargo.lock)
with `--locked`. Keep source changes under [native](../native/).

1. Prefer existing APIs. For an upstream change, inspect the pinned source
   and preceding patches that touch the same code. Generate the diff against
   that state in a disposable checkout. Exclude unrelated upstream changes.
2. Give the patch a descriptive name in [patches](../native/patches/).
   Use UTF-8 unified diffs with `a/` and `b/` paths relative to Zed's root.
   The builder supports edits and additions. Split out renames or deletions
   for explicit build support before introducing them.
3. List its relative filename once in [series](../native/patches/series),
   after its prerequisites. Order comes from the list. Keep it free of
   comments and blank lines. Remove the entry when removing a patch.
4. Run the source checks, rebuild and run the affected scenarios. For a
   revision change, review the upstream toolchain, lockfile, patch contexts
   and license notices together. Run the full suite including startup.

[zed_workspace.py](../native/zed_workspace.py) stages the affected blobs from
the pinned revision and applies the entire series before replacing patched
sources. A failed hunk identifies its patch. Fix the source diff or order.
The build regenerates `crates/monapad_native` and moves obsolete files from
its managed input directories to the cache's `.git/monapad-obsolete-*`.
For a clean comparison, keep the old cache and use a fresh cache directory.
Avoid concurrent builds against the same checkout.

## Selecting GUI tests

`python native/check.py gui` runs every GUI scenario against the existing
release. Append any names below to select a subset. Rebuild after source
changes. A new GUI script belongs in [the runner](../native/check.py) and
this table. Keep non-GUI unit tests in `native/tests/test_*.py`.

| Change | GUI scenarios |
| --- | --- |
| Launch, arguments, forwarding, Zed revision | `startup` |
| Editing, save, undo, splits and transfers | `editor` |
| Markdown, outlines and preview | `formatting preview` |
| Import, interrupted sessions, closed tabs and discarded drafts | `recovery reopen` |
| Notes tree, autosave, recent files, search and excerpts | `notes search` |
| External changes, missing files and comparison | `editor disk_view merge recovery` |
| Shortcuts and translated UI | `keymap localization` |
| Window controls, menus, themes, gutters and zoom | `shell appearance gutter zoom` |
| Editor padding, scrollbar range, markers and minimap | `scrollbar appearance` |
| Tab movement, detach and mixed-DPI displays | `tab_drag display_scale` |

The runner invokes the scripts in [native/tests](../native/tests/). For
example, `python native/tests/editor.py output/Monapad/Monapad.exe` runs
the editor scenario directly. The display-scale script reports a skip
(exit 77) without two monitors at different scales. Record skips separately.

All GUI tests must use temporary profiles and documents through
[DesktopJob](../native/tests/windows_job.py). It creates a private Windows
desktop, launches suspended, assigns the bounded Job Object and resumes.
Keep process, memory, window and watchdog limits active. Abort on containment
failure. Never switch the input desktop or drive a running user instance.
An ordinary launch, including `--run`, shares the user's profile.

## Installer and updates

Start with a fresh release build. With NSIS 3 and 7-Zip available, run

```powershell
python native/installer/package.py
python native/tests/package.py --seven-zip "C:\Program Files\7-Zip\7z.exe"
python native/tests/upgrade.py "C:\Program Files (x86)\NSIS\makensis.exe"
```

Adjust executable paths as needed. The packager accepts `--compiler` and
writes both installers and `latest.yml` under `output/installer/`. The package
test verifies the actual payload, identical copies and manifest. The upgrade test uses a
temporary directory and registry key. Add `--legacy-directory <unpacked-1.5.0>`
to exercise the complete legacy payload and silent relaunch.

Use the package version in [Cargo.toml](../native/Cargo.toml) for the binary,
installer and manifest. Include **both** `Monapad-Setup-<version>.exe` and
`Monapad-Setup.exe` in every release alongside `latest.yml` and the matching
source archive. The updater requires the versioned filename. The
[permanent download](https://github.com/sheetau/monapad/releases/latest/download/Monapad-Setup.exe)
uses the exact case of the stable copy. Verify both asset digests after publication.

Review the release notes, download links, license
notices and verification results before publishing. Keep local profiles,
captures, logs and generated binaries out of source commits.
