use gpui::{App, AppContext, Bounds, Context, DisplayId, Entity, Pixels, Window, point, px};
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint},
    UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
};
use workspace::{MultiWorkspace, Workspace, WorkspaceDb, notifications::DetachAndPromptErr};

gpui::actions!(monapad, [MoveTabToNewWindow]);
gpui::actions!(zed, [ToggleFullScreen]);

pub fn install(workspace: &mut Workspace) {
    workspace.register_action(|_, _: &ToggleFullScreen, window, _| window.toggle_fullscreen());
    workspace
        .register_action(|ws, _: &workspace::NewWindow, window, cx| open(ws, false, window, cx));
    workspace.register_action(|ws, _: &MoveTabToNewWindow, window, cx| open(ws, true, window, cx));
}

fn open(
    workspace: &mut Workspace,
    transfer: bool,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let source = workspace.active_pane().clone();
    let item = if transfer {
        let Some(item) = source.read(cx).active_item() else {
            return;
        };
        Some(item)
    } else {
        None
    };
    open_window(workspace, source, item, None, window, cx);
}

/// Windows screen coordinates are physical, while GPUI window placement uses the
/// target display's logical coordinates. Logical monitor rectangles can overlap.
pub struct DropMonitor {
    id: DisplayId,
    pub scale: f32,
}

impl DropMonitor {
    pub fn at(pointer: POINT) -> Option<Self> {
        let monitor = unsafe { MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST) };
        let (mut x, mut y) = (0, 0);
        if monitor.is_null()
            || unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } != 0
            || x == 0
        {
            return None;
        }
        // GPUI's Windows backend uses the HMONITOR as its display ID.
        Some(Self {
            id: DisplayId::new(monitor as u64),
            scale: x as f32 / 96.,
        })
    }

    fn placement(
        &self,
        screen_point: POINT,
        window: &Window,
        cx: &App,
    ) -> Option<(DisplayId, Bounds<Pixels>)> {
        let work = cx.find_display(self.id)?.visible_bounds();
        let pointer = point(
            px(screen_point.x as f32 / self.scale),
            px(screen_point.y as f32 / self.scale),
        );
        let mut bounds = window.window_bounds().get_bounds();
        bounds.size.width = bounds.size.width.min(work.size.width);
        bounds.size.height = bounds.size.height.min(work.size.height);
        bounds.origin.x =
            (pointer.x - px(64.)).clamp(work.origin.x, work.right() - bounds.size.width);
        bounds.origin.y =
            (pointer.y - px(16.)).clamp(work.origin.y, work.bottom() - bounds.size.height);
        Some((self.id, bounds))
    }
}

pub fn detach(
    workspace: &Workspace,
    source: Entity<workspace::Pane>,
    item: Box<dyn workspace::ItemHandle>,
    pointer: POINT,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let placement =
        DropMonitor::at(pointer).and_then(|monitor| monitor.placement(pointer, window, cx));
    open_window(workspace, source, Some(item), placement, window, cx);
}

fn open_window(
    workspace: &Workspace,
    source: Entity<workspace::Pane>,
    item: Option<Box<dyn workspace::ItemHandle>>,
    placement: Option<(DisplayId, Bounds<Pixels>)>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let project = workspace.project().clone();
    let state = workspace.app_state().clone();
    let docks = workspace.capture_dock_state(window, cx);
    let db = WorkspaceDb::global(cx);
    let mut options = (state.build_window_options)(None, cx);
    options.display_id = window.display(cx).map(|display| display.id());
    if let Some((display, bounds)) = placement {
        options.display_id = Some(display);
        options.window_bounds = Some(gpui::WindowBounds::Windowed(bounds));
    }
    let original_window = window.window_handle();
    cx.spawn(async move |_, cx| {
        let id = db.next_id().await?;
        let target = cx.open_window(options, |window, cx| {
            let ws = cx.new(|cx| Workspace::new(Some(id), project, state, window, cx));
            cx.new(|cx| MultiWorkspace::new(ws, window, cx))
        })?;
        target.update(cx, |root, window, cx| {
            let destination = root.workspace().clone();
            destination.update(cx, |ws, cx| ws.set_dock_structure(docks, window, cx));
            if let Some(item) = &item {
                // Moving the same item retains the buffer, diff model, selection and undo history.
                destination.update(cx, |ws, cx| {
                    ws.add_item_to_active_pane(item.clone(), None, true, window, cx)
                });
            } else {
                destination.update(cx, |ws, cx| {
                    crate::writing::new_document(ws, false, window, cx).detach_and_prompt_err(
                        crate::locale::text("menu.new"),
                        window,
                        cx,
                        |e, _, _| Some(e.to_string()),
                    );
                });
            }
            window.activate_window();
        })?;
        if let Some(item) = item {
            original_window.update(cx, |_, window, cx| {
                finish_transfer(&source, item.item_id(), window, cx)
            })?;
        }
        anyhow::Ok(())
    })
    .detach_and_prompt_err(crate::locale::text("menu.newWindow"), window, cx, |e, _, _| Some(e.to_string()));
}

/// The destination must already own the item before the source is removed.
pub fn finish_transfer(
    source: &Entity<workspace::Pane>,
    id: gpui::EntityId,
    window: &mut Window,
    cx: &mut App,
) {
    let last = Workspace::for_window(window, cx).is_some_and(|ws| {
        ws.read(cx)
            .panes()
            .iter()
            .map(|p| p.read(cx).items_len())
            .sum::<usize>()
            == 1
    });
    source.update(cx, |pane, cx| pane.remove_item(id, false, true, window, cx));
    if last {
        window.dispatch_action(Box::new(workspace::CloseWindow), cx);
    }
}
