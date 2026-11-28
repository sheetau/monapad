//! First launch imports into a staged library. Existing Electron data is read-only.
use crate::session_layout::{Layout, StartupWindow, TabView};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema_version: u32,
    revision: u64,
    last_active_window_id: Option<String>,
    windows: Vec<Window>,
}
#[derive(Deserialize)]
struct Window {
    id: String,
    #[serde(rename = "activeTabId")]
    active: Option<String>,
    #[serde(default, rename = "editorLayout")]
    layout: Layout,
    #[serde(default)]
    order: i64,
    tabs: Vec<Tab>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tab {
    #[serde(flatten)]
    view: TabView,
    kind: String,
    name: Option<String>,
    path: Option<PathBuf>,
    note_id: Option<String>,
    content_ref: Option<String>,
    content_hash: Option<String>,
    baseline_ref: Option<String>,
    file_baseline_hash: Option<String>,
    #[serde(default)]
    dirty: bool,
    #[serde(default)]
    baseline_known: bool,
    file_baseline_has_bom: Option<bool>,
    has_bom: Option<bool>,
    eol: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum StartupTab {
    File(PathBuf),
    Recovered(RecoveredFile),
    Draft { draft_copy: PathBuf },
}

#[derive(Serialize, Deserialize)]
pub struct RecoveredFile {
    pub original: PathBuf,
    pub working_copy: PathBuf,
    pub baseline: PathBuf,
    pub file_baseline_has_bom: Option<bool>,
    pub has_bom: Option<bool>,
    pub eol: Option<String>,
}

pub fn library() -> PathBuf {
    paths::data_dir().join("Library")
}
pub fn notes() -> PathBuf {
    library().join("Notes")
}

pub fn prepare(profile: &Path, legacy: Option<&Path>) -> Result<()> {
    let destination = profile.join("Library");
    if destination.is_dir() {
        return Ok(());
    }
    let staging = tempfile::Builder::new()
        .prefix(".library-")
        .tempdir_in(profile)?;
    let root = staging.path();
    fs::create_dir(root.join("Notes"))?;
    if let Some(legacy) = legacy.filter(|p| p.is_dir()) {
        let mapping = import_notes(&legacy.join("notes"), root)?;
        match crate::legacy_settings::read(legacy) {
            Ok(values) if !values.is_empty() => {
                crate::recent::import(root, &values, &mapping)?;
                fs::write(
                    root.join("legacy-preferences.json"),
                    serde_json::to_vec(&values)?,
                )?;
            }
            Ok(_) => {}
            Err(error) => fs::write(
                root.join("preference-import-error.log"),
                format!("{error:#}"),
            )?,
        }
        import_autosaves(&legacy.join("autosave"), root)?;
        let mode = legacy_restore_mode(legacy)?;
        fs::write(root.join("initial-restore-mode"), mode)?;
        import_session(&legacy.join("session"), root, &mapping, mode)?;
    }
    match fs::rename(root, &destination) {
        Ok(()) => Ok(()),
        Err(_) if destination.is_dir() => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn legacy_restore_mode(legacy: &Path) -> Result<&'static str> {
    let path = legacy.join("config.json");
    if !path.is_file() {
        return Ok("last_session");
    }
    let settings: serde_json::Value = serde_json::from_slice(&fs::read(path)?).unwrap_or_default();
    Ok(match settings["sessionRestoreMode"].as_str() {
        Some("none") => "empty_tab",
        Some("one") => "last_workspace",
        Some("all") => "last_session",
        _ if settings["sessionRestoreEnabled"] == false => "empty_tab",
        _ => "last_session",
    })
}

pub(crate) fn filename(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .take(72)
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let stem = clean
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if clean.is_empty() {
        return "Untitled".into();
    }
    if matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ((stem.starts_with("LPT") || stem.starts_with("COM")) && stem.chars().count() == 4)
    {
        return format!("_{clean}");
    }
    clean.into()
}

fn unique(dir: &Path, title: &str) -> PathBuf {
    let base = filename(title.trim_end_matches(".txt"));
    for i in 1u64.. {
        let name = if i == 1 {
            format!("{base}.txt")
        } else {
            format!("{base} ({i}).txt")
        };
        let path = dir.join(name);
        if !path.exists() {
            return path;
        }
    }
    unreachable!()
}

fn import_notes(source: &Path, root: &Path) -> Result<HashMap<String, PathBuf>> {
    let mut mapping = HashMap::new();
    if !source.is_dir() {
        return Ok(mapping);
    }
    let index = source.join("notes.json");
    if index.is_file() {
        fs::copy(&index, root.join("legacy-notes.json"))?;
    }
    let mut folders = vec![PathBuf::new()];
    while let Some(relative) = folders.pop() {
        let to = root.join("Notes").join(&relative);
        fs::create_dir_all(&to)?;
        let mut entries =
            fs::read_dir(source.join(&relative))?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in &entries {
            if entry.file_type()?.is_dir() {
                fs::create_dir(to.join(entry.file_name()))?;
                folders.push(relative.join(entry.file_name()));
            }
        }
        for entry in entries {
            let kind = entry.file_type()?;
            let path = entry.path();
            if !kind.is_file()
                || path
                    .extension()
                    .is_none_or(|e| !e.eq_ignore_ascii_case("txt"))
            {
                continue;
            }
            let id = path.file_stem().unwrap_or_default().to_string_lossy();
            let target = to.join(entry.file_name());
            fs::copy(&path, &target)?;
            mapping.insert(id.into_owned(), target.strip_prefix(root)?.to_owned());
        }
    }
    Ok(mapping)
}

fn import_autosaves(source: &Path, root: &Path) -> Result<()> {
    for kind in ["files", "drafts", "trash-current", "trash-previous"] {
        let dir = source.join(kind);
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_file() || path.extension().is_none_or(|e| e != "txt") {
                continue;
            }
            let meta = path.with_extension("json");
            let metadata: serde_json::Value = if meta.is_file() {
                serde_json::from_slice(&fs::read(&meta)?).unwrap_or_default()
            } else {
                serde_json::Value::Null
            };
            let dest = root.join("Recovery").join(kind);
            fs::create_dir_all(&dest)?;
            let fallback = entry.file_name().to_string_lossy().into_owned();
            let target = unique(&dest, metadata["name"].as_str().unwrap_or(&fallback));
            fs::copy(path, &target)?;
            if meta.is_file() {
                fs::copy(meta, target.with_extension("json"))?;
            }
        }
    }
    Ok(())
}

fn content(dir: &Path, reference: &str, hash: Option<&str>) -> Result<Vec<u8>> {
    let mut parts = Path::new(reference).components();
    ensure!(
        parts.next() == Some(Component::Normal("content".as_ref())),
        "Invalid session reference"
    );
    let Some(Component::Normal(name)) = parts.next() else {
        anyhow::bail!("Missing blob name")
    };
    ensure!(parts.next().is_none(), "Invalid session blob path");
    let source = dir.join("content").join(name);
    let bytes = fs::read(source)?;
    if let Some(hash) = hash {
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == hash,
            "Session checksum mismatch"
        );
    }
    Ok(bytes)
}

fn import_session(
    dir: &Path,
    root: &Path,
    notes: &HashMap<String, PathBuf>,
    mode: &str,
) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut candidates = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("manifest-") || !name.ends_with(".json") {
            continue;
        }
        let bytes = fs::read(entry.path())?;
        if let Ok(manifest) = serde_json::from_slice::<Manifest>(&bytes)
            && manifest.schema_version == 1
        {
            candidates.push((manifest, bytes));
        }
    }
    candidates.sort_by_key(|(m, _)| std::cmp::Reverse(m.revision));
    for (mut manifest, bytes) in candidates {
        let valid = manifest.windows.iter().flat_map(|w| &w.tabs).all(|tab| {
            [
                (&tab.content_ref, &tab.content_hash),
                (&tab.baseline_ref, &tab.file_baseline_hash),
            ]
            .iter()
            .all(|(r, hash)| {
                r.as_deref()
                    .is_none_or(|r| content(dir, r, hash.as_deref()).is_ok())
            })
        });
        if !valid {
            continue;
        }
        let mut windows = Vec::new();
        manifest.windows.sort_by_key(|window| window.order);
        let active = manifest
            .windows
            .iter()
            .position(|w| Some(&w.id) == manifest.last_active_window_id.as_ref())
            .or_else(|| manifest.windows.len().checked_sub(1));
        for (i, window) in manifest.windows.into_iter().enumerate() {
            let reopen = match mode {
                "empty_tab" => false,
                "last_workspace" => {
                    Some(i) == active
                        || window.tabs.iter().any(|tab| {
                            tab.dirty
                                || (matches!(tab.kind.as_str(), "draft" | "pendingNote")
                                    && tab.content_ref.is_some())
                        })
                }
                _ => true,
            };
            let mut group = StartupWindow {
                active: window.active,
                layout: window.layout,
                ..Default::default()
            };
            for tab in window.tabs {
                let original = tab
                    .note_id
                    .as_ref()
                    .and_then(|id| notes.get(id).cloned())
                    .or_else(|| tab.path.filter(|p| p.is_absolute() && p.is_file()));
                let untitled = matches!(tab.kind.as_str(), "draft" | "pendingNote");
                let path = if tab.dirty
                    || ((untitled || tab.content_ref.is_some()) && original.is_none())
                {
                    let dest = root.join("Recovery").join(format!("Window {}", i + 1));
                    fs::create_dir_all(&dest)?;
                    let target = unique(&dest, tab.name.as_deref().unwrap_or("Untitled"));
                    let has_working_copy = tab.content_ref.is_some();
                    let text = tab
                        .content_ref
                        .map(|r| content(dir, &r, tab.content_hash.as_deref()))
                        .transpose()?
                        .unwrap_or_default();
                    fs::write(&target, &text)?;
                    let working_copy = target.strip_prefix(root)?.to_owned();
                    if let Some(note) = original.as_ref().filter(|path| path.starts_with("Notes")) {
                        if has_working_copy {
                            fs::write(root.join(note), &text)?;
                        }
                        Some(StartupTab::File(note.clone()))
                    } else if let Some(original) = original.filter(|p| p.is_absolute())
                        && (tab.baseline_known || tab.baseline_ref.is_some())
                    {
                        let baseline = target.with_extension("saved-baseline");
                        let saved = tab
                            .baseline_ref
                            .map(|r| content(dir, &r, tab.file_baseline_hash.as_deref()))
                            .transpose()?
                            .unwrap_or_default();
                        fs::write(&baseline, saved)?;
                        Some(StartupTab::Recovered(RecoveredFile {
                            original,
                            working_copy,
                            baseline: baseline.strip_prefix(root)?.into(),
                            file_baseline_has_bom: tab.file_baseline_has_bom,
                            has_bom: tab.has_bom,
                            eol: tab.eol,
                        }))
                    } else {
                        if let Some(r) = tab.baseline_ref {
                            fs::write(
                                target.with_extension("saved-baseline"),
                                content(dir, &r, tab.file_baseline_hash.as_deref())?,
                            )?;
                        }
                        if tab.kind == "pendingNote" && !text.is_empty() {
                            let contents = String::from_utf8(text)?;
                            let note = crate::writing::write_note(&root.join("Notes"), &contents)?;
                            Some(StartupTab::File(note.strip_prefix(root)?.to_owned()))
                        } else if untitled {
                            Some(StartupTab::Draft {
                                draft_copy: working_copy,
                            })
                        } else {
                            Some(StartupTab::File(working_copy))
                        }
                    }
                } else {
                    original.map(StartupTab::File)
                };
                if let Some(path) = path {
                    group.tabs.push(path);
                    group.views.push(tab.view);
                }
            }
            if reopen && !group.tabs.is_empty() {
                windows.push(group);
            }
        }
        fs::write(root.join("legacy-session.json"), bytes)?;
        if !windows.is_empty() {
            fs::write(root.join("open-once.json"), serde_json::to_vec(&windows)?)?;
        }
        break;
    }
    Ok(())
}
