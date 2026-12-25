use settings::Settings;
use gpui::{AnyElement, App, AppContext, Entity, MouseButton, Window};
use ui::{IconButton, Tooltip, prelude::*};
use workspace::{Pane, SaveIntent, pane::DraggedTab};

use crate::{design, locale::label};

pub fn render(
    pane: &Entity<Pane>,
    slots: &crate::tab_drag::TabSlots,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    render_model(
        pane,
        pane.read(cx),
        slots,
        cx.theme().colors().title_bar_background,
        window,
        cx,
    )
}

pub fn render_model(
    pane: &Entity<Pane>,
    model: &Pane,
    slots: &crate::tab_drag::TabSlots,
    background: gpui::Hsla,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let mut strip = h_flex().min_w_0().flex_none();
    let items: Vec<_> = model.items().collect();
    let details = util::disambiguate::compute_disambiguation_details(&items, |item, detail| {
        item.tab_content_text(detail, cx)
    });
    let show_paths = cx.global::<editor::EditorDisplayOptions>().show_tab_paths;
    let titles: Vec<_> = items
        .iter()
        .map(|item| {
            let path = file_path(item.as_ref(), cx);
            (
                item.item_id(),
                tab_title(item.as_ref(), path.as_deref(), cx),
            )
        })
        .collect();
    let active = items
        .get(model.active_item_index())
        .map(|item| item.item_id());
    let slots = slots.for_pane(pane);
    let outside = slots.outside();
    let available = f32::from(slots.tab_space());
    let held = slots.held_span(model);
    let width = held.unwrap_or(available).min(available);
    let open_count = items.len()
        - usize::from(outside.is_some_and(|id| titles.iter().any(|(item, _)| *item == id)));
    // The original strip uses the shared whole-pixel width before distributing spare pixels.
    let compact = open_count > 0 && (width / open_count as f32).floor() <= 60.;
    let (faces, span) = slots.transitions.layout(
        pane,
        &titles,
        active,
        model.preview_item_id(),
        outside,
        slots.drag(),
        available,
        held,
        window,
    );
    strip = strip
        .relative()
        .h(px(design::ROW))
        .w(px(span))
        .overflow_hidden();
    let mut dragged_face = None;
    for face in faces {
        let fraction = face.opacity;
        // Every slot includes its trailing gap, including the one before the add button.
        let face_width = (face.rect.width - design::COMPACT_GAP).max(0.);
        let tab_face = div().w(px(face_width)).h_full();
        let slot = div()
            .absolute()
            .left(px(face.rect.x))
            .top_0()
            .min_w_0()
            .w(px(face.rect.width))
            .h(px(design::ROW));
        let Some(index) = face.index else {
            strip = strip.child(slot.child(
                tab_face.overflow_hidden()
                    .rounded(px(design::RADIUS))
                    .when(face.selected, |s| {
                        s.bg(cx.theme().colors().element_selected)
                    })
                    .opacity(fraction)
                    .child(
                        h_flex()
                            .h(px(design::ROW))
                            .pl(px(design::ROW_PADDING))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_fade()
                                    .child(
                                        Label::new(face.title)
                                            .size(design::label_size())
                                            .single_line(),
                                    ),
                            ),
                    ),
            ));
            continue;
        };
        let item = items[index];
        let id = item.item_id();
        let active = index == model.active_item_index();
        let pinned = index < model.pinned_count();
        let file = file_path(item.as_ref(), cx);
        let note = file.as_deref().is_some_and(crate::note_titles::is_note);
        let preview = model.preview_item_id() == Some(id);
        let title = face.title;
        let tooltip = file
            .as_deref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| title.clone());
        let detail = details[index].max(usize::from(show_paths));
        let directory = tab_directory(item.as_ref(), file.as_deref(), detail, cx);
        let comparing = model.has_presentation(id);
        let buffer = item
            .act_as::<editor::Editor>(cx)
            .and_then(|editor| editor.read(cx).buffer().read(cx).as_singleton());
        let disk_actions = buffer
            .as_ref()
            .map(|buffer| crate::disk::DiskActions::for_buffer(buffer.read(cx), comparing));
        let conflict = buffer.as_ref().map_or_else(
            || item.has_conflict(cx),
            |buffer| crate::disk_state::visible_conflict(buffer, cx),
        );
        let warning = disk_actions.and_then(|actions| actions.warning_label(conflict));
        let missing = disk_actions.is_some_and(|actions| actions.missing);
        let disk_indicator = comparing || warning.is_some();
        let dirty = !note && item.is_dirty(cx);
        let marked = dirty || conflict;
        let can_close = active || !compact;
        let show_end = pinned || active || marked || (can_close && slots.hovered(id));
        let end_width = design::ROW - 2. * design::COMPACT_GAP;
        let end_space = if show_end { end_width + 4. } else { 0. };
        let drag = DraggedTab {
            pane: pane.clone(),
            item: item.clone(),
            ix: index,
            detail: 0,
            is_active: active,
        };
        let hover_slots = slots.clone();
        let grab_slots = slots.clone();
        let drag_slots = slots.clone();
        let select = pane.clone();
        let invoke = pane.clone();
        let close = pane.clone();
        let close_slots = slots.clone();
        let middle_slots = slots.clone();
        let middle = pane.clone();
        let hit = crate::tab_transition::slot(index, items.len(), width);
        let model_x = hit.x;
        let bounds = slots.record(pane, id, px(face.rect.width));
        let hit_bounds = bounds.clone();
        let colors = cx.theme().colors();
        let hover = colors.element_hover.opacity(design::ROW_HOVER_OPACITY);
        let mut tab = h_flex()
            .id(("notebook-tab", id))
            .relative()
            .w_full()
            .group("notebook-tab")
            .role(gpui::Role::Tab)
            .aria_selected(active)
            .on_hover(move |inside, window, _| hover_slots.hover(id, *inside, window))
            .aria_label(title.clone())
            .on_click(move |event, window, cx| {
                if event.click_count() == 2 && preview {
                    invoke.update(cx, |pane, cx| {
                        pane.unpreview_item_if_preview(id);
                        cx.notify();
                    });
                } else if !matches!(event, gpui::ClickEvent::Mouse(_)) {
                    activate_tab(&invoke, id, window, cx);
                }
            })
            .min_w_0()
            .h(px(design::ROW))
            .pl(px(if disk_indicator {
                design::COMPACT_GAP
            } else {
                design::ROW_PADDING
            }))
            .pr(px(design::COMPACT_GAP))
            .gap(px(4.))
            .rounded(px(design::RADIUS))
            .map(|tab| {
                if active {
                    tab.bg(colors.element_selected)
                } else {
                    tab.hover(|tab| tab.bg(hover))
                }
            })
            .overflow_hidden()
            .tooltip(Tooltip::text(tooltip))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                grab_slots.grab(
                    id,
                    gpui::point(
                        event.position.x - hit_bounds.get().left() - px(face.rect.x - model_x),
                        event.position.y - hit_bounds.get().top(),
                    ),
                );
                window.prevent_default();
                activate_tab(&select, id, window, cx);
            })
            .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                if !pinned {
                    close_tab(&middle, &middle_slots, id, window, cx);
                }
                cx.stop_propagation();
            })
            .on_drag(drag, move |_, offset, window, cx| {
                let origin = window.mouse_position() - offset;
                let size = gpui::size(px(face_width.max(1.)), px(design::ROW));
                drag_slots.begin_feedback(gpui::Bounds::new(origin, size), window, cx);
                let slots = drag_slots.clone();
                cx.new(|cx| {
                    cx.on_release(move |_, cx| {
                        slots.settle(id);
                        crate::tab_drag::clear_feedback(cx);
                        cx.refresh_windows();
                    })
                    .detach();
                    gpui::EmptyView
                })
            });
        let mut text = h_flex()
            .relative()
            .flex_none()
            .gap(px(4.))
            .whitespace_nowrap();
        if disk_indicator {
            let owner = pane.clone();
            let control = if let Some(warning) = warning {
                crate::disk::warning_menu(
                    disk_actions.unwrap_or_default(),
                    warning,
                    gpui::Anchor::TopLeft,
                    move |window, cx| {
                        activate_tab(&owner, id, window, cx);
                        owner
                            .read(cx)
                            .presented_item()
                            .map(|item| item.item_focus_handle(cx))
                    },
                )
                .into_any_element()
            } else {
                IconButton::new(("compare", id), IconName::Diff)
                    .square_size(px(20.))
                    .icon_size(IconSize::Small)
                    .icon_color(Color::Muted)
                    .hover_color(Color::Default)
                    .tooltip(Tooltip::for_action_title(
                        label("external.closeDiff"),
                        &crate::disk::CompareWithDisk,
                    ))
                    .on_click(move |_, window, cx| {
                        activate_tab(&owner, id, window, cx);
                        window.dispatch_action(Box::new(crate::disk::CompareWithDisk), cx);
                    })
                    .into_any_element()
            };
            text = text.child(
                div()
                    .flex_none()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(control),
            );
        } else if item
            .downcast::<markdown_preview::markdown_preview_view::MarkdownPreviewView>()
            .is_some()
        {
            text = text.child(
                Icon::new(IconName::Eye)
                    .size(IconSize::Small)
                    .color(Color::Muted),
            );
        } else if item.downcast::<keymap_editor::KeymapEditor>().is_some() {
            text = text.child(
                Icon::new(IconName::Keyboard)
                    .size(IconSize::Small)
                    .color(Color::Muted),
            );
        } else if item.downcast::<search::ProjectSearchView>().is_some() {
            text = text.child(
                Icon::new(IconName::MagnifyingGlass)
                    .size(IconSize::Small)
                    .color(Color::Muted),
            );
        } else if workspace::item::ItemSettings::get_global(cx).file_icons
            && item.downcast::<editor::Editor>().is_some()
            && buffer.is_some()
            && let Some(icon) = item.tab_icon(window, cx)
        {
            text = text.child(icon.size(IconSize::Small).color(Color::Muted));
        }
        let text = text
            .child(
                div()
                    .flex_none()
                    .text_size(rems_from_px(ui::TEXT_MD))
                    .when(preview, |name| name.italic())
                    .text_color(if missing {
                        Color::Warning.color(cx)
                    } else if note {
                        cx.theme()
                            .colors()
                            .text_accent
                            .opacity(if active { 1. } else { 0.5 })
                    } else if active {
                        cx.theme().colors().text
                    } else {
                        cx.theme().colors().text_disabled
                    })
                    .group_hover("notebook-tab", |label| {
                        label.text_color(if missing {
                            Color::Warning.color(cx)
                        } else if note {
                            cx.theme().colors().text_accent
                        } else {
                            cx.theme().colors().text
                        })
                    })
                    .child(title),
            )
            .when_some(directory, |row, directory| {
                row.child(
                    div().flex_none().child(
                        Label::new(directory)
                            .size(design::caption_size())
                            .color(Color::Muted)
                            .single_line(),
                    ),
                )
            });
        let surface = if active {
            background.blend(colors.element_selected)
        } else if slots.hovered(id) {
            background.blend(hover)
        } else {
            background
        };
        // Paint across the full intrinsic content row, including icons and directory.
        // Its parent's content mask supplies the actual edge after flex layout.
        let fade = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let clip = bounds.intersect(&window.content_mask().bounds);
                if bounds.right() > clip.right() && clip.size.width > px(0.) {
                    let width = px(16.);
                    let band = gpui::Bounds::new(
                        gpui::point(clip.right() - width, bounds.top()),
                        gpui::size(width, bounds.size.height),
                    );
                    window.paint_quad(gpui::fill(
                        band,
                        gpui::linear_gradient(
                            90.,
                            gpui::linear_color_stop(surface.opacity(0.), 0.),
                            gpui::linear_color_stop(surface, 1.),
                        ),
                    ));
                }
            },
        )
        .absolute()
        .inset_0();
        tab = tab.child(
            h_flex()
                .mr(px(end_space))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(text.child(fade)),
        );
        if pinned {
            let owner = pane.clone();
            let unpin = IconButton::new(("unpin", id), IconName::Pin)
                .square_size(px(design::ROW - 2. * design::COMPACT_GAP))
                .icon_size(IconSize::XSmall)
                .icon_color(if conflict {
                    Color::Warning
                } else if dirty {
                    Color::Accent
                } else {
                    Color::Muted
                })
                .hover_color(Color::Default)
                .tooltip(Tooltip::for_action_title(
                    label("notes.unpin"),
                    &workspace::pane::TogglePinTab,
                ))
                .on_click(move |_, window, cx| {
                    owner.update(cx, |pane, cx| {
                        let index = pane.items().position(|item| item.item_id() == id);
                        if let Some(index) = index {
                            pane.unpin_tab_at(index, window, cx);
                        }
                    })
                });
            tab = tab.child(
                div()
                    .absolute()
                    .right(px(design::COMPACT_GAP))
                    .top(px(design::COMPACT_GAP))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(unpin),
            );
        } else if show_end {
            let end = h_flex()
                .absolute()
                .right(px(design::COMPACT_GAP))
                .top(px(design::COMPACT_GAP))
                .size(px(end_width))
                .justify_center()
                .when(can_close, |end| {
                    let close_button = IconButton::new(("close", id), IconName::Close)
                        .shape(ui::IconButtonShape::Square)
                        .icon_size(IconSize::XSmall)
                        .aria_label(label("shell.close"))
                        .tooltip(Tooltip::for_action_title(
                            label("shell.close"),
                            &workspace::pane::CloseActiveItem::default(),
                        ))
                        .on_click(move |_, window, cx| {
                            close_tab(&close, &close_slots, id, window, cx);
                        });
                    end.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .when(marked, |face| {
                                    face.invisible()
                                        .group_hover("notebook-tab", |face| face.visible())
                                })
                                .child(close_button),
                        )
                })
                .when(marked, |end| {
                    end.child(
                        h_flex()
                            .absolute()
                            .inset_0()
                            .justify_center()
                            .when(can_close, |dot| {
                                dot.group_hover("notebook-tab", |dot| dot.invisible())
                            })
                            .child(ui::Indicator::dot().color(if conflict {
                                Color::Warning
                            } else {
                                Color::Accent
                            })),
                    )
                });
            tab = tab.child(end);
        }
        let document_actions = disk_actions.filter(|_| file.is_some()).map(|actions| {
            let owner = pane.clone();
            std::rc::Rc::new(move |menu| actions.add_to_tab_menu(menu, &owner, id))
                as std::rc::Rc<dyn Fn(ui::ContextMenu) -> ui::ContextMenu>
        });
        let menu = model.tab_with_context_menu(
            pane.clone(),
            index,
            tab.into_any_element(),
            Some((
                label("tabMenu.openInNewWindow"),
                Box::new(crate::windows::MoveTabToNewWindow),
            )),
            document_actions,
            cx,
        );
        strip = strip.child(
            gpui::canvas(move |area, _, _| bounds.set(area), |_, _, _, _| {})
                .absolute()
                .left(px(hit.x))
                .top_0()
                .w(px(hit.width))
                .h(px(design::ROW)),
        );
        if outside == Some(id) {
            strip = strip.child(slot);
            continue;
        }
        let face = tab_face
            .relative()
            .opacity(fraction)
            .child(
                div().occlude()
                    .when(window.is_maximized(), |tab| {
                        tab.extend_hitbox_to_window_top(px(design::TAB_TOP))
                    })
                    .child(menu),
            );
        let face =
            slot.child(face)
                .when_some(crate::tab_drag::insertion_edge(id, cx), |slot, after| {
                    let edge = div().absolute().bg(cx.theme().colors().text);
                    slot.child(
                        edge.top_0()
                            .h_full()
                            .w(px(2.))
                            .map(|e| if after { e.right_0() } else { e.left_0() }),
                    )
                });
        if slots.drag().is_some_and(|drag| drag.id == id) {
            dragged_face = Some(face);
        } else {
            strip = strip.child(face);
        }
    }
    strip = strip.children(dragged_face);
    let owner = pane.clone();
    let strip = h_flex().relative().min_w_0().child(strip).child(
        div().relative().flex_none().child(
            h_flex()
                .relative()
                .w(px(design::ADD_SLOT))
                .justify_center()
                .child(slots.measure_add_button())
                .child(
                    div().occlude().child(
                        IconButton::new("new-tab", IconName::Plus)
                            .square_size(px(design::ROW))
                            .icon_size(IconSize::Small)
                            .tooltip(Tooltip::for_action_title(
                                label("menu.new"),
                                &crate::writing::NewDefaultDocument,
                            ))
                            .on_click(move |_, window, cx| {
                                owner.update(cx, |pane, cx| {
                                    pane.activate_item(
                                        pane.active_item_index(),
                                        true,
                                        true,
                                        window,
                                        cx,
                                    )
                                });
                                window.dispatch_action(
                                    Box::new(crate::writing::NewDefaultDocument),
                                    cx,
                                )
                            }),
                    ),
                ),
        ),
    );
    let lane = slots.lane(pane);
    strip
        .child(lane)
        .child(slots.close_hover_area())
        .into_any_element()
}

fn activate_tab(pane: &Entity<Pane>, id: gpui::EntityId, window: &mut Window, cx: &mut App) {
    pane.update(cx, |pane, cx| {
        let index = pane.items().position(|item| item.item_id() == id);
        if let Some(index) = index {
            pane.activate_item(index, true, true, window, cx);
        }
    });
}

fn close_tab(
    pane: &Entity<Pane>,
    slots: &crate::tab_drag::TabSlots,
    id: gpui::EntityId,
    window: &mut Window,
    cx: &mut App,
) {
    slots.hold_width(pane, id);
    let close = pane.update(cx, |pane, cx| {
        pane.close_item_by_id(id, SaveIntent::Close, window, cx)
    });
    let pane = pane.downgrade();
    let slots = slots.clone();
    cx.spawn(async move |cx| {
        let _ = close.await;
        let _ = pane.read_with(cx, |pane, _| {
            if pane.items().any(|item| item.item_id() == id) {
                slots.cancel_close(id);
            }
        });
    })
    .detach();
}

pub(crate) fn tab_directory(
    item: &dyn workspace::ItemHandle,
    path: Option<&std::path::Path>,
    detail: usize,
    cx: &App,
) -> Option<gpui::SharedString> {
    if detail == 0 {
        return None;
    }
    item.act_as::<editor::Editor>(cx)
        .and_then(|editor| editor.read(cx).tab_description(detail, cx))
        .or_else(|| directory_hint(path?).map(Into::into))
}

pub fn directory_hint(path: &std::path::Path) -> Option<String> {
    Some(path.parent()?.file_name()?.to_string_lossy().into_owned())
}

pub fn file_path(item: &dyn workspace::ItemHandle, cx: &App) -> Option<std::path::PathBuf> {
    let editor = item.act_as::<editor::Editor>(cx)?;
    let buffer = editor.read(cx).buffer().read(cx).as_singleton()?;
    Some(buffer.read(cx).file()?.as_local()?.abs_path(cx))
}

pub fn tab_title(
    item: &dyn workspace::ItemHandle,
    path: Option<&std::path::Path>,
    cx: &App,
) -> String {
    if path.is_some_and(crate::note_titles::is_note) {
        return item
            .act_as::<editor::Editor>(cx)
            .and_then(|editor| editor.read(cx).buffer().read(cx).as_singleton())
            .and_then(|buffer| crate::note_titles::buffer_title(buffer.read(cx)))
            .unwrap_or_else(|| crate::locale::label("menu.newNote").to_string());
    }
    path.and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| {
            let title = item.tab_content_text(0, cx).to_string();
            if title == multi_buffer::MultiBuffer::DEFAULT_TITLE
                && item.downcast::<editor::Editor>().is_some_and(|editor| {
                    editor
                        .read(cx)
                        .buffer()
                        .read(cx)
                        .as_singleton()
                        .is_some_and(|buffer| buffer.read(cx).file().is_none())
                })
            {
                return crate::locale::text("file.untitled").to_owned();
            }
            let path = std::path::Path::new(&title);
            if path.is_absolute()
                && let Some(name) = path.file_name()
            {
                return name.to_string_lossy().into_owned();
            }
            title
        })
}
