use gpui::{App, Context, Entity, Focusable, Subscription, Window};
use language::Buffer;
use std::time::{Duration, Instant};
use ui::{ContextMenu, IconButton, PopoverMenu, Tooltip, prelude::*};
use workspace::StatusItemView;

use crate::locale::label;

pub(crate) const BUTTON_SIZE: f32 = 20.;

pub(crate) fn status_text(cx: &App) -> gpui::Div {
    h_flex()
        .min_w_0()
        .h(px(20.))
        .px(DynamicSpacing::Base04.rems(cx))
}

#[derive(Default)]
pub struct DocumentStatus {
    backup: BackupIndicator,
    comparing: bool,
    editor: Option<Entity<editor::Editor>>,
    buffer: Option<Entity<Buffer>>,
    editor_observation: Option<Subscription>,
    observation: Option<Subscription>,
    edits: Option<Subscription>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Backup {
    #[default]
    Pending,
    Saved,
    Failed,
}

impl Backup {
    fn color(self) -> Color {
        match self {
            Self::Pending => Color::Muted,
            Self::Saved => Color::Success,
            Self::Failed => Color::Warning,
        }
    }
}

#[derive(Default)]
struct BackupIndicator {
    visible: Backup,
    target: Backup,
    debounce: Option<gpui::Task<()>>,
    fade: Option<(Backup, Instant)>,
}

impl BackupIndicator {
    fn color(
        &mut self,
        state: Backup,
        window: &mut Window,
        cx: &mut Context<DocumentStatus>,
    ) -> Color {
        // A revision usually goes from pending to saved in one short burst.
        // Dropping the old timer cancels the change without delaying any writes.
        if state != self.target {
            self.target = state;
            self.debounce = (state != self.visible).then(|| {
                cx.spawn(async move |status, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(650))
                        .await;
                    let _ = status.update(cx, |status, cx| {
                        let icon = &mut status.backup;
                        icon.fade = Some((icon.visible, Instant::now()));
                        icon.visible = state;
                        cx.notify();
                    });
                })
            });
        }
        let color = self.visible.color();
        if let Some((from, start)) = self.fade {
            let t = start.elapsed().as_secs_f32() / 0.22;
            if t < 1.0 {
                window.request_animation_frame();
                let mut to = color.color(cx);
                to.a = t * t * (3. - 2. * t);
                return Color::Custom(from.color().color(cx).blend(to));
            }
            self.fade = None;
        }
        color
    }
}

impl StatusItemView for DocumentStatus {
    fn hide_setting(&self, _: &App) -> Option<workspace::HideStatusItem> {
        None
    }

    fn set_active_pane_item(
        &mut self,
        item: Option<&dyn workspace::ItemHandle>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor = item.and_then(|item| item.act_as::<editor::Editor>(cx));
        self.editor_observation = self
            .editor
            .as_ref()
            .map(|editor| cx.observe(editor, |_, _, cx| cx.notify()));
        let comparison =
            item.and_then(|item| item.downcast::<git_ui_core::file_diff_view::FileDiffView>());
        self.comparing = comparison.is_some();
        let buffer = comparison
            .map(|view| view.read(cx).buffers().1.clone())
            .or_else(|| {
                self.editor
                    .as_ref()
                    .and_then(|editor| editor.read(cx).buffer().read(cx).as_singleton())
            });
        if buffer != self.buffer {
            self.backup = BackupIndicator::default();
        }
        self.buffer = buffer;
        self.edits = self.buffer.as_ref().map(|buffer| {
            cx.subscribe(buffer, |status, _, event, cx| {
                if matches!(event, language::BufferEvent::Edited { .. }) {
                    // Continuous typing can leave several revisions pending in
                    // a row. Start the quiet period again even in that case.
                    status.backup.debounce.take();
                    status.backup.target = status.backup.visible;
                    cx.notify();
                }
            })
        });
        self.observation = self
            .buffer
            .as_ref()
            .map(|buffer| cx.observe(buffer, |_, _, cx| cx.notify()));
        cx.notify();
    }
}

impl Render for DocumentStatus {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = h_flex().min_w_0().gap(px(crate::design::GAP));
        let Some(editor) = &self.editor else {
            return row;
        };
        let focus = editor.focus_handle(cx);
        let find = focus.clone();
        row = row.child(
            IconButton::new("find-in-editor", IconName::MagnifyingGlass)
                .square_size(px(BUTTON_SIZE))
                .icon_size(IconSize::Small)
                .tooltip(Tooltip::for_action_title_in(
                    label("menu.find"),
                    &zed_actions::buffer_search::Deploy::find(),
                    &focus,
                ))
                .on_click(move |_, w, cx| {
                    find.dispatch_action(&zed_actions::buffer_search::Deploy::find(), w, cx)
                }),
        );
        if markdown_preview::markdown_preview_view::MarkdownPreviewView::is_markdown_file(
            editor, cx,
        ) {
            let preview = focus.clone();
            let tooltip_focus = focus.clone();
            let action = |window: &Window| -> &'static dyn gpui::Action {
                if window.modifiers().alt {
                    &zed_actions::preview::markdown::OpenPreviewToTheSide
                } else {
                    &zed_actions::preview::markdown::OpenPreview
                }
            };
            row = row.child(
                IconButton::new("preview-markdown", IconName::Eye)
                    .square_size(px(BUTTON_SIZE))
                    .icon_size(IconSize::Small)
                    .tooltip(move |window, cx| {
                        Tooltip::for_action_in(
                            label("menu.preview"),
                            action(window),
                            &tooltip_focus,
                            cx,
                        )
                    })
                    .on_click(move |_, window, cx| {
                        preview.dispatch_action(action(window), window, cx)
                    }),
            );
        }
        let selection_focus = focus.clone();
        row = row.child(
            PopoverMenu::new("selection-controls")
                .anchor(gpui::Anchor::BottomLeft)
                .trigger_with_tooltip(
                    IconButton::new("selection", IconName::CursorIBeam)
                        .square_size(px(BUTTON_SIZE))
                        .icon_size(IconSize::Small),
                    Tooltip::text(label("shell.selection")),
                )
                .menu(move |w, cx| {
                    Some(ContextMenu::build(w, cx, |menu, _, _| {
                        use editor::actions::*;
                        menu.context(selection_focus.clone())
                            .action(label("shell.selectAll"), Box::new(SelectAll))
                            .action(
                                label("shell.selectNext"),
                                Box::new(SelectNext {
                                    replace_newest: false,
                                }),
                            )
                            .action(
                                label("shell.expandSelection"),
                                Box::new(SelectLargerSyntaxNode),
                            )
                            .action(
                                label("shell.shrinkSelection"),
                                Box::new(SelectSmallerSyntaxNode),
                            )
                            .action(
                                label("shell.cursorAbove"),
                                Box::new(AddSelectionAbove {
                                    skip_soft_wrap: true,
                                }),
                            )
                            .action(
                                label("shell.cursorBelow"),
                                Box::new(AddSelectionBelow {
                                    skip_soft_wrap: true,
                                }),
                            )
                    }))
                }),
        );
        let Some(buffer) = &self.buffer else {
            return row;
        };
        let conflict = crate::disk_state::visible_conflict(buffer, cx);
        let buffer = buffer.read(cx);
        row = row.child(
            IconButton::new("share-document", IconName::Share)
                .square_size(px(BUTTON_SIZE))
                .icon_size(IconSize::Small)
                .tooltip(Tooltip::for_action_title(
                    label("deviceShare.title"),
                    &crate::share::ShareNote,
                ))
                .on_click(|_, w, cx| w.dispatch_action(Box::new(crate::share::ShareNote), cx)),
        );
        let actions = crate::disk::DiskActions::for_buffer(buffer, self.comparing);
        let compare_focus = focus.clone();
        row = row.child(
            IconButton::new("compare-document", IconName::Diff)
                .square_size(px(BUTTON_SIZE))
                .icon_size(IconSize::Small)
                .icon_color(if actions.comparing {
                    Color::Accent
                } else {
                    Color::Default
                })
                .disabled(!actions.compare)
                .aria_label(label(actions.compare_label()))
                .tooltip(Tooltip::for_action_title_in(
                    label(actions.compare_label()),
                    &crate::disk::CompareWithDisk,
                    &focus,
                ))
                .on_click(move |_, w, cx| {
                    compare_focus.dispatch_action(&crate::disk::CompareWithDisk, w, cx)
                }),
        );
        if let Some(warning) = actions.warning_label(conflict) {
            row = row.child(crate::disk::warning_menu(
                actions,
                warning,
                gpui::Anchor::BottomLeft,
                move |_, _| Some(focus.clone()),
            ));
        }
        if let Some(file) = buffer.file() {
            let path = file
                .as_local()
                .map(|f| f.abs_path(cx))
                .unwrap_or_else(|| file.full_path(cx));
            let title = if path.starts_with(crate::import::notes()) {
                crate::writing::note_location(
                    path.parent().unwrap_or(&path),
                    &crate::note_titles::buffer_title(buffer)
                        .unwrap_or_else(|| label("menu.newNote").to_string()),
                )
            } else {
                path.to_string_lossy().into_owned()
            };
            row = row.child(
                status_text(cx)
                    .id("document-path")
                    .min_w_0()
                    .overflow_hidden()
                    .tooltip(Tooltip::text(title.clone()))
                    .child(
                        Label::new(title)
                            .size(crate::design::caption_size())
                            .color(Color::Muted)
                            .truncate(),
                    ),
            );
        }
        if buffer.is_dirty() {
            row = row.child(
                IconButton::new("save-edits", IconName::Circle)
                    .icon_color(Color::Accent)
                    .square_size(px(BUTTON_SIZE))
                    .icon_size(IconSize::Small)
                    .tooltip(Tooltip::for_action_title(
                        label("statusBar.modified"),
                        &workspace::Save { save_intent: None },
                    ))
                    .on_click(|_, w, cx| {
                        w.dispatch_action(Box::new(workspace::Save { save_intent: None }), cx)
                    }),
            );
        }
        if buffer.is_dirty()
            && !buffer
                .file()
                .and_then(|f| f.as_local())
                .is_some_and(|f| f.abs_path(cx).starts_with(crate::import::notes()))
        {
            let (status, state) = match self
                .editor
                .as_ref()
                .and_then(|editor| editor.read(cx).recovery_write_result(buffer))
            {
                Some(true) => ("statusBar.backupSaved", Backup::Saved),
                Some(false) => ("statusBar.backupMissing", Backup::Failed),
                None => ("statusBar.backupPending", Backup::Pending),
            };
            let color = self.backup.color(state, window, cx);
            row = row.child(
                div()
                    .id("draft-backup")
                    .tooltip(Tooltip::text(label(status)))
                    .child(
                        Icon::new(IconName::Archive)
                            .size(IconSize::Small)
                            .color(color),
                    ),
            );
        } else {
            self.backup = BackupIndicator::default();
        }
        if let Some(keys) = window
            .pending_input_keystrokes()
            .filter(|keys| !keys.is_empty())
        {
            let keys = keys
                .iter()
                .map(|key| key.unparse(gpui::OperatingSystem::Windows))
                .collect::<Vec<_>>()
                .join(" ");
            row = row.child(
                status_text(cx).child(
                    Label::new(keys)
                        .size(crate::design::caption_size())
                        .color(Color::Accent),
                ),
            );
        }
        row
    }
}
