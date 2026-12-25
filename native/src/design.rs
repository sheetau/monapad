//! Geometry shared by the notebook chrome. Color roles come from the active theme.
use gpui::{AnyElement, PathBuilder, Pixels, canvas, point};
use ui::prelude::*;

pub const INSET: f32 = 5.;
pub const GAP: f32 = 5.;
pub const COMPACT_GAP: f32 = 2.;
pub const ROW: f32 = 24.;
// Keep the full inset below the topmost Windows frame pixel.
pub const FRAME_TOP: f32 = 1.;
pub const TAB_TOP: f32 = INSET + FRAME_TOP;
pub const CAPTION_HEIGHT: f32 = ROW + TAB_TOP;
pub const EDITOR_TOP_PADDING: f32 = 15.;
pub const FOCUS_TOP_PADDING: f32 = 50.;
pub const CONTROL: f32 = 22.;
pub const ROW_PADDING: f32 = 7.;
pub const RADIUS: f32 = 5.;
pub const ADD_SLOT: f32 = ROW + 2. * COMPACT_GAP;
pub const TAB_WIDTH: f32 = 220.;
pub const CHOICE_MENU_WIDTH: f32 = 230.;
pub const SIDE_WIDTH: f32 = 225.;
pub const ROW_HOVER_OPACITY: f32 = 0.6;

pub fn label_size() -> LabelSize {
    LabelSize::Custom(rems_from_px(ui::TEXT_MD))
}
pub fn caption_size() -> LabelSize {
    LabelSize::Custom(rems_from_px(ui::TEXT_XS))
}

/// Keep a translated label on one line and reserve space for its adjacent controls.
pub fn settings_label(key: &'static str, color: Color) -> gpui::Stateful<gpui::Div> {
    let text = crate::locale::label(key);
    div()
        .id(key)
        .min_w_0()
        .flex_1()
        .overflow_hidden()
        .tooltip(ui::Tooltip::text(text.clone()))
        .child(Label::new(text).size(label_size()).color(color).truncate())
}

/// GPUI's overflow mask is rectangular. Paint only the four areas outside the
/// quarter circles after the editor, gutter and minimap have all painted.
pub fn editor_corners(radius: Pixels) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let mut mask = PathBuilder::fill();
            for (corner, dx, dy) in [
                (bounds.origin, 1., 1.),
                (bounds.top_right(), -1., 1.),
                (bounds.bottom_left(), 1., -1.),
                (bounds.bottom_right(), -1., -1.),
            ] {
                let offset = |x, y| corner + point(radius * dx * x, radius * dy * y);
                mask.move_to(corner);
                mask.line_to(offset(1., 0.));
                mask.cubic_bezier_to(offset(0., 1.), offset(0.447715, 0.), offset(0., 0.447715));
                mask.close();
            }
            if let Ok(path) = mask.build() {
                window.paint_path(path, cx.theme().colors().panel_background);
            }
            let mut border = gpui::outline(
                bounds,
                cx.theme().colors().border_variant,
                gpui::BorderStyle::Solid,
            );
            border.corner_radii = radius.into();
            window.paint_quad(border);
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
