// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

use std::ptr::null_mut;
use std::sync::mpsc::channel;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NINF_KEY, NIN_BALLOONUSERCLICK, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, FindWindowW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, HICON, IMAGE_ICON, KillTimer, LoadImageW, MSG, MSGFLT_ALLOW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXICON,
    SM_CXSMICON, SendMessageW, SetTimer, SetWindowLongPtrW, WM_APP, WM_DESTROY, WM_NCCREATE, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW,
};

const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const WM_ICON: u32 = WM_APP + 1;
const WM_END: u32 = WM_APP + 2;
const RETRY: usize = 1;

struct State {
    on_click: Option<Box<dyn FnOnce() + Send>>,
    icons: [HICON; 2],
    dpi: u32,
    tip: String,
    taskbar: u32,
}

impl Drop for State {
    fn drop(&mut self) {
        for icon in self.icons {
            if !icon.is_null() {
                unsafe { DestroyIcon(icon) };
            }
        }
    }
}

pub struct ReleaseNote(usize);

impl ReleaseNote {
    pub fn show(name: &str, title: &str, text: &str, on_click: impl FnOnce() + Send + 'static) -> Option<ReleaseNote> {
        let (tip, title, text) = (format!("{name}: {title}"), title.to_owned(), text.to_owned());
        let (sender, receiver) = channel();
        std::thread::spawn(move || unsafe {
            let hwnd = create_window(Box::new(on_click), tip);
            let shown = !hwnd.is_null() && add(hwnd, Some((&title, &text)));
            if !hwnd.is_null() && !shown {
                DestroyWindow(hwnd);
            }
            let _ = sender.send(shown.then_some(hwnd as usize));
            let mut message: MSG = std::mem::zeroed();
            while shown && GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        });
        receiver.recv().ok().flatten().map(ReleaseNote)
    }
}

impl Drop for ReleaseNote {
    fn drop(&mut self) {
        unsafe { SendMessageW(self.0 as HWND, WM_END, 0, 0) };
    }
}

fn copy(target: &mut [u16], text: &str) {
    let mut length = 0;
    for c in text.chars() {
        if length + c.len_utf16() >= target.len() {
            break;
        }
        c.encode_utf16(&mut target[length..]);
        length += c.len_utf16();
    }
    target[length] = 0;
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data
}

unsafe fn taskbar_dpi() -> u32 {
    unsafe {
        let bar = FindWindowW(windows_sys::w!("Shell_TrayWnd"), std::ptr::null());
        match GetDpiForWindow(bar) {
            0 => GetDpiForSystem(),
            dpi => dpi,
        }
    }
}

unsafe fn icon(metric: i32, dpi: u32) -> HICON {
    unsafe {
        let size = GetSystemMetricsForDpi(metric, dpi);
        LoadImageW(GetModuleHandleW(std::ptr::null()), std::ptr::without_provenance(2), IMAGE_ICON, size, size, 0)
    }
}

unsafe fn create_window(on_click: Box<dyn FnOnce() + Send>, tip: String) -> HWND {
    let class: Vec<u16> = "release-note\0".encode_utf16().collect();
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut window: WNDCLASSW = std::mem::zeroed();
        window.lpfnWndProc = Some(proc);
        window.hInstance = instance;
        window.lpszClassName = class.as_ptr();
        RegisterClassW(&window);
        let taskbar = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
        let dpi = taskbar_dpi();
        let mut state = Some(Box::new(State {
            on_click: Some(on_click),
            icons: [icon(SM_CXSMICON, dpi), icon(SM_CXICON, dpi)],
            dpi,
            tip,
            taskbar,
        }));
        let parameter = (&raw mut state).cast();
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance, parameter);
        if !hwnd.is_null() && taskbar != 0 {
            ChangeWindowMessageFilterEx(hwnd, taskbar, MSGFLT_ALLOW, null_mut());
        }
        hwnd
    }
}

unsafe fn add(hwnd: HWND, notice: Option<(&str, &str)>) -> bool {
    unsafe {
        let state = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State);
        let mut data = data(hwnd);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = WM_ICON;
        data.hIcon = state.icons[0];
        copy(&mut data.szTip, &state.tip);
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 && (notice.is_some() || Shell_NotifyIconW(NIM_MODIFY, &data) == 0) {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if Shell_NotifyIconW(NIM_SETVERSION, &data) == 0 {
            Shell_NotifyIconW(NIM_DELETE, &data);
            return false;
        }
        let Some((title, text)) = notice else { return true };
        data.uFlags = NIF_INFO | NIF_SHOWTIP;
        data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        data.hBalloonIcon = state.icons[1];
        copy(&mut data.szInfoTitle, title);
        copy(&mut data.szInfo, text);
        if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            Shell_NotifyIconW(NIM_DELETE, &data);
            return false;
        }
        true
    }
}

unsafe extern "system" fn proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        match message {
            WM_NCCREATE => {
                let slot = (*(lparam as *const CREATESTRUCTW)).lpCreateParams as *mut Option<Box<State>>;
                if let Some(state) = (*slot).take() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            id if id != 0 && !state.is_null() && (id == (*state).taskbar || id == WM_SETTINGCHANGE) => {
                let dpi = taskbar_dpi();
                if (*state).on_click.is_some() && (id == (*state).taskbar || dpi != (*state).dpi) {
                    if dpi != (*state).dpi {
                        let new = icon(SM_CXSMICON, dpi);
                        if !new.is_null() {
                            let old = std::mem::replace(&mut (*state).icons[0], new);
                            (*state).dpi = dpi;
                            DestroyIcon(old);
                        }
                    }
                    KillTimer(hwnd, RETRY);
                    if !add(hwnd, None) && SetTimer(hwnd, RETRY, 1000, None) == 0 {
                        add(hwnd, None);
                    }
                }
                0
            }
            WM_TIMER if wparam == RETRY && !state.is_null() => {
                if KillTimer(hwnd, RETRY) != 0 && (*state).on_click.is_some() {
                    add(hwnd, None);
                }
                0
            }
            WM_ICON if !state.is_null() && matches!(lparam as u32 & 0xFFFF, NIN_BALLOONUSERCLICK | NIN_SELECT | NIN_KEYSELECT) => {
                if let Some(on_click) = (*state).on_click.take() {
                    Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
                    on_click();
                }
                0
            }
            WM_END if !state.is_null() => {
                if (*state).on_click.is_some() {
                    // Without the empty text the notification stays in the notification center,
                    // where a click does nothing any more.
                    let mut data = data(hwnd);
                    data.uFlags = NIF_INFO;
                    Shell_NotifyIconW(NIM_MODIFY, &data);
                    Shell_NotifyIconW(NIM_DELETE, &data);
                }
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY if !state.is_null() => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(state));
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}
