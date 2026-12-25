use std::rc::Rc;

use gpui::{
    Action, AnyElement, App, AppContext, Context, Entity, Focusable, WeakEntity, Window,
    WindowControlArea,
};
use project_panel::ProjectPanel;
use settings::Settings;
use ui::{IconButton, Tooltip, WithScrollbar, prelude::*};
use workspace::{Workspace, dock::DockPosition};

use crate::design;
use crate::{chrome::NotebookMenu, locale::label, writing};

gpui::actions!(
    monapad,
    [
        HistoryBack,
        HistoryForward,
        OpenThemesFolder,
        ShowSettings,
        ShowNotes,
        NewNoteFolder,
        RefreshNotes,
        ToggleSidebar,
        ToggleStatusBar
    ]
);

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Notes,
    Settings,
}

pub struct NotebookShell {
    pub(crate) slots: crate::tab_drag::TabSlots,
    workspace: WeakEntity<Workspace>,
    menu: Entity<NotebookMenu>,
    page: Page,
    settings_scroll: gpui::ScrollHandle,
    back: Vec<Page>,
    forward: Vec<Page>,
}

pub fn install(
    ws: &mut Workspace,
    menu: Entity<NotebookMenu>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Entity<NotebookShell> {
    if !cx.has_global::<workspace::EditorFrame>() {
        cx.set_global(workspace::EditorFrame {
            gap: px(design::GAP),
            inset: px(design::INSET),
            radius: px(design::RADIUS),
            toggle_sidebar: || Box::new(ToggleSidebar),
            zoom_titlebar: crate::pane_zoom::titlebar,
            corner_overlay: design::editor_corners,
            tab_strip_handles_drag: crate::tab_drag::handles_drag,
            external_tab_split: crate::tab_drag::external_split,
        });
    }
    ws.register_action(|ws, _: &RefreshNotes, _, cx| {
        for tree in ws.project().read(cx).visible_worktrees(cx) {
            if let Some(local) = tree.read(cx).as_local() {
                let _ = local.refresh_entries_for_paths(vec![util::rel_path::RelPath::empty_arc()]);
            }
        }
    });
    let owner = cx.weak_entity();
    let shell = cx.new(|_| NotebookShell {
        slots: Default::default(),
        settings_scroll: Default::default(),
        workspace: owner,
        menu,
        page: Page::Notes,
        back: Vec::new(),
        forward: Vec::new(),
    });
    ws.set_titlebar_item(shell.clone().into(), window, cx);
    let show_page = |page: Page| {
        let shell = shell.clone();
        move |ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            shell.update(cx, |shell, cx| {
                if page != shell.page {
                    if shell.back.last() == Some(&page) {
                        shell.back.pop();
                        shell.forward.push(shell.page);
                    } else if shell.forward.last() == Some(&page) {
                        shell.forward.pop();
                        shell.back.push(shell.page);
                    } else {
                        shell.back.push(shell.page);
                        shell.forward.clear();
                    }
                    shell.page = page;
                }
                cx.notify();
            });
            ws.focus_panel::<ProjectPanel>(window, cx);
            cx.refresh_windows();
        }
    };
    let navigation = shell.clone();
    ws.register_action(move |ws, _: &HistoryBack, window, cx| {
        if ws.is_dock_at_position_open(DockPosition::Left, cx)
            && navigation.update(cx, |shell, cx| {
                if let Some(page) = shell.back.pop() {
                    shell.forward.push(shell.page);
                    shell.page = page;
                    cx.notify();
                    true
                } else {
                    false
                }
            })
        {
            ws.focus_panel::<ProjectPanel>(window, cx);
            cx.refresh_windows();
            return;
        }
        ws.go_back(ws.active_pane().downgrade(), window, cx)
            .detach();
    });
    let navigation = shell.clone();
    ws.register_action(move |ws, _: &HistoryForward, window, cx| {
        if ws.is_dock_at_position_open(DockPosition::Left, cx)
            && navigation.update(cx, |shell, cx| {
                if let Some(page) = shell.forward.pop() {
                    shell.back.push(shell.page);
                    shell.page = page;
                    cx.notify();
                    true
                } else {
                    false
                }
            })
        {
            ws.focus_panel::<ProjectPanel>(window, cx);
            cx.refresh_windows();
            return;
        }
        ws.go_forward(ws.active_pane().downgrade(), window, cx)
            .detach();
    });
    ws.register_action(|_, _: &OpenThemesFolder, window, cx| {
        let folder = paths::themes_dir();
        match crate::themes::prepare_theme_folder(folder) {
            Ok(()) => cx.open_with_system(folder),
            Err(error) => {
                let _ = window.prompt(
                    gpui::PromptLevel::Warning,
                    "Monapad",
                    Some(&error.to_string()),
                    &[crate::locale::text("common.ok")],
                    cx,
                );
            }
        }
    });
    ws.register_action(|ws, _: &NewNoteFolder, window, cx| {
        if let Some(panel) = ws.panel::<ProjectPanel>(cx) {
            panel.update(cx, |panel, cx| {
                panel.new_directory_in(&crate::import::notes(), window, cx)
            });
        }
    });
    ws.register_action(|ws, _: &crate::locale::ChooseLanguage, window, cx| {
        crate::locale::choose(ws, window, cx)
    });
    let settings = show_page(Page::Settings);
    ws.register_action(move |ws, _: &ShowSettings, window, cx| settings(ws, window, cx));
    let notes = show_page(Page::Notes);
    ws.register_action(move |ws, _: &ShowNotes, window, cx| notes(ws, window, cx));
    ws.register_action(|ws, _: &ToggleSidebar, window, cx| {
        ws.toggle_dock(DockPosition::Left, window, cx)
    });
    ws.register_action(|_, _: &ToggleStatusBar, _, cx| {
        let enabled = !workspace::StatusBarSettings::get_global(cx).show;
        settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            file.status_bar.get_or_insert_default().show = Some(enabled);
        });
    });
    shell
}

pub fn frame_notes(shell: &Entity<NotebookShell>, panel: &Entity<ProjectPanel>, cx: &mut App) {
    let shell = shell.clone();
    let focus = panel.read(cx).focus_handle(cx);
    panel.update(cx, |panel, cx| {
        panel.set_frame(
            Rc::new(move |tree, window, cx| {
                shell.update(cx, |shell, cx| shell.sidebar(tree, &focus, window, cx))
            }),
            cx,
        );
    });
}

fn icon(
    id: &'static str,
    glyph: IconName,
    title: &'static str,
    size: f32,
    action: impl Action,
) -> IconButton {
    IconButton::new(id, glyph)
        .square_size(px(size))
        .icon_size(IconSize::Small)
        .tooltip(Tooltip::for_action_title(label(title), &action))
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

pub(crate) fn row(
    id: &'static str,
    glyph: Option<IconName>,
    title: &'static str,
    action: impl Action,
    checked: Option<bool>,
    cx: &App,
) -> AnyElement {
    h_flex()
        .id(id)
        .group("sidebar-row")
        .focusable()
        .role(if checked.is_some() {
            gpui::Role::CheckBox
        } else {
            gpui::Role::Button
        })
        .aria_label(label(title))
        .when_some(checked, |row, value| {
            row.aria_toggled(if value {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
        })
        .h(px(design::ROW))
        .flex_none()
        .w_full()
        .pl(px(design::ROW_PADDING))
        .when(checked.is_none(), |row| row.pr(px(design::ROW_PADDING)))
        .gap(px(7.))
        .rounded(px(design::RADIUS))
        .hover(|row| row.bg(cx.theme().colors().ghost_element_hover))
        .when_some(glyph, |row, glyph| {
            row.child(
                gpui::svg()
                    .path(glyph.path())
                    .size(IconSize::Small.rems())
                    .flex_none()
                    .text_color(cx.theme().colors().icon),
            )
        })
        .child(
            design::settings_label(title, Color::Default)
                .tooltip(Tooltip::for_action_title(label(title), &action)),
        )
        .when_some(checked, |row, checked| {
            row.child(
                h_flex()
                    .size(px(design::CONTROL))
                    .flex_none()
                    .justify_center()
                    .when(checked, |slot| {
                        slot.child(
                            Icon::new(IconName::Check)
                                .size(IconSize::Small)
                                .color(Color::Accent),
                        )
                    }),
            )
        })
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        .into_any_element()
}

impl NotebookShell {
    fn sidebar(
        &self,
        tree: AnyElement,
        focus: &gpui::FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some(ws) = self.workspace.upgrade() else {
            return tree;
        };
        let split = ws.read(cx).panes().len() > 1;
        let history = self.history(ws.read(cx), cx);
        let base = v_flex()
            .id("notebook-sidebar")
            .size_full()
            .min_h_0()
            .pb(px(design::GAP))
            .bg(cx.theme().colors().panel_background);
        let actions = v_flex()
            .flex_none()
            .px(px(design::INSET))
            .child(row(
                "search",
                Some(IconName::MagnifyingGlass),
                "shell.search",
                workspace::pane::DeploySearch::default(),
                None,
                cx,
            ))
            .child(match self.page {
                Page::Notes => row(
                    "settings",
                    Some(IconName::Settings),
                    "menu.settings",
                    ShowSettings,
                    None,
                    cx,
                ),
                Page::Settings => row(
                    "notes",
                    Some(IconName::Notepad),
                    "menu.notes",
                    ShowNotes,
                    None,
                    cx,
                ),
            });
        let base = base.child(actions);
        let content = match self.page {
            Page::Settings => base
                .child(
                    div()
                        .relative()
                        .id("settings-viewport")
                        .mt(px(design::GAP))
                        .pl(px(design::INSET))
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(
                            v_flex()
                                .id("notebook-settings")
                                .pr(px(design::GAP))
                                .size_full()
                                .min_h_0()
                                .track_focus(focus)
                                .overflow_y_scroll()
                                .track_scroll(&self.settings_scroll)
                                .child(section("menu.settings", crate::preferences::Group::Display))
                                .child(row(
                                    "status",
                                    None,
                                    "shell.status",
                                    ToggleStatusBar,
                                    Some(workspace::StatusBarSettings::get_global(cx).show),
                                    cx,
                                ))
                                .children(crate::preferences::display_rows(cx))
                                .child(section("shell.writing", crate::preferences::Group::Writing))
                                .child(crate::locale::dropdown(cx))
                                .child(row(
                                    "word",
                                    None,
                                    "settings.kuromoji",
                                    crate::japanese::ToggleJapaneseWordSegmentation,
                                    Some(
                                        paths::config_dir()
                                            .join("japanese-word-segmentation")
                                            .is_file(),
                                    ),
                                    cx,
                                ))
                                .child(row(
                                    "default",
                                    None,
                                    "shell.defaultNote",
                                    writing::ToggleDefaultNote,
                                    Some(paths::config_dir().join("new-tab-is-note").is_file()),
                                    cx,
                                ))
                                .child(crate::appearance::controls(cx))
                                .child(row(
                                    "markdown-format",
                                    None,
                                    "format.markdown",
                                    crate::formatting::ToggleMarkdownFormatOnSave,
                                    Some(crate::formatting::enabled("Markdown", cx)),
                                    cx,
                                ))
                                .child(row(
                                    "monapad-format",
                                    None,
                                    "format.monapad",
                                    crate::formatting::ToggleMonapadFormatOnSave,
                                    Some(crate::formatting::enabled("Monapad", cx)),
                                    cx,
                                ))
                                .child(section(
                                    "shell.advanced",
                                    crate::preferences::Group::Advanced,
                                ))
                                .child(row(
                                    "theme-folder",
                                    None,
                                    "shell.themeFolder",
                                    OpenThemesFolder,
                                    None,
                                    cx,
                                ))
                                .child(row(
                                    "theme",
                                    None,
                                    "menu.theme",
                                    zed_actions::theme_selector::Toggle::default(),
                                    None,
                                    cx,
                                ))
                                .child(row(
                                    "keys",
                                    None,
                                    "menu.keymap",
                                    writing::OpenKeymap,
                                    None,
                                    cx,
                                ))
                                .children(crate::appearance::sort_controls(cx))
                                .child(row(
                                    "json",
                                    None,
                                    "menu.settingsFile",
                                    writing::OpenPreferences,
                                    None,
                                    cx,
                                )),
                        )
                        .custom_scrollbars(
                            ui::Scrollbars::new(ui::ScrollAxes::Vertical)
                                .tracked_scroll_handle(&self.settings_scroll),
                            window,
                            cx,
                        ),
                )
                .into_any_element(),
            Page::Notes => base
                .child(
                    h_flex()
                        .mt(px(design::GAP))
                        .flex_none()
                        .h(px(design::ROW))
                        .pl(px(design::INSET + design::ROW_PADDING))
                        .pr(px(design::GAP))
                        .child(
                            Label::new(label("menu.notes"))
                                .size(design::label_size())
                                .color(Color::Muted),
                        )
                        .child(div().flex_1())
                        .child(
                            icon(
                                "new-note",
                                IconName::Plus,
                                "menu.newNote",
                                design::CONTROL,
                                writing::NewNote,
                            )
                            .tooltip(|window, cx| {
                                Tooltip::for_action(
                                    label("menu.newNote"),
                                    writing::new_note_command(window),
                                    cx,
                                )
                            }),
                        )
                        .child(icon(
                            "new-folder",
                            IconName::FolderAdd,
                            "shell.folder",
                            design::CONTROL,
                            NewNoteFolder,
                        ))
                        .child(icon(
                            "refresh-notes",
                            IconName::RotateCw,
                            "shell.refresh",
                            design::CONTROL,
                            RefreshNotes,
                        )),
                )
                .child(div().flex_1().min_h_0().child(tree))
                .into_any_element(),
        };
        if split {
            v_flex()
                .size_full()
                .min_h_0()
                .child(
                    h_flex()
                        .flex_none()
                        .w_full()
                        .h(px(design::ROW + design::GAP))
                        .window_control_area(WindowControlArea::Drag)
                        .px(px(design::INSET))
                        .pb(px(design::GAP))
                        .child(div().occlude().child(self.menu.clone()))
                        .child(drag_space())
                        .child(div().occlude().child(history)),
                )
                .child(div().flex_1().min_h_0().child(content))
                .into_any_element()
        } else {
            content
        }
    }
}

fn section(key: &'static str, group: crate::preferences::Group) -> impl IntoElement {
    h_flex()
        .flex_none()
        .when(
            !matches!(group, crate::preferences::Group::Display),
            |header| header.mt(px(design::GAP)),
        )
        .h(px(design::ROW))
        .pl(px(design::ROW_PADDING))
        .justify_between()
        .child(design::settings_label(key, Color::Muted))
        .child(
            IconButton::new(("reset-section", group as usize), IconName::RotateCw)
                .square_size(px(design::CONTROL))
                .icon_size(IconSize::Small)
                .tooltip(Tooltip::for_action_title(
                    label("settings.resetSection"),
                    match group {
                        crate::preferences::Group::Display => {
                            &crate::preferences::ResetDisplaySettings
                        }
                        crate::preferences::Group::Writing => {
                            &crate::preferences::ResetWritingSettings
                        }
                        crate::preferences::Group::Advanced => {
                            &crate::preferences::ResetAdvancedSettings
                        }
                    },
                ))
                .on_click(move |_, window, cx| group.reset(window, cx)),
        )
}

impl NotebookShell {
    fn history(&self, ws: &Workspace, cx: &App) -> gpui::Div {
        let pane = ws.active_pane().read(cx);
        h_flex()
            .child(
                icon(
                    "back",
                    IconName::ChevronLeft,
                    "shell.back",
                    design::ROW,
                    HistoryBack,
                )
                .disabled(self.back.is_empty() && !pane.can_navigate_backward()),
            )
            .child(
                icon(
                    "forward",
                    IconName::ChevronRight,
                    "shell.forward",
                    design::ROW,
                    HistoryForward,
                )
                .disabled(self.forward.is_empty() && !pane.can_navigate_forward()),
            )
    }
}

// Caption buttons use their platform dimensions independently of pane sizing.
const CAPTION_WIDTH: f32 = 3. * 36.;

fn caption_space() -> gpui::Div {
    div().w(px(CAPTION_WIDTH)).h(px(design::ROW)).flex_none()
}

fn caption_controls(cx: &App) -> gpui::Div {
    div().absolute().right_0().top_0().child(gpui::deferred(
        div()
            .occlude()
            .bg(cx.theme().colors().panel_background)
            .child(
                platform_title_bar::platforms::platform_windows::WindowsWindowControls::new(px(
                    design::CAPTION_HEIGHT,
                ))
                .minimize_radius(px(design::RADIUS))
                .symbol_offset_y(px(1. - design::FRAME_TOP / 2.)),
            ),
    ))
}

impl NotebookShell {
    fn tab_track(&self, pane: &Entity<workspace::Pane>, tabs: AnyElement) -> gpui::Div {
        h_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.slots.for_pane(pane).measure_track())
            .child(tabs)
            .child(drag_space().relative().child(self.slots.lane(pane)))
    }

    pub(crate) fn pane_header(
        &self,
        pane: &workspace::Pane,
        owner: &Entity<workspace::Pane>,
        window: &mut Window,
        cx: &App,
    ) -> AnyElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        let workspace = workspace.read(cx);
        let corners = workspace.pane_header_corners(owner);
        let sidebar = workspace
            .dock_at_position(DockPosition::Left)
            .read(cx)
            .is_open();
        self.slots.clear_pane(owner);
        self.slots.for_pane(owner).set_width_limit(None);
        let tabs = crate::tab_strip::render_model(
            owner,
            pane,
            &self.slots,
            cx.theme().colors().panel_background,
            window,
            cx,
        );
        h_flex()
            .w_full()
            .min_w_0()
            .flex_none()
            .h(px(design::ROW + design::GAP))
            .window_control_area(WindowControlArea::Drag)
            .pb(px(design::GAP))
            .gap(px(design::COMPACT_GAP))
            .bg(cx.theme().colors().panel_background)
            .when(corners.0 && !sidebar, |bar| {
                bar.child(div().occlude().child(self.menu.clone()))
            })
            .child(self.tab_track(owner, tabs))
            .when(corners.1, |bar| bar.child(caption_space()))
            .into_any_element()
    }
}

impl Render for NotebookShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = h_flex()
            .relative()
            .window_control_area(WindowControlArea::Drag)
            .w_full()
            .flex_none()
            .px(px(design::INSET))
            .pt(px(design::TAB_TOP))
            .gap(px(design::COMPACT_GAP))
            .on_drag_move::<workspace::pane::DraggedTab>(crate::tab_drag::moved)
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    |_, _, window, _| {
                        window.on_mouse_event(|event: &gpui::MouseUpEvent, phase, window, cx| {
                            if phase == gpui::DispatchPhase::Capture {
                                crate::tab_drag::release(event, window, cx);
                            }
                        });
                    },
                )
                .absolute(),
            )
            .bg(cx.theme().colors().title_bar_background);

        if let Some(ws) = self.workspace.upgrade() {
            let workspace = ws.read(cx);
            let dock = workspace.dock_at_position(DockPosition::Left).read(cx);
            if workspace.panes().len() > 1 {
                return bar
                    .h(px(design::TAB_TOP))
                    .p_0()
                    .window_control_area(WindowControlArea::Drag)
                    .child(caption_controls(cx));
            }
            bar = bar.child(div().occlude().child(self.menu.clone()));
            let pane = workspace.active_pane();
            let mut sidebar_offset = px(0.);
            let reveal = dock.reveal_fraction(window);
            if reveal > 0. {
                let width = dock
                    .active_panel_size()
                    .and_then(|size| size.size)
                    .or_else(|| dock.active_panel().map(|p| p.default_size(window, cx)))
                    .unwrap_or(px(design::SIDE_WIDTH + design::INSET))
                    .clamp(px(200.), px(300.));
                sidebar_offset = (width - px(41.)) * reveal;
                let tools = self.history(workspace, cx);
                bar = bar.child(
                    h_flex()
                        .w((width
                            - px(design::INSET + design::ROW + 2. * design::COMPACT_GAP
                                - design::GAP))
                            * reveal)
                        .overflow_hidden()
                        .flex_none()
                        .justify_end()
                        .child(
                            div()
                                .h_full()
                                .flex_1()
                                .window_control_area(WindowControlArea::Drag),
                        )
                        .child(div().occlude().child(tools)),
                );
            }
            {
                self.slots.clear();
                let strip_limit =
                    (window.viewport_size().width - px(230.) - sidebar_offset).max(px(design::ROW));
                self.slots.for_pane(pane).set_width_limit(Some(strip_limit));
                let tabs = crate::tab_strip::render(pane, &self.slots, window, cx);
                bar = bar.child(self.tab_track(pane, tabs));
            }
        }
        bar.h(px(design::CAPTION_HEIGHT + design::GAP))
            .pb(px(design::GAP))
            .child(caption_space())
            .child(caption_controls(cx))
    }
}

fn drag_space() -> gpui::Div {
    div()
        .h_full()
        .flex_1()
        .min_w(px(design::ROW))
        .window_control_area(WindowControlArea::Drag)
}
