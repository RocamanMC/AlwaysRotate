use crate::win32::{is_iconic, is_window_visible, show_window_no_activate, to_hwnd};
use std::ffi::c_void;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ, SRCCOPY,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

const PW_RENDERFULLCONTENT_FLAG: u32 = 2;

pub struct CapturedFrame {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub target_width: i32,
    pub target_height: i32,
}

pub fn capture_window(handle: isize, rotation_angle: i32) -> Option<CapturedFrame> {
    if handle == 0 || !is_window_visible(handle) {
        return None;
    }

    if is_iconic(handle) {
        show_window_no_activate(handle);
    }

    let hwnd = to_hwnd(handle);
    let mut rect = RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
    }

    let width = (rect.right - rect.left).max(1);
    let height = (rect.bottom - rect.top).max(1);

    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }

        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            ReleaseDC(None, hdc_screen);
            return None;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let Ok(h_bmp) = CreateDIBSection(hdc_mem, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
        else {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            return None;
        };

        if h_bmp.is_invalid() || bits_ptr.is_null() {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            return None;
        }

        let old_obj: HGDIOBJ = SelectObject(hdc_mem, h_bmp);

        let mut success =
            PrintWindow(hwnd, hdc_mem, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT_FLAG)).as_bool();
        if !success {
            success = PrintWindow(hwnd, hdc_mem, PRINT_WINDOW_FLAGS(0)).as_bool();
        }
        if !success && is_window_visible(handle) && !is_iconic(handle) {
            success = BitBlt(
                hdc_mem,
                0,
                0,
                width,
                height,
                hdc_screen,
                rect.left,
                rect.top,
                SRCCOPY,
            )
            .is_ok();
        }
        if !success {
            let hdc_wnd = GetDC(hwnd);
            if !hdc_wnd.is_invalid() {
                success = BitBlt(hdc_mem, 0, 0, width, height, hdc_wnd, 0, 0, SRCCOPY).is_ok();
                ReleaseDC(hwnd, hdc_wnd);
            }
        }

        let result = if success {
            let src_len = (width as usize) * (height as usize) * 4;
            let bgra = std::slice::from_raw_parts(bits_ptr as *const u8, src_len);
            let (rgba, out_w, out_h) =
                bgra_to_rotated_rgba(bgra, width as usize, height as usize, rotation_angle);
            Some(CapturedFrame {
                rgba,
                width: out_w as u32,
                height: out_h as u32,
                target_width: width,
                target_height: height,
            })
        } else {
            None
        };

        SelectObject(hdc_mem, old_obj);
        let _ = DeleteObject(h_bmp);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        result
    }
}

#[inline]
fn write_bgra(bgra: &[u8], src_idx: usize, dst: &mut [u8], dst_idx: usize) {
    let s = src_idx * 4;
    let d = dst_idx * 4;
    // egui::ColorImage espera RGBA
    dst[d] = bgra[s + 2];
    dst[d + 1] = bgra[s + 1];
    dst[d + 2] = bgra[s];
    dst[d + 3] = 255;
}

fn bgra_to_rotated_rgba(bgra: &[u8], w: usize, h: usize, angle: i32) -> (Vec<u8>, usize, usize) {
    let norm = ((angle % 360) + 360) % 360;
    let mut out = vec![0u8; w * h * 4];
    match norm {
        90 => {
            for dy in 0..w {
                for dx in 0..h {
                    let sx = dy;
                    let sy = h - 1 - dx;
                    write_bgra(bgra, sy * w + sx, &mut out, dy * h + dx);
                }
            }
            (out, h, w)
        }
        180 => {
            for dy in 0..h {
                let sy = h - 1 - dy;
                for dx in 0..w {
                    let sx = w - 1 - dx;
                    write_bgra(bgra, sy * w + sx, &mut out, dy * w + dx);
                }
            }
            (out, w, h)
        }
        270 => {
            for dy in 0..w {
                let sx = w - 1 - dy;
                for dx in 0..h {
                    let sy = dx;
                    write_bgra(bgra, sy * w + sx, &mut out, dy * h + dx);
                }
            }
            (out, h, w)
        }
        _ => {
            for (i, chunk) in bgra.chunks_exact(4).enumerate() {
                let d = i * 4;
                out[d] = chunk[2];
                out[d + 1] = chunk[1];
                out[d + 2] = chunk[0];
                out[d + 3] = 255;
            }
            (out, w, h)
        }
    }
}
