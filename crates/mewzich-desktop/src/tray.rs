#![allow(unsafe_op_in_unsafe_fn)]
use std::sync::{
    Arc, Mutex,
    mpsc::{self, Receiver, Sender},
};

#[derive(Clone, Copy)]
pub enum TrayEvent {
    Restore,
    Exit,
    TrayUnavailable,
    WindowStateChanged,
}
#[derive(Clone)]
pub struct TrayService {
    commands: Sender<Command>,
    pub events: Arc<Mutex<Receiver<TrayEvent>>>,
}

enum Command {
    SetMainWindow(isize),
    Hide,
    Restore,
    ToggleMaximize,
}

impl TrayService {
    pub fn new() -> Self {
        let (commands, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        #[cfg(target_os = "windows")]
        std::thread::Builder::new()
            .name("mewzich-tray".into())
            .spawn(move || windows_tray::run(command_rx, event_tx))
            .ok();
        #[cfg(not(target_os = "windows"))]
        drop((command_rx, event_tx));

        Self {
            commands,
            events: Arc::new(Mutex::new(event_rx)),
        }
    }

    pub fn set_main_window(&self, handle: isize) {
        let _ = self.commands.send(Command::SetMainWindow(handle));
    }

    pub fn hide(&self) -> bool {
        self.commands.send(Command::Hide).is_ok()
    }

    pub fn restore(&self) {
        let _ = self.commands.send(Command::Restore);
    }

    pub fn toggle_maximize(&self) {
        let _ = self.commands.send(Command::ToggleMaximize);
    }
}

#[cfg(target_os = "windows")]
mod windows_tray {
    use super::{Command, TrayEvent};
    use std::{
        mem::{size_of, zeroed},
        ptr::{null, null_mut},
        sync::{
            Mutex, OnceLock,
            atomic::{AtomicIsize, Ordering},
            mpsc::{Receiver, Sender},
        },
        thread,
        time::Duration,
    };
    use windows_sys::Win32::{
        Foundation::{HWND, POINT},
        Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CS_HREDRAW, CS_VREDRAW, CreatePopupMenu, CreateWindowExW,
                DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos, HICON, ICON_BIG,
                ICON_SMALL, IMAGE_ICON, IsZoomed, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, MF_STRING,
                MSG, PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassW, SW_HIDE, SW_MAXIMIZE,
                SW_RESTORE, SendMessageW, SetForegroundWindow, ShowWindow, TPM_RETURNCMD,
                TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_LBUTTONUP, WM_NULL,
                WM_RBUTTONUP, WM_SETICON, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    };

    const TRAY_MESSAGE: u32 = WM_APP + 17;
    const MENU_OPEN: usize = 101;
    const MENU_EXIT: usize = 102;
    static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);
    static EVENTS: OnceLock<Mutex<Sender<TrayEvent>>> = OnceLock::new();

    unsafe extern "system" fn tray_window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if msg == TRAY_MESSAGE {
            match lparam as u32 {
                WM_LBUTTONUP => {
                    if let Some(events) = EVENTS.get() {
                        let _ = events.lock().unwrap().send(TrayEvent::Restore);
                    }
                    return 0;
                }
                WM_RBUTTONUP => {
                    show_context_menu(hwnd);
                    return 0;
                }
                _ => {}
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    unsafe fn show_context_menu(hwnd: HWND) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open: Vec<u16> = "打开 MewZich\0".encode_utf16().collect();
        let exit: Vec<u16> = "退出程序\0".encode_utf16().collect();
        AppendMenuW(menu, MF_STRING, MENU_OPEN, open.as_ptr());
        AppendMenuW(menu, MF_STRING, MENU_EXIT, exit.as_ptr());
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        if let Some(events) = EVENTS.get() {
            let event = match selected as usize {
                MENU_OPEN => Some(TrayEvent::Restore),
                MENU_EXIT => Some(TrayEvent::Exit),
                _ => None,
            };
            if let Some(event) = event {
                let _ = events.lock().unwrap().send(event);
            }
        }
    }

    unsafe fn set_window_appearance(hwnd: HWND) {
        let preference = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &preference as *const _ as _,
            size_of::<i32>() as u32,
        );
        let no_border: u32 = 0xffff_fffe;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &no_border as *const _ as _,
            size_of::<u32>() as u32,
        );
    }

    const APP_ICON_RESOURCE: usize = 101;

    unsafe fn load_app_icon() -> HICON {
        let instance = GetModuleHandleW(null());
        LoadImageW(
            instance,
            APP_ICON_RESOURCE as *const u16,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        ) as HICON
    }

    unsafe fn set_window_icon(hwnd: HWND) {
        let icon = load_app_icon();
        if !icon.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon as isize);
        }
    }

    unsafe fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = load_app_icon();
        let tip: Vec<u16> = "MewZich\0".encode_utf16().collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }

    pub fn run(commands: Receiver<Command>, events: Sender<TrayEvent>) {
        let _ = EVENTS.set(Mutex::new(events));
        let class_name: Vec<u16> = "MewZichTrayWindow\0".encode_utf16().collect();
        let instance = unsafe { GetModuleHandleW(null()) };
        let mut class: WNDCLASSW = unsafe { zeroed() };
        class.style = CS_HREDRAW | CS_VREDRAW;
        class.lpfnWndProc = Some(tray_window_proc);
        class.hInstance = instance;
        class.lpszClassName = class_name.as_ptr();
        unsafe {
            RegisterClassW(&class);
        }
        let window_name: Vec<u16> = "MewZich tray host\0".encode_utf16().collect();
        let tray_hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                window_name.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if tray_hwnd.is_null() {
            return;
        }

        let mut main_hwnd: HWND = null_mut();
        let mut icon_added = false;
        let mut message: MSG = unsafe { zeroed() };
        let mut running = true;
        while running {
            loop {
                match commands.try_recv() {
                    Ok(Command::SetMainWindow(handle)) => {
                        main_hwnd = handle as HWND;
                        MAIN_WINDOW.store(handle, Ordering::Relaxed);
                        if !main_hwnd.is_null() {
                            unsafe {
                                set_window_appearance(main_hwnd);
                                set_window_icon(main_hwnd);
                            }
                        }
                    }
                    Ok(Command::Hide) => {
                        if !main_hwnd.is_null() {
                            unsafe { ShowWindow(main_hwnd, SW_HIDE) };
                        }
                        if !icon_added {
                            let data = unsafe { icon_data(tray_hwnd) };
                            icon_added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 };
                            if !icon_added {
                                if !main_hwnd.is_null() {
                                    unsafe { ShowWindow(main_hwnd, SW_RESTORE) };
                                }
                                if let Some(events) = EVENTS.get() {
                                    let _ = events.lock().unwrap().send(TrayEvent::TrayUnavailable);
                                }
                            }
                        }
                    }
                    Ok(Command::Restore) => {
                        if !main_hwnd.is_null() {
                            unsafe {
                                ShowWindow(main_hwnd, SW_RESTORE);
                                SetForegroundWindow(main_hwnd);
                            }
                        }
                        if icon_added {
                            let data = unsafe { icon_data(tray_hwnd) };
                            unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
                            icon_added = false;
                        }
                    }
                    Ok(Command::ToggleMaximize) => {
                        if !main_hwnd.is_null() {
                            let command = if unsafe { IsZoomed(main_hwnd) } != 0 {
                                SW_RESTORE
                            } else {
                                SW_MAXIMIZE
                            };
                            unsafe { ShowWindow(main_hwnd, command) };
                            if let Some(events) = EVENTS.get() {
                                let _ = events.lock().unwrap().send(TrayEvent::WindowStateChanged);
                            }
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        running = false;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                }
            }
            if !running {
                break;
            }
            while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            thread::sleep(Duration::from_millis(30));
        }

        if icon_added {
            let data = unsafe { icon_data(tray_hwnd) };
            unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        }
        let _ = MAIN_WINDOW.swap(0, Ordering::Relaxed);
    }
}
