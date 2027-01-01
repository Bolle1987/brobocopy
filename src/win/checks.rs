// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::{checked, rgb, wide};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, OpenThemeDataForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn glyph_size(dpi: i32) -> i32 {
    (12 * dpi / 96).max(12)
}

unsafe fn draw_check(dc: HDC, area: RECT, accent: u32, mark: u32) {
    let side = area.right - area.left;
    let brush = CreateSolidBrush(accent);
    let old_brush = SelectObject(dc, brush);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let radius = (side / 3).max(2);
    RoundRect(
        dc,
        area.left,
        area.top,
        area.right,
        area.bottom,
        radius,
        radius,
    );
    let pen = CreatePen(PS_SOLID, (side / 10).max(1), mark);
    SelectObject(dc, pen);
    let points = [(3, 6), (5, 8), (9, 4)].map(|(x, y)| POINT {
        x: area.left + x * side / 12,
        y: area.top + y * side / 12,
    });
    Polyline(dc, points.as_ptr(), points.len() as i32);
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    DeleteObject(pen);
    DeleteObject(brush);
}

pub unsafe fn tint_button(hwnd: HWND, dark: bool, accent: u32, mark: u32) {
    let class = wide(if dark { "DarkMode_Explorer" } else { "Explorer" });
    SetWindowTheme(hwnd, class.as_ptr(), null());
    let colors = accent as usize | (usize::from(mark != 0) << 24);
    SetWindowSubclass(hwnd, Some(check_message), 1, colors);
}

unsafe extern "system" fn check_message(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    colors: usize,
) -> LRESULT {
    if message == WM_PAINT && IsWindowEnabled(hwnd) != 0 && checked(hwnd) {
        let mut paint: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(hwnd, &mut paint);
        let mut client: RECT = zeroed();
        GetClientRect(hwnd, &mut client);
        let background = SendMessageW(GetParent(hwnd), WM_CTLCOLORBTN, dc as usize, hwnd as isize);
        FillRect(dc, &client, background as HBRUSH);
        let size = glyph_size(GetDpiForWindow(hwnd) as i32).min(client.bottom);
        let top = (client.bottom - size) / 2;
        let area = RECT {
            left: 0,
            top,
            right: size,
            bottom: top + size,
        };
        let mark = if colors >> 24 != 0 {
            rgb(255, 255, 255)
        } else {
            0
        };
        draw_check(dc, area, colors as u32 & 0x00ff_ffff, mark);
        if GetFocus() == hwnd
            && SendMessageW(hwnd, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0
        {
            DrawFocusRect(dc, &area);
        }
        EndPaint(hwnd, &paint);
        return 0;
    }
    let result = DefSubclassProc(hwnd, message, w, l);
    if matches!(
        message,
        BM_SETCHECK | WM_LBUTTONUP | WM_KEYUP | WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE
    ) {
        InvalidateRect(hwnd, null(), 0);
    }
    result
}

unsafe fn draw_unchecked(dc: HDC, dpi: i32, dark: bool, width: i32, height: i32) -> bool {
    let class = wide(if dark { "DarkMode_Explorer::Button" } else { "Button" });
    let theme = OpenThemeDataForDpi(null_mut(), class.as_ptr(), dpi as u32);
    if theme == 0 {
        return false;
    }
    let mut size: SIZE = zeroed();
    GetThemePartSize(
        theme,
        null_mut(),
        BP_CHECKBOX,
        CBS_UNCHECKEDNORMAL,
        null(),
        TS_DRAW,
        &mut size,
    );
    let left = (width - size.cx) / 2;
    let top = (height - size.cy) / 2;
    let area = RECT {
        left,
        top,
        right: left + size.cx,
        bottom: top + size.cy,
    };
    let drawn =
        DrawThemeBackground(theme, dc, BP_CHECKBOX, CBS_UNCHECKEDNORMAL, &area, null()) >= 0;
    CloseThemeData(theme);
    drawn
}

pub unsafe fn tint_list(list: HWND, dpi: i32, dark: bool, accent: u32, mark: u32) {
    let images = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_STATE as usize, 0) as HIMAGELIST;
    let mut width = 0;
    let mut height = 0;
    if images == 0 || ImageList_GetIconSize(images, &mut width, &mut height) == 0 {
        return;
    }
    let index = ImageList_GetImageCount(images) - 1;
    if index < 1 || width <= 0 || height <= 0 {
        return;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        },
        ..zeroed()
    };
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return;
    }
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bitmap.is_null() && !bits.is_null() {
        let old = SelectObject(dc, bitmap);
        let unchecked = draw_unchecked(dc, dpi, dark, width, height);
        GdiFlush();
        SelectObject(dc, old);
        if unchecked {
            ImageList_Replace(images, index - 1, bitmap, null_mut());
        }
        SelectObject(dc, bitmap);
        let key = if accent == rgb(255, 0, 255) {
            rgb(0, 255, 255)
        } else {
            rgb(255, 0, 255)
        };
        let brush = CreateSolidBrush(key);
        FillRect(
            dc,
            &RECT {
                right: width,
                bottom: height,
                ..zeroed()
            },
            brush,
        );
        DeleteObject(brush);
        let side = glyph_size(dpi).min(width).min(height);
        let x = (width - side) / 2;
        let y = (height - side) / 2;
        draw_check(
            dc,
            RECT {
                left: x,
                top: y,
                right: x + side,
                bottom: y + side,
            },
            accent,
            mark,
        );
        GdiFlush();
        let key = ((key & 255) << 16) | (key & 0xff00) | ((key >> 16) & 255);
        for pixel in std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize) {
            *pixel = if *pixel & 0x00ff_ffff == key {
                0
            } else {
                *pixel | 0xff00_0000
            };
        }
        SelectObject(dc, old);
        ImageList_Replace(images, index, bitmap, null_mut());
    }
    DeleteObject(bitmap);
    DeleteDC(dc);
}
