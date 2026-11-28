use gpui::{App, Task};
use settings::Settings;
use std::sync::Arc;
use workspace::{
    AppState, RestoreOnStartupBehavior, SessionWorkspace, WorkspaceDb, WorkspaceSettings,
};

/// Search and bookmark excerpts edit the same buffers as their source tabs. Give
/// each dirty buffer a normal document tab for the existing save/recovery flow,
/// including edits made in an excerpt whose source has never been opened.
pub fn prepare_close_buffers(
    workspace: &mut workspace::Workspace,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<workspace::Workspace>,
) -> Vec<gpui::EntityId> {
    use editor::Editor;
    use std::collections::{BTreeMap, HashSet};

    let mut documents = HashSet::new();
    let mut sources = BTreeMap::new();
    let mut views = Vec::new();
    for pane in workspace.panes() {
        for item in pane.read(cx).items() {
            let editor = item.downcast::<Editor>().or_else(|| {
                item.downcast::<search::ProjectSearchView>()?;
                item.act_as::<Editor>(cx)
            });
            let Some(editor) = editor else { continue };
            let buffer = editor.read(cx).buffer().read(cx);
            if let Some(source) = buffer.as_singleton() {
                documents.insert(source.entity_id());
            } else if item.is_dirty(cx) {
                let mut contains_edits = false;
                buffer.for_each_buffer(&mut |source| {
                    if source.read(cx).is_dirty() {
                        contains_edits = true;
                        sources
                            .entry(source.entity_id())
                            .or_insert_with(|| (pane.clone(), source.clone()));
                    }
                });
                if contains_edits {
                    views.push(item.item_id());
                }
            }
        }
    }
    for (id, (pane, source)) in sources {
        if !documents.contains(&id) {
            workspace.open_project_item::<Editor>(
                Some(pane),
                source,
                false,
                false,
                true,
                false,
                window,
                cx,
            );
        }
    }
    views
}

pub fn previous_windows(state: Arc<AppState>, cx: &mut App) -> Task<bool> {
    let mode = WorkspaceSettings::get_global(cx).restore_on_startup;
    let session = state.session.read(cx);
    let id = session.last_session_id().map(str::to_owned);
    let order = session.last_session_window_stack();
    let db = WorkspaceDb::global(cx);
    cx.spawn(async move |cx| {
        let locations = match (mode, id) {
            (
                RestoreOnStartupBehavior::LastSession | RestoreOnStartupBehavior::LastWorkspace,
                Some(id),
            ) => {
                let ordered = order.is_some();
                let mut windows =
                    workspace::last_session_workspace_locations(&db, &id, order, state.fs.as_ref())
                        .await
                        .unwrap_or_default();
                if matches!(mode, RestoreOnStartupBehavior::LastWorkspace) {
                    windows.truncate(1);
                } else if ordered {
                    windows.reverse();
                }
                windows
            }
            (
                RestoreOnStartupBehavior::LastSession | RestoreOnStartupBehavior::LastWorkspace,
                _,
            ) => workspace::last_opened_workspace_location(&db, state.fs.as_ref())
                .await
                .into_iter()
                .map(|(workspace_id, location, paths)| SessionWorkspace {
                    workspace_id,
                    location,
                    paths,
                    window_id: None,
                })
                .collect(),
            _ => return false,
        };
        let windows = cx.update(|cx| workspace::read_serialized_multi_workspaces(locations, cx));
        let mut last = None;
        for (index, window) in windows.into_iter().enumerate() {
            if !approve_batch(index, last, cx).await {
                break;
            }
            if let Ok(handle) = workspace::restore_multiworkspace(window, state.clone(), cx).await {
                last = Some(handle);
            }
        }
        last.is_some()
    })
}

pub async fn approve_batch(
    index: usize,
    last: Option<gpui::WindowHandle<workspace::MultiWorkspace>>,
    cx: &mut gpui::AsyncApp,
) -> bool {
    if index >= 12 {
        return false;
    }
    if index == 0 || index % 3 != 0 {
        return true;
    }
    let Some(window) = last else {
        return false;
    };
    let Ok(response) = window.update(cx, |_, window, cx| {
        window.prompt(
            gpui::PromptLevel::Info,
            crate::locale::text("restore.moreTitle"),
            Some(crate::locale::text("restore.moreDetail")),
            &[
                crate::locale::text("restore.keep"),
                crate::locale::text("restore.more"),
            ],
            cx,
        )
    }) else {
        return false;
    };
    response.await == Ok(1)
}
