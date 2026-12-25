use anyhow::{Result, ensure};
use editor::Editor;
use gpui::{App, AppContext, Entity, Task, Window};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use workspace::{ItemHandle, Pane, pane::DraftRecovery};

const MAX_DRAFT: u64 = 64 * 1024 * 1024;
const MAX_DISCARDS: u64 = 1024 * 1024 * 1024;
static WRITER: Mutex<()> = Mutex::new(());

pub fn install(cx: &mut App) {
    cx.set_global(DraftRecovery {
        preserve: protect_draft,
        reopen: reopen_draft,
    });
}

// The reopened draft gets its own session record. Ctrl+S must never overwrite
// the recovery copy and Undo must not remove the restored contents.
fn reopen_draft(
    path: PathBuf,
    project: Entity<project::Project>,
    pane: Entity<Pane>,
    index: usize,
    window: &mut Window,
    cx: &mut App,
) -> Task<Result<()>> {
    window.spawn(cx, async move |cx| {
        let text = cx
            .background_spawn(async move { fs::read_to_string(path) })
            .await?;
        let buffer = project
            .update(cx, |project, cx| project.create_buffer(None, true, cx))
            .await?;
        buffer.update(cx, |buffer, cx| {
            buffer.set_content_language_detection_enabled(true);
            buffer.set_text(text, cx);
            if let Some(entry) = buffer.peek_undo_stack() {
                buffer.forget_transaction(entry.transaction_id());
            }
        });
        pane.update_in(cx, |pane, window, cx| {
            let editor = cx.new(|cx| Editor::for_buffer(buffer, Some(project), window, cx));
            pane.add_item(
                Box::new(editor),
                true,
                true,
                Some(index.max(pane.pinned_count())),
                window,
                cx,
            );
        })
    })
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
