use crossbeam_channel::Sender;
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, BOOL, COLORREF, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW,
    MonitorFromWindow, ReleaseDC, ScreenToClient, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    mouse_event, GetAsyncKeyState, GetDoubleClickTime, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, VK_CONTROL, VK_LBUTTON,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_SHIFT,
};
use windows::Win32::UI::Shell::{SHGetFileInfoW, ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DestroyIcon, EnumWindows, FindWindowExW, GetClassLongPtrW, GetClassNameW,
    GetClientRect, GetCursorPos, GetForegroundWindow, GetIconInfo, GetMessageW, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, IsZoomed, PostMessageW, SendMessageTimeoutW, SetCursorPos,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos,
    SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, WindowFromPoint, GCLP_HICON, GCLP_HICONSM,
    GWL_EXSTYLE, HICON, HWND_NOTOPMOST, HWND_TOPMOST, ICONINFO, KBDLLHOOKSTRUCT, LWA_ALPHA, MSG,
    SMTO_ABORTIFHUNG, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SW_SHOWNOACTIVATE, WH_KEYBOARD_LL, WM_GETICON, WM_KEYDOWN, WM_MOUSEMOVE, WM_SYSKEYDOWN,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

#[derive(Debug, Clone)]
pub struct WindowItem {
    pub handle: isize,
    pub title: String,
    pub process_name: String,
    pub icon_rgba: Option<(u32, u32, Vec<u8>)>,
}

impl WindowItem {
    pub fn display_title(&self) -> String {
        if self.title.trim().is_empty() {
            format!("[{}]", self.process_name)
        } else {
            self.title.clone()
        }
    }

    pub fn display_badge(&self) -> String {
        self.process_name.to_uppercase()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GlobalKeyEvent {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk_code: u32,
}

pub static IS_SIMULATING_INPUT: AtomicBool = AtomicBool::new(false);
static INPUT_MUTEX: Mutex<()> = Mutex::new(());
static KEY_SENDER: OnceLock<Sender<GlobalKeyEvent>> = OnceLock::new();

pub fn get_double_click_time_ms() -> u32 {
    unsafe { GetDoubleClickTime().clamp(200, 1000) }
}

#[inline]
pub fn to_hwnd(handle: isize) -> HWND {
    HWND(handle as *mut c_void)
}

#[inline]
pub fn from_hwnd(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

pub fn is_window_valid(handle: isize) -> bool {
    if handle == 0 {
        return false;
    }
    unsafe { IsWindow(to_hwnd(handle)).as_bool() }
}

pub fn is_window_visible(handle: isize) -> bool {
    if handle == 0 {
        return false;
    }
    unsafe { IsWindowVisible(to_hwnd(handle)).as_bool() }
}

pub fn is_iconic(handle: isize) -> bool {
    if handle == 0 {
        return false;
    }
    unsafe { IsIconic(to_hwnd(handle)).as_bool() }
}

pub fn is_window_maximized(handle: isize) -> bool {
    if handle == 0 {
        return false;
    }
    unsafe { IsZoomed(to_hwnd(handle)).as_bool() }
}

pub fn show_window_no_activate(handle: isize) {
    if handle != 0 {
        unsafe {
            let _ = ShowWindow(to_hwnd(handle), SW_SHOWNOACTIVATE);
        }
    }
}

pub fn restore_window(handle: isize) {
    if handle != 0 {
        unsafe {
            let _ = ShowWindow(to_hwnd(handle), SW_RESTORE);
        }
    }
}

pub fn minimize_window(handle: isize) {
    if handle != 0 {
        unsafe {
            let _ = ShowWindow(to_hwnd(handle), SW_MINIMIZE);
        }
    }
}

pub fn toggle_maximize_window(handle: isize) {
    if handle == 0 {
        return;
    }
    unsafe {
        let hwnd = to_hwnd(handle);
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
    }
}

pub fn get_window_rect(handle: isize) -> Option<(i32, i32, i32, i32)> {
    if handle == 0 {
        return None;
    }
    unsafe {
        let mut rc = RECT::default();
        if GetWindowRect(to_hwnd(handle), &mut rc).is_ok() {
            Some((rc.left, rc.top, rc.right, rc.bottom))
        } else {
            None
        }
    }
}

pub fn get_monitor_rect_for_window(handle: isize) -> Option<(i32, i32, i32, i32)> {
    if handle == 0 {
        return None;
    }
    unsafe {
        let hmon = MonitorFromWindow(to_hwnd(handle), MONITOR_DEFAULTTONEAREST);
        if hmon.0.is_null() {
            return None;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let r = mi.rcMonitor;
            Some((r.left, r.top, r.right, r.bottom))
        } else {
            None
        }
    }
}

pub fn get_foreground_window() -> isize {
    unsafe { from_hwnd(GetForegroundWindow()) }
}

pub fn get_window_title(handle: isize) -> String {
    if handle == 0 {
        return String::new();
    }
    unsafe {
        let hwnd = to_hwnd(handle);
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
            .trim()
            .to_string()
    }
}

fn get_process_exe_path(pid: u32) -> Option<String> {
    unsafe {
        let h_proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h_proc,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(h_proc);
        if ok && size > 0 {
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    }
}

fn process_name_from_path(exe_path: Option<&str>) -> String {
    exe_path
        .and_then(|p| Path::new(p).file_stem().and_then(|s| s.to_str()))
        .map(|s| s.to_string())
        .unwrap_or_else(|| "App".to_string())
}

fn get_class_name(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 256];
        let len = GetClassNameW(hwnd, &mut buf);
        if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }
}

fn hicon_to_rgba(hicon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    if hicon.0.is_null() {
        return None;
    }
    unsafe {
        let mut info = ICONINFO::default();
        if GetIconInfo(hicon, &mut info).is_err() {
            return None;
        }

        let result = (|| -> Option<(u32, u32, Vec<u8>)> {
            let hbm_color = info.hbmColor;
            let hbm_mask = info.hbmMask;
            if hbm_color.0.is_null() {
                return None;
            }

            let mut bm = BITMAP::default();
            if GetObjectW(
                hbm_color,
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut BITMAP as *mut c_void),
            ) == 0
            {
                return None;
            }

            let w = bm.bmWidth;
            let h = bm.bmHeight.abs();
            if w <= 0 || h <= 0 || w > 256 || h > 256 {
                return None;
            }

            let hdc_screen = GetDC(None);
            if hdc_screen.is_invalid() {
                return None;
            }
            let hdc_mem = CreateCompatibleDC(hdc_screen);
            if hdc_mem.is_invalid() {
                ReleaseDC(None, hdc_screen);
                return None;
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let len = (w as usize) * (h as usize) * 4;
            let mut color_buf = vec![0u8; len];
            let got = GetDIBits(
                hdc_mem,
                hbm_color,
                0,
                h as u32,
                Some(color_buf.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );

            let mut has_alpha = false;
            if got > 0 {
                for px in color_buf.chunks_exact(4) {
                    if px[3] != 0 {
                        has_alpha = true;
                        break;
                    }
                }
            }

            let mut mask_buf = vec![0u8; len];
            if got > 0 && !has_alpha && !hbm_mask.0.is_null() {
                let mut mask_bmi = bmi;
                let _ = GetDIBits(
                    hdc_mem,
                    hbm_mask,
                    0,
                    h as u32,
                    Some(mask_buf.as_mut_ptr() as *mut c_void),
                    &mut mask_bmi,
                    DIB_RGB_COLORS,
                );
            }

            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);

            if got == 0 {
                return None;
            }

            let mut rgba = vec![0u8; len];
            for (i, src) in color_buf.chunks_exact(4).enumerate() {
                let d = i * 4;
                rgba[d] = src[2];
                rgba[d + 1] = src[1];
                rgba[d + 2] = src[0];
                rgba[d + 3] = if has_alpha {
                    src[3]
                } else {
                    // En mask 32bpp, negro (0) = opaco, blanco (>0) = transparente
                    if mask_buf[d] == 0 {
                        255
                    } else {
                        0
                    }
                };
            }
            Some((w as u32, h as u32, rgba))
        })();

        if !info.hbmColor.0.is_null() {
            let _ = DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.0.is_null() {
            let _ = DeleteObject(info.hbmMask);
        }
        result
    }
}

fn extract_window_icon(hwnd: HWND, exe_path: Option<&str>) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        // 1. WM_GETICON con timeout corto para nunca colgar la UI
        for kind in [2usize /* ICON_SMALL2 */, 0usize /* ICON_SMALL */, 1usize /* ICON_BIG */] {
            let mut result: usize = 0;
            let sent = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(kind),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                40,
                Some(&mut result),
            );
            if sent.0 != 0 && result != 0 {
                if let Some(icon) = hicon_to_rgba(HICON(result as *mut c_void)) {
                    return Some(icon);
                }
            }
        }

        // 2. Class icon
        for idx in [GCLP_HICONSM, GCLP_HICON] {
            let h = GetClassLongPtrW(hwnd, idx);
            if h != 0 {
                if let Some(icon) = hicon_to_rgba(HICON(h as *mut c_void)) {
                    return Some(icon);
                }
            }
        }

        // 3. Icono asociado al ejecutable vía SHGetFileInfoW
        if let Some(path) = exe_path {
            if Path::new(path).exists() {
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                let mut shfi = SHFILEINFOW::default();
                let ret = SHGetFileInfoW(
                    PCWSTR(wide.as_ptr()),
                    windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
                    Some(&mut shfi),
                    std::mem::size_of::<SHFILEINFOW>() as u32,
                    SHGFI_ICON | SHGFI_SMALLICON,
                );
                if ret != 0 && !shfi.hIcon.0.is_null() {
                    let icon = hicon_to_rgba(shfi.hIcon);
                    let _ = DestroyIcon(shfi.hIcon);
                    if icon.is_some() {
                        return icon;
                    }
                }
            }
        }
    }
    None
}

pub fn enforce_topmost(handle: isize, enable: bool) {
    if handle == 0 {
        return;
    }
    unsafe {
        let flag = if enable { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(
            to_hwnd(handle),
            flag,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

pub fn set_window_ghost(handle: isize, ghost: bool) {
    if handle == 0 {
        return;
    }
    unsafe {
        let hwnd = to_hwnd(handle);
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        if ghost {
            SetWindowLongW(
                hwnd,
                GWL_EXSTYLE,
                ex_style | (WS_EX_LAYERED.0 as i32) | (WS_EX_TRANSPARENT.0 as i32),
            );
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
        } else {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(
                hwnd,
                GWL_EXSTYLE,
                ex_style & !((WS_EX_LAYERED.0 as i32) | (WS_EX_TRANSPARENT.0 as i32)),
            );
        }
    }
}

pub fn set_window_pos_size(handle: isize, x: i32, y: i32, w: i32, h: i32) {
    if handle == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            to_hwnd(handle),
            HWND::default(),
            x,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn set_window_size_only(handle: isize, w: i32, h: i32) {
    if handle == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            to_hwnd(handle),
            HWND::default(),
            0,
            0,
            w,
            h,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

pub fn set_window_fullscreen_bounds(
    handle: isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    topmost: bool,
) {
    if handle == 0 {
        return;
    }
    unsafe {
        let flag = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(
            to_hwnd(handle),
            flag,
            x,
            y,
            w,
            h,
            SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );
    }
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

pub fn is_left_mouse_down() -> bool {
    is_key_down(VK_LBUTTON.0 as i32)
}

pub fn is_cursor_over_window(handle: isize, screen_x: i32, screen_y: i32) -> bool {
    if handle == 0 {
        return false;
    }
    unsafe {
        WindowFromPoint(POINT {
            x: screen_x,
            y: screen_y,
        }) == to_hwnd(handle)
    }
}

/// Restaura el estado de hover en winit/egui-winit tras mover la ventana fuera de pantalla
/// durante un clic simulado. winit no limpia `mouse.last_position` en WM_MOUSELEAVE y
/// egui-winit descarta clics mientras `pointer_pos_in_points` sea `None`, por lo que un
/// pulso de 1 px (sin mover el cursor físico) reactiva `IN_WINDOW` y el siguiente clic.
pub fn restore_cursor_hover(handle: isize, screen_x: i32, screen_y: i32) {
    if handle == 0 {
        return;
    }
    unsafe {
        let hwnd = to_hwnd(handle);
        if !IsWindow(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return;
        }
        let mut pt = POINT {
            x: screen_x,
            y: screen_y,
        };
        if !ScreenToClient(hwnd, &mut pt).as_bool() {
            return;
        }
        let mut rc = RECT::default();
        if GetClientRect(hwnd, &mut rc).is_err() {
            return;
        }
        if pt.x < rc.left || pt.x >= rc.right || pt.y < rc.top || pt.y >= rc.bottom {
            return;
        }
        let make_lparam = |x: i32, y: i32| -> LPARAM {
            LPARAM((((y & 0xFFFF) as u32) << 16 | ((x & 0xFFFF) as u32)) as isize)
        };
        let nudge_x = if pt.x + 1 < rc.right {
            pt.x + 1
        } else if pt.x > rc.left {
            pt.x - 1
        } else {
            pt.x
        };
        let _ = PostMessageW(hwnd, WM_MOUSEMOVE, WPARAM(0), make_lparam(nudge_x, pt.y));
        let _ = PostMessageW(hwnd, WM_MOUSEMOVE, WPARAM(0), make_lparam(pt.x, pt.y));
    }
}

pub fn move_window_to(handle: isize, x: i32, y: i32) {
    if handle == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            to_hwnd(handle),
            HWND::default(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

struct EnumState {
    exclude_hwnd: isize,
    items: Vec<WindowItem>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut EnumState);
    let handle = from_hwnd(hwnd);

    if handle == state.exclude_hwnd {
        return BOOL(1);
    }
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }

    let mut cloaked: i32 = 0;
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut i32 as *mut c_void,
        std::mem::size_of::<i32>() as u32,
    );
    if cloaked != 0 {
        return BOOL(1);
    }

    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_err() {
        return BOOL(1);
    }
    let width = rc.right - rc.left;
    let height = rc.bottom - rc.top;
    if !IsIconic(hwnd).as_bool() && (width <= 30 || height <= 30) {
        return BOOL(1);
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let mut exe_path = get_process_exe_path(pid);
    let mut proc_name = process_name_from_path(exe_path.as_deref());

    if proc_name.eq_ignore_ascii_case("ApplicationFrameHost") {
        let child_core = FindWindowExW(
            hwnd,
            HWND::default(),
            w!("Windows.UI.Core.CoreWindow"),
            PCWSTR::null(),
        );
        if let Ok(child) = child_core {
            if !child.0.is_null() {
                let mut child_pid: u32 = 0;
                GetWindowThreadProcessId(child, Some(&mut child_pid));
                if child_pid != 0 {
                    exe_path = get_process_exe_path(child_pid);
                    proc_name = process_name_from_path(exe_path.as_deref());
                }
            }
        }
    }

    let is_whatsapp = proc_name.to_lowercase().contains("whatsapp");
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
    let is_tool_window = (ex_style & (WS_EX_TOOLWINDOW.0 as i32)) != 0;

    if is_tool_window && (!is_whatsapp || width < 100 || height < 100) {
        return BOOL(1);
    }

    let mut title = get_window_title(handle);
    if title.is_empty() {
        if is_whatsapp && width >= 120 && height >= 120 {
            let class_name = get_class_name(hwnd).to_lowercase();
            title = if class_name.contains("call") || class_name.contains("video") {
                "WhatsApp - Videollamada".to_string()
            } else {
                "WhatsApp (Llamada / Vídeo)".to_string()
            };
        } else {
            return BOOL(1);
        }
    }

    if title == "Program Manager"
        || title == "Windows Input Experience"
        || title.starts_with("AlwaysRotate")
    {
        return BOOL(1);
    }

    let title_lower = title.to_lowercase();
    if is_whatsapp || title_lower.contains("whatsapp") {
        proc_name = "WhatsApp".to_string();
        if (title_lower.contains("video call")
            || title_lower.contains("videollamada")
            || title_lower.contains("llamada")
            || title_lower.contains("call"))
            && !title_lower.starts_with("whatsapp")
        {
            title = format!("WhatsApp - {title}");
        }
    }

    let icon_rgba = extract_window_icon(hwnd, exe_path.as_deref());

    state.items.push(WindowItem {
        handle,
        title,
        process_name: proc_name,
        icon_rgba,
    });

    BOOL(1)
}

pub fn get_open_windows(exclude_hwnd: isize) -> Vec<WindowItem> {
    let mut state = EnumState {
        exclude_hwnd,
        items: Vec::new(),
    };

    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_proc),
            LPARAM(&mut state as *mut EnumState as isize),
        );
    }

    state.items.sort_by(|a, b| {
        let is_wa_call = |w: &WindowItem| {
            let t = w.title.to_lowercase();
            t.contains("whatsapp")
                && (t.contains("call") || t.contains("llamada") || t.contains("video"))
        };
        let is_wa = |w: &WindowItem| {
            w.process_name.to_lowercase().contains("whatsapp")
                || w.title.to_lowercase().contains("whatsapp")
        };

        let a_call = is_wa_call(a);
        let b_call = is_wa_call(b);
        if a_call != b_call {
            return b_call.cmp(&a_call);
        }

        let a_wa = is_wa(a);
        let b_wa = is_wa(b);
        if a_wa != b_wa {
            return b_wa.cmp(&a_wa);
        }

        a.display_title()
            .to_lowercase()
            .cmp(&b.display_title().to_lowercase())
    });

    state.items
}

pub fn find_whatsapp_main_window(exclude_hwnd: isize, my_hwnd: isize) -> Option<isize> {
    let windows = get_open_windows(my_hwnd);
    windows
        .into_iter()
        .find(|w| {
            w.handle != exclude_hwnd
                && (w.process_name.eq_ignore_ascii_case("WhatsApp")
                    || w.title.to_lowercase().contains("whatsapp"))
        })
        .map(|w| w.handle)
}

pub fn forward_mouse_click(
    my_hwnd: isize,
    target_hwnd: isize,
    screen_x: i32,
    screen_y: i32,
    is_right_click: bool,
    is_double_click: bool,
    is_ghost: bool,
    is_always_on_top: bool,
) {
    if target_hwnd == 0 {
        return;
    }

    std::thread::spawn(move || {
        // Serializar clics evita perder el segundo clic y evita leer my_rect en (-15000, -15000)
        let _guard = INPUT_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let my_rect = get_window_rect(my_hwnd);
        IS_SIMULATING_INPUT.store(true, Ordering::SeqCst);
        unsafe {
            let target = to_hwnd(target_hwnd);
            let me = to_hwnd(my_hwnd);

            let mut target_orig_ex_style = 0;
            if is_ghost {
                target_orig_ex_style = GetWindowLongW(target, GWL_EXSTYLE);
                SetWindowLongW(
                    target,
                    GWL_EXSTYLE,
                    target_orig_ex_style & !(WS_EX_TRANSPARENT.0 as i32),
                );
                let _ = SetWindowPos(
                    target,
                    HWND::default(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
                );
            }

            let mut old_cursor = POINT::default();
            let _ = GetCursorPos(&mut old_cursor);

            let already_fg = GetForegroundWindow() == target;
            let _ = SetForegroundWindow(target);
            std::thread::sleep(std::time::Duration::from_millis(if already_fg { 8 } else { 18 }));

            let is_covered = if let Some((l, t, r, b)) = my_rect {
                my_hwnd != 0 && screen_x >= l && screen_x <= r && screen_y >= t && screen_y <= b
            } else {
                false
            };

            if is_covered {
                let _ = SetWindowPos(
                    me,
                    HWND::default(),
                    -15000,
                    -15000,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let _ = SetCursorPos(screen_x, screen_y);

            let (down, up) = if is_right_click {
                (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
            } else {
                (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
            };

            mouse_event(down, 0, 0, 0, 0);
            mouse_event(up, 0, 0, 0, 0);
            if is_double_click && !is_right_click {
                std::thread::sleep(std::time::Duration::from_millis(35));
                mouse_event(down, 0, 0, 0, 0);
                mouse_event(up, 0, 0, 0, 0);
            }

            if is_covered {
                if let Some((l, t, _, _)) = my_rect {
                    let flag = if is_always_on_top {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    };
                    let _ = SetWindowPos(me, flag, l, t, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }

            let _ = SetCursorPos(old_cursor.x, old_cursor.y);
            if is_covered && is_cursor_over_window(my_hwnd, old_cursor.x, old_cursor.y) {
                restore_cursor_hover(my_hwnd, old_cursor.x, old_cursor.y);
            }

            if is_ghost {
                SetWindowLongW(
                    target,
                    GWL_EXSTYLE,
                    target_orig_ex_style | (WS_EX_TRANSPARENT.0 as i32),
                );
                let _ = SetWindowPos(
                    target,
                    HWND::default(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
                );
            }
        }
        IS_SIMULATING_INPUT.store(false, Ordering::SeqCst);
    });
}

pub fn forward_mouse_wheel(
    my_hwnd: isize,
    target_hwnd: isize,
    screen_x: i32,
    screen_y: i32,
    delta: i32,
    is_ghost: bool,
    is_always_on_top: bool,
) {
    if target_hwnd == 0 || delta == 0 {
        return;
    }

    std::thread::spawn(move || {
        let _guard = INPUT_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let my_rect = get_window_rect(my_hwnd);
        IS_SIMULATING_INPUT.store(true, Ordering::SeqCst);
        unsafe {
            let target = to_hwnd(target_hwnd);
            let me = to_hwnd(my_hwnd);

            let mut target_orig_ex_style = 0;
            if is_ghost {
                target_orig_ex_style = GetWindowLongW(target, GWL_EXSTYLE);
                SetWindowLongW(
                    target,
                    GWL_EXSTYLE,
                    target_orig_ex_style & !(WS_EX_TRANSPARENT.0 as i32),
                );
                let _ = SetWindowPos(
                    target,
                    HWND::default(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
                );
            }

            let mut old_cursor = POINT::default();
            let _ = GetCursorPos(&mut old_cursor);

            let _ = SetForegroundWindow(target);
            let _ = SetCursorPos(screen_x, screen_y);

            let is_covered = if let Some((l, t, r, b)) = my_rect {
                my_hwnd != 0 && screen_x >= l && screen_x <= r && screen_y >= t && screen_y <= b
            } else {
                false
            };

            if is_covered {
                let _ = SetWindowPos(
                    me,
                    HWND::default(),
                    -15000,
                    -15000,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }

            mouse_event(MOUSEEVENTF_WHEEL, 0, 0, delta, 0);

            if is_covered {
                if let Some((l, t, _, _)) = my_rect {
                    let flag = if is_always_on_top {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    };
                    let _ = SetWindowPos(me, flag, l, t, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }

            let _ = SetCursorPos(old_cursor.x, old_cursor.y);
            if is_covered && is_cursor_over_window(my_hwnd, old_cursor.x, old_cursor.y) {
                restore_cursor_hover(my_hwnd, old_cursor.x, old_cursor.y);
            }

            if is_ghost {
                SetWindowLongW(
                    target,
                    GWL_EXSTYLE,
                    target_orig_ex_style | (WS_EX_TRANSPARENT.0 as i32),
                );
                let _ = SetWindowPos(
                    target,
                    HWND::default(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
                );
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        IS_SIMULATING_INPUT.store(false, Ordering::SeqCst);
    });
}

fn is_key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

static KEY_CALLBACK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

unsafe extern "system" fn keyboard_hook_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code >= 0 && (w_param.0 as u32 == WM_KEYDOWN || w_param.0 as u32 == WM_SYSKEYDOWN) {
        let kb = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode;

        let is_mod = matches!(
            vk as u16,
            x if x == VK_CONTROL.0
                || x == VK_LCONTROL.0
                || x == VK_RCONTROL.0
                || x == VK_MENU.0
                || x == VK_LMENU.0
                || x == VK_RMENU.0
                || x == VK_SHIFT.0
                || x == VK_LSHIFT.0
                || x == VK_RSHIFT.0
        );

        if !is_mod {
            let ctrl = is_key_down(VK_CONTROL.0 as i32)
                || is_key_down(VK_LCONTROL.0 as i32)
                || is_key_down(VK_RCONTROL.0 as i32);
            let alt = is_key_down(VK_MENU.0 as i32)
                || is_key_down(VK_LMENU.0 as i32)
                || is_key_down(VK_RMENU.0 as i32);
            let shift = is_key_down(VK_SHIFT.0 as i32)
                || is_key_down(VK_LSHIFT.0 as i32)
                || is_key_down(VK_RSHIFT.0 as i32);

            if let Some(tx) = KEY_SENDER.get() {
                let _ = tx.try_send(GlobalKeyEvent {
                    ctrl,
                    alt,
                    shift,
                    vk_code: vk,
                });
                if let Some(cb) = KEY_CALLBACK.get() {
                    cb();
                }
            }
        }
    }
    CallNextHookEx(None, n_code, w_param, l_param)
}

pub fn start_global_keyboard_hook<F>(tx: Sender<GlobalKeyEvent>, on_event: F)
where
    F: Fn() + Send + Sync + 'static,
{
    let _ = KEY_SENDER.set(tx);
    let _ = KEY_CALLBACK.set(Box::new(on_event));
    std::thread::spawn(|| unsafe {
        let h_mod: HMODULE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), h_mod, 0) else {
            return;
        };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {}
        let _ = UnhookWindowsHookEx(hook);
    });
}

pub fn is_auto_start_enabled() -> bool {
    unsafe {
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let ok = RegQueryValueExW(hkey, w!("AlwaysRotate"), None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_auto_start(enable: bool) {
    unsafe {
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }

        if enable {
            if let Ok(exe) = std::env::current_exe() {
                let val = format!("\"{}\"", exe.to_string_lossy());
                let wide: Vec<u16> = val.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                );
                let _ = RegSetValueExW(hkey, w!("AlwaysRotate"), 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, w!("AlwaysRotate"));
        }
        let _ = RegCloseKey(hkey);
    }
}

pub fn open_url(url: &str) {
    let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOW,
        );
    }
}

unsafe extern "system" fn find_own_hwnd_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let result_ptr = lparam.0 as *mut (u32, isize);
    let (my_pid, _) = *result_ptr;
    if IsWindowVisible(hwnd).as_bool() {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == my_pid {
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok()
                && (rc.right - rc.left) > 200
                && (rc.bottom - rc.top) > 150
            {
                (*result_ptr).1 = from_hwnd(hwnd);
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

pub fn find_own_hwnd() -> isize {
    unsafe {
        let my_pid = GetCurrentProcessId();
        let mut data = (my_pid, 0isize);
        let _ = EnumWindows(
            Some(find_own_hwnd_proc),
            LPARAM(&mut data as *mut (u32, isize) as isize),
        );
        data.1
    }
}
