//! Managed notes use their first line for display, search and sorting. Their
//! stable backing paths remain the identity used by Zed's file operations.
use gpui::{App, AppContext, Entity, Window};
use language::Buffer;
use project_panel::EntryCustomization;
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

const NOTE_ICON: ui::IconName = ui::IconName::Notepad;

fn title(chars: impl Iterator<Item = char>) -> Option<String> {
    let title: String = chars
        .skip_while(|c| c.is_whitespace() || *c == '\u{feff}')
        .take_while(|c| !matches!(c, '\r' | '\n'))
        .collect();
    let title = title.trim_end();
    (!title.is_empty()).then(|| title.to_owned())
}

pub fn buffer_title(buffer: &Buffer) -> Option<String> {
    title(buffer.chars_at(0usize))
}

pub fn is_note(path: &Path) -> bool {
    path.starts_with(crate::import::notes())
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("txt") || e.eq_ignore_ascii_case("monapad"))
}

fn disk_title(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .find_map(|line| title(line.chars()))
}

// Sorting and the finder run on background executors. Reuse the first line until
// the worktree reports a different file revision.
fn saved_title(root: &Path, entry: &worktree::Entry) -> Option<String> {
    use std::{
        collections::HashMap,
        sync::{LazyLock, Mutex},
    };
    type Revision = (Option<fs::MTime>, u64);
    static TITLES: LazyLock<Mutex<HashMap<PathBuf, (Revision, String)>>> =
        LazyLock::new(Default::default);
    let path = root.join(entry.path.as_std_path());
    if !entry.is_file() || !is_note(&path) {
        return None;
    }
    let revision = (entry.mtime, entry.size);
    if let Some((stamp, name)) = TITLES.lock().ok()?.get(&path)
        && *stamp == revision
    {
        return Some(name.clone());
    }
    let name = disk_title(&path).unwrap_or_else(|| crate::locale::text("menu.newNote").into());
    TITLES.lock().ok()?.insert(path, (revision, name.clone()));
    Some(name)
}

#[derive(Default)]
struct CachedTitle {
    source: Option<(PathBuf, Option<fs::MTime>, u64)>,
    title: Option<String>,
}

fn display_name(
    root: &Path,
    entry: &worktree::Entry,
    buffer: Option<Entity<Buffer>>,
    window: &mut Window,
    cx: &mut App,
) -> Option<String> {
    let path = root.join(entry.path.as_std_path());
    if !entry.kind.is_file() || !is_note(&path) {
        return None;
    }
    let fallback = || Some(crate::locale::label("menu.newNote").to_string());
    if let Some(buffer) = buffer {
        return buffer_title(buffer.read(cx)).or_else(fallback);
    }
    let state = window.use_keyed_state(("note-title", entry.id.to_proto()), cx, |_, _| {
        CachedTitle::default()
    });
    let source = (path.clone(), entry.mtime, entry.size);
    if state.read(cx).source.as_ref() != Some(&source) {
        state.update(cx, |cache, _| {
            cache.source = Some(source.clone());
            cache.title = None;
        });
        let task =
            cx.background_spawn(async move { disk_title(&source.0).map(|title| (source, title)) });
        let weak = state.downgrade();
        cx.spawn(async move |cx| {
            if let Some((source, title)) = task.await {
                let _ = weak.update(cx, |cache, cx| {
                    if cache.source.as_ref() == Some(&source) {
                        cache.title = Some(title);
                        cx.refresh_windows();
                    }
                });
            }
        })
        .detach();
    }
    state.read(cx).title.clone().or_else(fallback)
}

fn finder_documents(
    project: &project::Project,
    cx: &App,
) -> gpui::Task<file_finder::LocalDocuments> {
    let history = crate::recent::paths(cx);
    let root = crate::import::notes();
    let tree = project
        .visible_worktrees(cx)
        .find(|tree| tree.read(cx).abs_path().as_ref() == root)
        .map(|tree| tree.read(cx).snapshot());
    let mut notes = std::collections::BTreeMap::new();
    let directory = |path: &Path| crate::tab_strip::directory_hint(path).unwrap_or_default();
    for buffer in project.opened_buffers(cx) {
        let buffer = buffer.read(cx);
        if let Some(path) = buffer
            .file()
            .and_then(|f| f.as_local())
            .map(|f| f.abs_path(cx))
            && is_note(&path)
        {
            let name =
                buffer_title(buffer).unwrap_or_else(|| crate::locale::text("menu.newNote").into());
            notes.insert(path.clone(), (name, directory(&path)));
        }
    }
    cx.background_spawn(async move {
        if let Some(tree) = tree {
            for entry in tree.files(false, 0) {
                let path = root.join(entry.path.as_std_path());
                if !notes.contains_key(&path)
                    && let Some(title) = saved_title(&root, entry)
                {
                    notes.insert(path.clone(), (title, directory(&path)));
                }
            }
        }
        let history = history
            .into_iter()
            .filter(|path| notes.contains_key(path) || path.is_file())
            .collect();
        file_finder::LocalDocuments { history, notes }
    })
}

fn document_title(project: &project::Project, path: &project::ProjectPath, cx: &App) -> Option<String> {
    let absolute = project.absolute_path(path, cx)?;
    if !is_note(&absolute) {
        return None;
    }
    let entry = project.entry_for_path(path, cx);
    if entry.is_some_and(|entry| !entry.is_file()) {
        return None;
    }
    let name = if let Some(buffer) = project.get_open_buffer(path, cx) {
        buffer_title(buffer.read(cx))
    } else if let Some(entry) = entry {
        let tree = project.worktree_for_id(path.worktree_id, cx)?;
        saved_title(&tree.read(cx).abs_path(), entry)
    } else {
        disk_title(&absolute)
    };
    Some(name.unwrap_or_else(|| crate::locale::text("menu.newNote").into()))
}

pub fn initialize(cx: &mut App) {
    cx.set_global(file_finder::LocalDocumentSource {
        load: finder_documents,
        include: crate::recent::include_document,
        directory: crate::tab_strip::directory_hint,
        note_icon: NOTE_ICON,
    });
    cx.set_global(workspace::DocumentTitle {
        title: document_title,
        icon: NOTE_ICON,
        filename: crate::import::filename,
    });
    cx.set_global(EntryCustomization {
        sidebar_label: || crate::locale::text("shell.sidebar"),
        display_name,
        protect_filename: is_note,
        duplicate_managed_file: || Box::new(crate::note_actions::DuplicateNote),
        label_size: crate::design::label_size(),
        row_height: gpui::px(crate::design::ROW),
        row_hover_opacity: crate::design::ROW_HOVER_OPACITY,
        row_radius: gpui::px(crate::design::RADIUS),
        row_inset: gpui::px(crate::design::INSET),
        note_icon: NOTE_ICON,
        sort_name: saved_title,
        row_padding: gpui::px(crate::design::ROW_PADDING),
        menu: |menu, path, _| {
            if !is_note(path) || !path.is_file() {
                return menu;
            }
            use crate::locale::label;
            menu.action(
                label("sidePanel.copyText"),
                Box::new(crate::note_actions::CopyNoteText),
            )
            .action(
                label("sidePanel.duplicate"),
                Box::new(crate::note_actions::DuplicateNote),
            )
            .action(
                label("sidePanel.convertToUntitled"),
                Box::new(crate::note_actions::ConvertNoteToUntitled),
            )
            .action(
                label("sidePanel.convertToFile"),
                Box::new(crate::note_actions::ConvertNoteToFile),
            )
            .separator()
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_title_retains_the_end_of_long_unicode_names() {
        let name = "日本語".repeat(60) + "末尾";
        let body = format!("\u{feff}\n  {name}  \r\n本文");
        assert_eq!(title(body.chars()).as_deref(), Some(name.as_str()));
    }
}
