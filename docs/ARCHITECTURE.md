# Monapad architecture and behavior

Use this guide to locate a change and identify the state it must preserve. The
[Windows guide](../native/README.md) describes user actions. The
[development guide](DEVELOPMENT.md) maps those actions to regression tests.

## Ownership

Monapad is a Rust application in a pinned Zed workspace. GPUI owns rendering
and event delivery. Zed supplies buffers, undo, editors, panes, workspaces and
session storage. Monapad selects the features to initialize and owns their
behavior as a notebook.

| Change | Start here |
| --- | --- |
| Profile selection, launch forwarding, updates | [main.rs](../native/src/main.rs), [instance.rs](../native/src/instance.rs), [updates.rs](../native/src/updates.rs) |
| Services, windows and workspace setup | [app.rs](../native/src/app.rs), [notebook.rs](../native/src/notebook.rs), [windows.rs](../native/src/windows.rs) |
| Documents, Notes and titles | [writing.rs](../native/src/writing.rs), [note_actions.rs](../native/src/note_actions.rs), [note_titles.rs](../native/src/note_titles.rs) |
| Language registration, parsing and editing | [languages.rs](../native/src/languages.rs), [grammar](../native/grammar/), [folding.rs](../native/src/folding.rs), [formatting.rs](../native/src/formatting.rs), [japanese.rs](../native/src/japanese.rs) |
| Actions and presentation | [shell.rs](../native/src/shell.rs), [palette.rs](../native/src/palette.rs), [keymap.rs](../native/src/keymap.rs), [preferences.rs](../native/src/preferences.rs) |
| File associations, packaging and migration helper | [installer](../native/installer/), [build.rs](../native/build.rs), [bin](../native/src/bin/) |

Prefer a named module in [native/src](../native/src/) for product policy.
Use existing Zed actions, extension points and views. When behavior requires
access to upstream internals, isolate that change in the [patch series](../native/patches/series).
For example, [saved-baseline.patch](../native/patches/saved-baseline.patch)
connects buffer state to persistence. The choice of how to resolve an overlap
belongs in [merge.rs](../native/src/merge.rs).

## Launch and restoration

1. Handle internal arguments before opening windows. Acquire one instance per
   profile. A second launch forwards paths to the owner of that profile.
2. The default profile is `%APPDATA%\monapad\native`. Development and installed
   copies share it. Setting `MONAPAD_PROFILE` selects a separate profile and
   disables implicit legacy import. Migration tests supply a synthetic
   `MONAPAD_LEGACY_PROFILE`.
3. [Import](../native/src/import.rs) prepares the library before the first
   workspace opens. Preserve existing native paths, imported note IDs and the
   original legacy data. [Legacy settings](../native/src/legacy_settings.rs)
   are read from a copy.
4. [Restore](../native/src/restore.rs) coordinates close and startup decisions.
   [Session layout](../native/src/session_layout.rs) carries window, pane and
   tab state. Respect the selected startup mode, confirmation for additional
   groups of three windows and the profile limit of twelve live windows.

## Document state

Keep three independent values for a file-backed edit. The **working copy** is
the buffer including unsaved edits. The **saved baseline** is the revision the
edit started from. **Disk** is the current content at the original path and
may be absent. An empty working copy is valid data. A session backup records
recoverable edits without saving the document.

| Event | Required result |
| --- | --- |
| Disk matches the working copy after an external change | Clear the warning and dirty state without writing or replacing undo history. |
| Disk returns to the baseline while local edits remain | Clear the warning and keep the local edits dirty. |
| Both sides diverge | Preserve both versions. Compare in the current tab. Reload asks before replacing dirty text. |
| Merge | Use the baseline for a three-way merge. Preserve both sides of overlaps, working text first. Only Save writes the result. |
| Path disappears | Keep the buffer and warn. Save can recreate the original path. Save As can choose another. Recheck conflicts if the path returns. |
| Transfer or crash recovery | Retain working text and baseline separately. Recheck disk before resolving an external change. A live tab transfer also retains undo history. |

[disk_state.rs](../native/src/disk_state.rs) reconciles changes using encoding,
BOM, line endings and the final newline. Ignore superseded asynchronous results.
Use [DiskActions](../native/src/disk.rs) for command availability across menus,
tabs and the [comparison toolbar](../native/src/disk_toolbar.rs). Search and
bookmark excerpts operate on their source buffers. Edits made only through an
excerpt must survive restoration.

## Notes, drafts and formatting

- New managed Notes have UUID filenames. The first nonblank line provides
  the display title. Changing the title must preserve identity. An ordinary
  Save As remembers the last external folder independently of the library.
- Explicitly discarded drafts have protected copies in `Library/Recovery/Discarded`.
  [Reopen](../native/src/recovery.rs) creates an independent untitled buffer at
  the recorded pane position, respecting pinned tabs. Undo must not erase the
  initial restored text. Save asks for a destination. [Recent documents](../native/src/recent.rs)
  and Quick Open exclude the profile's Recovery tree.
- Markdown and Monapad use separate format-on-save preferences, both initially
  off. Manual formatting and explicit saves use editor transactions. Background
  Note saves preserve typed text. Keep fenced code, mixed two-space and backslash
  hard breaks, outline indentation and the outline's final newline.

## Interaction and privacy

Reuse [shared geometry](../native/src/design.rs), [theme roles](../native/src/themes.rs)
and [catalog keys](../native/locales/README.md). Route menus, shortcuts and the
palette through the same action. Keep editor focus during caption drags and use
Zed's Windows caption buttons with their native symbol fonts. Give the tab
strip its full inset below the top frame pixel. Align the caption buttons
with the tab faces at the bottom and round only the minimize button's lower
left corner to the tab radius. Extend maximized tab targets to the top edge.

Keep [tab placement](../native/src/tab_strip.rs), [drag targeting](../native/src/tab_drag.rs)
and the [drag preview](../native/src/tab_ghost.rs) consistent across window
scales. Snap each edge of the captured tab with the source window's GPUI
pixel rounding. Preserve its original pixels and pointer grip throughout the
drag. Across windows use the destination's coordinates for both the preview
and the drop. Tab strips accept insertions. Editor bodies reuse Zed's split
overlay and edge directions. Where Zed would merge, split on the pointer's
side of the receiving pane's midpoint (right at the midpoint). Keep the
source tab hidden during a move even over forbidden targets. Remove the
source item only after the receiving pane owns the live item.

Editor text zoom, global font size and [pane zoom](../native/src/pane_zoom.rs)
have independent scopes.

Use the editor's maximum scroll position for the scrollbar, markers and
minimap. The full track includes the top inset in both normal and focused
panes. With no scroll travel the thumb fills the track. Refresh cached
markers when the distance per display row changes, even at fixed window size.

Session data can contain private text and paths. Use synthetic documents in
fixtures and reports. Changes to [sharing](../native/src/share.rs), update
requests or stored data should include a review of [Privacy](../PRIVACY.md).
