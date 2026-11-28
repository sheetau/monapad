use std::num::NonZeroU32;

use gpui::{AnyElement, App};
use settings::{RestoreOnStartupBehavior, Settings, update_settings_file};
use ui::{ButtonLike, ContextMenu, IconButton, PopoverMenu, prelude::*};

use crate::locale::label;

gpui::actions!(
    monapad,
    [
        SetLineHighlightPreference,
        SetFoldingPreference,
        ChooseEditorFont,
        ChooseRestoreMode,
        IncreaseEditorFontSize,
        DecreaseEditorFontSize,
        IncreaseTabSize,
        DecreaseTabSize,
        ChooseNoteSortMode,
        ChooseNoteSortOrder
    ]
);

use crate::design::CONTROL;

pub fn install(ws: &mut workspace::Workspace) {
    ws.register_action(|_, _: &IncreaseEditorFontSize, _, cx| Number::Font.step(1, cx));
    ws.register_action(|_, _: &DecreaseEditorFontSize, _, cx| Number::Font.step(-1, cx));
    ws.register_action(|_, _: &IncreaseTabSize, _, cx| Number::Indent.step(1, cx));
    ws.register_action(|_, _: &DecreaseTabSize, _, cx| Number::Indent.step(-1, cx));
    ws.register_action(|ws, _: &ChooseNoteSortMode, w, cx| choose_sort(ws, MODES, set_mode, w, cx));
    ws.register_action(|ws, _: &ChooseNoteSortOrder, w, cx| {
        choose_sort(ws, ORDERS, set_order, w, cx)
    });
    ws.register_action(|ws, _: &ChooseEditorFont, window, cx| {
        crate::choice_picker::choose_font(ws, window, cx)
    });
    ws.register_action(|ws, _: &ChooseRestoreMode, window, cx| {
        let choices = restore_modes();
        let labels = choices.iter().map(|(_, key)| label(key)).collect();
        crate::choice_picker::show(ws, labels, window, cx, move |index, _, cx| {
            set_restore(choices[index].0, cx)
        });
    });
    ws.register_action(|_, _: &SetLineHighlightPreference, _, cx| {
        let current = editor::EditorSettings::get_global(cx).current_line_highlight;
        let next = if current == editor::CurrentLineHighlight::None {
            editor::CurrentLineHighlight::All
        } else {
            editor::CurrentLineHighlight::None
        };
        update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            file.editor.current_line_highlight = Some(next);
        });
    });
    ws.register_action(|_, _: &SetFoldingPreference, _, cx| {
        let enabled = !editor::EditorSettings::get_global(cx).gutter.folds;
        update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            file.editor.gutter.get_or_insert_default().folds = Some(enabled);
        });
    });
}

#[derive(Clone, Copy)]
enum Number {
    Font,
    Indent,
}

impl Number {
    fn value(self, cx: &App) -> u32 {
        match self {
            Self::Font => {
                f32::from(theme_settings::ThemeSettings::get_global(cx).buffer_font_size(cx))
                    .round() as u32
            }
            Self::Indent => language::language_settings::AllLanguageSettings::get_global(cx)
                .defaults
                .tab_size
                .get(),
        }
    }

    fn step(self, delta: i32, cx: &mut App) {
        let current = self.value(cx).saturating_add_signed(delta);
        update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| match self {
            Self::Font => file.theme.buffer_font_size = Some((current.clamp(6, 96) as f32).into()),
            Self::Indent => {
                file.project.all_languages.defaults.tab_size = NonZeroU32::new(current.clamp(1, 16))
            }
        });
    }

    fn render(self, text: &'static str, cx: &App) -> AnyElement {
        h_flex()
            .w_full()
            .pl(px(crate::design::ROW_PADDING))
            .h(px(crate::design::ROW))
            .flex_none()
            .child(crate::design::settings_label(text, Color::Default))
            .child(
                IconButton::new((text, 0usize), IconName::Dash)
                    .square_size(px(CONTROL))
                    .icon_size(IconSize::XSmall)
                    .tooltip(ui::Tooltip::for_action_title(
                        format!("{} −", label(text)),
                        match self {
                            Self::Font => &DecreaseEditorFontSize as &dyn gpui::Action,
                            Self::Indent => &DecreaseTabSize,
                        },
                    ))
                    .on_click(move |_, _, cx| self.step(-1, cx)),
            )
            .gap(px(crate::design::GAP))
            .child(
                h_flex()
                    .w(rems_from_px(20_f32))
                    .flex_none()
                    .justify_center()
                    .child(
                        Label::new(self.value(cx).to_string()).size(crate::design::label_size()),
                    ),
            )
            .child(
                IconButton::new((text, 1usize), IconName::Plus)
                    .square_size(px(CONTROL))
                    .icon_size(IconSize::XSmall)
                    .tooltip(ui::Tooltip::for_action_title(
                        format!("{} +", label(text)),
                        match self {
                            Self::Font => &IncreaseEditorFontSize as &dyn gpui::Action,
                            Self::Indent => &IncreaseTabSize,
                        },
                    ))
                    .on_click(move |_, _, cx| self.step(1, cx)),
            )
            .into_any_element()
    }
}

pub(crate) fn choice_menu(menu: ContextMenu) -> ContextMenu {
    menu.fixed_width(rems_from_px(crate::design::CHOICE_MENU_WIDTH).into())
}

pub(crate) fn choice_button(
    id: &'static str,
    value: impl Into<SharedString>,
    action: &dyn gpui::Action,
    cx: &App,
) -> ButtonLike {
    let value = value.into();
    ButtonLike::new(id)
        .style(ui::ButtonStyle::OutlinedCustom(
            cx.theme().colors().ghost_element_hover,
        ))
        .tooltip(ui::Tooltip::for_action_title(value.clone(), action))
        .height(px(CONTROL).into())
        .width(px(106.))
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .justify_between()
                .child(
                    Label::new(value)
                        .size(crate::design::label_size())
                        .truncate(),
                )
                .child(
                    div()
                        .flex_none()
                        .child(Icon::new(IconName::ChevronDown).size(IconSize::Small)),
                ),
        )
}

pub(crate) fn choice_row(
    key: &'static str,
    action: &dyn gpui::Action,
    control: impl IntoElement,
) -> gpui::Div {
    h_flex()
        .w_full()
        .h(px(crate::design::ROW))
        .flex_none()
        .pl(px(crate::design::ROW_PADDING))
        .gap(px(crate::design::GAP))
        .child(
            crate::design::settings_label(key, Color::Default)
                .tooltip(ui::Tooltip::for_action_title(label(key), action)),
        )
        .child(div().flex_none().child(control))
}

fn restore_modes() -> [(RestoreOnStartupBehavior, &'static str); 3] {
    [
        (RestoreOnStartupBehavior::LastSession, "shell.allWindows"),
        (RestoreOnStartupBehavior::LastWorkspace, "shell.lastWindow"),
        (RestoreOnStartupBehavior::EmptyTab, "shell.emptyWindow"),
    ]
}

fn set_restore(mode: RestoreOnStartupBehavior, cx: &mut App) {
    update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
        crate::preferences::set_restore_mode(file, mode);
    });
}

pub fn controls(cx: &App) -> impl IntoElement + use<> {
    let family = theme_settings::ThemeSettings::get_global(cx)
        .buffer_font
        .family
        .clone();
    let font = PopoverMenu::new("font-family-menu")
        .keep_vertical_side(crate::choice_picker::place_font_search)
        .trigger(choice_button("font-family", family, &ChooseEditorFont, cx))
        .menu(|window, cx| Some(crate::choice_picker::font_menu(window, cx)));
    let modes = restore_modes();
    let current = workspace::WorkspaceSettings::get_global(cx).restore_on_startup;
    let current_label = modes
        .iter()
        .find(|(mode, _)| *mode == current)
        .map_or("shell.emptyWindow", |(_, key)| *key);
    let restore = PopoverMenu::new("restore-menu")
        .trigger(choice_button(
            "restore-choice",
            label(current_label),
            &ChooseRestoreMode,
            cx,
        ))
        .menu(move |window, cx| {
            Some(ContextMenu::build(window, cx, |mut menu, _, _| {
                menu = choice_menu(menu);
                for (mode, key) in modes {
                    menu = menu.toggleable_entry(
                        label(key),
                        mode == current,
                        ui::IconPosition::Start,
                        None,
                        move |_, cx| set_restore(mode, cx),
                    );
                }
                menu
            }))
        });
    v_flex()
        .flex_none()
        .w_full()
        .child(Number::Indent.render("shell.tabSize", cx))
        .child(Number::Font.render("shell.fontSize", cx))
        .child(choice_row("shell.font", &ChooseEditorFont, font))
        .child(choice_row("shell.restore", &ChooseRestoreMode, restore))
}

fn sort_choice<T: Copy + PartialEq + Send + Sync + 'static>(
    key: &'static str,
    current: T,
    action: &dyn gpui::Action,
    choices: &'static [(T, &'static str)],
    set: fn(&mut settings::SettingsContent, T),
    cx: &App,
) -> AnyElement {
    let value = choices
        .iter()
        .find(|(value, _)| *value == current)
        .unwrap()
        .1;
    choice_row(
        key,
        action,
        PopoverMenu::new(key)
            .trigger(choice_button(key, label(value), action, cx))
            .menu(move |window, cx| {
                Some(ContextMenu::build(window, cx, |menu, _, _| {
                    let mut menu = choice_menu(menu);
                    for &(value, name) in choices {
                        menu = menu.toggleable_entry(
                            label(name),
                            value == current,
                            ui::IconPosition::Start,
                            None,
                            move |_, cx| {
                                update_settings_file(
                                    <dyn fs::Fs>::global(cx),
                                    cx,
                                    move |file, _| set(file, value),
                                );
                            },
                        );
                    }
                    menu
                }))
            }),
    )
    .into_any_element()
}

use settings::{ProjectPanelSortMode as Mode, ProjectPanelSortOrder as Order};

const MODES: &[(Mode, &str)] = &[
    (Mode::DirectoriesFirst, "sort.folders"),
    (Mode::Mixed, "sort.mixed"),
    (Mode::FilesFirst, "sort.files"),
];
const ORDERS: &[(Order, &str)] = &[
    (Order::Default, "sort.default"),
    (Order::Upper, "sort.upper"),
    (Order::Lower, "sort.lower"),
    (Order::Unicode, "sort.unicode"),
    (Order::Extension, "sort.extension"),
];

fn set_mode(file: &mut settings::SettingsContent, mode: Mode) {
    file.project_panel.get_or_insert_default().sort_mode = Some(mode);
}

fn set_order(file: &mut settings::SettingsContent, order: Order) {
    file.project_panel.get_or_insert_default().sort_order = Some(order);
}

fn choose_sort<T: Copy + Send + Sync + 'static>(
    ws: &mut workspace::Workspace,
    choices: &'static [(T, &'static str)],
    set: fn(&mut settings::SettingsContent, T),
    window: &mut gpui::Window,
    cx: &mut App,
) {
    let names = choices.iter().map(|(_, key)| label(key)).collect();
    crate::choice_picker::show(ws, names, window, cx, move |index, _, cx| {
        let value = choices[index].0;
        update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
            set(file, value)
        });
    });
}

pub fn sort_controls(cx: &App) -> [AnyElement; 2] {
    let panel = project_panel::project_panel_settings::ProjectPanelSettings::get_global(cx);
    [
        sort_choice(
            "sort.mode",
            panel.sort_mode,
            &ChooseNoteSortMode,
            MODES,
            set_mode,
            cx,
        ),
        sort_choice(
            "sort.order",
            panel.sort_order,
            &ChooseNoteSortOrder,
            ORDERS,
            set_order,
            cx,
        ),
    ]
}
