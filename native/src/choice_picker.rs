use std::sync::Arc;

use gpui::{App, AppContext, Context, DismissEvent, Entity, Task, Window};
use picker::{Picker, PickerDelegate, PickerEditorPosition};
use settings::{Settings, update_settings_file};
use ui::{Divider, ListItem, prelude::*};
use ui_input::ErasedEditor;
use workspace::Workspace;

type SelectChoice = Box<dyn Fn(usize, &mut Window, &mut App)>;

pub struct Choices {
    names: Vec<SharedString>,
    matches: Vec<usize>,
    selected: usize,
    preferred: Option<usize>,
    font_dropdown: bool,
    search_position: PickerEditorPosition,
    choose: SelectChoice,
}

impl Choices {
    fn new(names: Vec<SharedString>, choose: SelectChoice) -> Self {
        Self {
            matches: (0..names.len()).collect(),
            names,
            selected: 0,
            preferred: None,
            font_dropdown: false,
            search_position: PickerEditorPosition::Start,
            choose,
        }
    }
}

pub fn show(
    ws: &mut Workspace,
    names: Vec<SharedString>,
    window: &mut Window,
    cx: &mut App,
    choose: impl Fn(usize, &mut Window, &mut App) + 'static,
) {
    ws.toggle_modal(window, cx, move |window, cx| {
        Picker::uniform_list(Choices::new(names, Box::new(choose)), window, cx).show_scrollbar(true)
    });
}

fn fonts(cx: &App) -> Choices {
    let names = theme::FontFamilyCache::global(cx).list_font_families(cx);
    let current = &theme_settings::ThemeSettings::get_global(cx)
        .buffer_font
        .family;
    let preferred = names
        .iter()
        .position(|name| name.as_ref() == current.as_ref());
    let choices = names.clone();
    let mut picker = Choices::new(
        names,
        Box::new(move |index, _, cx| {
            let family = choices[index].clone();
            update_settings_file(<dyn fs::Fs>::global(cx), cx, move |file, _| {
                file.theme.buffer_font_family =
                    Some(settings::FontFamilyName(family.clone().into()));
            });
        }),
    );
    picker.preferred = preferred;
    picker
}

pub fn place_font_search(
    picker: &mut Picker<Choices>,
    flipped: bool,
    cx: &mut Context<Picker<Choices>>,
) {
    let position = if flipped {
        PickerEditorPosition::End
    } else {
        PickerEditorPosition::Start
    };
    if picker.delegate.search_position != position {
        picker.delegate.search_position = position;
        cx.notify();
    }
}

pub fn font_menu(window: &mut Window, cx: &mut App) -> Entity<Picker<Choices>> {
    let mut choices = fonts(cx);
    choices.font_dropdown = true;
    cx.new(|cx| {
        Picker::uniform_list(choices, window, cx)
            .show_scrollbar(true)
            .initial_width(rems_from_px(crate::design::CHOICE_MENU_WIDTH))
            .max_height(rems(18.))
            .popover()
    })
}

pub fn choose_font(ws: &mut Workspace, window: &mut Window, cx: &mut App) {
    ws.toggle_modal(window, cx, |window, cx| {
        Picker::uniform_list(fonts(cx), window, cx).show_scrollbar(true)
    });
}

impl PickerDelegate for Choices {
    type ListItem = ListItem;

    fn name() -> &'static str {
        "notebook-choices"
    }
    fn match_count(&self) -> usize {
        self.matches.len()
    }
    fn selected_index(&self) -> usize {
        self.selected
    }

    fn set_selected_index(&mut self, index: usize, _: &mut Window, cx: &mut Context<Picker<Self>>) {
        self.selected = index.min(self.matches.len().saturating_sub(1));
        cx.notify();
    }

    fn placeholder_text(&self, _: &mut Window, _: &mut App) -> Arc<str> {
        crate::locale::label("shell.search").to_string().into()
    }

    fn editor_position(&self) -> PickerEditorPosition {
        self.search_position
    }

    fn render_editor(
        &self,
        editor: &Arc<dyn ErasedEditor>,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<gpui::Div> {
        Some(
            v_flex()
                .when(self.search_position == PickerEditorPosition::End, |row| {
                    row.child(Divider::horizontal())
                })
                .child(
                    h_flex()
                        .h(px(30.))
                        .px(px(7.))
                        .gap(px(5.))
                        .when(!self.font_dropdown, |row| {
                            row.child(
                                Icon::new(IconName::MagnifyingGlass)
                                    .size(IconSize::Small)
                                    .color(Color::Muted),
                            )
                        })
                        .child(div().min_w_0().flex_1().child(editor.render(window, cx))),
                )
                .when(self.search_position == PickerEditorPosition::Start, |row| {
                    row.child(Divider::horizontal())
                }),
        )
    }

    fn update_matches(
        &mut self,
        query: String,
        _: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<()> {
        let query = query.trim().to_lowercase();
        self.matches = self
            .names
            .iter()
            .enumerate()
            .filter(|(_, name)| name.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();
        self.selected = self
            .preferred
            .and_then(|preferred| self.matches.iter().position(|ix| *ix == preferred))
            .unwrap_or(0);
        cx.notify();
        Task::ready(())
    }

    fn render_match(
        &self,
        ix: usize,
        selected: bool,
        _: &mut Window,
        _: &mut Context<Picker<Self>>,
    ) -> Option<Self::ListItem> {
        let name = self.names.get(*self.matches.get(ix)?)?;
        Some(
            ListItem::new(ix)
                .spacing(ui::ListItemSpacing::Comfortable)
                .inset(true)
                .toggle_state(selected)
                .when(self.font_dropdown, |row| {
                    row.start_slot(div().w(px(16.)).when(
                        self.preferred == Some(self.matches[ix]),
                        |slot| {
                            slot.child(
                                Icon::new(IconName::Check)
                                    .size(IconSize::Small)
                                    .color(Color::Accent),
                            )
                        },
                    ))
                })
                .child(Label::new(name.clone()).size(crate::design::label_size())),
        )
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<Picker<Self>>) {
        if let Some(&ix) = self.matches.get(self.selected) {
            if self.font_dropdown {
                self.preferred = Some(ix);
            }
            if self.font_dropdown && !window.last_input_was_keyboard() {
                cx.notify();
            } else {
                cx.emit(DismissEvent);
            }
            (self.choose)(ix, window, cx);
        }
    }

    fn dismissed(&mut self, _: &mut Window, cx: &mut Context<Picker<Self>>) {
        cx.emit(DismissEvent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{EventEmitter, FocusHandle, Focusable, TestAppContext, canvas, size};
    use std::{cell::RefCell, rc::Rc};
    use ui::{Button, PopoverMenu, PopoverMenuHandle};

    struct Menu {
        focus: FocusHandle,
        flipped: bool,
        paints: Rc<RefCell<Vec<bool>>>,
    }

    impl EventEmitter<DismissEvent> for Menu {}
    impl Focusable for Menu {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus.clone()
        }
    }
    impl Render for Menu {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let paints = self.paints.clone();
            let flipped = self.flipped;
            canvas(
                |_, _, _| (),
                move |_, _, _, _| paints.borrow_mut().push(flipped),
            )
            .w(px(200.))
            .h(px(120.))
        }
    }

    struct Trigger {
        top: f32,
        handle: PopoverMenuHandle<Menu>,
        paints: Rc<RefCell<Vec<bool>>>,
    }

    impl Render for Trigger {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let paints = self.paints.clone();
            div().size_full().child(
                div().absolute().top(px(self.top)).child(
                    PopoverMenu::new("font-position-test")
                        .trigger(Button::new("trigger", "Open"))
                        .keep_vertical_side(|menu: &mut Menu, flipped, _| menu.flipped = flipped)
                        .menu(move |_, cx| {
                            Some(cx.new(|cx| Menu {
                                focus: cx.focus_handle(),
                                flipped: false,
                                paints: paints.clone(),
                            }))
                        })
                        .with_handle(self.handle.clone()),
                ),
            )
        }
    }

    #[gpui::test]
    fn first_paint_uses_the_final_popup_side(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let settings = settings::SettingsStore::test(cx);
            cx.set_global(settings);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
        });
        for (top, above) in [(30., false), (355., true)] {
            let handle = PopoverMenuHandle::default();
            let paints = Rc::new(RefCell::new(Vec::new()));
            let window = cx.open_window(size(px(600.), px(400.)), |_, _| Trigger {
                top,
                handle: handle.clone(),
                paints: paints.clone(),
            });
            cx.run_until_parked();
            let mut view = gpui::VisualTestContext::from_window(window.into(), cx);
            view.update(|window, cx| window.draw(cx).clear(cx));
            view.update(|window, cx| handle.show(window, cx));
            view.update(|window, cx| window.draw(cx).clear(cx));
            let frames = paints.borrow();
            assert!(!frames.is_empty());
            assert!(frames.iter().all(|side| *side == above), "{frames:?}");
        }
    }
}
