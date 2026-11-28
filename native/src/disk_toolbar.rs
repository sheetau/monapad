use git_ui_core::file_diff_view::FileDiffView;
use gpui::{Context, Entity, EventEmitter, Subscription, Window};
use language::Buffer;
use ui::{IconButton, Tooltip, prelude::*};
use workspace::{ItemHandle, ToolbarItemEvent, ToolbarItemLocation, ToolbarItemView};

use crate::{disk, locale::label};

#[derive(Default)]
pub struct DiskToolbar {
    buffer: Option<Entity<Buffer>>,
    observation: Option<Subscription>,
}

impl EventEmitter<ToolbarItemEvent> for DiskToolbar {}

impl ToolbarItemView for DiskToolbar {
    fn set_active_pane_item(
        &mut self,
        item: Option<&dyn ItemHandle>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> ToolbarItemLocation {
        self.buffer = item
            .and_then(|item| item.downcast::<FileDiffView>())
            .map(|view| view.read(cx).buffers().1.clone());
        self.observation = self
            .buffer
            .as_ref()
            .map(|buffer| cx.observe(buffer, |_, _, cx| cx.notify()));
        if self.buffer.is_some() {
            ToolbarItemLocation::PrimaryRight
        } else {
            ToolbarItemLocation::Hidden
        }
    }
}

impl Render for DiskToolbar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let buffer = self.buffer.as_ref().map(|buffer| buffer.read(cx));
        let merge_enabled = buffer.is_some_and(disk::can_merge);
        h_flex()
            .pr_0p5()
            .gap_1()
            .child(
                IconButton::new("reload-disk", IconName::RotateCcw)
                    .icon_size(IconSize::Small)
                    .aria_label(label("external.reload"))
                    .tooltip(Tooltip::for_action_title(
                        label("external.reload"),
                        &disk::ReloadFromDisk,
                    ))
                    .disabled(!buffer.is_some_and(disk::on_disk))
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(disk::ReloadFromDisk), cx)),
            )
            .child(
                IconButton::new("merge-disk", IconName::GitGraph)
                    .icon_size(IconSize::Small)
                    .aria_label(label("external.merge"))
                    .tooltip(Tooltip::for_action_title(
                        label("external.merge"),
                        &disk::MergeFromDisk,
                    ))
                    .disabled(!merge_enabled)
                    .on_click(|_, w, cx| w.dispatch_action(Box::new(disk::MergeFromDisk), cx)),
            )
    }
}
