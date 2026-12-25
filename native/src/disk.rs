use crate::locale::label;
use anyhow::{Context as _, Result, ensure};
use editor::Editor;
use git_ui_core::file_diff_view::{FileDiffView, build_buffer_diff};
use gpui::{App, AppContext, Context, Entity, TaskExt, Window};
use language::Buffer;
use std::{path::Path, sync::Arc};
use ui::{ContextMenu, IconButton, PopoverMenu, Tooltip, prelude::*};
use workspace::{Pane, Workspace, notifications::DetachAndPromptErr};

gpui::actions!(monapad, [CompareWithDisk, MergeFromDisk, ReloadFromDisk]);

fn buffer(workspace: &Workspace, cx: &App) -> Option<Entity<Buffer>> {
    workspace
        .active_item_as::<Editor>(cx)?
        .read(cx)
        .buffer()
        .read(cx)
        .as_singleton()
}

pub fn on_disk(buffer: &Buffer) -> bool {
    buffer
        .file()
        .is_some_and(|file| file.disk_state().mtime().is_some())
}

pub fn can_merge(buffer: &Buffer) -> bool {
    buffer.is_dirty() && on_disk(buffer)
}

#[derive(Clone, Copy, Default)]
pub struct DiskActions {
    pub missing: bool,
    pub comparing: bool,
    pub compare: bool,
    pub merge: bool,
    pub reload: bool,
}

impl DiskActions {
    pub fn for_workspace(ws: &Workspace, cx: &App) -> Self {
        let Some(buffer) = buffer(ws, cx) else {
            return Self::default();
        };
        let pane = ws.active_pane().read(cx);
        let comparing = pane
            .active_item()
            .is_some_and(|item| pane.has_presentation(item.item_id()));
        Self::for_buffer(buffer.read(cx), comparing)
    }

    pub fn for_buffer(buffer: &Buffer, comparing: bool) -> Self {
        Self {
            missing: buffer
                .file()
                .is_some_and(|file| file.disk_state().is_deleted()),
            comparing,
            compare: comparing || on_disk(buffer),
            merge: can_merge(buffer),
            reload: on_disk(buffer),
        }
    }

    pub fn warning_label(self, conflict: bool) -> Option<&'static str> {
        if self.missing {
            Some("statusBar.fileNotFound")
        } else if conflict {
            Some("statusBar.externalModified")
        } else {
            None
        }
    }
    pub fn compare_label(self) -> &'static str {
        if self.comparing {
            "external.closeDiff"
        } else {
            "external.diff"
        }
    }

    fn entries(self) -> [(&'static str, DiskCommand, bool); 3] {
        [
            (self.compare_label(), DiskCommand::Compare, self.compare),
            ("external.merge", DiskCommand::Merge, self.merge),
            ("external.reload", DiskCommand::Reload, self.reload),
        ]
    }

    pub fn add_to_menu(self, mut menu: ContextMenu) -> ContextMenu {
        for (key, command, enabled) in self.entries() {
            menu = menu.action_checked_with_disabled(label(key), command.action(), false, !enabled);
        }
        menu
    }

    pub fn add_to_tab_menu(
        self,
        mut menu: ContextMenu,
        pane: &Entity<Pane>,
        id: gpui::EntityId,
    ) -> ContextMenu {
        for (key, command, enabled) in self.entries() {
            let owner = pane.downgrade();
            let entry = ui::ContextMenuEntry::new(label(key))
                .action(command.action())
                .disabled(!enabled)
                .handler(move |window, cx| {
                    let Some(pane) = owner.upgrade() else { return };
                    let Some(ws) = Workspace::for_window(window, cx) else {
                        return;
                    };
                    ws.update(cx, |ws, cx| command.run(ws, pane, id, window, cx));
                });
            menu = menu.item(entry);
        }
        menu
    }
}

pub fn warning_menu(
    actions: DiskActions,
    warning: &'static str,
    anchor: gpui::Anchor,
    focus_target: impl Fn(&mut Window, &mut App) -> Option<gpui::FocusHandle> + 'static,
) -> PopoverMenu<ContextMenu> {
    PopoverMenu::new("external-change-menu")
        .anchor(anchor)
        .trigger_with_tooltip(
            IconButton::new("external-warning", IconName::Warning)
                .square_size(px(20.))
                .icon_size(IconSize::Small)
                .icon_color(Color::Warning)
                .selected_icon_color(Color::Warning)
                .aria_label(label(warning)),
            Tooltip::text(label(warning)),
        )
        .menu(move |window, cx| {
            let focus = focus_target(window, cx)?;
            Some(ContextMenu::build(window, cx, |menu, _, _| {
                let menu = menu.context(focus);
                if actions.missing {
                    // Use normal save actions so a reappearing file still gets
                    // the workspace's conflict checks and encoding handling.
                    menu.action(
                        label("menu.save"),
                        Box::new(workspace::Save { save_intent: None }),
                    )
                    .action(label("menu.saveAs"), Box::new(workspace::SaveAs))
                    .when(actions.comparing, |menu| {
                        menu.action(label("external.closeDiff"), Box::new(CompareWithDisk))
                    })
                } else {
                    actions.add_to_menu(menu)
                }
            }))
        })
}

#[derive(Clone, Copy)]
enum DiskCommand {
    Compare,
    Merge,
    Reload,
}

impl DiskCommand {
    fn action(self) -> Box<dyn gpui::Action> {
        match self {
            Self::Compare => Box::new(CompareWithDisk),
            Self::Merge => Box::new(MergeFromDisk),
            Self::Reload => Box::new(ReloadFromDisk),
        }
    }

    fn run_active(self, ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
        let pane = ws.active_pane().clone();
        if let Some(item) = pane.read(cx).active_item() {
            self.run(ws, pane, item.item_id(), window, cx);
        }
    }

    fn run(
        self,
        ws: &mut Workspace,
        pane: Entity<Pane>,
        id: gpui::EntityId,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(index) = pane.read(cx).items().position(|item| item.item_id() == id) else {
            return;
        };
        let Some(editor) = pane
            .read(cx)
            .item_for_index(index)
            .and_then(|item| item.act_as::<Editor>(cx))
        else {
            return;
        };
        let Some(buffer) = editor.read(cx).buffer().read(cx).as_singleton() else {
            return;
        };
        match self {
            Self::Compare => {
                pane.update(cx, |pane, cx| {
                    pane.activate_item(index, true, true, window, cx)
                });
                if pane.read(cx).has_presentation(id) {
                    pane.update(cx, |pane, cx| pane.set_presentation(id, None, window, cx));
                } else {
                    compare(ws, pane, id, buffer, false, window, cx);
                }
            }
            Self::Merge => compare(ws, pane, id, buffer, true, window, cx),
            Self::Reload => reload(editor, buffer, window, cx),
        }
    }
}

pub fn install(workspace: &mut Workspace) {
    workspace.register_action(|ws, _: &CompareWithDisk, w, cx| {
        DiskCommand::Compare.run_active(ws, w, cx)
    });
    workspace
        .register_action(|ws, _: &MergeFromDisk, w, cx| DiskCommand::Merge.run_active(ws, w, cx));
    workspace
        .register_action(|ws, _: &ReloadFromDisk, w, cx| DiskCommand::Reload.run_active(ws, w, cx));
}

fn reload(
    editor: Entity<Editor>,
    buffer: Entity<Buffer>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if !on_disk(buffer.read(cx)) {
        return;
    }
    let revision = buffer.read(cx).version();
    let answer = buffer.read(cx).is_dirty().then(|| {
        window.prompt(
            gpui::PromptLevel::Warning,
            crate::locale::text("external.reload"),
            Some(crate::locale::text("external.replaceEdits")),
            &[
                gpui::PromptButton::Cancel(crate::locale::label("merge.cancel")),
                gpui::PromptButton::Other(crate::locale::label("external.reload")),
            ],
            cx,
        )
    });
    cx.spawn_in(window, async move |_, cx| {
        if let Some(answer) = answer
            && answer.await != Ok(1)
        {
            return Ok(());
        }
        ensure!(
            buffer.read_with(cx, |b, _| b.version() == revision),
            "The document changed. Reload it again."
        );
        editor.update_in(cx, |editor, window, cx| {
            editor.reload_file(&editor::actions::ReloadFile, window, cx)
        })?;
        anyhow::Ok(())
    })
    .detach_and_prompt_err(crate::locale::text("external.reload"), window, cx, |e, _, _| Some(e.to_string()));
}

fn compare(
    workspace: &mut Workspace,
    pane: Entity<Pane>,
    id: gpui::EntityId,
    buffer: Entity<Buffer>,
    merge: bool,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if !on_disk(buffer.read(cx)) || (merge && !can_merge(buffer.read(cx))) {
        return;
    }
    let project = workspace.project().clone();
    let fs = workspace.app_state().fs.clone();
    cx.spawn_in(window, async move |ws, cx| {
        let (path, snapshot, saved, bom, eol) = buffer.read_with(cx, |buffer, cx| {
            (
                buffer
                    .file()
                    .and_then(|file| file.as_local())
                    .map(|file| file.abs_path(cx)),
                buffer.text_snapshot(),
                buffer.saved_version().clone(),
                buffer.has_bom(),
                buffer.line_ending(),
            )
        });
        let path = path.context("Save this document before comparing it with disk.")?;
        let read_fs = fs.clone();
        let read_path = path.clone();
        let (disk, mtime) = cx
            .background_spawn(async move { read_disk(&read_fs, &read_path).await })
            .await?;
        if merge {
            let version = snapshot.version().clone();
            let saved_for_plan = saved.clone();
            let (disk, result) = cx
                .background_spawn(async move {
                    let result = crate::merge::keep_both(
                        &snapshot.rope_for_version(&saved_for_plan).to_string(),
                        &snapshot.as_rope().to_string(),
                        &disk,
                    );
                    (disk, result)
                })
                .await;
            let result = result?;
            let (latest, latest_mtime) = {
                let fs = fs.clone();
                let path = path.clone();
                cx.background_spawn(async move { read_disk(&fs, &path).await })
                    .await?
            };
            ensure!(
                mtime == latest_mtime && disk == latest,
                "The file on disk changed. Run Merge From Disk again."
            );
            buffer.update(cx, |buffer, cx| {
                ensure!(
                    buffer.version() == version
                        && buffer.saved_version() == &saved
                        && buffer.has_bom() == bom
                        && buffer.line_ending() == eol,
                    "The document changed. Run Merge From Disk again."
                );
                ensure!(
                    buffer
                        .file()
                        .and_then(|f| f.as_local())
                        .is_some_and(|f| f.abs_path(cx) == path)
                        && buffer.file().and_then(|f| f.disk_state().mtime()) == Some(mtime),
                    "The file on disk changed. Run Merge From Disk again."
                );
                buffer.apply_disk_merge(disk, result, mtime, cx);
                anyhow::Ok(())
            })?;
        } else {
            let disk_buffer = cx.new(|cx| Buffer::local(disk, cx));
            let diff = build_buffer_diff(&disk_buffer, &buffer, cx).await?;
            ws.update_in(cx, |ws, window, cx| {
                if ws.active_pane() != &pane
                    || pane
                        .read(cx)
                        .active_item()
                        .is_none_or(|item| item.item_id() != id)
                {
                    return;
                }
                let workspace = cx.entity();
                let view = cx.new(|cx| {
                    watch_disk(&buffer, fs, cx);
                    FileDiffView::new(disk_buffer, buffer, diff, project, workspace, window, cx)
                });
                pane.update(cx, |pane, cx| {
                    pane.set_presentation(id, Some(Box::new(view)), window, cx)
                });
            })?;
        }
        Ok(())
    })
    .detach_and_prompt_err(crate::locale::text("external.diff"), window, cx, |error, _, _| {
        Some(error.to_string())
    });
}

async fn read_disk(fs: &Arc<dyn fs::Fs>, path: &Path) -> Result<(String, fs::MTime)> {
    let before = fs.metadata(path).await?.context("File was removed")?;
    let (rope, _, _, _) = worktree::decode_file_text_to_rope(fs.as_ref(), path).await?;
    let after = fs.metadata(path).await?.context("File was removed")?;
    ensure!(
        before.inode == after.inode && before.mtime == after.mtime && before.len == after.len,
        "The file changed while it was being read. Compare it again."
    );
    Ok((rope.to_string(), after.mtime))
}

fn watch_disk(working: &Entity<Buffer>, fs: Arc<dyn fs::Fs>, cx: &mut Context<FileDiffView>) {
    cx.subscribe(working, move |_, working, event, cx| {
        if !matches!(
            event,
            language::BufferEvent::FileHandleChanged
                | language::BufferEvent::Reloaded
                | language::BufferEvent::Saved
        ) {
            return;
        }
        let Some(path) = working
            .read(cx)
            .file()
            .and_then(|f| f.as_local())
            .map(|f| f.abs_path(cx))
        else {
            return;
        };
        let fs = fs.clone();
        cx.spawn(async move |view, cx| {
            let (text, mtime) = cx
                .background_spawn(async move { read_disk(&fs, &path).await })
                .await?;
            view.update(cx, |view, cx| {
                let (disk, current) = view.buffers();
                if current.read(cx).file().and_then(|f| f.disk_state().mtime()) == Some(mtime) {
                    disk.update(cx, |buffer, cx| {
                        if !buffer.text_snapshot().as_rope().chars().eq(text.chars()) {
                            buffer.set_text(text, cx);
                            if let Some(entry) = buffer.peek_undo_stack() {
                                buffer.forget_transaction(entry.transaction_id());
                            }
                        }
                    });
                }
            })?;
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    })
    .detach();
}
