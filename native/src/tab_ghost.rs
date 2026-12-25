//! A single non-activating Win32 popup follows a tab outside its source strip.
//! It belongs to the GPUI gesture and never becomes a workspace or a saved window.
use gpui::{Bounds, Pixels, Point, Window};
use std::{mem, ptr, sync::OnceLock};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
        Graphics::Gdi::*,
        Storage::Xps::PrintWindow,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    w,
};

/// Keep the original tab pixels for the entire gesture, including trips between windows.
struct TabImage {
    surface: Surface,
    size: SIZE,
    offset: POINT,
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    data: *mut u8,
}

impl Surface {
    fn new(size: SIZE) -> Option<Self> {
        if size.cx <= 0 || size.cy <= 0 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = mem::zeroed();
            info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = size.cx;
            info.bmiHeader.biHeight = -size.cy;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut data = ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, ptr::null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                data: data.cast(),
            })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

impl TabImage {
    fn capture(
        owner: HWND,
        bounds: Bounds<Pixels>,
        anchor: Point<Pixels>,
        window: &Window,
    ) -> Option<Self> {
        // Match GPUI's painted edges, including half-pixel ties at fractional DPI.
        // Snap the far edge independently so the popup excludes the adjacent gap.
        let scale = window.scale_factor();
        let device = |v: Pixels| (f32::from(window.pixel_snap(v)) * scale).round() as i32;
        let left = device(bounds.left());
        let top = device(bounds.top());
        let size = SIZE {
            cx: device(bounds.right()) - left,
            cy: device(bounds.bottom()) - top,
        };
        // PrintWindow paints from the client origin even when the DC has a viewport
        // offset. Only allocate the part of the client reaching the tab's far edge.
        let client = Surface::new(SIZE {
            cx: left + size.cx,
            cy: top + size.cy,
        })?;
        let surface = Surface::new(size)?;
        unsafe {
            // PW_CLIENTONLY | PW_RENDERFULLCONTENT includes the GPU-rendered frame.
            if PrintWindow(owner, client.dc, 3) == 0
                || BitBlt(
                    surface.dc, 0, 0, size.cx, size.cy, client.dc, left, top, SRCCOPY,
                ) == 0
            {
                return None;
            }
            GdiFlush();
            let bytes = std::slice::from_raw_parts_mut(
                surface.data,
                size.cx as usize * size.cy as usize * 4,
            );
            mask_tab(
                bytes,
                size.cx as usize,
                size.cy as usize,
                crate::design::RADIUS * scale,
            );
        }
        Some(Self {
            surface,
            size,
            offset: POINT {
                x: device(bounds.left() + anchor.x) - left,
                y: device(bounds.top() + anchor.y) - top,
            },
        })
    }
}

// UpdateLayeredWindow expects premultiplied BGRA. Clip the captured strip
// background from the rounded corners and apply the drag opacity only once.
fn mask_tab(bytes: &mut [u8], width: usize, height: usize, radius: f32) {
    let radius = radius.min(width.min(height) as f32 / 2.);
    for (y, row) in bytes.chunks_exact_mut(width * 4).enumerate() {
        let dy = (radius - y.min(height - 1 - y) as f32 - 0.5).max(0.);
        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
            let dx = (radius - x.min(width - 1 - x) as f32 - 0.5).max(0.);
            let coverage = (radius + 0.5 - dx.hypot(dy)).clamp(0., 1.);
            // Chromium hands custom drag images to the Windows shell, which scales
            // opaque pixels to 191/255 before compositing its drag window.
            let alpha = (191. * coverage).round() as u16;
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
            pixel[3] = alpha as u8;
        }
    }
}

pub struct TabGhost {
    handle: HWND,
    offset: POINT,
}

impl TabGhost {
    pub fn new(
        owner: HWND,
        bounds: Bounds<Pixels>,
        anchor: Point<Pixels>,
        window: &Window,
    ) -> Option<Self> {
        let tab = TabImage::capture(owner, bounds, anchor, window)?;
        static REGISTERED: OnceLock<bool> = OnceLock::new();
        // This class and all HWNDs using it live on the GPUI thread.
        let instance = unsafe { GetModuleHandleW(ptr::null()) };
        if !REGISTERED.get_or_init(|| unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(paint_window),
                hInstance: instance,
                lpszClassName: w!("Monapad.TabDragFeedback"),
                ..mem::zeroed()
            };
            RegisterClassW(&class) != 0
        }) {
            return None;
        }
        let handle = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED
                    | WS_EX_TOPMOST,
                w!("Monapad.TabDragFeedback"),
                ptr::null(),
                WS_POPUP | WS_DISABLED,
                0,
                0,
                1,
                1,
                owner,
                ptr::null_mut(),
                instance,
                ptr::null(),
            )
        };
        if handle.is_null() {
            return None;
        }
        let ghost = Self {
            handle,
            offset: tab.offset,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let origin = POINT { x: 0, y: 0 };
        // The layered window retains the bitmap. Moving it needs no recapture or upload.
        let painted = unsafe {
            UpdateLayeredWindow(
                handle,
                ptr::null_mut(),
                ptr::null(),
                &tab.size,
                tab.surface.dc,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        (painted != 0).then_some(ghost)
    }

    pub fn show(&self, cursor: POINT) {
        unsafe {
            SetWindowPos(
                self.handle,
                HWND_TOPMOST,
                cursor.x - self.offset.x,
                cursor.y - self.offset.y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn hide(&self) {
        unsafe {
            ShowWindow(self.handle, SW_HIDE);
        }
    }
}

impl Drop for TabGhost {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.handle);
        }
    }
}

unsafe extern "system" fn paint_window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_NCHITTEST {
        HTTRANSPARENT as isize
    } else {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_mask_matches_windows_drag_opacity_and_clips_the_corners() {
        let mut pixels = [200; 24 * 24 * 4];
        mask_tab(&mut pixels, 24, 24, 5.);
        let pixel = |x: usize, y: usize| &pixels[(24 * y + x) * 4..(24 * y + x + 1) * 4];
        for (x, y) in [(0, 0), (23, 0), (0, 23), (23, 23)] {
            assert_eq!(pixel(x, y), &[0, 0, 0, 0]);
        }
        assert_eq!(pixel(12, 12), &[150, 150, 150, 191]);
        assert!((1..191).contains(&pixel(1, 1)[3]));
    }
}
