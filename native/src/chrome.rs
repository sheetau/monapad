use gpui::{AppContext, Context, Window};
use ui::{ButtonLike, ContextMenu, PopoverMenu, prelude::*};
use workspace::Workspace;

use crate::{disk, share, writing};

pub fn install(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> gpui::Entity<crate::shell::NotebookShell> {
    crate::recent::install(workspace);
    let workspace_handle = cx.weak_entity();
    let menu = cx.new(|_| NotebookMenu {
        workspace: workspace_handle,
        press: Default::default(),
    });
    let document = cx.new(|_| crate::status::DocumentStatus::default());
    let encoding = cx.new(|_| encoding_selector::ActiveBufferEncoding::new(workspace));
    let language = cx.new(|_| language_selector::ActiveBufferLanguage::new(workspace));
    let ending = cx.new(|_| line_ending_selector::LineEndingIndicator::default());
    let owner = cx.weak_entity();
    let zoom = cx.new(|_| ZoomIndicator {
        workspace: owner,
        percent: None,
        observation: None,
    });
    let cursor = cx.new(|_| go_to_line::cursor_position::CursorPosition::new(workspace));
    workspace.status_bar().update(cx, |bar, cx| {
        bar.add_left_item(document, window, cx);
        bar.add_right_item(encoding, window, cx);
        bar.add_right_item(language, window, cx);
        bar.add_right_item(ending, window, cx);
        bar.add_right_item(zoom, window, cx);
        bar.add_right_item(cursor, window, cx);
    });
    crate::shell::install(workspace, menu, window, cx)
}

pub(crate) struct NotebookMenu {
    workspace: gpui::WeakEntity<Workspace>,
    press: std::rc::Rc<std::cell::Cell<gpui::Point<gpui::Pixels>>>,
}

#[derive(Clone)]
struct MenuSwipe;

fn menu_glyph(cx: &App) -> impl IntoElement {
    let ink = cx.theme().colors().text_disabled;
    let accent = cx.theme().colors().text_accent;
    v_flex()
        .w(px(16.))
        .gap(px(4.))
        .children([16., 9.].map(|width| {
            div()
                .w(px(width))
                .h(px(2.))
                .rounded_full()
                .bg(ink)
                .group_hover("notebook-menu-button", |glyph| glyph.bg(accent))
        }))
}

impl Render for NotebookMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::locale::label;
        let workspace = self.workspace.clone();
        let menu = PopoverMenu::new("notebook-menu")
            .anchor(gpui::Anchor::TopLeft)
            .trigger(
                ButtonLike::new("monapad")
                    .style(ui::ButtonStyle::Transparent)
                    .width(px(crate::design::ROW))
                    .height(px(crate::design::ROW).into())
                    .tooltip(ui::Tooltip::text(label("shell.menuHint")))
                    .child(menu_glyph(cx)),
            )
            .menu(move |window, cx| {
                Some(ContextMenu::build(window, cx, |menu, _, cx| {
                    let disk_actions = workspace
                        .upgrade()
                        .map(|ws| disk::DiskActions::for_workspace(ws.read(cx), cx))
                        .unwrap_or_default();
                    let focus = workspace
                        .upgrade()
                        .and_then(|ws| ws.read(cx).active_pane().read(cx).presented_item())
                        .map(|item| item.item_focus_handle(cx));
                    menu.when_some(focus, |menu, focus| menu.context(focus))
                        .submenu(label("shell.file"), {
                            |menu, _, _| {
                                menu.action(
                                    label("menu.new"),
                                    Box::new(writing::NewDefaultDocument),
                                )
                                .action(label("menu.newWindow"), Box::new(workspace::NewWindow))
                                .action(label("menu.open"), Box::new(workspace::OpenFiles))
                                .action(
                                    label("menu.recent"),
                                    Box::new(workspace::ToggleFileFinder::default()),
                                )
                                .separator()
                                .action(
                                    label("menu.save"),
                                    Box::new(workspace::Save { save_intent: None }),
                                )
                                .action(label("menu.saveAs"), Box::new(workspace::SaveAs))
                                .action(label("menu.saveAsNote"), Box::new(writing::SaveAsNote))
                                .separator()
                                .action(
                                    label("tabMenu.openInNewWindow"),
                                    Box::new(crate::windows::MoveTabToNewWindow),
                                )
                                .action(
                                    label("shell.close"),
                                    Box::new(workspace::pane::CloseActiveItem::default()),
                                )
                            }
                        })
                        .submenu(label("shell.edit"), |menu, _, _| {
                            menu.action(label("shell.undo"), Box::new(editor::actions::Undo))
                                .action(label("shell.redo"), Box::new(editor::actions::Redo))
                                .separator()
                                .action(label("shell.cut"), Box::new(editor::actions::Cut))
                                .action(label("shell.copy"), Box::new(editor::actions::Copy))
                                .action(label("shell.paste"), Box::new(editor::actions::Paste))
                                .action(
                                    label("shell.selectAll"),
                                    Box::new(editor::actions::SelectAll),
                                )
                                .separator()
                                .action(label("format.document"), Box::new(editor::actions::Format))
                        })
                        .submenu(label("menu.find"), |menu, _, _| {
                            menu.action(
                                label("menu.find"),
                                Box::new(zed_actions::buffer_search::Deploy::find()),
                            )
                            .action(
                                label("menu.replace"),
                                Box::new(zed_actions::buffer_search::Deploy::replace()),
                            )
                            .action(
                                label("menu.findAll"),
                                Box::new(workspace::pane::DeploySearch::default()),
                            )
                            .action(
                                label("menu.quickOpen"),
                                Box::new(workspace::ToggleFileFinder::default()),
                            )
                            .action(
                                label("menu.goToLine"),
                                Box::new(editor::actions::ToggleGoToLine),
                            )
                            .action(
                                label("menu.outline"),
                                Box::new(zed_actions::outline::ToggleOutline),
                            )
                        })
                        .separator()
                        .submenu(label("menu.notes"), |menu, window, _| {
                            menu.action(label("menu.notes"), Box::new(crate::shell::ShowNotes))
                                .action(
                                    label("menu.newNote"),
                                    writing::new_note_command(window).boxed_clone(),
                                )
                                .action(
                                    label("menu.recovery"),
                                    Box::new(writing::OpenRecoveryFolder),
                                )
                        })
                        .submenu(label("menu.view"), move |menu, _, _| {
                            menu.action(
                                label("menu.preview"),
                                Box::new(zed_actions::preview::markdown::OpenPreviewToTheSide),
                            )
                            .map(|menu| disk_actions.add_to_menu(menu))
                        })
                        .action(label("deviceShare.title"), Box::new(share::ShareNote))
                        .separator()
                        .action(
                            label("shell.sidebar"),
                            Box::new(crate::shell::ToggleSidebar),
                        )
                        .action(label("menu.settings"), Box::new(crate::shell::ShowSettings))
                        .action(label("menu.keymap"), Box::new(writing::OpenKeymap))
                        .action(
                            label("menu.showCommands"),
                            Box::new(zed_actions::command_palette::Toggle),
                        )
                        .separator()
                        .action(
                            label("menu.update"),
                            Box::new(crate::updates::CheckForUpdates),
                        )
                        .action(label("menu.about"), Box::new(writing::About))
                }))
            });
        let start = self.press.clone();
        let origin = self.press.clone();
        let workspace = self.workspace.clone();
        div()
            .id("menu-swipe")
            .group("notebook-menu-button")
            .flex_none()
            .child(menu)
            .on_mouse_down(gpui::MouseButton::Left, move |event, _, _| {
                start.set(event.position)
            })
            .on_drag(MenuSwipe, |_, _, _, cx| cx.new(|_| gpui::EmptyView))
            .on_drag_move::<MenuSwipe>(move |event, window, cx| {
                let delta = event.event.position - origin.get();
                if delta.y.abs() >= px(40.) || delta.x.abs() < px(42.) {
                    return;
                }
                if let Some(workspace) = workspace.upgrade() {
                    workspace.update(cx, |ws, cx| {
                        let left = workspace::dock::DockPosition::Left;
                        if (delta.x > px(0.)) != ws.is_dock_at_position_open(left, cx) {
                            ws.toggle_dock(left, window, cx);
                        }
                    });
                }
                cx.stop_active_drag(window);
            })
    }
}

struct ZoomIndicator {
    workspace: gpui::WeakEntity<Workspace>,
    percent: Option<u32>,
    observation: Option<gpui::Subscription>,
}

impl ZoomIndicator {
    fn update(&mut self, editor: &gpui::Entity<editor::Editor>, cx: &mut Context<Self>) {
        let percent = Some((editor.read(cx).view_zoom() * 100.).round() as u32);
        if self.percent != percent {
            self.percent = percent;
            cx.notify();
        }
    }
}

impl workspace::StatusItemView for ZoomIndicator {
    fn hide_setting(&self, _: &App) -> Option<workspace::HideStatusItem> {
        None
    }

    fn set_active_pane_item(
        &mut self,
        item: Option<&dyn workspace::ItemHandle>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.observation = item
            .and_then(|item| item.act_as::<editor::Editor>(cx))
            .map(|editor| {
                self.update(&editor, cx);
                cx.observe(&editor, |this, editor, cx| this.update(&editor, cx))
            });
        if self.observation.is_none() {
            self.percent = None;
            cx.notify();
        }
    }
}

impl Render for ZoomIndicator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = self.workspace.clone();
        div().when_some(self.percent, |el, percent| {
            el.flex()
                .gap(px(crate::design::GAP))
                .items_center()
                .child(
                    ui::IconButton::new("zoom-pane", IconName::Maximize)
                        .square_size(px(20.))
                        .icon_size(IconSize::Small)
                        .aria_label(crate::locale::label("pane.zoomIn"))
                        .tooltip(|window, cx| {
                            ui::Tooltip::for_action(
                                crate::locale::label("pane.zoomIn"),
                                crate::pane_zoom::command(false, window),
                                cx,
                            )
                        })
                        .on_click(move |_, window, cx| {
                            if let Some(ws) = owner.upgrade() {
                                ws.read(cx).active_pane().clone().update(cx, |pane, cx| {
                                    pane.toggle_zoom(&workspace::ToggleZoom, window, cx)
                                });
                            }
                        }),
                )
                .ml(px(crate::design::GAP))
                .child(
                    crate::status::status_text(cx).child(
                        Label::new(format!("{percent}%"))
                            .size(crate::design::label_size())
                            .color(Color::Muted),
                    ),
                )
        })
    }
}
