use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use crate::tab_cursor::{DropCursor, TabDragCursor};
use crate::tab_ghost::TabGhost;
use gpui::{
    App, Bounds, Entity, EntityId, MouseUpEvent, Pixels, Point, WeakEntity, Window, point, px,
};
use raw_window_handle::RawWindowHandle;
use ui::prelude::*;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::{ClientToScreen, ScreenToClient},
    UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint},
};
use workspace::{MultiWorkspace, Pane, SplitDirection, Workspace, pane::DraggedTab};

const TAB_DETACH_TOLERANCE: f32 = 15.;

/// Painted bounds belong to a single window. Rebuilding its strip replaces all old slots.
#[derive(Default, Clone)]
pub struct TabSlots {
    entries: Rc<RefCell<Vec<Slot>>>,
    lanes: Rc<RefCell<Vec<(WeakEntity<Pane>, Rc<Cell<Bounds<Pixels>>>)>>>,
    panes: Rc<RefCell<HashMap<WeakEntity<Pane>, Rc<PaneStrip>>>>,
    strip: Rc<PaneStrip>,
    pub(crate) transitions: crate::tab_transition::Transitions,
}

#[derive(Default)]
struct PaneStrip {
    motion: RefCell<StripMotion>,
    closing: Cell<Option<(EntityId, Pixels)>>,
    hovered: Cell<Option<EntityId>>,
    limit: Cell<Option<Pixels>>,
    track_width: Cell<Pixels>,
    add_button: Cell<Bounds<Pixels>>,
}

struct Slot {
    pane: WeakEntity<Pane>,
    id: EntityId,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    painted_width: Pixels,
}

#[derive(Default)]
struct StripMotion {
    grab: Option<(EntityId, Point<Pixels>)>,
    drag: Option<crate::tab_transition::DragPosition>,
    outside: Option<EntityId>,
}

impl TabSlots {
    pub fn for_pane(&self, pane: &Entity<Pane>) -> Self {
        let mut panes = self.panes.borrow_mut();
        panes.retain(|pane, _| pane.upgrade().is_some());
        let strip = panes.entry(pane.downgrade()).or_default().clone();
        Self {
            strip,
            ..self.clone()
        }
    }

    pub fn hovered(&self, id: EntityId) -> bool {
        self.strip.hovered.get() == Some(id)
    }

    pub fn hover(&self, id: EntityId, inside: bool, window: &mut Window) {
        if inside != self.hovered(id) {
            self.strip.hovered.set(inside.then_some(id));
            window.refresh();
        }
    }

    pub fn set_width_limit(&self, limit: Option<Pixels>) {
        self.strip.limit.set(limit);
    }

    // The track fills the space between the fixed controls. Moving tab faces and
    // the add button cannot change its width, including in a split pane.
    pub fn measure_track(&self) -> impl IntoElement {
        let strip = self.strip.clone();
        gpui::canvas(
            move |bounds, window, _| {
                if strip.track_width.replace(bounds.size.width) != bounds.size.width {
                    strip.closing.set(None);
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn available(&self) -> Pixels {
        let available = (self.strip.track_width.get() - px(crate::design::ROW)).max(px(0.));
        self.strip
            .limit
            .get()
            .map_or(available, |limit| available.min(limit))
    }

    pub fn measure_add_button(&self) -> impl IntoElement {
        let strip = self.strip.clone();
        gpui::canvas(
            move |bounds, _, _| strip.add_button.set(bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub fn grab(&self, id: EntityId, pointer_offset: Point<Pixels>) {
        self.strip.motion.borrow_mut().grab = Some((id, pointer_offset));
    }

    pub fn begin_feedback(&self, bounds: Bounds<Pixels>, window: &Window, cx: &mut App) {
        let Some((_, offset)) = self.strip.motion.borrow().grab else { return };
        let Some(owner) = hwnd(window) else { return };
        cx.default_global::<Feedback>().ghost = TabGhost::new(owner, bounds, offset, window);
    }

    pub fn lane(&self, pane: &Entity<Pane>) -> impl IntoElement {
        let bounds = Rc::new(Cell::new(Bounds::default()));
        self.lanes
            .borrow_mut()
            .push((pane.downgrade(), bounds.clone()));
        gpui::canvas(
            move |area, window, _| bounds.set(area.intersect(&window.content_mask().bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn header_span(&self, owner: &WeakEntity<Pane>) -> Option<Bounds<Pixels>> {
        self.lanes
            .borrow()
            .iter()
            .filter(|(pane, _)| pane == owner)
            .map(|(_, part)| part.get())
            .filter(|bounds| bounds.size.width > px(0.))
            .reduce(|a, b| a.union(&b))
    }

    fn strip_right(span: Bounds<Pixels>, pane: &PaneStrip) -> Pixels {
        let track = (pane.track_width.get() - px(crate::design::ROW)).max(px(0.));
        let container = pane.limit.get().map_or(track, |limit| limit.min(track));
        span.left() + (container - px(crate::design::ADD_SLOT)).max(px(0.))
    }

    fn in_header_band(y: Pixels, span: Bounds<Pixels>) -> bool {
        // Same logical-pixel tolerance as the original notebook tab strip.
        y >= span.top() - px(TAB_DETACH_TOLERANCE)
            && y <= span.bottom() + px(TAB_DETACH_TOLERANCE)
    }

    fn local_pane(&self, position: Point<Pixels>) -> Option<Entity<Pane>> {
        self.panes.borrow().iter().find_map(|(pane, strip)| {
            let span = self.header_span(pane)?;
            (Self::in_header_band(position.y, span)
                && position.x >= span.left()
                && position.x <= Self::strip_right(span, strip))
            .then(|| pane.upgrade())
            .flatten()
        })
    }

    fn past_strip_end(&self, pane: &Entity<Pane>, position: Point<Pixels>) -> bool {
        self.header_span(&pane.downgrade()).is_some_and(|span| {
            Self::in_header_band(position.y, span)
                && position.x > Self::strip_right(span, &self.strip)
        })
    }

    pub fn settle(&self, id: EntityId) {
        let mut state = self.strip.motion.borrow_mut();
        if state.grab.is_some_and(|(grabbed, _)| grabbed == id) {
            *state = StripMotion::default();
        }
    }

    /// Resolve insertion against the stationary model slots. The pressed point
    /// stays under the cursor even when the strip is expanding or contracting.
    fn slide(&self, tab: &DraggedTab, position: Point<Pixels>, cx: &App) -> Option<usize> {
        use crate::tab_transition::{DragPosition, slot};
        let model = tab.pane.read(cx);
        let count = model.items_len();
        let from = model.index_for_item(tab.item.as_ref())?;
        let mut state = self.strip.motion.borrow_mut();
        let (id, offset) = state.grab?;
        if id != tab.item.item_id() {
            return None;
        }
        let origin = self.header_span(&tab.pane.downgrade())?.left();
        let available = f32::from(self.tab_space());
        let width = slot(from, count, available).width;
        let left = f32::from(position.x - origin - offset.x).clamp(0., (available - width).max(0.));
        let pins = model.pinned_count();
        let candidates = if from < pins { 0..pins } else { pins..count };
        let index = candidates.min_by(|&a, &b| {
            let distance = |i| (slot(i, count, available).x - left).abs();
            distance(a).total_cmp(&distance(b))
        })?;
        state.outside = None;
        state.drag = Some(DragPosition { id, index, left });
        Some(index)
    }

    pub fn drag(&self) -> Option<crate::tab_transition::DragPosition> {
        self.strip.motion.borrow().drag
    }

    pub fn outside(&self) -> Option<EntityId> {
        self.strip.motion.borrow().outside
    }

    fn leave_lane(&self, hidden: Option<EntityId>) {
        let mut state = self.strip.motion.borrow_mut();
        state.drag = None;
        state.outside = hidden;
    }

    pub fn tab_space(&self) -> Pixels {
        (self.available() - px(crate::design::ADD_SLOT)).max(px(0.))
    }

    pub fn held_span(&self, pane: &Pane) -> Option<f32> {
        let (closed, width) = self.strip.closing.get()?;
        if pane.items().any(|item| item.item_id() == closed) {
            return None;
        }
        // A sparse strip already fits at its natural width after the close.
        if pane.items_len() == 0
            || f32::from(width) > pane.items_len() as f32 * crate::design::TAB_WIDTH
        {
            self.strip.closing.set(None);
            return None;
        }
        Some(f32::from(width))
    }

    pub fn cancel_close(&self, id: EntityId) {
        if self
            .strip
            .closing
            .get()
            .is_some_and(|(closed, _)| closed == id)
        {
            self.strip.closing.set(None);
        }
    }

    pub fn hold_width(&self, pane: &Entity<Pane>, id: EntityId) {
        let entries = self.entries.borrow();
        let mut slots = entries.iter().filter(|s| s.pane == pane.downgrade());
        let Some(first) = slots.next() else { return };
        let last = slots.next_back().unwrap_or(first);
        let span = self.strip.add_button.get().left() - first.bounds.get().left();
        let closed = entries.iter().find(|s| s.pane == first.pane && s.id == id);
        let width = if last.id == id {
            span
        } else {
            span - closed.map_or(px(0.), |slot| slot.painted_width)
        };
        self.strip.closing.set(Some((id, width.max(px(0.)))));
    }

    // Match the original close-mode rectangle, including the 15px below the
    // painted row. Observe pointer positions without intercepting editor input.
    pub fn close_hover_area(&self) -> impl IntoElement {
        let slots = self.clone();
        gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if slots.strip.closing.get().is_none() {
                    return;
                }
                let right = slots.strip.add_button.get().right() - px(crate::design::COMPACT_GAP);
                let area =
                    Bounds::from_corners(bounds.origin, point(right, bounds.bottom() + px(TAB_DETACH_TOLERANCE)));
                // Closing can move the right edge past a stationary pointer.
                if !area.contains(&window.mouse_position()) {
                    slots.release_width(window);
                    return;
                }
                let slots = slots.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, _| {
                    if phase == gpui::DispatchPhase::Capture && !area.contains(&event.position) {
                        slots.release_width(window);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn release_width(&self, window: &mut Window) {
        if self.strip.closing.take().is_some() {
            window.refresh();
        }
    }

    pub fn clear_pane(&self, pane: &Entity<Pane>) {
        self.lanes
            .borrow_mut()
            .retain(|(owner, _)| owner.upgrade().is_some_and(|owner| owner != *pane));
        self.entries
            .borrow_mut()
            .retain(|s| s.pane.upgrade().is_some_and(|owner| owner != *pane));
    }

    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
        self.lanes.borrow_mut().clear();
    }

    pub fn record(
        &self,
        pane: &Entity<Pane>,
        id: EntityId,
        painted_width: Pixels,
    ) -> Rc<Cell<Bounds<Pixels>>> {
        let bounds = Rc::new(Cell::new(Bounds::default()));
        self.entries.borrow_mut().push(Slot {
            pane: pane.downgrade(),
            id,
            bounds: bounds.clone(),
            painted_width,
        });
        bounds
    }

    fn placement(
        &self,
        position: Point<Pixels>,
        fallback: &Entity<Pane>,
        cx: &App,
    ) -> Option<Placement> {
        let entries = self.entries.borrow();
        let hit = entries
            .iter()
            .find(|slot| slot.bounds.get().contains(&position));
        let pane = hit
            .and_then(|slot| slot.pane.upgrade())
            .or_else(|| self.local_pane(position))
            .unwrap_or_else(|| fallback.clone());
        let mut slots: Vec<_> = entries
            .iter()
            .filter(|slot| {
                slot.pane.upgrade().as_ref() == Some(&pane) && slot.bounds.get().size.width > px(0.)
            })
            .collect();
        let model = pane.read(cx);
        slots.sort_by_key(|slot| model.items().position(|item| item.item_id() == slot.id));
        let start = model.pinned_count();
        let last = slots.last()?;
        let index = slots
            .iter()
            .position(|slot| {
                let center = slot.bounds.get().center();
                position.x < center.x
            })
            .unwrap_or(slots.len())
            .max(start);
        let (slot, after) = slots
            .get(index)
            .map_or((*last, true), |slot| (*slot, false));
        Some(Placement {
            pane,
            index,
            mark: Mark { id: slot.id, after },
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Mark {
    id: EntityId,
    after: bool,
}
struct Placement {
    pane: Entity<Pane>,
    index: usize,
    mark: Mark,
}

#[derive(Clone, Copy, PartialEq)]
enum DropHint {
    Insert(Mark),
    Split(EntityId, SplitDirection),
}

enum ExternalDrop {
    Strip(Entity<Pane>, Option<Placement>),
    Split(Entity<Pane>, SplitDirection),
}

impl ExternalDrop {
    fn hint(&self) -> Option<DropHint> {
        match self {
            Self::Strip(_, placement) => placement.as_ref().map(|p| DropHint::Insert(p.mark)),
            Self::Split(pane, direction) => Some(DropHint::Split(pane.entity_id(), *direction)),
        }
    }
}

#[derive(Default)]
struct Feedback {
    external: bool,
    header_window: Option<gpui::AnyWindowHandle>,
    ghost: Option<TabGhost>,
    cursor: Option<TabDragCursor>,
    hint: Option<DropHint>,
}
impl gpui::Global for Feedback {}

pub fn insertion_edge(id: EntityId, cx: &App) -> Option<bool> {
    match cx.try_global::<Feedback>()?.hint? {
        DropHint::Insert(mark) if mark.id == id => Some(mark.after),
        _ => None,
    }
}

pub fn external_split(id: EntityId, cx: &App) -> Option<SplitDirection> {
    match cx.try_global::<Feedback>()?.hint? {
        DropHint::Split(pane, direction) if pane == id => Some(direction),
        _ => None,
    }
}

pub fn handles_drag(window: &Window, cx: &App) -> bool {
    cx.try_global::<Feedback>().is_some_and(|feedback| {
        feedback.external || feedback.header_window == Some(window.window_handle())
    })
}

pub fn clear_feedback(cx: &mut App) {
    if cx.has_global::<Feedback>() {
        let feedback = cx.remove_global::<Feedback>();
        if feedback.hint.is_some() {
            cx.refresh_windows();
        }
    }
}

pub fn install(cx: &mut App) {
    cx.intercept_keystrokes(|event, window, cx| {
        if event.keystroke.key != "escape" {
            return;
        }
        if cx.active_drag_value::<DraggedTab>().is_some() {
            cx.stop_active_drag(window);
            cx.stop_propagation();
        }
    })
    .detach();
}

fn hwnd(window: &Window) -> Option<HWND> {
    match raw_window_handle::HasWindowHandle::window_handle(window)
        .ok()?
        .as_raw()
    {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

struct PointerTarget {
    source: HWND,
    target: HWND,
    screen: POINT,
}

fn pointer_target(position: Point<Pixels>, window: &Window) -> Option<PointerTarget> {
    let source = hwnd(window)?;
    let scale = window.scale_factor();
    let mut screen = POINT {
        x: (f32::from(position.x) * scale).round() as i32,
        y: (f32::from(position.y) * scale).round() as i32,
    };
    if unsafe { ClientToScreen(source, &mut screen) } == 0 {
        return None;
    }
    let target = unsafe { GetAncestor(WindowFromPoint(screen), GA_ROOT) };
    Some(PointerTarget {
        source,
        target,
        screen,
    })
}

/// Use the painted editor body, which excludes the dock, status bar and pane gutters.
fn body_at(workspace: &Workspace, position: Point<Pixels>, cx: &App) -> Option<Entity<Pane>> {
    workspace
        .panes()
        .iter()
        .find(|pane| {
            (workspace.zoomed_item().is_none() || pane.read(cx).is_zoomed())
                && pane.read(cx).tab_drop_bounds().contains(&position)
        })
        .cloned()
}

enum LocalDrop {
    Strip(Entity<Pane>),
    Body,
    NewWindow,
    Forbidden,
}

fn local_drop(
    slots: &TabSlots,
    tab: &DraggedTab,
    position: Point<Pixels>,
    control: bool,
    workspace: &Workspace,
    cx: &App,
) -> LocalDrop {
    let pane = tab.pane.read(cx);
    let pinned = pane
        .index_for_item(tab.item.as_ref())
        .is_some_and(|i| i < pane.pinned_count());
    if let Some(target) = slots.local_pane(position) {
        return if pinned && target != tab.pane {
            LocalDrop::Forbidden
        } else {
            LocalDrop::Strip(target)
        };
    }
    if pinned {
        return LocalDrop::Forbidden;
    }
    if slots.past_strip_end(&tab.pane, position) {
        return if can_detach(workspace, cx) {
            LocalDrop::NewWindow
        } else {
            LocalDrop::Forbidden
        };
    }
    if let Some(target) = body_at(workspace, position, cx)
        && (target != tab.pane
            || control
            || (pane.items_len() > 1
                && Pane::split_direction_at(pane.tab_drop_bounds(), position, cx).is_some()))
    {
        return LocalDrop::Body;
    }
    LocalDrop::Forbidden
}

/// Resolve the same slot for the insertion line and the actual transfer, including
/// when another window covers part of the source's client rectangle.
fn destination<R>(
    pointer: &PointerTarget,
    source: &Window,
    cx: &mut App,
    mut visit: impl FnMut(Option<ExternalDrop>, &Entity<Workspace>, &mut Window, &mut App) -> R,
) -> Option<R> {
    for other in cx.windows() {
        if other == source.window_handle() {
            continue;
        }
        let Some(other) = other.downcast::<MultiWorkspace>() else {
            continue;
        };
        let result = other.update(cx, |root, window, cx| {
            if hwnd(window) != Some(pointer.target) {
                return None;
            }
            let mut client = pointer.screen;
            if unsafe { ScreenToClient(pointer.target, &mut client) } == 0 {
                return None;
            }
            let pos = point(
                px(client.x as f32 / window.scale_factor()),
                px(client.y as f32 / window.scale_factor()),
            );
            let ws = root.workspace().read(cx);
            let shell = ws
                .titlebar_item()
                .and_then(|v| v.downcast::<crate::shell::NotebookShell>().ok());
            let slots = shell.as_ref().map(|shell| &shell.read(cx).slots);
            let lane = slots.and_then(|slots| {
                slots.local_pane(pos).or_else(|| {
                    ws.panes()
                        .iter()
                        .find(|pane| slots.for_pane(pane).past_strip_end(pane, pos))
                        .cloned()
                })
            });
            let site = if let Some(pane) = lane {
                let placement = slots.and_then(|slots| slots.placement(pos, &pane, cx));
                Some(ExternalDrop::Strip(pane, placement))
            } else {
                body_at(ws, pos, cx).map(|pane| {
                    let bounds = pane.read(cx).tab_drop_bounds();
                    // Keep Zed's edge targets. Where a local drag would merge,
                    // split on the pointer's side of the receiving pane.
                    let direction = Pane::split_direction_at(bounds, pos, cx).unwrap_or_else(|| {
                        if pos.x < bounds.center().x {
                            SplitDirection::Left
                        } else {
                            SplitDirection::Right
                        }
                    });
                    ExternalDrop::Split(pane, direction)
                })
            };
            Some(visit(site, root.workspace(), window, cx))
        });
        if let Ok(Some(result)) = result {
            return Some(result);
        }
    }
    None
}

fn window_slots(window: &Window, pane: &Entity<Pane>, cx: &App) -> Option<TabSlots> {
    let workspace = Workspace::for_window(window, cx)?;
    let shell = workspace
        .read(cx)
        .titlebar_item()?
        .downcast::<crate::shell::NotebookShell>()
        .ok()?;
    Some(shell.read(cx).slots.for_pane(pane))
}

fn can_detach(workspace: &Workspace, cx: &App) -> bool {
    workspace
        .panes()
        .iter()
        .map(|pane| pane.read(cx).items_len())
        .sum::<usize>()
        > 1
}

pub fn moved(event: &gpui::DragMoveEvent<DraggedTab>, window: &mut Window, cx: &mut App) {
    let Some(pointer) = pointer_target(event.event.position, window) else {
        return;
    };
    let tab = event.drag(cx);
    let id = tab.item.item_id();
    let owner = tab.pane.clone();
    let pinned = tab
        .pane
        .read(cx)
        .index_for_item(tab.item.as_ref())
        .is_some_and(|ix| ix < tab.pane.read(cx).pinned_count());
    let Some(workspace) = Workspace::for_window(window, cx) else {
        return;
    };
    if pointer.source == pointer.target {
        let Some(slots) = window_slots(window, &tab.pane, cx) else {
            return;
        };
        let position = event.event.position;
        let control = event.event.modifiers.control;
        let site = local_drop(&slots, tab, position, control, workspace.read(cx), cx);
        let source_lane = matches!(&site, LocalDrop::Strip(pane) if *pane == tab.pane);
        let cursor = match &site {
            LocalDrop::Strip(_) if source_lane => None,
            LocalDrop::Strip(_) | LocalDrop::Body => Some(DropCursor::Move),
            LocalDrop::NewWindow => Some(DropCursor::NewWindow),
            LocalDrop::Forbidden => Some(DropCursor::Forbidden),
        };
        let mark = if source_lane && !control {
            slots.slide(tab, position, cx);
            None
        } else {
            let copying = control && !matches!(site, LocalDrop::Forbidden);
            slots.leave_lane((!copying).then_some(id));
            match &site {
                LocalDrop::Strip(pane) => slots.placement(position, pane, cx).map(|p| p.mark),
                _ => None,
            }
        };
        update_target(
            false,
            (!matches!(site, LocalDrop::Body)).then(|| window.window_handle()),
            cx,
        );
        feedback(&pointer, None, cursor, mark.map(DropHint::Insert), cx);
        window.refresh();
        return;
    }
    let target = destination(&pointer, window, cx, |site, _, _, _| {
        (site.is_some(), site.as_ref().and_then(ExternalDrop::hint))
    });
    let cursor = match target {
        Some((true, _)) if !pinned => DropCursor::Move,
        None if !pinned && can_detach(workspace.read(cx), cx) => DropCursor::NewWindow,
        _ => DropCursor::Forbidden,
    };
    let hint = if pinned {
        None
    } else {
        target.and_then(|(_, hint)| hint)
    };
    if let Some(slots) = window_slots(window, &owner, cx) {
        // A forbidden target changes the cursor, not the source strip.
        slots.leave_lane(Some(id));
        window.refresh();
    }
    update_target(true, None, cx);
    feedback(
        &pointer,
        target.map(|_| pointer.target),
        Some(cursor),
        hint,
        cx,
    );
}

fn update_target(external: bool, header: Option<gpui::AnyWindowHandle>, cx: &mut App) {
    let state = cx.default_global::<Feedback>();
    if state.external != external || state.header_window != header {
        state.external = external;
        state.header_window = header;
        cx.refresh_windows();
    }
}

fn feedback(
    pointer: &PointerTarget,
    destination: Option<HWND>,
    cursor: Option<DropCursor>,
    hint: Option<DropHint>,
    cx: &mut App,
) {
    let state = cx.default_global::<Feedback>();
    if let Some(ghost) = &state.ghost {
        if cursor.is_some() {
            ghost.show(pointer.screen);
        } else {
            ghost.hide();
        }
    }
    if let Some(style) = cursor {
        TabDragCursor::show(&mut state.cursor, pointer.source, destination, style);
    } else {
        state.cursor = None;
    }
    if state.hint != hint {
        state.hint = hint;
        cx.refresh_windows();
    }
}

pub fn release(event: &MouseUpEvent, window: &mut Window, cx: &mut App) {
    if event.button != gpui::MouseButton::Left {
        return;
    }
    let Some(tab) = cx.active_drag_value::<DraggedTab>().cloned() else {
        return;
    };
    let Some(pointer) = pointer_target(event.position, window) else {
        return;
    };
    let Some(workspace) = Workspace::for_window(window, cx) else {
        return;
    };
    if pointer.source == pointer.target {
        let Some(slots) = window_slots(window, &tab.pane, cx) else {
            return;
        };
        let site = local_drop(
            &slots,
            &tab,
            event.position,
            event.modifiers.control,
            workspace.read(cx),
            cx,
        );
        match site {
            LocalDrop::Strip(target) => {
                let same = target == tab.pane;
                let index = if same && !event.modifiers.control {
                    slots.slide(&tab, event.position, cx).unwrap_or(tab.ix)
                } else {
                    slots
                        .placement(event.position, &target, cx)
                        .map_or(0, |p| p.index)
                };
                cx.stop_active_drag(window);
                slots.settle(tab.item.item_id());
                clear_feedback(cx);
                if event.modifiers.control {
                    target.update(cx, |pane, cx| {
                        pane.handle_tab_drop(&tab, index, false, window, cx)
                    });
                } else if !same || index != tab.ix {
                    workspace::move_item(
                        &tab.pane,
                        &target,
                        tab.item.item_id(),
                        index,
                        true,
                        window,
                        cx,
                    );
                }
                window.refresh();
                return;
            }
            LocalDrop::Forbidden => {
                cx.stop_active_drag(window);
                clear_feedback(cx);
                window.refresh();
                return;
            }
            LocalDrop::Body => return, // The native pane handles its own drop.
            LocalDrop::NewWindow => {}
        }
    }
    let source = tab.pane;
    let item = tab.item;
    let id = item.item_id();
    if !workspace.read(cx).panes().contains(&source) {
        return;
    }
    let Some(index) = source.read(cx).index_for_item(item.as_ref()) else {
        return;
    };
    cx.stop_active_drag(window);
    clear_feedback(cx);
    if index < source.read(cx).pinned_count() {
        return;
    }
    if let Some(moved) = destination(&pointer, window, cx, |site, workspace, window, cx| {
        let (pane, index) = match site {
            Some(ExternalDrop::Strip(fallback, placement)) => {
                placement.map_or((fallback, None), |p| (p.pane, Some(p.index)))
            }
            Some(ExternalDrop::Split(target, direction)) => {
                let pane = workspace.update(cx, |ws, cx| ws.split_pane(target, direction, window, cx));
                (pane, None)
            }
            None => return false,
        };
        pane.update(cx, |pane, cx| {
            pane.add_item(item.clone(), true, true, index, window, cx)
        });
        window.activate_window();
        pane.read(cx).items().any(|it| it.item_id() == id)
    }) {
        if moved {
            crate::windows::finish_transfer(&source, id, window, cx);
        }
        return;
    }
    if can_detach(workspace.read(cx), cx) {
        workspace.update(cx, |ws, cx| {
            crate::windows::detach(ws, source, item, pointer.screen, window, cx)
        });
    }
}
