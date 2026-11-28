//! The strip and its faces interpolate between fixed layout targets. Measuring an
//! animated face never changes the target of its neighbours.
use gpui::{Entity, EntityId, WeakEntity, Window};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};
use workspace::Pane;

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub width: f32,
}

/// Distribute the remaining pixels from the left, as in the original tab strip.
pub fn slot(index: usize, count: usize, available: f32) -> Rect {
    if count == 0 {
        return Rect::default();
    }
    let total = available
        .max(0.)
        .min(count as f32 * crate::design::TAB_WIDTH);
    let base = (total / count as f32).floor();
    let extra = (total - base * count as f32).ceil() as usize;
    Rect {
        x: index as f32 * base + index.min(extra) as f32,
        width: base + u8::from(index < extra) as f32,
    }
}

#[derive(Clone, Copy)]
struct Motion {
    from: Rect,
    to: Rect,
    since: Instant,
}
impl Motion {
    fn at(self, now: Instant) -> Rect {
        let t = (now.duration_since(self.since).as_secs_f32() / 0.2).min(1.);
        let remaining = (1. - t).powi(2);
        Rect {
            x: self.to.x + (self.from.x - self.to.x) * remaining,
            width: self.to.width + (self.from.width - self.to.width) * remaining,
        }
    }
}

#[derive(Clone, Default)]
pub struct Transitions(Rc<RefCell<HashMap<WeakEntity<Pane>, Layout>>>);
#[derive(Default)]
struct Layout {
    order: Vec<EntityId>,
    faces: HashMap<EntityId, (Motion, String, bool)>,
    preview: Option<EntityId>,
    span: Option<Motion>,
    available: f32,
}

#[derive(Clone, Copy)]
pub struct DragPosition {
    pub id: EntityId,
    pub index: usize,
    pub left: f32,
}

pub struct Face {
    pub index: Option<usize>,
    pub title: String,
    pub selected: bool,
    pub rect: Rect,
    pub opacity: f32,
}

impl Transitions {
    pub fn layout(
        &self,
        pane: &Entity<Pane>,
        tabs: &[(EntityId, String)],
        active: Option<EntityId>,
        preview: Option<EntityId>,
        outside: Option<EntityId>,
        drag: Option<DragPosition>,
        available: f32,
        held: Option<f32>,
        window: &Window,
    ) -> (Vec<Face>, f32) {
        let now = Instant::now();
        let mut layouts = self.0.borrow_mut();
        layouts.retain(|owner, _| owner.upgrade().is_some());
        let state = layouts.entry(pane.downgrade()).or_default();
        let indices: HashMap<_, _> = tabs
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (*id, i))
            .collect();
        // Replacing a preview changes the editor entity within the same tab.
        if let (Some(previous), Some(next)) = (state.preview, preview)
            && !indices.contains_key(&previous)
            && indices.contains_key(&next)
            && !state.faces.contains_key(&next)
            && let Some(slot) = state.order.iter_mut().find(|id| **id == previous)
            && let Some(face) = state.faces.remove(&previous)
        {
            *slot = next;
            state.faces.insert(next, face);
        }
        state.preview = preview;
        let mut order: Vec<_> = tabs.iter().map(|(id, _)| *id).collect();
        let count = tabs.iter().filter(|(id, _)| Some(*id) != outside).count();
        let width = held.unwrap_or(available).min(available);
        let drag_end = drag
            .map_or(0., |drag| drag.left + slot(drag.index, count, width).width)
            .min(available);
        let total = width
            .min(count as f32 * crate::design::TAB_WIDTH)
            .max(drag_end);
        let animate = state.span.is_some() && state.available == available;
        state.available = available;
        if let Some(drag) = drag
            && let Some(from) = order.iter().position(|id| *id == drag.id)
        {
            order.remove(from);
            order.insert(drag.index.min(order.len()), drag.id);
        }
        for (i, id) in state.order.iter().enumerate() {
            if !indices.contains_key(id) {
                order.insert(i.min(order.len()), *id);
            }
        }
        let opening_x: HashMap<_, _> = tabs
            .iter()
            .enumerate()
            .filter_map(|(index, (id, _))| {
                if state.faces.contains_key(id) {
                    return None;
                }
                let previous = index
                    .checked_sub(1)
                    .and_then(|i| state.faces.get(&tabs[i].0));
                let next = tabs.get(index + 1).and_then(|(id, _)| state.faces.get(id));
                let x = previous
                    .map(|(motion, _, _)| {
                        let rect = motion.at(now);
                        rect.x + rect.width
                    })
                    .or_else(|| next.map(|(motion, _, _)| motion.at(now).x))?;
                Some((*id, x))
            })
            .collect();
        let mut x = 0.;
        let mut live_index = 0;
        let mut frames = Vec::with_capacity(order.len());
        order.retain(|id| {
            let index = indices.get(id).copied();
            let visible = index.is_some() && outside != Some(*id);
            let mut target = if visible {
                let target = slot(live_index, count, width);
                live_index += 1;
                x = target.x + target.width;
                target
            } else {
                Rect { x, width: 0. }
            };
            let pointer = drag.filter(|drag| drag.id == *id);
            if let Some(pointer) = pointer {
                target.x = pointer.left.clamp(0., (available - target.width).max(0.));
            }
            let entering = !state.faces.contains_key(id);
            let (motion, title, selected) = state.faces.entry(*id).or_insert_with(|| {
                (
                    Motion {
                        from: Rect {
                            x: opening_x.get(id).copied().unwrap_or(target.x),
                            width: 0.,
                        },
                        to: target,
                        since: now,
                    },
                    String::new(),
                    false,
                )
            });
            if let Some(i) = index {
                title.clone_from(&tabs[i].1);
                *selected = active == Some(*id);
            }
            if motion.to != target || entering {
                let mut from = motion.at(now);
                if !animate || pointer.is_some() || (entering && opening_x.get(id).is_none()) {
                    from = target;
                }
                *motion = Motion {
                    from,
                    to: target,
                    since: now,
                };
            }
            let rect = motion.at(now);
            if rect != target {
                window.request_animation_frame();
            }
            if index.is_none() && rect.width <= 0. {
                return false;
            }
            let opacity = if visible {
                1.
            } else {
                (rect.width / motion.from.width.max(1.)).clamp(0., 1.)
            };
            frames.push(Face {
                index,
                title: title.clone(),
                selected: *selected,
                rect,
                opacity,
            });
            true
        });
        state.faces.retain(|id, _| order.contains(id));
        state.order = order;

        let target = Rect {
            x: 0.,
            width: total,
        };
        let span = state.span.get_or_insert(Motion {
            from: target,
            to: target,
            since: now,
        });
        if span.to != target {
            *span = Motion {
                from: if animate { span.at(now) } else { target },
                to: target,
                since: now,
            };
        }
        // The add button interpolates from its last visible position. During a
        // drag it must also clear the face currently held under the pointer.
        let mut painted = span.at(now).width;
        if painted < drag_end {
            painted = drag_end;
            *span = Motion {
                from: Rect {
                    x: 0.,
                    width: painted,
                },
                to: target,
                since: now,
            };
        }
        if painted != total {
            window.request_animation_frame();
        }
        (frames, painted.min(available))
    }
}
