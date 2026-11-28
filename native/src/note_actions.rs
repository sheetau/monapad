use std::path::Path;

use anyhow::{Context as _, Result, ensure};
use editor::Editor;
use gpui::{AppContext, ClipboardItem, Context, Window};
use project_panel::ProjectPanel;
use workspace::{Pane, SaveIntent, Workspace, notifications::DetachAndPromptErr};

gpui::actions!(
    monapad,
    [
        CopyNoteText,
        DuplicateNote,
        ConvertNoteToUntitled,
        ConvertNoteToFile
    ]
);

#[derive(Clone, Copy)]
enum Operation {
    Copy,
    Duplicate,
    Untitled,
    File,
}

pub fn install(workspace: &mut Workspace) {
    workspace.register_action(|ws, _: &CopyNoteText, w, cx| selected(ws, Operation::Copy, w, cx));
    workspace
        .register_action(|ws, _: &DuplicateNote, w, cx| selected(ws, Operation::Duplicate, w, cx));
    workspace.register_action(|ws, _: &ConvertNoteToUntitled, w, cx| {
        selected(ws, Operation::Untitled, w, cx)
    });
    workspace
        .register_action(|ws, _: &ConvertNoteToFile, w, cx| selected(ws, Operation::File, w, cx));
}

pub fn selected_note(
    ws: &Workspace,
    cx: &gpui::App,
) -> Option<(project::ProjectPath, std::path::PathBuf)> {
    let source = ws
        .panel::<ProjectPanel>(cx)?
        .read(cx)
        .selected_entry_project_path(cx)?;
    let path = ws.project().read(cx).absolute_path(&source, cx)?;
    (path.starts_with(crate::import::notes()) && path.is_file()).then_some((source, path))
}

fn selected(
    ws: &mut Workspace,
    action: Operation,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some((source, path)) = selected_note(ws, cx) else {
        return;
    };
    let project = ws.project().clone();
    let open = project.update(cx, |p, cx| p.open_local_buffer(&path, cx));
    cx.spawn_in(window, async move |ws, cx| {
        let buffer = open.await?;
        let (text, version) = buffer.read_with(cx, |b, _| (b.text(), b.version()));
        match action {
            Operation::Copy => {
                cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text)))?
            }
            Operation::Duplicate => {
                let folder = path.parent().context("Note has no folder")?.to_owned();
                let copy = cx
                    .background_spawn(async move { crate::writing::write_note(&folder, &text) })
                    .await?;
                ws.update_in(cx, |ws, w, cx| {
                    ws.open_abs_path(copy, Default::default(), w, cx)
                })?
                .await?;
            }
            Operation::Untitled | Operation::File => {
                // Read through the project for unsaved edits. Keep the original note until
                // its replacement is open and, for a file, the user has completed Save As.
                let original = path.clone();
                let original_stamp = cx.background_spawn(async move { stamp(&original) }).await?;
                if matches!(action, Operation::File) {
                    let item = ws
                        .update_in(cx, |ws, w, cx| {
                            ws.open_abs_path(path.clone(), Default::default(), w, cx)
                        })?
                        .await?;
                    let pane = ws
                        .read_with(cx, |ws, _| ws.pane_for(item.as_ref()))?
                        .context("Note was closed")?;
                    if !Pane::save_item(
                        project.clone(),
                        pane,
                        item.as_ref(),
                        SaveIntent::SaveAs,
                        cx,
                    )
                    .await?
                    {
                        return Ok(());
                    }
                    let saved_to = buffer.read_with(cx, |b, cx| {
                        b.file().and_then(|f| f.as_local()).map(|f| f.abs_path(cx))
                    });
                    if saved_to.is_none_or(|saved| saved == path) {
                        return Ok(());
                    }
                } else {
                    let editor = ws
                        .update_in(cx, |ws, w, cx| Editor::new_in_workspace(ws, w, cx))?
                        .await?;
                    editor.update_in(cx, |editor, w, cx| editor.set_text(text, w, cx))?;
                }
                let check = path.clone();
                ensure!(
                    cx.background_spawn(async move {
                        stamp(&check).map(|value| value == original_stamp)
                    })
                    .await?,
                    "The note changed on disk; both copies have been kept."
                );
                ensure!(
                    buffer.read_with(cx, |b, _| b.version() == version && !b.has_conflict()),
                    "The note changed during conversion; both copies have been kept."
                );
                let trash = project
                    .update(cx, |project, cx| project.trash_file(source.clone(), cx))
                    .context("Note no longer exists")?;
                trash.await?;
                ws.update_in(cx, |ws, w, cx| {
                    ws.close_items_with_project_path(&source, SaveIntent::Skip, true, w, cx)
                })?;
            }
        }
        anyhow::Ok(())
    })
    .detach_and_prompt_err(
        crate::locale::text("menu.notes"),
        window,
        cx,
        |error, _, _| Some(error.to_string()),
    );
}

fn stamp(path: &Path) -> Result<(std::time::SystemTime, u64)> {
    let metadata = std::fs::metadata(path)?;
    Ok((metadata.modified()?, metadata.len()))
}
