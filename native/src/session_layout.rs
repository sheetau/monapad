use editor::Editor;
use gpui::{Context, Entity, Window};
use serde::{Deserialize, Serialize};
use settings::Settings as _;
use workspace::{Pane, SplitDirection, Workspace};

use crate::import::StartupTab;

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TabView {
    pub id: Option<String>,
    pub pinned: bool,
    pub word_wrap: Option<bool>,
    pub font_size: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_view_state")]
    pub view_state: Option<EditorViewState>,
}

// Monaco occasionally persisted null or an older, partial view-state object.
fn deserialize_view_state<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<EditorViewState>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EditorViewState {
    cursor_state: Vec<Cursor>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Cursor {
    position: Position,
    selection_start: Position,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Position {
    line_number: u32,
    column: u32,
}

impl Position {
    fn point(&self, buffer: &language::BufferSnapshot) -> language::Point {
        let point = language::PointUtf16::new(
            self.line_number.saturating_sub(1),
            self.column.saturating_sub(1),
        );
        buffer.point_utf16_to_point(
            buffer.clip_point_utf16(language::Unclipped(point), language::Bias::Left),
        )
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layout {
    primary_tab_id: Option<String>,
    split: Option<Split>,
    ratios: Option<Ratios>,
}

#[derive(Deserialize, Serialize)]
struct Ratios {
    left: Option<f32>,
    top: Option<f32>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Split {
    tab_id: String,
    side: String,
}

#[derive(Default, Deserialize, Serialize)]
pub struct StartupWindow {
    pub tabs: Vec<StartupTab>,
    pub views: Vec<TabView>,
    pub layout: Layout,
    pub active: Option<String>,
}

// Earlier beta profiles may already have a staged first-launch file.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum PendingWindow {
    Current(StartupWindow),
    Earlier(Vec<StartupTab>),
}

impl From<PendingWindow> for StartupWindow {
    fn from(value: PendingWindow) -> Self {
        match value {
            PendingWindow::Current(window) => window,
            PendingWindow::Earlier(tabs) => Self {
                tabs,
                ..Self::default()
            },
        }
    }
}

pub fn apply(
    views: &[(TabView, Entity<Editor>)],
    layout: &Layout,
    active: Option<&str>,
    ws: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let find = |id: &str| {
        views
            .iter()
            .find(|(view, _)| view.id.as_deref() == Some(id))
            .map(|(_, editor)| editor)
    };
    let primary = ws.active_pane().clone();
    let mut secondary: Option<(Entity<Pane>, &Entity<Editor>)> = None;
    if let Some(split) = &layout.split
        && let Some(editor) = find(&split.tab_id)
        && primary.read(cx).items_len() > 1
    {
        let direction = match split.side.as_str() {
            "left" => Some(SplitDirection::Left),
            "right" => Some(SplitDirection::Right),
            "top" => Some(SplitDirection::Up),
            "bottom" => Some(SplitDirection::Down),
            _ => None,
        };
        if let Some(direction) = direction {
            let pane = ws.split_pane(primary.clone(), direction, window, cx);
            workspace::move_item(&primary, &pane, editor.entity_id(), 0, true, window, cx);
            if let Some(ratio) = layout.ratios.as_ref().and_then(|r| match direction {
                SplitDirection::Left | SplitDirection::Right => r.left,
                SplitDirection::Up | SplitDirection::Down => r.top,
            }) {
                ws.set_initial_split_ratio(ratio, window, cx);
            }
            secondary = Some((pane, editor));
        }
    }
    for (view, editor) in views {
        editor.update(cx, |e, cx| {
            if let Some(state) = &view.view_state
                && !state.cursor_state.is_empty()
                && let Some(buffer) = e.buffer().read(cx).as_singleton()
            {
                let snapshot = buffer.read(cx).snapshot();
                let selections = state.cursor_state.iter().map(|cursor| {
                    cursor.selection_start.point(&snapshot)..cursor.position.point(&snapshot)
                });
                e.change_selections(editor::SelectionEffects::no_scroll(), window, cx, |s| {
                    s.select_ranges(selections)
                });
            }
            if let Some(wrap) = view.word_wrap {
                e.set_soft_wrap_mode(
                    if wrap {
                        settings::SoftWrap::EditorWidth
                    } else {
                        settings::SoftWrap::None
                    },
                    cx,
                );
            }
            if let Some(size) = view.font_size.filter(|size| (6.0..=96.0).contains(size)) {
                let base = theme_settings::ThemeSettings::get_global(cx).buffer_font_size(cx);
                e.set_view_zoom(size / f32::from(base), cx);
            }
        });
        if view.pinned {
            let pane = secondary
                .as_ref()
                .filter(|(_, item)| *item == editor)
                .map(|(p, _)| p)
                .unwrap_or(&primary);
            pane.update(cx, |p, cx| {
                if let Some(i) = p.index_for_item(editor) {
                    p.pin_tab_at(i, window, cx);
                }
            });
        }
    }
    if let Some(editor) = layout.primary_tab_id.as_deref().and_then(find) {
        ws.activate_item(editor, true, true, window, cx);
    }
    if let Some(editor) = active.and_then(find) {
        ws.activate_item(editor, true, true, window, cx);
    }
}
