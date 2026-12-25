use gpui::{App, Global};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
use workspace::Workspace;

const LIMIT: usize = 24;
const FILE: &str = "recent-documents.json";

struct History(Vec<PathBuf>);
impl Global for History {}

pub fn include_document(path: &Path) -> bool {
    outside_recovery(path, &crate::import::library().join("Recovery"))
}

fn outside_recovery(path: &Path, recovery: &Path) -> bool {
    // Windows history can contain different casing and extended-length paths.
    let path = util::paths::SanitizedPath::new(path).as_path();
    let normalized;
    let path = if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        normalized = util::paths::normalize_path(path);
        normalized.as_path()
    } else {
        path
    };
    let mut parts = path.components();
    !util::paths::SanitizedPath::new(recovery)
        .as_path()
        .components()
        .all(|expected| {
            parts
                .next()
                .is_some_and(|part| part.as_os_str().eq_ignore_ascii_case(expected.as_os_str()))
        })
}

pub fn import(
    root: &Path,
    values: &crate::legacy_settings::Values,
    notes: &HashMap<String, PathBuf>,
) -> anyhow::Result<()> {
    let rows: Vec<Value> = values
        .get("recentFiles")
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let mut paths = Vec::new();
    for row in rows {
        let path = if row["type"] == "note" {
            row["noteId"].as_str().and_then(|id| notes.get(id).cloned())
        } else {
            row.as_str()
                .or_else(|| row["path"].as_str())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        if let Some(path) = path
            && include_document(&root.join(&path))
            && !paths.contains(&path)
        {
            paths.push(path);
        }
        if paths.len() == LIMIT {
            break;
        }
    }
    fs::write(root.join(FILE), serde_json::to_vec(&paths)?)?;
    Ok(())
}

pub fn initialize(cx: &mut App) {
    cx.set_global(workspace::LocalSaveDirectory(save_directory));
    let library = crate::import::library();
    let paths: Vec<PathBuf> = fs::read(library.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    cx.set_global(History(
        paths
            .into_iter()
            .map(|p| library.join(p))
            .filter(|path| include_document(path))
            .take(LIMIT)
            .collect(),
    ));
}

fn save_directory(cx: &App) -> PathBuf {
    let library = crate::import::library();
    cx.global::<History>()
        .0
        .iter()
        .map(PathBuf::as_path)
        .filter(|path| !path.starts_with(&library))
        .filter_map(Path::parent)
        .find(|parent| parent.is_dir())
        .map(Path::to_owned)
        .or_else(|| dirs::document_dir().filter(|dir| dir.is_dir()))
        .or_else(dirs::home_dir)
        .unwrap_or_default()
}

pub fn record(workspace: &Workspace, cx: &mut App) {
    let Some(editor) = workspace.active_item_as::<editor::Editor>(cx) else {
        return;
    };
    let Some(path) = editor
        .read(cx)
        .buffer()
        .read(cx)
        .as_singleton()
        .and_then(|b| b.read(cx).file()?.as_local().map(|file| file.abs_path(cx)))
    else {
        return;
    };
    if !include_document(&path) {
        return;
    }
    let history = &mut cx.global_mut::<History>().0;
    if history.first() == Some(&path) {
        return;
    }
    history.retain(|p| p != &path);
    history.insert(0, path);
    history.truncate(LIMIT);
    let persist = || -> anyhow::Result<()> {
        let library = crate::import::library();
        let mut staged = tempfile::NamedTempFile::new_in(&library)?;
        serde_json::to_writer(&mut staged, history)?;
        staged.persist(library.join(FILE))?;
        Ok(())
    };
    if let Err(error) = persist() {
        let _ = fs::write(
            crate::import::library().join("recent-documents-error.log"),
            error.to_string(),
        );
    }
}

gpui::actions!(monapad, [OpenRecentFile]);

pub fn install(ws: &mut Workspace) {
    ws.register_action(|_, _: &OpenRecentFile, window, cx| {
        window.dispatch_action(Box::new(workspace::ToggleFileFinder::default()), cx);
    });
}

pub fn paths(cx: &App) -> Vec<PathBuf> {
    cx.global::<History>().0.clone()
}

#[test]
fn only_private_recovery_paths_are_excluded() {
    let root = Path::new(r"C:\profile\Library\Recovery");
    for name in [
        r"c:\PROFILE\Library\Recovery\Discarded\old.txt",
        r"\\?\C:\profile\Library\Recovery\Window 1\draft.txt",
        r"C:\profile\Library\Recovery",
        r"C:\profile\Library\Notes\..\Recovery\old.txt",
    ] {
        assert!(!outside_recovery(Path::new(name), root));
    }
    for name in [
        r"C:\profile\Library\Recovery Notes\mine.txt",
        r"C:\profile\Library\Notes\Recovery\mine.txt",
        r"C:\other\Library\Recovery\mine.txt",
    ] {
        assert!(outside_recovery(Path::new(name), root));
    }
}
