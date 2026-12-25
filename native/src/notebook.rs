use crate::import::{RecoveredFile, StartupTab};
use crate::session_layout::{PendingWindow, StartupWindow};
use gpui::{App, AppContext, Context, Entity, TaskExt, Window};
use std::{path::PathBuf, sync::Arc};
use workspace::{AppState, OpenMode, Pane, Workspace};

pub fn start(
    notes: PathBuf,
    files: Vec<PathBuf>,
    state: Arc<AppState>,
    instance: crate::instance::Instance,
    cx: &mut App,
) {
    let restore = files
        .is_empty()
        .then(|| crate::restore::previous_windows(state.clone(), cx));
    let startup = cx.spawn(async move |cx| {
        let restored = match restore {
            Some(restore) => restore.await,
            None => false,
        };
        if !restored {
            let pending = crate::import::library().join("open-once.json");
            let mut groups: Vec<StartupWindow> = match std::fs::read(&pending) {
                Ok(data) => serde_json::from_slice::<Vec<PendingWindow>>(&data)?
                    .into_iter()
                    .map(Into::into)
                    .collect(),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(error) => return Err(error.into()),
            };
            if groups.is_empty() {
                groups.push(StartupWindow::default());
            }
            groups[0]
                .tabs
                .extend(files.into_iter().map(StartupTab::File));
            let mut last = None;
            for (index, group) in groups.into_iter().enumerate() {
                if !crate::restore::approve_batch(index, last, cx).await {
                    break;
                }
                last = Some(new_window(&notes, group, state.clone(), cx).await?);
            }
            if pending.exists() {
                std::fs::rename(&pending, pending.with_file_name("imported-windows.json"))?;
            }
        }
        anyhow::Ok(())
    });
    instance.listen(startup, cx);
}

async fn new_window(
    notes: &std::path::Path,
    group: StartupWindow,
    state: Arc<AppState>,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<gpui::WindowHandle<workspace::MultiWorkspace>> {
    let opened = cx
        .update(|cx| {
            Workspace::new_local(Vec::new(), state, None, None, None, OpenMode::NewWindow, cx)
        })
        .await?;
    let open_paths = |paths, cx: &mut gpui::AsyncApp| {
        opened.window.update(cx, |_, window, cx| {
            opened.workspace.update(cx, |ws, cx| {
                ws.open_paths(
                    paths,
                    workspace::OpenOptions {
                        visible: Some(workspace::OpenVisible::OnlyDirectories),
                        ..Default::default()
                    },
                    None,
                    window,
                    cx,
                )
            })
        })
    };
    open_paths(vec![notes.to_owned()], cx)?.await;
    if group.tabs.is_empty() {
        opened
            .window
            .update(cx, |_, window, cx| {
                opened.workspace.update(cx, |ws, cx| {
                    crate::writing::new_document(ws, false, window, cx)
                })
            })?
            .await?;
    } else {
        let mut editors = Vec::new();
        let mut views = group.views.into_iter();
        let mut last_explicit = None;
        for tab in group.tabs {
            let open_editor = |path, cx: &mut gpui::AsyncApp| {
                let task = open_paths(vec![path], cx)?;
                anyhow::Ok(async move {
                    let mut editor = None;
                    for item in task.await.into_iter().flatten() {
                        editor = item?.downcast::<editor::Editor>();
                    }
                    anyhow::Ok(editor)
                })
            };
            let editor = match tab {
                StartupTab::File(path) => {
                    open_editor(crate::import::library().join(path), cx)?.await?
                }
                StartupTab::Draft { draft_copy } => {
                    Some(restore_draft(&opened, draft_copy, cx).await?)
                }
                StartupTab::Recovered(file) => {
                    let original = open_editor(file.original.clone(), cx)?.await;
                    if let Ok(Some(editor)) = original
                        && restore_file(&file, editor.clone(), cx).await?
                    {
                        Some(editor)
                    } else {
                        Some(restore_draft(&opened, file.working_copy, cx).await?)
                    }
                }
            };
            match (views.next(), editor) {
                (Some(view), Some(editor)) => editors.push((view, editor)),
                (None, Some(editor)) => last_explicit = Some(editor),
                _ => {}
            }
        }
        opened.window.update(cx, |_, window, cx| {
            opened.workspace.update(cx, |ws, cx| {
                crate::session_layout::apply(
                    &editors,
                    &group.layout,
                    group.active.as_deref(),
                    ws,
                    window,
                    cx,
                );
                if let Some(editor) = last_explicit {
                    ws.activate_item(&editor, true, true, window, cx);
                }
            })
        })?;
    }
    opened
        .window
        .update(cx, |_, window, _| window.activate_window())?;
    Ok(opened.window)
}

// When the original or a reliable saved baseline is unavailable, recover the
// text without making the private backup the destination of a future Save.
async fn restore_draft(
    opened: &workspace::OpenResult,
    draft_copy: PathBuf,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<Entity<editor::Editor>> {
    let path = crate::import::library().join(draft_copy);
    let text = cx
        .background_executor()
        .spawn(async move { std::fs::read_to_string(path) })
        .await?;
    let editor = opened
        .window
        .update(cx, |_, window, cx| {
            opened.workspace.update(cx, |ws, cx| {
                editor::Editor::new_in_workspace(ws, window, cx)
            })
        })?
        .await?;
    opened.window.update(cx, |_, window, cx| {
        editor.update(cx, |editor, cx| editor.set_text(text, window, cx))
    })?;
    Ok(editor)
}

async fn restore_file(
    file: &RecoveredFile,
    editor: Entity<editor::Editor>,
    cx: &mut gpui::AsyncApp,
) -> anyhow::Result<bool> {
    let working_copy = crate::import::library().join(&file.working_copy);
    let baseline = crate::import::library().join(&file.baseline);
    let (contents, mut baseline) = cx
        .background_executor()
        .spawn(async move {
            Ok::<_, std::io::Error>((
                std::fs::read_to_string(working_copy)?,
                std::fs::read_to_string(baseline)?,
            ))
        })
        .await?;
    language::LineEnding::normalize(&mut baseline);
    Ok(cx.update(|cx| {
        let Some(buffer) = editor.read(cx).buffer().read(cx).as_singleton() else {
            return false;
        };
        buffer.update(cx, |buffer, cx| {
            if buffer.is_dirty() {
                return false;
            }
            let bom_changed = file
                .file_baseline_has_bom
                .is_some_and(|bom| bom != buffer.has_bom());
            buffer.restore_unsaved_contents(contents, Some(baseline), buffer.saved_mtime(), cx);
            if bom_changed {
                buffer.set_conflict();
            }
            if let Some(bom) = file.has_bom {
                buffer.set_has_bom(bom);
            }
            match file.eol.as_deref() {
                Some("\r\n") => buffer.set_line_ending(language::LineEnding::Windows, cx),
                Some("\n") => buffer.set_line_ending(language::LineEnding::Unix, cx),
                _ => {}
            }
            true
        })
    }))
}

pub fn install(cx: &mut App) {
    cx.observe_new(|_: &mut workspace::MultiWorkspace, window, cx| {
        if let Some(window) = window {
            let root = cx.weak_entity();
            window.on_window_should_close(cx, move |window, cx| {
                root.update(cx, |root, cx| {
                    root.close_window(&workspace::CloseWindow, window, cx);
                    false
                })
                .unwrap_or(true)
            });
        }
    })
    .detach();
    cx.set_global(workspace::PaneSearchBarCallbacks {
        setup_search_bar: |languages, toolbar, window, cx| {
            let bar = cx.new(|cx| search::BufferSearchBar::new(languages, window, cx));
            toolbar.update(cx, |toolbar, cx| {
                toolbar.add_item(bar, window, cx);
            });
        },
        wrap_div_with_search_actions: search::buffer_search::register_pane_search_actions,
    });
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let Some(window) = window else { return };
        let shell = crate::chrome::install(workspace, window, cx);
        crate::share::install(workspace);
        crate::writing::install(workspace);
        crate::preferences::install(workspace);
        crate::appearance::install(workspace);
        crate::note_actions::install(workspace);
        crate::windows::install(workspace);
        crate::disk::install(workspace);
        crate::updates::install(workspace, window, cx);
        crate::japanese::install(workspace);
        initialize_pane(workspace, workspace.active_pane(), window, cx);
        cx.subscribe_in(&cx.entity(), window, |workspace, _, event, window, cx| {
            if let workspace::Event::PaneAdded(pane) = event {
                initialize_pane(workspace, pane, window, cx);
            }
            if matches!(
                event,
                workspace::Event::ActiveItemChanged | workspace::Event::UserSavedItem { .. }
            ) {
                crate::recent::record(workspace, cx);
            }
        })
        .detach();
        cx.spawn_in(window, async move |workspace, cx| {
            let panel = project_panel::ProjectPanel::load(workspace.clone(), cx.clone()).await?;
            workspace.update_in(cx, |workspace, window, cx| {
                crate::shell::frame_notes(&shell, &panel, cx);
                workspace.add_panel(panel, window, cx);
            })?;
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    })
    .detach();
}

fn initialize_pane(
    workspace: &Workspace,
    pane: &Entity<Pane>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let owner = cx.weak_entity();
    let shell = workspace
        .titlebar_item()
        .and_then(|view| view.downcast::<crate::shell::NotebookShell>().ok());
    pane.update(cx, |pane, cx| {
        if let Some(shell) = shell {
            pane.set_render_tab_bar(cx, move |pane, window, cx| {
                shell.read(cx).pane_header(pane, &cx.entity(), window, cx)
            });
        }
        pane.set_should_display_tab_bar(move |_, cx| {
            owner
                .upgrade()
                .is_some_and(|ws| ws.read(cx).panes().len() > 1)
        })
    });
    let languages = workspace.project().read(cx).languages().clone();
    pane.read(cx).toolbar().clone().update(cx, |toolbar, cx| {
        let search = cx.new(|cx| search::BufferSearchBar::new(Some(languages), window, cx));
        toolbar.add_item(search, window, cx);
        let style = cx.new(git_ui_core::file_diff_view::FileDiffStyleToolbar::new);
        toolbar.add_item(style, window, cx);
        let disk = cx.new(|_| crate::disk_toolbar::DiskToolbar::default());
        toolbar.add_item(disk, window, cx);
        let results = cx.new(|_| search::project_search::ProjectSearchBar::new());
        toolbar.add_item(results, window, cx);
    });
}
