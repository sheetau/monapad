//! Reconcile an externally changed document without writing it or editing its undo history.
use encoding_rs::Encoding;
use gpui::{App, AppContext, Context, Entity, EntityId, Global, Task};
use language::{Buffer, BufferEvent, DiskState, LineEnding};
use project::buffer_store::{BufferStore, BufferStoreEvent};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc, time::Duration};

#[derive(PartialEq)]
enum WarningState {
    Checking,
    Visible,
}

enum DiskComparison {
    Working,
    Saved,
    Different,
    Superseded,
}

#[derive(Default)]
struct DiskWarnings(HashMap<EntityId, WarningState>);
impl Global for DiskWarnings {}

pub fn visible_conflict(buffer: &Entity<Buffer>, cx: &App) -> bool {
    buffer.read(cx).has_conflict()
        && cx.global::<DiskWarnings>().0.get(&buffer.entity_id()) != Some(&WarningState::Checking)
}

fn clear_warning(id: EntityId, cx: &mut App) {
    if cx.global::<DiskWarnings>().0.contains_key(&id) {
        cx.global_mut::<DiskWarnings>().0.remove(&id);
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Format {
    encoding: &'static Encoding,
    bom: bool,
    eol: LineEnding,
}

impl Format {
    fn of(buffer: &Buffer) -> Self {
        Self {
            encoding: buffer.encoding(),
            bom: buffer.has_bom(),
            eol: buffer.line_ending(),
        }
    }

    fn can_fit(self, len: usize, rows: u32, disk_size: u64) -> bool {
        if self.encoding != encoding_rs::UTF_8 {
            return true;
        }
        let bom_len = if self.bom { 3 } else { 0 };
        let cr_count = if self.eol == LineEnding::Windows {
            u64::from(rows)
        } else {
            0
        };
        len as u64 + bom_len + cr_count == disk_size
    }

    fn matches<'a>(&self, bytes: &[u8], chunks: impl Iterator<Item = &'a str>) -> bool {
        let prefix = Encoding::for_bom(bytes);
        if prefix.is_some() != self.bom || prefix.is_some_and(|(enc, _)| enc != self.encoding) {
            return false;
        }
        let payload = &bytes[prefix.map_or(0, |(_, len)| len)..];
        let Some(decoded) = self
            .encoding
            .decode_without_bom_handling_and_without_replacement(payload)
        else {
            return false;
        };
        let mut remaining = decoded.as_ref();
        for chunk in chunks {
            for line in chunk.split_inclusive('\n') {
                let prefix = line.strip_suffix('\n').unwrap_or(line);
                let Some(rest) = remaining.strip_prefix(prefix) else {
                    return false;
                };
                remaining = rest;
                if line.ends_with('\n') {
                    let Some(rest) = remaining.strip_prefix(self.eol.as_str()) else {
                        return false;
                    };
                    remaining = rest;
                }
            }
        }
        remaining.is_empty()
    }
}

pub fn initialize(cx: &mut App) {
    cx.set_global(DiskWarnings::default());
    cx.observe_new(|_: &mut BufferStore, _, cx| {
        cx.subscribe_self(|_, event, cx| {
            if let BufferStoreEvent::BufferAdded(buffer) = event {
                buffer.update(cx, observe_disk);
            }
        })
        .detach();
    })
    .detach();
}

fn observe_disk(buffer: &mut Buffer, cx: &mut Context<Buffer>) {
    let id = cx.entity_id();
    cx.on_release(move |_, cx| clear_warning(id, cx)).detach();
    let baseline = Rc::new(RefCell::new((
        buffer.saved_version().clone(),
        buffer.saved_mtime(),
        Format::of(buffer),
    )));
    let mut tracking = false;
    let mut pending: Option<Task<()>> = None;
    cx.subscribe_self(move |buffer, event, cx| {
        match event {
            BufferEvent::Saved | BufferEvent::Reloaded if !buffer.is_dirty() => {
                clear_warning(id, cx);
                pending.take();
                tracking = false;
                *baseline.borrow_mut() = (
                    buffer.saved_version().clone(),
                    buffer.saved_mtime(),
                    Format::of(buffer),
                );
                return;
            }
            BufferEvent::DirtyChanged if !buffer.is_dirty() => {
                clear_warning(id, cx);
                tracking = false;
                pending.take();
                return;
            }
            BufferEvent::Edited { .. }
            | BufferEvent::FileHandleChanged
            | BufferEvent::Reloaded
            | BufferEvent::Operation {
                operation: language::Operation::UpdateLineEnding { .. },
                ..
            } => {}
            _ => return,
        }
        pending.take();
        if !buffer.has_conflict() {
            clear_warning(id, cx);
        }
        if !buffer.is_dirty() {
            tracking = false;
            return;
        }
        let Some(file) = buffer.file().cloned() else {
            clear_warning(id, cx);
            return;
        };
        let DiskState::Present { mtime, size } = file.disk_state() else {
            clear_warning(id, cx);
            return;
        };
        let Some(local) = file.as_local() else {
            clear_warning(id, cx);
            return;
        };
        tracking |= matches!(event, BufferEvent::Reloaded)
            || buffer.has_conflict()
            || Some(mtime) != buffer.saved_mtime();
        if !tracking {
            return;
        }
        // Prompting on save still uses the buffer's immediate conflict flag. Only the
        // first visual warning waits for evidence; an existing warning stays visible.
        let first_check = buffer.has_conflict()
            && *cx
                .global_mut::<DiskWarnings>()
                .0
                .entry(id)
                .or_insert(WarningState::Checking)
                == WarningState::Checking;
        let path = local.abs_path(cx);
        let snapshot = buffer.text_snapshot();
        let version = buffer.version();
        let saved = buffer.saved_version().clone();
        let saved_mtime = buffer.saved_mtime();
        let format = Format::of(buffer);
        // A recovered baseline can predate this process. Its encoding and BOM
        // are only known when we observed that revision being loaded or saved.
        let check_baseline = *baseline.borrow() == (saved.clone(), saved_mtime, format)
            && (saved_mtime != Some(mtime) || buffer.has_conflict());
        let baseline = baseline.clone();
        let fs = <dyn fs::Fs>::global(cx);
        pending = Some(cx.spawn(async move |buffer, cx| {
            if !first_check {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
            }
            let saved_for_check = saved.clone();
            let result = cx
                .background_spawn(async move {
                    // Most edits change the byte length. Avoid opening a large
                    // UTF-8 file if neither revision could match it.
                    let before = fs.metadata(&path).await.ok()??;
                    if before.mtime != mtime || before.len != size {
                        return Some(DiskComparison::Superseded);
                    }
                    if before.is_dir || before.is_fifo {
                        return None;
                    }
                    let working = snapshot.as_rope();
                    let base = check_baseline.then(|| snapshot.rope_for_version(&saved_for_check));
                    let check_working =
                        format.can_fit(working.len(), working.max_point().row, size);
                    let base =
                        base.filter(|base| format.can_fit(base.len(), base.max_point().row, size));
                    if !check_working && base.is_none() {
                        return Some(DiskComparison::Different);
                    }
                    let bytes = fs.load_bytes(&path).await.ok()?;
                    let comparison = if check_working && format.matches(&bytes, working.chunks()) {
                        DiskComparison::Working
                    } else if base.is_some_and(|base| format.matches(&bytes, base.chunks())) {
                        DiskComparison::Saved
                    } else {
                        DiskComparison::Different
                    };
                    let after = fs.metadata(&path).await.ok()??;
                    if before.inode != after.inode
                        || after.mtime != mtime
                        || after.len != size
                        || bytes.len() as u64 != size
                    {
                        return Some(DiskComparison::Superseded);
                    }
                    Some(comparison)
                })
                .await;
            let _ = buffer.update(cx, |buffer, cx| {
                if buffer.version() != version
                    || buffer.saved_version() != &saved
                    || buffer.saved_mtime() != saved_mtime
                    || Format::of(buffer) != format
                    || !buffer
                        .file()
                        .is_some_and(|current| Arc::ptr_eq(current, &file))
                    || !buffer.is_dirty()
                {
                    return;
                }
                let confirmed = match result {
                    Some(DiskComparison::Working) => version,
                    Some(DiskComparison::Saved) => saved,
                    // The watcher will supply the replacement revision's own file handle.
                    Some(DiskComparison::Superseded) => return,
                    Some(DiskComparison::Different) | None => {
                        if first_check {
                            cx.global_mut::<DiskWarnings>()
                                .0
                                .insert(id, WarningState::Visible);
                            cx.notify();
                        }
                        return;
                    }
                };
                clear_warning(id, cx);
                *baseline.borrow_mut() = (confirmed.clone(), Some(mtime), format);
                buffer.acknowledge_disk_revision(confirmed, mtime, cx);
            });
        }));
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_preserves_file_representation_across_rope_chunks() {
        let windows = Format {
            encoding: encoding_rs::UTF_8,
            bom: true,
            eol: LineEnding::Windows,
        };
        let chunks = || ["ab", "\n", "\nc", "d"].into_iter();
        assert!(windows.matches(b"\xef\xbb\xbfab\r\n\r\ncd", chunks()));
        for bytes in [
            b"ab\r\n\r\ncd".as_slice(),
            b"\xef\xbb\xbfab\r\n\ncd",
            b"\xef\xbb\xbfab\r\n\r\ncd\r\n",
            b"\xef\xbb\xbfab\r\n\r\nc\xff",
        ] {
            assert!(!windows.matches(bytes, chunks()));
        }

        let japanese = Format {
            encoding: encoding_rs::SHIFT_JIS,
            bom: false,
            eol: LineEnding::Unix,
        };
        assert!(japanese.matches(&[0x82, 0xa0, b'\n'], ["あ", "\n"].into_iter()));
        assert!(!japanese.matches(&[0x82], ["�"].into_iter()));
        let utf16 = Format {
            encoding: encoding_rs::UTF_16LE,
            bom: true,
            eol: LineEnding::Unix,
        };
        assert!(utf16.matches(&[0xff, 0xfe, 0x42, 0x30], ["あ"].into_iter()));
        assert!(!utf16.matches(&[0xfe, 0xff, 0x30, 0x42], ["あ"].into_iter()));
    }
}
