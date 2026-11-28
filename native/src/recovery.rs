use anyhow::{Result, ensure};
use editor::Editor;
use gpui::{App, AppContext, Task};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use workspace::{ItemHandle, pane::BeforeDiscard};

const MAX_DRAFT: u64 = 64 * 1024 * 1024;
const MAX_DISCARDS: u64 = 1024 * 1024 * 1024;
static WRITER: Mutex<()> = Mutex::new(());

pub fn install(cx: &mut App) {
    cx.set_global(BeforeDiscard(protect_draft));
}

fn protect_draft(item: &dyn ItemHandle, cx: &mut App) -> Task<Result<Option<PathBuf>>> {
    let Some(buffer) = item
        .downcast::<Editor>()
        .and_then(|editor| editor.read(cx).buffer().read(cx).as_singleton())
    else {
        return Task::ready(Ok(None));
    };
    let current = buffer.read(cx);
    if current.file().is_some() || !current.is_dirty() {
        return Task::ready(Ok(None));
    }
    let snapshot = current.text_snapshot();
    let version = snapshot.version().clone();
    let dir = crate::import::library().join("Recovery/Discarded");
    cx.spawn(async move |cx| {
        let recovery_path = cx
            .background_spawn(async move {
                ensure!(
                    snapshot.len() as u64 <= MAX_DRAFT,
                    "This draft exceeds the 64 MiB recovery limit."
                );
                store_draft(&dir, &snapshot.as_rope().to_string())
            })
            .await?;
        ensure!(
            buffer.read_with(cx, |b, _| b.version() == version),
            "This draft changed while its recovery copy was being saved. Close it again."
        );
        Ok(recovery_path)
    })
}

fn store_draft(dir: &Path, text: &str) -> Result<Option<PathBuf>> {
    if text.is_empty() {
        return Ok(None);
    }
    let _guard = WRITER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fs::create_dir_all(dir)?;
    let mut bytes = text.len() as u64;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            bytes = bytes.saturating_add(entry.metadata()?.len());
        }
    }
    ensure!(
        bytes <= MAX_DISCARDS,
        "The discarded-draft folder is full. Move recovered documents out of it before discarding this draft."
    );
    let first_line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("New Note");
    let title = crate::import::filename(first_line);
    let path = crate::writing::write_new_text(dir, text, |attempt| {
        if attempt == 1 {
            format!("{title}.txt")
        } else {
            format!("{title} ({attempt}).txt")
        }
    })?;
    Ok(Some(path))
}
