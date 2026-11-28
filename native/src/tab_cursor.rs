//! Native cursor feedback for the duration of a tab drag outside its strip.
use std::ptr;
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                GetCursor, HCURSOR, IDC_ARROW, IDC_NO, LoadCursorW, SetCursor, WM_NCDESTROY,
                WM_SETCURSOR,
            },
        },
    },
    w,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DropCursor {
    Move,
    NewWindow,
    Forbidden,
}

impl DropCursor {
    fn load(self) -> HCURSOR {
        unsafe {
            let resource: u16 = match self {
                Self::Move => 2,
                Self::NewWindow => 3,
                Self::Forbidden => return LoadCursorW(ptr::null_mut(), IDC_NO),
            };
            // The system OLE library supplies the arrow with a dotted rectangle.
            // Its resource IDs are private, so keep the arrow fallback.
            let ole = GetModuleHandleW(w!("ole32.dll"));
            if !ole.is_null() {
                let cursor = LoadCursorW(ole, resource as usize as *const u16);
                if !cursor.is_null() {
                    return cursor;
                }
            }
            LoadCursorW(ptr::null_mut(), IDC_ARROW)
        }
    }
}

pub struct TabDragCursor {
    style: DropCursor,
    windows: [HWND; 2],
    handle: HCURSOR,
    previous: HCURSOR,
}

impl TabDragCursor {
    /// Only the source and a verified Monapad destination share this override.
    pub fn show(
        slot: &mut Option<Self>,
        source: HWND,
        destination: Option<HWND>,
        style: DropCursor,
    ) {
        let windows = [source, destination.unwrap_or(ptr::null_mut())];
        if let Some(active) = slot.as_ref()
            && active.style == style
            && active.windows == windows
        {
            unsafe {
                if GetCursor() != active.handle {
                    SetCursor(active.handle);
                }
            }
            return;
        }
        *slot = None;
        let handle = style.load();
        if handle.is_null() {
            return;
        }
        unsafe {
            for hwnd in windows.into_iter().filter(|hwnd| !hwnd.is_null()) {
                SetWindowSubclass(hwnd, Some(drag_cursor_proc), 1, handle as usize);
            }
            // During mouse capture Windows need not send WM_SETCURSOR at a boundary.
            let previous = SetCursor(handle);
            *slot = Some(Self {
                style,
                windows,
                handle,
                previous,
            });
        }
    }
}

impl Drop for TabDragCursor {
    fn drop(&mut self) {
        unsafe {
            for hwnd in self.windows.into_iter().filter(|hwnd| !hwnd.is_null()) {
                RemoveWindowSubclass(hwnd, Some(drag_cursor_proc), 1);
            }
            if GetCursor() == self.handle {
                SetCursor(self.previous);
            }
        }
    }
}

unsafe extern "system" fn drag_cursor_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    cursor: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_SETCURSOR {
            SetCursor(cursor as HCURSOR);
            return 1;
        }
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(drag_cursor_proc), id);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}
