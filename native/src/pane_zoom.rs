use gpui::{AnyElement, App, Entity, WindowControlArea};
use platform_title_bar::platforms::platform_windows::WindowsWindowControls;
use ui::{IconButton, Tooltip, prelude::*};
use workspace::Pane;

use crate::{design, tab_strip};

/// Prefer an explicit directional shortcut, then the shared Focus toggle.
pub fn command(focused: bool, window: &gpui::Window) -> &'static dyn gpui::Action {
    let direction: &dyn gpui::Action = if focused {
        &workspace::ZoomOut
    } else {
        &workspace::ZoomIn
    };
    if window
        .highest_precedence_binding_for_action(direction)
        .is_some()
    {
        direction
    } else {
        &workspace::ToggleZoom
    }
}

pub fn titlebar(pane: Entity<Pane>, cx: &App) -> AnyElement {
    let model = pane.read(cx);
    let items: Vec<_> = model.items().collect();
    let index = model.active_item_index();
    let title = items.get(index).map(|item| {
        let item = item.as_ref();
        let path = tab_strip::file_path(item, cx);
        let note = path.as_deref().is_some_and(crate::note_titles::is_note);
        div()
            .min_w_0()
            .truncate()
            .text_size(rems_from_px(ui::TEXT_MD))
            .text_color(if note {
                cx.theme().colors().text_accent.opacity(0.5)
            } else {
                cx.theme().colors().text_disabled
            })
            .when(model.preview_item_id() == Some(item.item_id()), |name| {
                name.italic()
            })
            .child(tab_strip::tab_title(item, path.as_deref(), cx))
    });
    let height = px(design::ROW + design::FRAME_TOP);
    h_flex()
        .h(height)
        .w_full()
        .flex_none()
        .bg(cx.theme().colors().editor_background)
        .child(
            IconButton::new("restore-pane", IconName::Minimize)
                .square_size(px(crate::status::BUTTON_SIZE))
                .icon_size(IconSize::Small)
                .style(ui::ButtonStyle::Transparent)
                .icon_color(Color::Muted)
                .hover_color(Color::Default)
                .aria_label(crate::locale::label("pane.zoomOut"))
                .tooltip(|window, cx| {
                    Tooltip::for_action(
                        crate::locale::label("pane.zoomOut"),
                        command(true, window),
                        cx,
                    )
                })
                .on_click(move |_, window, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.toggle_zoom(&workspace::ToggleZoom, window, cx)
                    })
                }),
        )
        .child(
            h_flex()
                .h_full()
                .flex_1()
                .min_w_0()
                .justify_center()
                .px(px(design::ROW_PADDING))
                .overflow_hidden()
                .window_control_area(WindowControlArea::Drag)
                .children(title),
        )
        .child(
            WindowsWindowControls::new(height)
                .minimize_radius(px(design::RADIUS))
                .symbol_offset_y(px(-design::FRAME_TOP / 2.)),
        )
        .into_any_element()
}
