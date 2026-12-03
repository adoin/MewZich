//! Win32 chrome for the borderless main window: DWM blur-behind of whatever is
//! behind the window (wallpaper and other programs), rounded window region and
//! edge/corner resize hit-testing.
//!
//! GPUI's Windows backend implements neither `start_window_move` nor
//! `start_window_resize`, and Windows 10 has no DWM rounded corners, so the
//! main window is subclassed here. Must run on the thread that owns the HWND.
//!
//! It also samples the luminance behind the window so the theme can follow the
//! desktop. Sampling is a GDI StretchBlt of the window rect down to 32x20 every
//! few seconds (about a millisecond of CPU, no GPU work of ours), skipped while
//! the window is moved/resized, minimised or in the background.

use std::{
    ffi::c_void,
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::DwmFlush,
        Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
            CreateRoundRectRgn, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE,
            ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, SetWindowRgn, StretchBlt,
        },
    },
    System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetCursorPos, GetForegroundWindow, GetWindowRect, HTBOTTOM, HTBOTTOMLEFT,
            HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
            IsIconic, IsWindowVisible, IsZoomed, NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER,
            SM_CXSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            SetWindowDisplayAffinity, SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_ACTIVATE,
            WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST, WM_SIZE,
        },
    },
};

/// Window corner radius in logical pixels; the root view uses the same value.
pub const RADIUS: f32 = 14.;
const EDGE: i32 = 6;
const SUBCLASS_ID: usize = 0x4d5a_6368;

static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);
static MOVING: AtomicBool = AtomicBool::new(false);
/// Set when a move/resize ends or the window is re-activated: sample at once.
static SAMPLE_NOW: AtomicBool = AtomicBool::new(true);
const SAMPLE_EVERY: Duration = Duration::from_millis(2500);
const SAMPLE_W: i32 = 32;
const SAMPLE_H: i32 = 20;

pub fn install(hwnd: isize) {
    MAIN_WINDOW.store(hwnd, Ordering::Relaxed);
    let hwnd = hwnd as HWND;
    unsafe {
        enable_blur_behind(hwnd);
        SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0);
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        update_region(hwnd);
    }
}

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct CompositionAttributeData {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
/// Plain blur: cheap and smooth while dragging, but detail behind stays legible.
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
/// Acrylic: heavier blur plus noise, so text behind turns into soft colour.
/// It lags when moving a window on Windows 10, hence the swap during moves.
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
/// AABBGGRR tint for acrylic. Kept nearly clear: the app's own veil tints.
/// A zero alpha makes some Windows 10 builds draw the window fully transparent.
const ACRYLIC_TINT: u32 = 0x10_80_80_80;

unsafe fn enable_blur_behind(hwnd: HWND) {
    unsafe { set_accent(hwnd, ACCENT_ENABLE_ACRYLICBLURBEHIND, ACRYLIC_TINT) }
}

unsafe fn set_accent(hwnd: HWND, state: u32, gradient_color: u32) {
    type SetAttribute = unsafe extern "system" fn(HWND, *mut CompositionAttributeData) -> i32;
    let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    unsafe {
        let module = GetModuleHandleW(user32.as_ptr());
        if module.is_null() {
            return;
        }
        let Some(function) =
            GetProcAddress(module, c"SetWindowCompositionAttribute".as_ptr().cast())
        else {
            return;
        };
        let set_attribute: SetAttribute = std::mem::transmute(function);
        let mut accent = AccentPolicy {
            state,
            flags: 0,
            gradient_color,
            animation_id: 0,
        };
        let mut data = CompositionAttributeData {
            attribute: WCA_ACCENT_POLICY,
            data: (&raw mut accent).cast(),
            size: size_of::<AccentPolicy>(),
        };
        set_attribute(hwnd, &mut data);
    }
}

fn scaled(hwnd: HWND, value: f32) -> i32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    (value * dpi as f32 / 96.).round() as i32
}

unsafe fn update_region(hwnd: HWND) {
    unsafe {
        if IsZoomed(hwnd) != 0 {
            SetWindowRgn(hwnd, null_mut(), 1);
            return;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return;
        }
        let diameter = scaled(hwnd, RADIUS * 2.);
        let region = CreateRoundRectRgn(
            0,
            0,
            rect.right - rect.left + 1,
            rect.bottom - rect.top + 1,
            diameter,
            diameter,
        );
        // The system owns the region after a successful call.
        SetWindowRgn(hwnd, region, 1);
    }
}

unsafe fn frame_thickness() -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics;
    unsafe { GetSystemMetrics(SM_CXSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER) }
}

unsafe fn edge_hit(hwnd: HWND) -> Option<u32> {
    unsafe {
        if IsZoomed(hwnd) != 0 {
            return None;
        }
        let mut rect: RECT = std::mem::zeroed();
        let mut cursor = POINT { x: 0, y: 0 };
        if GetWindowRect(hwnd, &mut rect) == 0 || GetCursorPos(&mut cursor) == 0 {
            return None;
        }
        let edge = scaled(hwnd, EDGE as f32);
        // Corners get a wider grab zone so the rounded corner stays easy to catch.
        let corner = scaled(hwnd, RADIUS);
        let left = cursor.x < rect.left + edge;
        let right = cursor.x >= rect.right - edge;
        let top = cursor.y < rect.top + edge;
        let bottom = cursor.y >= rect.bottom - edge;
        let near_left = cursor.x < rect.left + corner;
        let near_right = cursor.x >= rect.right - corner;
        let near_top = cursor.y < rect.top + corner;
        let near_bottom = cursor.y >= rect.bottom - corner;
        Some(match () {
            _ if (top && near_left) || (left && near_top) => HTTOPLEFT,
            _ if (top && near_right) || (right && near_top) => HTTOPRIGHT,
            _ if (bottom && near_left) || (left && near_bottom) => HTBOTTOMLEFT,
            _ if (bottom && near_right) || (right && near_bottom) => HTBOTTOMRIGHT,
            _ if left => HTLEFT,
            _ if right => HTRIGHT,
            _ if top => HTTOP,
            _ if bottom => HTBOTTOM,
            _ => return None,
        })
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match message {
            // Client area covers the whole window, so no system frame is drawn.
            // A maximised window overhangs the monitor by its frame; trim it back.
            WM_NCCALCSIZE if wparam != 0 => {
                if IsZoomed(hwnd) != 0 {
                    let frame = frame_thickness();
                    let rect = &mut (*(lparam as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    rect.left += frame;
                    rect.top += frame;
                    rect.right -= frame;
                    rect.bottom -= frame;
                }
                0
            }
            WM_NCHITTEST => {
                let hit = DefSubclassProc(hwnd, message, wparam, lparam);
                let resizable_target = hit == HTCLIENT as LRESULT
                    || hit == HTCAPTION as LRESULT
                    || hit == HTTOP as LRESULT
                    || hit == HTTOPLEFT as LRESULT
                    || hit == HTTOPRIGHT as LRESULT;
                match edge_hit(hwnd) {
                    Some(edge) if resizable_target => edge as LRESULT,
                    _ => hit,
                }
            }
            WM_ENTERSIZEMOVE => {
                MOVING.store(true, Ordering::Relaxed);
                set_accent(hwnd, ACCENT_ENABLE_BLURBEHIND, 0);
                DefSubclassProc(hwnd, message, wparam, lparam)
            }
            WM_EXITSIZEMOVE => {
                MOVING.store(false, Ordering::Relaxed);
                enable_blur_behind(hwnd);
                SAMPLE_NOW.store(true, Ordering::Relaxed);
                DefSubclassProc(hwnd, message, wparam, lparam)
            }
            WM_ACTIVATE => {
                if wparam & 0xffff != 0 {
                    SAMPLE_NOW.store(true, Ordering::Relaxed);
                }
                DefSubclassProc(hwnd, message, wparam, lparam)
            }
            WM_SIZE => {
                let result = DefSubclassProc(hwnd, message, wparam, lparam);
                update_region(hwnd);
                result
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID);
                DefSubclassProc(hwnd, message, wparam, lparam)
            }
            _ => DefSubclassProc(hwnd, message, wparam, lparam),
        }
    }
}

/// Throttled backdrop sampler; call from the UI thread as often as convenient.
pub struct BackdropSampler {
    last: Option<Instant>,
}

impl BackdropSampler {
    pub fn new() -> Self {
        Self { last: None }
    }

    /// Mean sRGB luminance (0..=1) behind the window when a sample is due.
    pub fn poll(&mut self) -> Option<f32> {
        let due = SAMPLE_NOW.load(Ordering::Relaxed)
            || self.last.is_none_or(|at| at.elapsed() >= SAMPLE_EVERY);
        if !due || MOVING.load(Ordering::Relaxed) {
            return None;
        }
        let hwnd = MAIN_WINDOW.load(Ordering::Relaxed) as HWND;
        if hwnd.is_null() {
            return None;
        }
        unsafe {
            if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 || GetForegroundWindow() != hwnd {
                return None;
            }
        }
        SAMPLE_NOW.store(false, Ordering::Relaxed);
        self.last = Some(Instant::now());
        unsafe { sample_luminance(hwnd) }
    }
}

unsafe fn sample_luminance(hwnd: HWND) -> Option<f32> {
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        if width <= 0 || height <= 0 {
            return None;
        }
        // Hide ourselves from screen capture for one composed frame, so the
        // blit sees what is behind the window. Needs Windows 10 2004+.
        if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) == 0 {
            return None;
        }
        DwmFlush();
        let screen = GetDC(null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, SAMPLE_W, SAMPLE_H);
        let previous = SelectObject(memory, bitmap);
        SetStretchBltMode(memory, HALFTONE);
        let copied = StretchBlt(
            memory, 0, 0, SAMPLE_W, SAMPLE_H, screen, rect.left, rect.top, width, height, SRCCOPY,
        ) != 0;
        SetWindowDisplayAffinity(hwnd, WDA_NONE);
        SelectObject(memory, previous);

        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SAMPLE_W,
            biHeight: -SAMPLE_H,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut pixels = vec![0u8; (SAMPLE_W * SAMPLE_H * 4) as usize];
        let rows = GetDIBits(
            memory,
            bitmap,
            0,
            SAMPLE_H as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        if !copied || rows == 0 {
            return None;
        }
        let total: f32 = pixels
            .chunks_exact(4)
            .map(|bgra| {
                (0.0722 * bgra[0] as f32 + 0.7152 * bgra[1] as f32 + 0.2126 * bgra[2] as f32) / 255.
            })
            .sum();
        Some(total / (SAMPLE_W * SAMPLE_H) as f32)
    }
}
