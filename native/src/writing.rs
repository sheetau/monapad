use editor::Editor;
use gpui::{App, AppContext, Context, KeyBinding, Window};
use multi_buffer::MultiBufferOffset;
use std::{
    collections::BTreeSet,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};
use workspace::{Workspace, notifications::DetachAndPromptErr};

gpui::actions!(
    monapad,
    [
        NewNote,
        NewDefaultDocument,
        NewAlternateDocument,
        ToggleDefaultNote,
        ToggleSyntaxColors,
        ToggleTabPaths,
        SaveAsNote,
        OpenRecoveryFolder,
        OpenPreferences,
        OpenKeymap,
        About,
        FoldHeadings,
        ToggleSubtext,
        HeadingOne,
        HeadingTwo,
        HeadingThree
    ]
);

pub fn install(workspace: &mut Workspace) {
    workspace.register_action(|_, _: &About, window, cx| {
        let links: [(&str, &str); 4] = [
            ("Sheeta", "https://linktr.ee/sheetau"),
            (
                crate::locale::text("modal.website"),
                "https://sheetau.github.io/monapad/",
            ),
            ("GitHub", "https://github.com/sheetau/monapad"),
            ("Discord", "https://discord.gg/2dXs5HwXuW"),
        ];
        let mut detail = format!(
            "Monapad {} · Rust / GPUI\n\n{}: Sheeta\n",
            env!("CARGO_PKG_VERSION"),
            crate::locale::text("modal.creator")
        );
        for (name, url) in &links[1..] {
            detail.push_str(&format!("{name}: {url}\n"));
        }
        detail.push('\n');
        detail.push_str("GPL-3.0-or-later\nCopyright © 2025–2026 Sheeta.");
        let choices = [
            crate::locale::text("common.ok"),
            links[0].0,
            links[1].0,
            links[2].0,
            links[3].0,
        ];
        let result = window.prompt(
            gpui::PromptLevel::Info,
            &crate::locale::label("menu.about"),
            Some(&detail),
            &choices,
            cx,
        );
        cx.spawn(async move |_, cx| {
            if let Ok(index @ 1..=4) = result.await {
                cx.update(|cx| cx.open_url(links[index - 1].1));
            }
        })
        .detach();
    });
    workspace.register_action(|ws, _: &zed_actions::IncreaseBufferFontSize, window, cx| {
        zoom(ws, Some(1.0), window, cx)
    });
    workspace.register_action(|ws, _: &zed_actions::DecreaseBufferFontSize, window, cx| {
        zoom(ws, Some(-1.0), window, cx)
    });
    workspace.register_action(|ws, _: &zed_actions::ResetBufferFontSize, window, cx| {
        zoom(ws, None, window, cx)
    });
    workspace.register_action(|_, _: &OpenKeymap, window, cx| {
        window.dispatch_action(Box::new(zed_actions::OpenKeymap), cx);
    });
    workspace.register_action(|ws, _: &zed_actions::OpenKeymapFile, window, cx| {
        ws.open_paths(
            vec![paths::keymap_file().clone()],
            Default::default(),
            None,
            window,
            cx,
        )
        .detach();
    });
    workspace.register_action(|ws, _: &NewNote, window, cx| {
        new_note(ws, window, cx).detach_and_prompt_err(
            crate::locale::text("menu.newNote"),
            window,
            cx,
            |e, _, _| Some(e.to_string()),
        );
    });
    workspace.register_action(|ws, _: &NewDefaultDocument, window, cx| {
        new_document(ws, false, window, cx).detach_and_prompt_err(
            crate::locale::text("menu.new"),
            window,
            cx,
            |e, _, _| Some(e.to_string()),
        );
    });
    workspace.register_action(|ws, _: &NewAlternateDocument, window, cx| {
        new_document(ws, true, window, cx).detach_and_prompt_err(
            crate::locale::text("menu.new"),
            window,
            cx,
            |e, _, _| Some(e.to_string()),
        );
    });
    workspace.register_action(|_, _: &ToggleSyntaxColors, window, cx| {
        crate::preferences::toggle_display_option("hide-syntax-colors", window, cx);
    });
    workspace.register_action(|_, _: &ToggleTabPaths, window, cx| {
        crate::preferences::toggle_display_option("show-tab-paths", window, cx);
    });
    workspace.register_action(|_, _: &ToggleDefaultNote, window, cx| {
        let path = paths::config_dir().join("new-tab-is-note");
        let result = if path.is_file() {
            std::fs::remove_file(path)
        } else {
            std::fs::write(path, "note")
        };
        if let Err(error) = result {
            let _ = window.prompt(
                gpui::PromptLevel::Warning,
                crate::locale::text("menu.notes"),
                Some(&error.to_string()),
                &[crate::locale::text("common.ok")],
                cx,
            );
        }
    });
    workspace.register_action(|ws, _: &SaveAsNote, window, cx| save_as_note(ws, window, cx));
    workspace.register_action(|_, _: &OpenRecoveryFolder, window, cx| {
        let folder = crate::import::library().join("Recovery");
        cx.spawn_in(window, async move |workspace, cx| {
            std::fs::create_dir_all(&folder)?;
            workspace
                .update_in(cx, |ws, window, cx| {
                    ws.open_paths(
                        vec![folder],
                        workspace::OpenOptions {
                            visible: Some(workspace::OpenVisible::All),
                            ..Default::default()
                        },
                        None,
                        window,
                        cx,
                    )
                })?
                .await;
            workspace.update_in(cx, |ws, window, cx| {
                ws.focus_panel::<project_panel::ProjectPanel>(window, cx);
            })?;
            anyhow::Ok(())
        })
        .detach_and_prompt_err(
            crate::locale::text("menu.recovery"),
            window,
            cx,
            |e, _, _| Some(e.to_string()),
        );
    });
    workspace.register_action(|ws, _: &OpenPreferences, window, cx| {
        ws.open_paths(
            vec![paths::settings_file().clone()],
            Default::default(),
            None,
            window,
            cx,
        )
        .detach();
    });
    workspace.register_action(|ws, _: &FoldHeadings, window, cx| {
        if let Some(editor) = ws.active_item_as::<Editor>(cx) {
            editor.update(cx, |editor, cx| {
                let ranges = crate::folding::fold_ranges(&editor.text(cx), 4)
                    .into_iter()
                    .map(|r| MultiBufferOffset(r.start)..MultiBufferOffset(r.end))
                    .collect();
                editor.fold_ranges(ranges, false, window, cx);
            });
        }
    });
    workspace.register_action(|ws, _: &ToggleSubtext, win, cx| prefix(ws, "-# ", win, cx));
    workspace.register_action(|ws, _: &HeadingOne, win, cx| prefix(ws, "# ", win, cx));
    workspace.register_action(|ws, _: &HeadingTwo, win, cx| prefix(ws, "## ", win, cx));
    workspace.register_action(|ws, _: &HeadingThree, win, cx| prefix(ws, "### ", win, cx));
}

fn note_folder(ws: &Workspace, cx: &App) -> PathBuf {
    let root = crate::import::notes();
    let selected = ws
        .panel::<project_panel::ProjectPanel>(cx)
        .and_then(|panel| {
            let (tree, entry) = panel.read(cx).selected_entry(cx)?;
            let mut path = tree.absolutize(&entry.path);
            if !entry.is_dir() {
                path.pop();
            }
            Some(path)
        });
    selected
        .filter(|path| path.starts_with(&root))
        .unwrap_or(root)
}

fn zoom(ws: &Workspace, step: Option<f32>, _window: &Window, cx: &mut Context<Workspace>) {
    if let Some(editor) = ws.active_item_as::<Editor>(cx) {
        editor.update(cx, |editor, cx| match step {
            Some(step) => editor.step_view_zoom(step, cx),
            None => editor.set_view_zoom(1.0, cx),
        });
    }
}

pub(crate) fn write_note(folder: &Path, content: &str) -> std::io::Result<PathBuf> {
    write_new_text(folder, content, |_| format!("{}.txt", uuid::Uuid::new_v4()))
}

/// Publish a complete file without replacing a concurrent writer's document.
pub(crate) fn write_new_text(
    folder: &Path,
    content: &str,
    filename: impl Fn(u64) -> String,
) -> std::io::Result<PathBuf> {
    let mut pending = tempfile::NamedTempFile::new_in(folder)?;
    pending.write_all(content.as_bytes())?;
    for attempt in 1.. {
        let path = folder.join(filename(attempt));
        match pending.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => pending = error.file,
            Err(error) => return Err(error.error),
        }
    }
    unreachable!()
}

pub(crate) fn new_document(
    ws: &mut Workspace,
    alternate: bool,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> gpui::Task<anyhow::Result<gpui::Entity<Editor>>> {
    if default_is_note() != alternate {
        new_note(ws, window, cx)
    } else {
        Editor::new_in_workspace(ws, window, cx)
    }
}

pub fn note_location(folder: &Path, title: &str) -> String {
    let folder = folder
        .strip_prefix(crate::import::notes())
        .unwrap_or(folder);
    let notes = crate::locale::label("menu.notes");
    if folder.as_os_str().is_empty() {
        format!("{notes} / {title}")
    } else {
        format!("{notes} / {} / {title}", folder.display())
    }
}

fn new_note(
    ws: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> gpui::Task<anyhow::Result<gpui::Entity<Editor>>> {
    // Zed represents a named buffer which has never been saved as DiskState::New.
    // Giving it its destination now makes manual, delayed and close saves share one path.
    let target = note_folder(ws, cx).join(format!("{}.txt", uuid::Uuid::new_v4()));
    let location = ws.project().update(cx, |project, cx| {
        project.find_or_create_worktree(&target, false, cx)
    });
    cx.spawn_in(window, async move |ws, cx| {
        let (worktree, path) = location.await?;
        let path = project::ProjectPath {
            worktree_id: worktree.read_with(cx, |tree, _| tree.id()),
            path,
        };
        ws.update_in(cx, |ws, window, cx| {
            ws.open_path(path, None, true, window, cx)
        })?
        .await?
        .downcast::<Editor>()
        .ok_or_else(|| anyhow::anyhow!("Could not open note editor"))
    })
}

fn save_as_note(ws: &Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(editor) = ws.active_item_as::<Editor>(cx) else {
        return;
    };
    let Some(buffer) = editor.read(cx).buffer().read(cx).as_singleton() else {
        return;
    };
    let file = buffer.read(cx).file();
    if file
        .and_then(|f| f.as_local())
        .is_some_and(|f| f.abs_path(cx).starts_with(crate::import::notes()))
    {
        return;
    }
    let folder = note_folder(ws, cx);
    let project = ws.project().clone();
    let content = buffer.read(cx).text();
    let draft = file.is_none().then_some(buffer);
    cx.spawn_in(window, async move |workspace, cx| {
        if let Some(path) = persist_note(project, draft, folder, content, cx).await? {
            workspace
                .update_in(cx, |ws, window, cx| {
                    ws.open_abs_path(path, Default::default(), window, cx)
                })?
                .await?;
        }
        anyhow::Ok(())
    })
    .detach_and_prompt_err(
        crate::locale::text("menu.saveAsNote"),
        window,
        cx,
        |error, _, _| Some(error.to_string()),
    );
}

async fn persist_note(
    project: gpui::Entity<project::Project>,
    draft: Option<gpui::Entity<language::Buffer>>,
    folder: PathBuf,
    content: String,
    cx: &mut gpui::AsyncWindowContext,
) -> anyhow::Result<Option<PathBuf>> {
    let mut content = content;
    if let Some(buffer) = &draft
        && buffer.read_with(cx, |buffer, cx| {
            crate::formatting::enabled_for_buffer(buffer, cx)
        })
    {
        project
            .update(cx, |project, cx| {
                project.format(
                    [buffer.clone()].into_iter().collect(),
                    project::lsp_store::LspFormatTarget::Buffers,
                    true,
                    project::lsp_store::FormatTrigger::Save,
                    cx,
                )
            })
            .await?;
        content = buffer.read_with(cx, |buffer, _| buffer.text());
    }
    let format_copy =
        draft.is_none() && cx.update(|_, cx| crate::formatting::enabled("Monapad", cx))?;
    let path = cx
        .background_spawn(async move {
            if format_copy && let Some(formatted) = crate::formatting::notebook(&content, &[])? {
                content = formatted;
            }
            anyhow::Ok(write_note(&folder, &content)?)
        })
        .await?;
    let Some(draft) = draft else {
        return Ok(Some(path));
    };
    let (worktree, relative) = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(&path, false, cx)
        })
        .await?;
    let target = project::ProjectPath {
        worktree_id: worktree.read_with(cx, |tree, _| tree.id()),
        path: relative,
    };
    if draft.read_with(cx, |buffer, _| buffer.file().is_none()) {
        project
            .update(cx, |project, cx| project.save_buffer_as(draft, target, cx))
            .await?;
    }
    Ok(None)
}

fn prefix(ws: &Workspace, target: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(editor) = ws.active_item_as::<Editor>(cx) else {
        return;
    };
    editor.update(cx, |editor, cx| {
        let snapshot = editor.display_snapshot(cx);
        let selections = editor.selections.all::<language::Point>(&snapshot);
        let text = editor.text(cx);
        let mut rows = BTreeSet::new();
        for selection in selections {
            let end = if selection.end.column == 0 && selection.end.row > selection.start.row {
                selection.end.row - 1
            } else {
                selection.end.row
            };
            rows.extend(selection.start.row..=end);
        }
        let mut start = 0;
        let mut edits = Vec::new();
        for (row, line) in text.split('\n').enumerate() {
            if rows.contains(&(row as u32)) {
                let body = line.trim_start_matches([' ', '\t']);
                let offset = start + line.len() - body.len();
                let old = ["-# ", "### ", "## ", "# "]
                    .into_iter()
                    .find(|p| body.starts_with(p))
                    .unwrap_or("");
                let replacement = if old == target { "" } else { target };
                edits.push((
                    MultiBufferOffset(offset)..MultiBufferOffset(offset + old.len()),
                    replacement,
                ));
            }
            start += line.len() + 1;
        }
        editor.transact(window, cx, |editor, _, cx| editor.edit(edits, cx));
    });
}

pub fn default_is_note() -> bool {
    paths::config_dir().join("new-tab-is-note").is_file()
}

pub fn new_note_command(window: &Window) -> &'static dyn gpui::Action {
    if window
        .highest_precedence_binding_for_action(&NewNote)
        .is_some()
    {
        &NewNote
    } else if default_is_note() {
        &NewDefaultDocument
    } else {
        &NewAlternateDocument
    }
}

pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-,", crate::shell::ShowSettings, Some("Workspace")),
        KeyBinding::new("ctrl-,", crate::shell::ShowSettings, Some("Editor")),
        KeyBinding::new(
            "ctrl-n",
            workspace::NewWindow,
            Some("Editor && mode == full"),
        ),
        KeyBinding::new("ctrl-n", workspace::NewWindow, Some("Workspace")),
        KeyBinding::new(
            "ctrl-alt-n",
            crate::windows::MoveTabToNewWindow,
            Some("Pane"),
        ),
        KeyBinding::new("ctrl-alt-t", NewAlternateDocument, Some("Workspace")),
        KeyBinding::new("ctrl-alt-s", SaveAsNote, Some("Editor")),
        KeyBinding::new("ctrl-alt-d", crate::disk::CompareWithDisk, Some("Editor")),
        KeyBinding::new("ctrl-/", ToggleSubtext, Some("Editor && mode == full")),
        KeyBinding::new("ctrl-shift-1", HeadingOne, Some("Editor && mode == full")),
        KeyBinding::new("ctrl-shift-2", HeadingTwo, Some("Editor && mode == full")),
        KeyBinding::new("ctrl-shift-3", HeadingThree, Some("Editor && mode == full")),
        KeyBinding::new(
            "ctrl-k ctrl-0",
            FoldHeadings,
            Some("Editor && mode == full"),
        ),
    ]);
}
