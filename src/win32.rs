//! Win32 helpers:
//! - `HwndHandle` for `rfd::AsyncFileDialog::set_parent`
//! - `UpdateLayeredWindow` 32-bit ARGB snipping overlay (cutout `alpha=1`, zero click-through)
//! - Global hotkey (configurable, default `Ctrl+Alt+K`) + system tray icon (`TaskbarCreated` auto re-register, sync `NIM_DELETE`)

use async_channel::Receiver;

use crate::settings::CaptureHotkey;

#[cfg(target_os = "windows")]
use std::ffi::c_void;
#[cfg(target_os = "windows")]
use std::num::NonZeroIsize;
#[cfg(target_os = "windows")]
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

#[cfg(target_os = "windows")]
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowHandle, WindowsDisplayHandle,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct HwndHandle(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnipSelection {
    pub rect: CaptureRect,
    /// True if Shift was held at drag start or release (triggers Append Mode).
    pub shift_held: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    StartSnip,
    OcrClipboard,
    ShowWindow,
    QuitApp,
    HotkeyRegisterResult {
        hotkey: CaptureHotkey,
        ok: bool,
        is_initial: bool,
    },
}

#[cfg(target_os = "windows")]
impl HasWindowHandle for HwndHandle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let Some(hwnd) = NonZeroIsize::new(self.0 as isize) else {
            return Err(HandleError::Unavailable);
        };
        let handle = Win32WindowHandle::new(hwnd);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

#[cfg(target_os = "windows")]
impl HasDisplayHandle for HwndHandle {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Windows(WindowsDisplayHandle::new()))
        })
    }
}

#[cfg(target_os = "windows")]
pub fn extract_hwnd(window: &gpui::Window) -> Option<HwndHandle> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(HwndHandle(win32.hwnd.get() as usize)),
        _ => None,
    }
}

#[cfg(not(target_os = "windows"))]
pub fn extract_hwnd(_window: &gpui::Window) -> Option<HwndHandle> {
    None
}

#[cfg(target_os = "windows")]
pub fn show_window(hwnd: Option<HwndHandle>, show: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOW, ShowWindow};

    let Some(handle) = hwnd else {
        return;
    };
    unsafe {
        let _ = ShowWindow(
            HWND(handle.0 as *mut c_void),
            if show { SW_SHOW } else { SW_HIDE },
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn show_window(_hwnd: Option<HwndHandle>, _show: bool) {}

#[cfg(target_os = "windows")]
pub fn restore_and_focus_window(hwnd: Option<HwndHandle>) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };

    let Some(handle) = hwnd else {
        return;
    };
    let h = HWND(handle.0 as *mut c_void);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        } else {
            let _ = ShowWindow(h, SW_SHOW);
        }
        let _ = SetForegroundWindow(h);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn restore_and_focus_window(_hwnd: Option<HwndHandle>) {}

#[cfg(target_os = "windows")]
pub fn is_window_visible(hwnd: Option<HwndHandle>) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    let Some(handle) = hwnd else {
        return false;
    };
    unsafe { IsWindowVisible(HWND(handle.0 as *mut c_void)).as_bool() }
}

#[cfg(not(target_os = "windows"))]
pub fn is_window_visible(_hwnd: Option<HwndHandle>) -> bool {
    true
}

/// Returns the primary monitor work area `(left, top, width, height)` in physical pixels
/// (excluding the taskbar), suitable for positioning bottom-right floating toasts.
#[cfg(target_os = "windows")]
pub fn primary_work_area() -> (i32, i32, i32, i32) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        SystemParametersInfoW,
    };

    let mut rc = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut rc).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if ok && rc.right > rc.left && rc.bottom > rc.top {
        (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
    } else {
        let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
        let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);
        (0, 0, w, h)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn primary_work_area() -> (i32, i32, i32, i32) {
    (0, 0, 1920, 1040)
}

/// Positions a GPUI `WindowKind::PopUp` window at `(x, y, w, h)` in physical pixels as topmost
/// without stealing focus (`SWP_NOACTIVATE`), matching `gpui-windows-dev` guidelines.
#[cfg(target_os = "windows")]
pub fn position_popup_topmost_noactivate(
    hwnd: Option<HwndHandle>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::InvalidateRect;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
    };

    let Some(handle) = hwnd else {
        return;
    };
    let h_win = HWND(handle.0 as *mut c_void);
    unsafe {
        let _ = SetWindowPos(
            h_win,
            Some(HWND_TOPMOST),
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(h_win, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(Some(h_win), None, false);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn position_popup_topmost_noactivate(
    _hwnd: Option<HwndHandle>,
    _x: i32,
    _y: i32,
    _w: i32,
    _h: i32,
) {
}

// ============================================================================
// Snipping-Tool Style Full-Virtual-Desktop Overlay (32-bit ARGB UpdateLayeredWindow)
// ============================================================================

const fn premultiply_argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    let a32 = a as u32;
    let rp = ((r as u32) * a32 + 127) / 255;
    let gp = ((g as u32) * a32 + 127) / 255;
    let bp = ((b as u32) * a32 + 127) / 255;
    (a32 << 24) | (rp << 16) | (gp << 8) | bp
}

// Every pixel MUST keep alpha >= 1 so Win32 hit-testing never passes clicks through.
const SNIP_DIM_PIXEL: u32 = premultiply_argb(135, 0x0C, 0x0F, 0x16);
const SNIP_CUTOUT_PIXEL: u32 = premultiply_argb(1, 0, 0, 0);
const SNIP_ACCENT_PIXEL: u32 = premultiply_argb(255, 0x38, 0xBD, 0xF8);
const SNIP_LABEL_BG_PIXEL: u32 = premultiply_argb(255, 0x16, 0x19, 0x22);

#[derive(Clone, Copy)]
struct ArgbRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

fn fill_argb_rect(pixels: &mut [u32], width: i32, height: i32, rect: ArgbRect, color: u32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let x0 = rect.left.clamp(0, width) as usize;
    let x1 = rect.right.clamp(0, width) as usize;
    let y0 = rect.top.clamp(0, height) as usize;
    let y1 = rect.bottom.clamp(0, height) as usize;
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let stride = width as usize;
    for y in y0..y1 {
        let row_start = y * stride;
        if let Some(slice) = pixels.get_mut(row_start + x0..row_start + x1) {
            slice.fill(color);
        }
    }
}

fn frame_argb_rect(
    pixels: &mut [u32],
    width: i32,
    height: i32,
    rect: ArgbRect,
    thickness: i32,
    color: u32,
) {
    if thickness <= 0 || rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    let t = thickness
        .min((rect.right - rect.left + 1) / 2)
        .min((rect.bottom - rect.top + 1) / 2)
        .max(1);
    fill_argb_rect(
        pixels,
        width,
        height,
        ArgbRect {
            bottom: rect.top + t,
            ..rect
        },
        color,
    );
    fill_argb_rect(
        pixels,
        width,
        height,
        ArgbRect {
            top: rect.bottom - t,
            ..rect
        },
        color,
    );
    fill_argb_rect(
        pixels,
        width,
        height,
        ArgbRect {
            right: rect.left + t,
            ..rect
        },
        color,
    );
    fill_argb_rect(
        pixels,
        width,
        height,
        ArgbRect {
            left: rect.right - t,
            ..rect
        },
        color,
    );
}

fn force_opaque_alpha_rect(pixels: &mut [u32], width: i32, height: i32, rect: ArgbRect) {
    if width <= 0 || height <= 0 {
        return;
    }
    let x0 = rect.left.clamp(0, width) as usize;
    let x1 = rect.right.clamp(0, width) as usize;
    let y0 = rect.top.clamp(0, height) as usize;
    let y1 = rect.bottom.clamp(0, height) as usize;
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let stride = width as usize;
    for y in y0..y1 {
        let row_start = y * stride;
        if let Some(slice) = pixels.get_mut(row_start + x0..row_start + x1) {
            for px in slice {
                *px |= 0xFF00_0000;
            }
        }
    }
}

/// Launches the full-virtual-desktop ARGB snipping overlay on a dedicated Win32 UI thread.
#[cfg(target_os = "windows")]
pub fn pick_region_overlay(
    hint_text: String,
    append_hint_text: String,
    initial_append: bool,
) -> Receiver<Option<SnipSelection>> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new()
        .name("kiriocr-snip".into())
        .spawn(move || {
            let res = run_snip_overlay_blocking(hint_text, append_hint_text, initial_append);
            let _ = tx.send_blocking(res);
        });
    rx
}

#[cfg(not(target_os = "windows"))]
pub fn pick_region_overlay(
    _hint_text: String,
    _append_hint_text: String,
    _initial_append: bool,
) -> Receiver<Option<SnipSelection>> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = tx.send_blocking(None);
    rx
}

#[cfg(target_os = "windows")]
fn run_snip_overlay_blocking(
    hint_text: String,
    append_hint_text: String,
    initial_append: bool,
) -> Option<SnipSelection> {
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Once;
    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        BeginPaint, CreateCompatibleDC, CreateDIBSection, DEFAULT_GUI_FONT, DIB_RGB_COLORS,
        DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, EndPaint,
        GdiFlush, GetStockObject, HBITMAP, HDC, HGDIOBJ, OPAQUE, PAINTSTRUCT, SelectObject,
        SetBkColor, SetBkMode, SetTextColor,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, HOT_KEY_MODIFIERS, RegisterHotKey, ReleaseCapture, SetActiveWindow,
        SetCapture, SetFocus, UnregisterHotKey, VK_ESCAPE, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GWLP_USERDATA, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HCURSOR, HTCLIENT,
        HWND_TOPMOST, IDC_CROSS, LoadCursorW, MA_ACTIVATE, MSG, PostQuitMessage, RegisterClassW,
        SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN, SW_SHOW, SWP_SHOWWINDOW, SetCursor, SetForegroundWindow,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA,
        UpdateLayeredWindow, WM_CAPTURECHANGED, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY,
        WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP,
        WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };
    use windows::core::PCWSTR;

    const LABEL_BG_COLORREF: u32 = 0x0022_1916;
    const LABEL_FG_COLORREF: u32 = 0x00F9_F5F1;
    const HK_CANCEL_ESC: i32 = 1;
    const MK_SHIFT_BIT: usize = 0x0004;

    struct OverlaySurface {
        mem_dc: HDC,
        dib: HBITMAP,
        old_bmp: HGDIOBJ,
        old_font: HGDIOBJ,
        pixels: *mut u32,
        len: usize,
    }

    impl OverlaySurface {
        fn new(vw: i32, vh: i32) -> Option<Self> {
            if vw <= 0 || vh <= 0 {
                return None;
            }
            let len = (vw as usize).checked_mul(vh as usize)?;
            unsafe {
                let mem_dc = CreateCompatibleDC(None);
                if mem_dc.is_invalid() {
                    return None;
                }
                let mut bmi = BITMAPINFO::default();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = vw;
                bmi.bmiHeader.biHeight = -vh;
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB.0;

                let mut bits: *mut c_void = std::ptr::null_mut();
                let Ok(dib) =
                    CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                else {
                    let _ = DeleteDC(mem_dc);
                    return None;
                };
                if bits.is_null() {
                    let _ = DeleteObject(dib.into());
                    let _ = DeleteDC(mem_dc);
                    return None;
                }

                let old_bmp = SelectObject(mem_dc, dib.into());
                let font = GetStockObject(DEFAULT_GUI_FONT);
                let old_font = SelectObject(mem_dc, font);
                let _ = SetBkMode(mem_dc, OPAQUE);
                let _ = SetBkColor(mem_dc, COLORREF(LABEL_BG_COLORREF));
                let _ = SetTextColor(mem_dc, COLORREF(LABEL_FG_COLORREF));

                Some(Self {
                    mem_dc,
                    dib,
                    old_bmp,
                    old_font,
                    pixels: bits.cast::<u32>(),
                    len,
                })
            }
        }
    }

    impl Drop for OverlaySurface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.mem_dc, self.old_font);
                SelectObject(self.mem_dc, self.old_bmp);
                let _ = DeleteObject(self.dib.into());
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }

    struct SnipState {
        vx: i32,
        vy: i32,
        vw: i32,
        vh: i32,
        hint_text: String,
        append_hint_text: String,
        initial_append: bool,
        shift_held: bool,
        drag_shift_held: bool,
        dragging: bool,
        right_cancel_pending: bool,
        start_x: i32,
        start_y: i32,
        curr_x: i32,
        curr_y: i32,
        result: Option<SnipSelection>,
        cursor: HCURSOR,
        surface: OverlaySurface,
    }

    impl SnipState {
        fn active_drag_rect(&self) -> Option<(i32, i32, i32, i32)> {
            if !self.dragging {
                return None;
            }
            let x1 = self.start_x.min(self.curr_x);
            let y1 = self.start_y.min(self.curr_y);
            let x2 = self.start_x.max(self.curr_x);
            let y2 = self.start_y.max(self.curr_y);
            if (x2 - x1) >= 8 && (y2 - y1) >= 8 {
                Some((x1, y1, x2, y2))
            } else {
                None
            }
        }

        unsafe fn draw_pill(&mut self, rect: RECT, text: &str) {
            let left = rect.left.clamp(0, self.vw);
            let top = rect.top.clamp(0, self.vh);
            let right = rect.right.clamp(0, self.vw);
            let bottom = rect.bottom.clamp(0, self.vh);
            if right <= left || bottom <= top {
                return;
            }
            let pill = ArgbRect {
                left,
                top,
                right,
                bottom,
            };

            {
                let pixels = unsafe {
                    std::slice::from_raw_parts_mut(self.surface.pixels, self.surface.len)
                };
                fill_argb_rect(pixels, self.vw, self.vh, pill, SNIP_LABEL_BG_PIXEL);
            }

            let mut draw_rect = RECT {
                left: left + 1,
                top: top + 1,
                right: (right - 1).max(left + 1),
                bottom: (bottom - 1).max(top + 1),
            };
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            unsafe {
                let _ = DrawTextW(
                    self.surface.mem_dc,
                    &mut wide,
                    &mut draw_rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                let _ = GdiFlush();
            }

            {
                let pixels = unsafe {
                    std::slice::from_raw_parts_mut(self.surface.pixels, self.surface.len)
                };
                force_opaque_alpha_rect(pixels, self.vw, self.vh, pill);
                frame_argb_rect(pixels, self.vw, self.vh, pill, 1, SNIP_ACCENT_PIXEL);
            }
        }

        unsafe fn render_and_present(&mut self, hwnd: HWND) {
            {
                let pixels = unsafe {
                    std::slice::from_raw_parts_mut(self.surface.pixels, self.surface.len)
                };
                pixels.fill(SNIP_DIM_PIXEL);
            }

            if let Some((x1, y1, x2, y2)) = self.active_drag_rect() {
                let cl = x1.clamp(0, self.vw);
                let ct = y1.clamp(0, self.vh);
                let cr = x2.clamp(0, self.vw);
                let cb = y2.clamp(0, self.vh);
                if cr > cl && cb > ct {
                    let sel_rect = ArgbRect {
                        left: cl,
                        top: ct,
                        right: cr,
                        bottom: cb,
                    };
                    let pixels = unsafe {
                        std::slice::from_raw_parts_mut(self.surface.pixels, self.surface.len)
                    };
                    fill_argb_rect(pixels, self.vw, self.vh, sel_rect, SNIP_CUTOUT_PIXEL);
                    frame_argb_rect(pixels, self.vw, self.vh, sel_rect, 2, SNIP_ACCENT_PIXEL);
                }

                let label_text = format!(" {} × {} ", cr - cl, cb - ct);
                let badge_w = ((label_text.chars().count() as i32) * 8 + 18).clamp(96, 240);
                let badge_h = 26;
                let badge_x = cl.clamp(8, (self.vw - badge_w - 8).max(8));
                let badge_y = if ct >= badge_h + 10 {
                    ct - badge_h - 6
                } else {
                    (ct + 8).min((self.vh - badge_h - 8).max(8))
                };
                unsafe {
                    self.draw_pill(
                        RECT {
                            left: badge_x,
                            top: badge_y,
                            right: badge_x + badge_w,
                            bottom: badge_y + badge_h,
                        },
                        &label_text,
                    );
                }
            }

            let hint = if self.initial_append || self.shift_held || self.drag_shift_held {
                self.append_hint_text.clone()
            } else {
                self.hint_text.clone()
            };
            let hint_w = ((hint.chars().count() as i32) * 11 + 36).clamp(380, 620);
            let hint_h = 30;
            let primary_w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(640);
            let primary_cx = (-self.vx).max(0) + primary_w / 2;
            let hint_x = (primary_cx - hint_w / 2).clamp(12, (self.vw - hint_w - 12).max(12));
            let hint_y = (-self.vy).max(0) + 18;
            unsafe {
                self.draw_pill(
                    RECT {
                        left: hint_x,
                        top: hint_y,
                        right: hint_x + hint_w,
                        bottom: hint_y + hint_h,
                    },
                    &hint,
                );
            }

            let pt_dst = POINT {
                x: self.vx,
                y: self.vy,
            };
            let size = SIZE {
                cx: self.vw,
                cy: self.vh,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            unsafe {
                let _ = UpdateLayeredWindow(
                    hwnd,
                    None,
                    Some(&pt_dst),
                    Some(&size),
                    Some(self.surface.mem_dc),
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
        }
    }

    fn loword_i32(lp: LPARAM) -> i32 {
        (lp.0 as u32 & 0xFFFF) as i16 as i32
    }
    fn hiword_i32(lp: LPARAM) -> i32 {
        ((lp.0 as u32 >> 16) & 0xFFFF) as i16 as i32
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SnipState };
        if ptr.is_null() {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        let state = unsafe { &mut *ptr };

        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_NCHITTEST => LRESULT(HTCLIENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_ACTIVATE as isize),
            WM_CONTEXTMENU => LRESULT(0),
            WM_SETCURSOR => {
                if (lparam.0 as u32 & 0xFFFF) == HTCLIENT {
                    unsafe {
                        SetCursor(Some(state.cursor));
                    }
                    LRESULT(1)
                } else {
                    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
                }
            }
            WM_PAINT => {
                unsafe {
                    let mut ps = PAINTSTRUCT::default();
                    let _ = BeginPaint(hwnd, &mut ps);
                    let _ = EndPaint(hwnd, &ps);
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                if state.dragging || state.right_cancel_pending {
                    state.dragging = false;
                    state.right_cancel_pending = false;
                    unsafe {
                        state.render_and_present(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                state.dragging = false;
                state.right_cancel_pending = false;
                state.result = None;
                unsafe {
                    let _ = ReleaseCapture();
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe {
                    let _ = UnregisterHotKey(Some(hwnd), HK_CANCEL_ESC);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if wparam.0 as u16 == VK_ESCAPE.0 {
                    state.dragging = false;
                    state.right_cancel_pending = false;
                    state.result = None;
                    unsafe {
                        let _ = ReleaseCapture();
                        let _ = DestroyWindow(hwnd);
                    }
                } else if wparam.0 as u16 == VK_SHIFT.0 && !state.shift_held {
                    state.shift_held = true;
                    unsafe {
                        state.render_and_present(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_KEYUP => {
                if wparam.0 as u16 == VK_SHIFT.0 && state.shift_held {
                    state.shift_held = false;
                    unsafe {
                        state.render_and_present(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_HOTKEY => {
                if wparam.0 as i32 == HK_CANCEL_ESC {
                    state.dragging = false;
                    state.right_cancel_pending = false;
                    state.result = None;
                    unsafe {
                        let _ = ReleaseCapture();
                        let _ = DestroyWindow(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                state.dragging = false;
                state.right_cancel_pending = true;
                unsafe {
                    SetCapture(hwnd);
                    let _ = SetFocus(Some(hwnd));
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                if state.right_cancel_pending {
                    state.right_cancel_pending = false;
                    state.result = None;
                    unsafe {
                        let _ = ReleaseCapture();
                        let _ = DestroyWindow(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let x = loword_i32(lparam);
                let y = hiword_i32(lparam);
                let shift_now = (wparam.0 & MK_SHIFT_BIT) != 0
                    || unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                state.shift_held = shift_now;
                state.drag_shift_held = shift_now;
                state.right_cancel_pending = false;
                state.dragging = true;
                state.start_x = x;
                state.start_y = y;
                state.curr_x = x;
                state.curr_y = y;
                unsafe {
                    SetCapture(hwnd);
                    let _ = SetFocus(Some(hwnd));
                    state.render_and_present(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if state.dragging {
                    let shift_now = (wparam.0 & MK_SHIFT_BIT) != 0
                        || unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                    state.shift_held = shift_now;
                    if shift_now {
                        state.drag_shift_held = true;
                    }
                    state.curr_x = loword_i32(lparam);
                    state.curr_y = hiword_i32(lparam);
                    unsafe {
                        state.render_and_present(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if !state.dragging {
                    return LRESULT(0);
                }
                let shift_now = (wparam.0 & MK_SHIFT_BIT) != 0
                    || unsafe { (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 };
                let shift_held = state.drag_shift_held || shift_now;
                state.curr_x = loword_i32(lparam);
                state.curr_y = hiword_i32(lparam);

                // Snapshot BEFORE ReleaseCapture(), which synchronously fires WM_CAPTURECHANGED.
                let drag_rect = state.active_drag_rect();
                state.dragging = false;
                state.drag_shift_held = false;

                unsafe {
                    let _ = ReleaseCapture();
                }

                if let Some((x1, y1, x2, y2)) = drag_rect {
                    state.result = Some(SnipSelection {
                        rect: CaptureRect {
                            x: state.vx + x1,
                            y: state.vy + y1,
                            width: (x2 - x1).max(8) as u32,
                            height: (y2 - y1).max(8) as u32,
                        },
                        shift_held,
                    });
                }

                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    static REGISTER_ONCE: Once = Once::new();
    let class_name: Vec<u16> = std::ffi::OsStr::new("KiriOcrSnipOverlayClass")
        .encode_wide()
        .chain(Some(0))
        .collect();

    let hmodule = unsafe { GetModuleHandleW(None).ok()? };
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_CROSS).unwrap_or_default() };

    REGISTER_ONCE.call_once(|| unsafe {
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: cursor,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(160);
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(120);

    let surface = OverlaySurface::new(vw, vh)?;

    let mut state = Box::new(SnipState {
        vx,
        vy,
        vw,
        vh,
        hint_text,
        append_hint_text,
        initial_append,
        shift_held: false,
        drag_shift_held: false,
        dragging: false,
        right_cancel_pending: false,
        start_x: 0,
        start_y: 0,
        curr_x: 0,
        curr_y: 0,
        result: None,
        cursor,
        surface,
    });

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            vx,
            vy,
            vw,
            vh,
            None,
            None,
            Some(hinstance),
            None,
        )
        .ok()?
    };

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&raw mut *state) as isize);
        let _ = RegisterHotKey(
            Some(hwnd),
            HK_CANCEL_ESC,
            HOT_KEY_MODIFIERS(0),
            VK_ESCAPE.0 as u32,
        );
        state.render_and_present(hwnd);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), vx, vy, vw, vh, SWP_SHOWWINDOW);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetActiveWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnregisterHotKey(Some(hwnd), HK_CANCEL_ESC);
    }

    state.result.take()
}

// ============================================================================
// Global Hotkey (configurable, default `Ctrl+Alt+K`) + System Tray Resident Guard
// ============================================================================

#[cfg(target_os = "windows")]
const TRAY_ICON_ID: u32 = 1;
#[cfg(target_os = "windows")]
const WM_TRAYICON_MSG: u32 = 0x0400 + 1; // WM_USER + 1
#[cfg(target_os = "windows")]
const WM_UPDATE_HOTKEY_MSG: u32 = 0x0400 + 2; // WM_USER + 2

pub fn tray_tooltip_text(hotkey: CaptureHotkey) -> String {
    match hotkey {
        CaptureHotkey::Off => "KiriOCR".to_string(),
        _ => format!("KiriOCR ({})", hotkey.display_label()),
    }
}

pub fn tray_snip_menu_label(is_ja: bool, hotkey: CaptureHotkey) -> String {
    match (is_ja, hotkey) {
        (true, CaptureHotkey::Off) => "画面範囲 OCR".to_string(),
        (false, CaptureHotkey::Off) => "Capture Region OCR".to_string(),
        (true, _) => format!("画面範囲 OCR ({})", hotkey.display_label()),
        (false, _) => format!("Capture Region OCR ({})", hotkey.display_label()),
    }
}

#[cfg(target_os = "windows")]
pub fn hotkey_win32_spec(
    hotkey: CaptureHotkey,
) -> Option<(windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS, u32)> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
    };
    const VK_K_KEY: u32 = 0x4B;
    const VK_O_KEY: u32 = 0x4F;
    match hotkey {
        CaptureHotkey::CtrlAltK => Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_K_KEY)),
        CaptureHotkey::CtrlAltO => Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_O_KEY)),
        CaptureHotkey::AltShiftO => Some((MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_O_KEY)),
        CaptureHotkey::Off => None,
    }
}

pub struct TrayHotkeyGuard {
    #[cfg(target_os = "windows")]
    hwnd: std::sync::Arc<AtomicUsize>,
    #[cfg(target_os = "windows")]
    stopped: std::sync::Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    is_ja: std::sync::Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    desired_hotkey: std::sync::Arc<AtomicU8>,
}

impl TrayHotkeyGuard {
    #[cfg(target_os = "windows")]
    pub fn start(is_ja: bool, initial_hotkey: CaptureHotkey) -> (Self, Receiver<TrayEvent>) {
        let (tx, rx) = async_channel::unbounded();
        let hwnd_slot = std::sync::Arc::new(AtomicUsize::new(0));
        let stopped = std::sync::Arc::new(AtomicBool::new(false));
        let is_ja_flag = std::sync::Arc::new(AtomicBool::new(is_ja));
        let desired_hotkey = std::sync::Arc::new(AtomicU8::new(initial_hotkey.to_u8()));

        let slot_clone = std::sync::Arc::clone(&hwnd_slot);
        let stopped_clone = std::sync::Arc::clone(&stopped);
        let ja_clone = std::sync::Arc::clone(&is_ja_flag);
        let hotkey_clone = std::sync::Arc::clone(&desired_hotkey);

        let _ = std::thread::Builder::new()
            .name("kiriocr-tray".into())
            .spawn(move || {
                run_tray_hotkey_thread(tx, slot_clone, stopped_clone, ja_clone, hotkey_clone);
            });

        (
            Self {
                hwnd: hwnd_slot,
                stopped,
                is_ja: is_ja_flag,
                desired_hotkey,
            },
            rx,
        )
    }

    #[cfg(not(target_os = "windows"))]
    pub fn start(_is_ja: bool, _initial_hotkey: CaptureHotkey) -> (Self, Receiver<TrayEvent>) {
        let (_tx, rx) = async_channel::unbounded();
        (Self {}, rx)
    }

    pub fn set_language(&self, is_ja: bool) {
        #[cfg(target_os = "windows")]
        self.is_ja.store(is_ja, Ordering::Release);
        #[cfg(not(target_os = "windows"))]
        let _ = is_ja;
    }

    pub fn set_hotkey(&self, hotkey: CaptureHotkey) {
        #[cfg(target_os = "windows")]
        {
            self.desired_hotkey.store(hotkey.to_u8(), Ordering::Release);
            let raw = self.hwnd.load(Ordering::Acquire);
            if raw != 0 {
                use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
                use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
                let hwnd = HWND(raw as *mut c_void);
                unsafe {
                    let _ = PostMessageW(
                        Some(hwnd),
                        WM_UPDATE_HOTKEY_MSG,
                        WPARAM(hotkey.to_u8() as usize),
                        LPARAM(0),
                    );
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = hotkey;
    }
}

#[cfg(target_os = "windows")]
impl Drop for TrayHotkeyGuard {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::Shell::{NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CANCELMODE, WM_CLOSE};

        self.stopped.store(true, Ordering::Release);
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            let hwnd = HWND(raw as *mut c_void);
            unsafe {
                // Synchronously remove tray icon before process exits so zero ghost icons remain.
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: TRAY_ICON_ID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                let _ = PostMessageW(Some(hwnd), WM_CANCELMODE, WPARAM(0), LPARAM(0));
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            for _ in 0..30 {
                if self.hwnd.load(Ordering::Acquire) == 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn run_tray_hotkey_thread(
    tx: async_channel::Sender<TrayEvent>,
    hwnd_slot: std::sync::Arc<AtomicUsize>,
    stopped: std::sync::Arc<AtomicBool>,
    is_ja: std::sync::Arc<AtomicBool>,
    desired_hotkey: std::sync::Arc<AtomicU8>,
) {
    use std::cell::Cell;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Once;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetSystemMetrics,
        GetWindowLongPtrW, HICON, IDI_APPLICATION, IMAGE_ICON, LR_SHARED, LoadIconW, LoadImageW,
        MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
        RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, SetWindowLongPtrW,
        TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
        TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK,
        WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::PCWSTR;

    const HK_SNIP_OCR: i32 = 1;

    const CMD_SNIP: usize = 101;
    const CMD_CLIPBOARD: usize = 102;
    const CMD_SHOW: usize = 103;
    const CMD_QUIT: usize = 104;

    struct TrayState {
        tx: async_channel::Sender<TrayEvent>,
        is_ja: std::sync::Arc<AtomicBool>,
        desired_hotkey: std::sync::Arc<AtomicU8>,
        active_hotkey: Cell<CaptureHotkey>,
        hotkey_registered: Cell<bool>,
        taskbar_created_msg: u32,
    }

    fn to_wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    fn write_tip(nid: &mut NOTIFYICONDATAW, hotkey: CaptureHotkey) {
        let tip = to_wide(&tray_tooltip_text(hotkey));
        let copy_len = tip.len().min(nid.szTip.len().saturating_sub(1));
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        nid.szTip[copy_len] = 0;
    }

    unsafe fn load_embedded_tray_icon() -> HICON {
        // MAKEINTRESOURCEW(1) matching `1 ICON "kiriocr.ico"` in resources/app.rc
        let icon_res = PCWSTR(std::ptr::without_provenance(1));
        if let Ok(hmodule) = unsafe { GetModuleHandleW(None) } {
            let hinst = HINSTANCE(hmodule.0);
            let cx = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
            let cy = unsafe { GetSystemMetrics(SM_CYSMICON) }.max(16);
            if let Ok(handle) = unsafe {
                LoadImageW(Some(hinst), icon_res, IMAGE_ICON, cx, cy, LR_SHARED)
            } && !handle.is_invalid()
            {
                return HICON(handle.0);
            }
            if let Ok(icon) = unsafe { LoadIconW(Some(hinst), icon_res) } {
                return icon;
            }
        }
        unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
    }

    unsafe fn add_tray_icon(hwnd: HWND, hotkey: CaptureHotkey) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAYICON_MSG,
            hIcon: unsafe { load_embedded_tray_icon() },
            ..Default::default()
        };
        write_tip(&mut nid, hotkey);
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
    }

    unsafe fn update_tray_tooltip(hwnd: HWND, hotkey: CaptureHotkey) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_TIP,
            ..Default::default()
        };
        write_tip(&mut nid, hotkey);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
    }

    unsafe fn apply_hotkey(hwnd: HWND, state: &TrayState, target: CaptureHotkey, is_initial: bool) {
        if state.hotkey_registered.get() {
            let _ = unsafe { UnregisterHotKey(Some(hwnd), HK_SNIP_OCR) };
            state.hotkey_registered.set(false);
        }
        state.active_hotkey.set(target);

        let ok = if let Some((mods, vk)) = hotkey_win32_spec(target) {
            let registered = unsafe { RegisterHotKey(Some(hwnd), HK_SNIP_OCR, mods, vk) }.is_ok();
            state.hotkey_registered.set(registered);
            registered
        } else {
            true
        };

        let _ = state.tx.send_blocking(TrayEvent::HotkeyRegisterResult {
            hotkey: target,
            ok,
            is_initial,
        });
    }

    unsafe extern "system" fn tray_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TRAYICON_MSG => {
                let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayState };
                if !ptr.is_null() {
                    let state = unsafe { &*ptr };
                    let mouse_msg = (lparam.0 as u32) & 0xFFFF;
                    match mouse_msg {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                            let _ = state.tx.send_blocking(TrayEvent::ShowWindow);
                        }
                        WM_RBUTTONUP => unsafe {
                            if let Ok(menu) = CreatePopupMenu() {
                                let ja = state.is_ja.load(Ordering::Acquire);
                                let hotkey = state.active_hotkey.get();
                                let snip_lbl = to_wide(&tray_snip_menu_label(ja, hotkey));
                                let clip_lbl = to_wide(if ja {
                                    "クリップボード画像を OCR"
                                } else {
                                    "OCR Clipboard Image"
                                });
                                let show_lbl = to_wide(if ja {
                                    "ウィンドウを表示"
                                } else {
                                    "Show KiriOCR"
                                });
                                let quit_lbl = to_wide(if ja {
                                    "KiriOCR を終了"
                                } else {
                                    "Quit KiriOCR"
                                });

                                let _ = AppendMenuW(
                                    menu,
                                    MF_STRING,
                                    CMD_SNIP,
                                    PCWSTR(snip_lbl.as_ptr()),
                                );
                                let _ = AppendMenuW(
                                    menu,
                                    MF_STRING,
                                    CMD_CLIPBOARD,
                                    PCWSTR(clip_lbl.as_ptr()),
                                );
                                let _ = AppendMenuW(
                                    menu,
                                    MF_STRING,
                                    CMD_SHOW,
                                    PCWSTR(show_lbl.as_ptr()),
                                );
                                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                                let _ = AppendMenuW(
                                    menu,
                                    MF_STRING,
                                    CMD_QUIT,
                                    PCWSTR(quit_lbl.as_ptr()),
                                );

                                let mut pt = POINT::default();
                                let _ = GetCursorPos(&mut pt);
                                let _ = SetForegroundWindow(hwnd);
                                let flags = (TPM_LEFTALIGN
                                    | TPM_BOTTOMALIGN
                                    | TPM_RETURNCMD
                                    | TPM_RIGHTBUTTON)
                                    .0;
                                let cmd = TrackPopupMenuEx(menu, flags, pt.x, pt.y, hwnd, None).0
                                    as usize;
                                let _ = DestroyMenu(menu);
                                let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));

                                match cmd {
                                    CMD_SNIP => {
                                        let _ = state.tx.send_blocking(TrayEvent::StartSnip);
                                    }
                                    CMD_CLIPBOARD => {
                                        let _ = state.tx.send_blocking(TrayEvent::OcrClipboard);
                                    }
                                    CMD_SHOW => {
                                        let _ = state.tx.send_blocking(TrayEvent::ShowWindow);
                                    }
                                    CMD_QUIT => {
                                        let _ = state.tx.send_blocking(TrayEvent::QuitApp);
                                    }
                                    _ => {}
                                }
                            }
                        },
                        _ => {}
                    }
                }
                LRESULT(0)
            }
            WM_UPDATE_HOTKEY_MSG => {
                let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayState };
                if !ptr.is_null() {
                    let state = unsafe { &*ptr };
                    let target = CaptureHotkey::from_u8(state.desired_hotkey.load(Ordering::Acquire));
                    unsafe {
                        apply_hotkey(hwnd, state, target, false);
                        update_tray_tooltip(hwnd, target);
                    }
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                unsafe {
                    remove_tray_icon(hwnd);
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => {
                let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayState };
                if !ptr.is_null() {
                    let state = unsafe { &*ptr };
                    if state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg {
                        unsafe {
                            add_tray_icon(hwnd, state.active_hotkey.get());
                        }
                        return LRESULT(0);
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }

    static TRAY_CLASS_ONCE: Once = Once::new();
    let class_name = to_wide("KiriOcrTrayHotkeyClass");

    let Ok(hmodule) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    let hinstance = HINSTANCE(hmodule.0);

    TRAY_CLASS_ONCE.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR::null(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        )
    }) else {
        return;
    };

    let taskbar_created_msg =
        unsafe { RegisterWindowMessageW(PCWSTR(to_wide("TaskbarCreated").as_ptr())) };
    let initial_hotkey = CaptureHotkey::from_u8(desired_hotkey.load(Ordering::Acquire));
    let state = Box::new(TrayState {
        tx: tx.clone(),
        is_ja,
        desired_hotkey,
        active_hotkey: Cell::new(initial_hotkey),
        hotkey_registered: Cell::new(false),
        taskbar_created_msg,
    });
    hwnd_slot.store(hwnd.0 as usize, Ordering::Release);
    if stopped.load(Ordering::Acquire) {
        hwnd_slot.store(0, Ordering::Release);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    }

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&raw const *state) as isize);
        let initial = CaptureHotkey::from_u8(state.desired_hotkey.load(Ordering::Acquire));
        apply_hotkey(hwnd, &state, initial, true);
        add_tray_icon(hwnd, initial);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HK_SNIP_OCR {
                let _ = tx.send_blocking(TrayEvent::StartSnip);
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        remove_tray_icon(hwnd);
        if state.hotkey_registered.get() {
            let _ = UnregisterHotKey(Some(hwnd), HK_SNIP_OCR);
            state.hotkey_registered.set(false);
        }
    }
    hwnd_slot.store(0, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_labels_reflect_configured_hotkey_preset() {
        assert_eq!(tray_tooltip_text(CaptureHotkey::CtrlAltK), "KiriOCR (Ctrl+Alt+K)");
        assert_eq!(tray_tooltip_text(CaptureHotkey::CtrlAltO), "KiriOCR (Ctrl+Alt+O)");
        assert_eq!(tray_tooltip_text(CaptureHotkey::AltShiftO), "KiriOCR (Alt+Shift+O)");
        assert_eq!(tray_tooltip_text(CaptureHotkey::Off), "KiriOCR");

        assert_eq!(
            tray_snip_menu_label(true, CaptureHotkey::CtrlAltK),
            "画面範囲 OCR (Ctrl+Alt+K)"
        );
        assert_eq!(
            tray_snip_menu_label(false, CaptureHotkey::CtrlAltO),
            "Capture Region OCR (Ctrl+Alt+O)"
        );
        assert_eq!(tray_snip_menu_label(true, CaptureHotkey::Off), "画面範囲 OCR");
        assert_eq!(tray_snip_menu_label(false, CaptureHotkey::Off), "Capture Region OCR");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn hotkey_win32_spec_maps_each_preset_correctly() {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
        };

        assert_eq!(
            hotkey_win32_spec(CaptureHotkey::CtrlAltK),
            Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x4B))
        );
        assert_eq!(
            hotkey_win32_spec(CaptureHotkey::CtrlAltO),
            Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x4F))
        );
        assert_eq!(
            hotkey_win32_spec(CaptureHotkey::AltShiftO),
            Some((MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, 0x4F))
        );
        assert_eq!(hotkey_win32_spec(CaptureHotkey::Off), None);
    }

    #[test]
    fn snip_overlay_pixels_always_have_nonzero_alpha_to_prevent_click_through() {
        assert_eq!(SNIP_CUTOUT_PIXEL >> 24, 1);
        assert_eq!(SNIP_CUTOUT_PIXEL & 0x00FF_FFFF, 0);
        assert_eq!(SNIP_DIM_PIXEL >> 24, 135);
        assert_eq!(SNIP_ACCENT_PIXEL, 0xFF38_BDF8);
        assert_eq!(SNIP_LABEL_BG_PIXEL, 0xFF16_1922);

        let (w, h) = (32, 24);
        let mut buf = vec![SNIP_DIM_PIXEL; (w * h) as usize];
        let cutout = ArgbRect {
            left: 4,
            top: 4,
            right: 24,
            bottom: 20,
        };
        let pill = ArgbRect {
            left: 6,
            top: 0,
            right: 20,
            bottom: 4,
        };
        fill_argb_rect(&mut buf, w, h, cutout, SNIP_CUTOUT_PIXEL);
        frame_argb_rect(&mut buf, w, h, cutout, 2, SNIP_ACCENT_PIXEL);
        fill_argb_rect(&mut buf, w, h, pill, 0x00F1_F5F9);
        force_opaque_alpha_rect(&mut buf, w, h, pill);

        assert!(buf.iter().all(|px| (px >> 24) >= 1));
        assert_eq!(buf[(10 * w + 10) as usize], SNIP_CUTOUT_PIXEL);
        assert_eq!(buf[(4 * w + 10) as usize], SNIP_ACCENT_PIXEL);
        assert_eq!(buf[(2 * w + 10) as usize] >> 24, 0xFF);
    }
}
