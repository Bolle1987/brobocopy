// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::{accent_colors, control, draw_button, font, rgb, text, wide, ButtonFace};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, SetFocus, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MESSAGE: i32 = 1;
const FIRST_BUTTON: usize = 100;
const FIRST_LINK: usize = 200;
const FIRST_CHECK: usize = 300;

pub struct Field<'a> {
    pub label: &'a str,
    pub value: String,
    pub enabled: Option<bool>,
}

pub(super) struct Card<'a> {
    pub caption: &'a str,
    pub lang: brobocopy::model::Lang,
    pub links: &'a [(&'a str, &'a str, &'a str)],
}

pub(super) struct Palette {
    pub(super) paper: u32,
    pub(super) face: u32,
    pub(super) ink: u32,
    pub(super) muted: u32,
    pub(super) line: u32,
    pub(super) accent: u32,
    pub(super) on_accent: u32,
}

impl Palette {
    pub(super) unsafe fn new(dark: bool) -> Self {
        let (accent, on_accent) = accent_colors(dark);
        if dark {
            Self {
                paper: rgb(32, 39, 49),
                face: rgb(24, 29, 36),
                ink: rgb(238, 243, 251),
                muted: rgb(175, 190, 210),
                line: rgb(80, 94, 111),
                accent,
                on_accent,
            }
        } else {
            Self {
                paper: rgb(243, 246, 250),
                face: rgb(255, 255, 255),
                ink: rgb(23, 30, 45),
                muted: rgb(69, 84, 106),
                line: rgb(192, 204, 219),
                accent,
                on_accent,
            }
        }
    }
}

struct Modal<'a> {
    inputs: Vec<(HWND, HWND)>,
    saved_focus: HWND,
    positioning: bool,
    done: bool,
    choice: Option<usize>,
    default: usize,
    title: &'a str,
    message: &'a str,
    fields: &'a [Field<'a>],
    buttons: &'a [&'a str],
    dark: bool,
    warning: bool,
    heading: HFONT,
    scrolling: bool,
    text_font: HFONT,
    fill: HBRUSH,
    color: Palette,
    card: Option<CardStyle>,
    link_color: u32,
    link_lang: Option<brobocopy::model::Lang>,
    links: &'a [(&'a str, &'a str, &'a str)],
}

struct CardStyle {
    footer_top: i32,
    footer_fill: HBRUSH,
    outline: HBRUSH,
    region: HRGN,
    button_edge: i32,
    button_corner: i32,
}

unsafe fn freeze_lists(owner: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(child: HWND, found: LPARAM) -> i32 {
        let mut class = [0u16; 32];
        let length = GetClassNameW(child, class.as_mut_ptr(), class.len() as i32);
        if IsWindowVisible(child) != 0
            && String::from_utf16_lossy(&class[..length.max(0) as usize]) == "SysListView32"
        {
            (*(found as *mut Vec<HWND>)).push(child);
        }
        1
    }
    let mut lists = Vec::new();
    if !owner.is_null() {
        EnumChildWindows(owner, Some(collect), &mut lists as *mut Vec<HWND> as LPARAM);
    }
    for &list in &lists {
        UpdateWindow(list);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
    }
    lists
}

unsafe fn thaw_lists(lists: &[HWND]) {
    for &list in lists {
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
    }
}

unsafe fn draw_card_button(item: &DRAWITEMSTRUCT, modal: &Modal<'_>, card: &CardStyle) {
    let dc = item.hDC;
    let mut area = item.rcItem;
    FillRect(dc, &area, card.footer_fill);
    let button = CreateRoundRectRgn(
        area.left,
        area.top,
        area.right,
        area.bottom,
        card.button_corner,
        card.button_corner,
    );
    let border = CreateSolidBrush(modal.color.accent);
    FillRgn(dc, button, modal.fill);
    FrameRgn(dc, button, border, card.button_edge, card.button_edge);
    DeleteObject(border);
    DeleteObject(button);
    let old_font = SelectObject(dc, modal.text_font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, modal.color.ink);
    let caption = wide(&text(item.hwndItem));
    DrawTextW(
        dc,
        caption.as_ptr(),
        (caption.len() - 1) as i32,
        &mut area,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(dc, old_font);
}

impl Modal<'_> {
    unsafe fn accept(&mut self, hwnd: HWND, id: usize) {
        if let Some(&(check, edit)) = id.checked_sub(FIRST_CHECK).and_then(|i| self.inputs.get(i)) {
            if !check.is_null() {
                EnableWindow(edit, super::checked(check) as i32);
            }
            return;
        }
        if let Some((_, _, url)) = id
            .checked_sub(FIRST_LINK)
            .and_then(|index| self.links.get(index))
        {
            if !super::open_link(hwnd, url) {
                if let Some(lang) = self.link_lang {
                    let message = super::link_failed(lang);
                    let text = if url.starts_with("https://chris-boll.de/") {
                        wide(message)
                    } else {
                        wide(&format!("{message}\r\n\r\n{url}"))
                    };
                    MessageBoxW(hwnd, text.as_ptr(), wide("bRoboCopy").as_ptr(), MB_ICONERROR);
                }
            }
        } else if (FIRST_BUTTON..FIRST_BUTTON + self.buttons.len()).contains(&id) {
            self.choice = Some(id - FIRST_BUTTON);
            self.done = true;
        } else if id == IDCANCEL as usize {
            self.done = true;
        }
    }
}

pub(super) unsafe fn activate_dialog(hwnd: HWND, w: WPARAM, l: LPARAM, saved: *mut HWND) -> LRESULT {
    if w & 0xffff == WA_INACTIVE as WPARAM {
        let focus = GetFocus();
        if IsChild(hwnd, focus) != 0 {
            *saved = focus;
        }
    } else {
        let focus = std::ptr::replace(saved, null_mut());
        if IsChild(hwnd, focus) != 0 && IsWindowVisible(focus) != 0 && IsWindowEnabled(focus) != 0 {
            SetFocus(focus);
            return 0;
        }
    }
    DefWindowProcW(hwnd, WM_ACTIVATE, w, l)
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let context = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Modal<'_>;
    if msg == WM_ACTIVATE && !context.is_null() {
        return activate_dialog(hwnd, w, l, &raw mut (*context).saved_focus);
    }
    if msg == WM_DPICHANGED && !context.is_null() && l != 0 {
        if !(*context).positioning {
            layout(hwnd, context, (w & 0xffff) as i32, Some(*(l as *const RECT)));
        }
        return 0;
    }
    let Some(modal) = context.as_mut() else {
        return DefWindowProcW(hwnd, msg, w, l);
    };
    match msg {
        WM_CLOSE => {
            modal.done = true;
            0
        }
        WM_COMMAND => {
            modal.accept(hwnd, w & 0xffff);
            0
        }
        DM_GETDEFID => ((DC_HASDEFID as LRESULT) << 16) | (FIRST_BUTTON + modal.default) as LRESULT,
        WM_ERASEBKGND => {
            let mut area = zeroed();
            GetClientRect(hwnd, &mut area);
            FillRect(w as HDC, &area, modal.fill);
            if let Some(card) = &modal.card {
                area.top = card.footer_top;
                FillRect(w as HDC, &area, card.footer_fill);
                let separator = RECT {
                    bottom: area.top + 1,
                    ..area
                };
                FillRect(w as HDC, &separator, card.outline);
                FrameRgn(w as HDC, card.region, card.outline, 1, 1);
            }
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT => {
            SetTextColor(w as HDC, modal.color.ink);
            SetBkColor(w as HDC, modal.color.paper);
            modal.fill as LRESULT
        }
        WM_DRAWITEM if l != 0 => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            let color = &modal.color;
            let id = item.CtlID as usize;
            if let Some(card) = modal.card.as_ref().filter(|_| id < FIRST_LINK) {
                draw_card_button(item, modal, card);
                return 1;
            }
            let (ink, fill, border) = if id >= FIRST_LINK {
                (modal.link_color, color.paper, color.paper)
            } else if id == FIRST_BUTTON + modal.default {
                (color.on_accent, color.accent, color.accent)
            } else {
                (color.ink, color.face, color.line)
            };
            draw_button(item, modal.text_font, ink, fill, border, ButtonFace::Text);
            1
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

pub(super) enum Kind<'a> {
    Buttons(usize),
    Countdown(u64),
    About(Card<'a>),
    Warning(brobocopy::model::Lang, &'a [(&'a str, &'a str, &'a str)]),
    Waiting(&'a crate::release_ui::Check),
}

pub(super) unsafe fn show(
    owner: HWND,
    title: &str,
    message: &str,
    buttons: &[&str],
    dark: bool,
    kind: Kind<'_>,
    fields: &mut [Field<'_>],
) -> Option<usize> {
    try_show(owner, title, message, buttons, dark, kind, fields).unwrap_or(None)
}

pub(super) unsafe fn dialog_bounds(owner: HWND, suggested: Option<RECT>) -> (RECT, RECT) {
    let monitor = if let Some(bounds) = suggested {
        MonitorFromRect(&bounds, MONITOR_DEFAULTTONEAREST)
    } else {
        MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST)
    };
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(monitor, &mut info);
    let mut bounds = suggested.unwrap_or(info.rcWork);
    if suggested.is_none() && !owner.is_null() && IsIconic(owner) == 0 {
        GetWindowRect(owner, &mut bounds);
    }
    (info.rcWork, bounds)
}

pub(super) unsafe fn dialog_frame(hwnd: HWND, dpi: i32) -> SIZE {
    let mut area = RECT::default();
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    AdjustWindowRectExForDpi(&mut area, style, 0, ex_style, dpi as u32);
    SIZE { cx: area.right - area.left, cy: area.bottom - area.top }
}

pub(super) unsafe fn position_dialog(
    hwnd: HWND,
    dpi: i32,
    width: i32,
    height: i32,
    work: RECT,
    bounds: RECT,
    moving: bool,
) {
    let frame = dialog_frame(hwnd, dpi);
    let width = width + frame.cx;
    let height = height + frame.cy;
    let (x, y) = if moving {
        (bounds.left, bounds.top)
    } else {
        ((bounds.left + bounds.right - width) / 2, (bounds.top + bounds.bottom - height) / 2)
    };
    SetWindowPos(
        hwnd,
        null_mut(),
        x.min(work.right - width).max(work.left),
        y.min(work.bottom - height).max(work.top),
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

unsafe fn layout(hwnd: HWND, context: *mut Modal<'_>, dpi: i32, suggested: Option<RECT>) -> HWND {
    let title = (*context).title;
    let message = (*context).message;
    let fields = (*context).fields;
    let buttons = (*context).buttons;
    let links = (*context).links;
    let default = (*context).default;
    let warning = (*context).warning;
    let centered = (*context).card.is_some();
    let initial = (*context).text_font.is_null();
    let instance = GetModuleHandleW(null());
    let scale = |value| value * dpi / 96;
    let heading = if centered {
        font(dpi, 20, 700)
    } else {
        font(dpi, 22, 600)
    };
    let normal = font(dpi, if centered { 14 } else { 16 }, 400);
    let title_text = wide(title);
    let body_text = wide(message);
    let margin = scale(20);
    let (top_margin, gap, button_height, bottom_margin) = if centered {
        (scale(22), scale(15), scale(32), scale(18))
    } else {
        (margin, scale(8), scale(30), margin)
    };
    let screen = GetDC(null_mut());
    let old_font = SelectObject(screen, normal);
    let extent = |value: &str| {
        let chars = wide(value);
        let mut size: SIZE = zeroed();
        GetTextExtentPoint32W(screen, chars.as_ptr(), (chars.len() - 1) as i32, &mut size);
        size.cx
    };
    let button_widths: Vec<i32> = buttons
        .iter()
        .map(|label| (extent(label) + scale(28)).max(scale(if centered { 160 } else { 92 })))
        .collect();
    let buttons_width = button_widths.iter().sum::<i32>() + gap * (buttons.len() as i32 - 1);
    let body_width = message.lines().map(extent).max().unwrap_or(0);
    SelectObject(screen, heading);
    let warning_size = if warning { scale(32) } else { 0 };
    let title_inset = if warning { warning_size + gap } else { 0 };
    let width = ((extent(title) + title_inset).max(body_width) + margin * 2)
        .clamp(scale(if centered { 380 } else { 320 }), scale(480))
        .max(buttons_width + margin * 2)
        .max(if fields.is_empty() { 0 } else { scale(440) });
    let text_width = width - margin * 2;
    let measure = |text: &[u16], available_width| {
        let mut area = RECT {
            left: 0,
            top: 0,
            right: available_width,
            bottom: 0,
        };
        DrawTextW(
            screen,
            text.as_ptr(),
            (text.len() - 1) as i32,
            &mut area,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        area.bottom
    };
    let title_height = measure(&title_text, text_width - title_inset).max(scale(if centered { 27 } else { 29 }));
    SelectObject(screen, normal);
    let body_height = if message.is_empty() {
        0
    } else if centered {
        measure(&body_text, text_width).max(scale(20))
    } else {
        measure(&body_text, text_width).max(scale(22)) + scale(4)
    };
    let link_height = scale(20);
    let link_gap = scale(4);
    let lead_widths: Vec<i32> = links.iter().map(|(lead, _, _)| extent(lead)).collect();
    let lead_link_padding = scale(16);
    let link_widths: Vec<i32> = links
        .iter()
        .map(|(lead, label, _)| {
            extent(label)
                + if lead.is_empty() {
                    scale(22)
                } else {
                    lead_link_padding
                }
        })
        .collect();
    SelectObject(screen, old_font);
    ReleaseDC(null_mut(), screen);

    let (work, bounds) = dialog_bounds(GetWindow(hwnd, GW_OWNER), suggested);
    let icon_height = if centered { scale(44) + gap } else { 0 };
    let header_line = title_height.max(warning_size);
    let header_height = top_margin + icon_height + header_line + gap;
    let links_height = link_height * links.len() as i32 + link_gap * links.len().saturating_sub(1) as i32;
    let footer = links_height + if centered {
        gap + scale(19) + 2 * bottom_margin + button_height
    } else {
        gap * 2 + button_height + bottom_margin
    };
    let input_height = fields.len() as i32 * scale(58);
    let available =
        (work.bottom - work.top - header_height - footer - input_height - scale(60)).max(scale(70));
    let scrolling = body_height > available;
    let height = header_height + body_height.min(available) + input_height + footer;
    let old_text = std::mem::replace(&mut (*context).text_font, normal);
    let old_heading = std::mem::replace(&mut (*context).heading, heading);
    (*context).positioning = true;
    position_dialog(hwnd, dpi, width, height, work, bounds, suggested.is_some());
    (*context).positioning = false;
    if let Some(card) = (*context).card.as_mut() {
        if !card.region.is_null() {
            DeleteObject(card.region);
        }
        let radius = scale(16);
        let region = CreateRoundRectRgn(0, 0, width, height, radius, radius);
        let window_region = CreateRoundRectRgn(0, 0, width, height, radius, radius);
        card.region = region;
        card.footer_top = height - 2 * bottom_margin - button_height;
        card.button_edge = scale(2);
        card.button_corner = scale(8);
        if SetWindowRgn(hwnd, window_region, 0) == 0 {
            DeleteObject(window_region);
        }
    }
    let replaced = if !initial && (*context).scrolling != scrolling {
        let old = GetDlgItem(hwnd, MESSAGE);
        let previous = GetWindow(old, GW_HWNDPREV);
        let focused = GetFocus() == old;
        DestroyWindow(old);
        Some((previous, focused, old))
    } else {
        None
    };
    (*context).scrolling = scrolling;
    let mut label = 1000;
    let mut place = |id, class, value, style, font, x, y, w, h| {
        let id = if id == 0 {
            label += 1;
            label
        } else {
            id
        };
        let existing = GetDlgItem(hwnd, id);
        let child = if existing.is_null() {
            control(hwnd, id, class, value, style | WS_VISIBLE, false)
        } else {
            existing
        };
        SendMessageW(child, WM_SETFONT, font as usize, 0);
        MoveWindow(child, x, y, w, h, 0);
        child
    };
    let static_style = 0x0080 | u32::from(centered);
    if centered {
        let size = scale(44);
        let icon = LoadImageW(
            instance,
            super::APP_ICON,
            IMAGE_ICON,
            size,
            size,
            LR_SHARED,
        );
        let child = place(
            0,
            "Static",
            "",
            3,
            normal,
            (width - size) / 2,
            top_margin,
            size,
            size,
        );
        SendMessageW(child, STM_SETICON, icon as usize, 0);
    }
    if warning {
        let icon = LoadImageW(null_mut(), IDI_WARNING, IMAGE_ICON, warning_size, warning_size, LR_SHARED);
        let y = top_margin + (header_line - warning_size) / 2;
        let child = place(0, "Static", "", 3, normal, margin, y, warning_size, warning_size);
        SendMessageW(child, STM_SETICON, icon as usize, 0);
    }
    place(
        0,
        "Static",
        title,
        static_style,
        heading,
        margin + title_inset,
        top_margin + icon_height + (header_line - title_height) / 2,
        text_width - title_inset,
        title_height,
    );
    let message_control = if scrolling {
        place(
            MESSAGE,
            "Edit",
            message,
            WS_TABSTOP | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            normal,
            margin,
            header_height,
            text_width,
            available,
        )
    } else {
        place(
            MESSAGE,
            "Static",
            message,
            static_style,
            normal,
            margin,
            header_height,
            text_width,
            body_height,
        )
    };
    let mut link_y = header_height + body_height.min(available) + gap;
    for (index, field) in fields.iter().enumerate() {
        let check = if let Some(enabled) = field.enabled {
            let check = place(
                (FIRST_CHECK + index) as i32,
                "Button",
                field.label,
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                normal,
                margin,
                link_y,
                text_width,
                scale(21),
            );
            if initial {
                super::checkbox(check, enabled);
                let color = &(*context).color;
                super::checks::tint_button(check, (*context).dark, color.accent, color.on_accent);
            }
            check
        } else {
            place(
                0,
                "Static",
                field.label,
                static_style,
                normal,
                margin,
                link_y,
                text_width,
                scale(21),
            );
            null_mut()
        };
        let edit = place(
            (400 + index) as i32,
            "Edit",
            &field.value,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            normal,
            margin,
            link_y + scale(23),
            text_width,
            scale(26),
        );
        if initial {
            EnableWindow(edit, field.enabled.unwrap_or(true) as i32);
            (*context).inputs.push((check, edit));
        }
        link_y += scale(58);
    }
    for (index, ((lead, label, _), (&width_link, &lead_width))) in
        links.iter().zip(link_widths.iter().zip(&lead_widths)).enumerate()
    {
        let mut left = if centered { (width - width_link) / 2 } else { margin - scale(11) };
        if !lead.is_empty() {
            let combined_width = lead_width + width_link - lead_link_padding;
            let lead_left = (width - combined_width) / 2;
            place(
                0,
                "Static",
                lead,
                0x0080 | 0x0200,
                normal,
                lead_left,
                link_y,
                lead_width,
                link_height,
            );
            left = lead_left + lead_width - lead_link_padding / 2;
        }
        place(
            (FIRST_LINK + index) as i32,
            "Button",
            label,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            normal,
            left,
            link_y,
            width_link,
            link_height,
        );
        link_y += link_height + link_gap;
    }
    let mut left = if centered {
        (width - buttons_width) / 2
    } else {
        width - buttons_width - margin
    };
    let mut focus = message_control;
    for (index, (&label, &button_width)) in buttons.iter().zip(&button_widths).enumerate() {
        let button = place(
            (FIRST_BUTTON + index) as i32,
            "Button",
            label,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            normal,
            left,
            height - bottom_margin - button_height,
            button_width,
            button_height,
        );
        if index == default {
            focus = button;
        }
        left += button_width + gap;
    }
    if let Some((previous, focused, old)) = replaced {
        SetWindowPos(message_control, previous, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        if (*context).saved_focus == old {
            (*context).saved_focus = focus;
        }
        if focused {
            SetFocus(focus);
        }
    }
    if !initial {
        DeleteObject(old_text);
        DeleteObject(old_heading);
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
        );
    }
    focus
}

pub(super) unsafe fn try_show(
    owner: HWND,
    title: &str,
    message: &str,
    buttons: &[&str],
    dark: bool,
    kind: Kind<'_>,
    fields: &mut [Field<'_>],
) -> std::io::Result<Option<usize>> {
    let wait = match &kind {
        Kind::Waiting(check) => Some(*check),
        _ => None,
    };
    let warning = matches!(&kind, Kind::Warning(..));
    let (links, link_lang) = match &kind {
        Kind::About(card) => (card.links, Some(card.lang)),
        Kind::Warning(lang, links) => (*links, Some(*lang)),
        _ => (&[][..], None),
    };
    let (default, card, seconds) = match kind {
        Kind::Buttons(default) => (default, None, None),
        Kind::Waiting(_) | Kind::Warning(..) => (0, None, None),
        Kind::Countdown(seconds) => (1, None, Some(seconds)),
        Kind::About(card) => (0, Some(card), None),
    };
    let centered = card.is_some();
    let class = wide("brobocopy.dialog");
    let instance = GetModuleHandleW(null());
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    });
    let (work, _) = dialog_bounds(owner, None);
    let style = WS_POPUP | WS_CLIPCHILDREN | if centered { 0 } else { WS_CAPTION | WS_SYSMENU };
    let ex_style = WS_EX_CONTROLPARENT | if centered { 0 } else { WS_EX_DLGMODALFRAME };
    let caption = wide(card.as_ref().map_or("bRoboCopy", |card| card.caption));
    let hwnd = CreateWindowExW(
        ex_style,
        class.as_ptr(),
        caption.as_ptr(),
        style,
        work.left,
        work.top,
        1,
        1,
        owner,
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(std::io::Error::last_os_error());
    }

    let mut color = Palette::new(dark);
    let card_style = centered.then(|| {
        std::mem::swap(&mut color.paper, &mut color.face);
        CardStyle {
            footer_top: 0,
            footer_fill: CreateSolidBrush(color.face),
            outline: CreateSolidBrush(color.line),
            region: null_mut(),
            button_edge: 0,
            button_corner: 0,
        }
    });
    let fill = CreateSolidBrush(color.paper);
    let mut modal = Modal {
        inputs: Vec::new(),
        saved_focus: null_mut(),
        positioning: false,
        done: false,
        choice: None,
        default,
        title,
        message,
        fields,
        buttons,
        dark,
        warning,
        heading: null_mut(),
        text_font: null_mut(),
        scrolling: false,
        fill,
        color,
        card: card_style,
        link_color: if dark {
            rgb(143, 218, 135)
        } else {
            rgb(12, 105, 14)
        },
        link_lang,
        links,
    };
    let context = std::ptr::addr_of_mut!(modal);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, context as isize);
    let dark = i32::from(dark);
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&dark as *const i32).cast(),
        size_of::<i32>() as u32,
    );
    let mut focus = layout(hwnd, context, GetDpiForWindow(hwnd).max(96) as i32, None);
    let old_focus = GetFocus();
    let frozen = freeze_lists(owner);
    let restore = !owner.is_null() && EnableWindow(owner, 0) == 0;
    ShowWindow(hwnd, SW_SHOW);
    if let Some(&(check, edit)) = modal.inputs.first() {
        focus = if check.is_null() { edit } else { check };
    }
    SetFocus(focus);
    if let Some(&(_, edit)) = modal.inputs.first() {
        if focus == edit {
            SendMessageW(edit, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
        }
    }
    let started = std::time::Instant::now();
    let original = message;
    if seconds.is_some() || wait.is_some() {
        SetTimer(hwnd, 2, 200, None);
    }
    let mut remaining = seconds;
    let mut message: MSG = zeroed();
    loop {
        let received = GetMessageW(&mut message, null_mut(), 0, 0);
        if received <= 0 {
            if received == 0 {
                PostQuitMessage(message.wParam as i32);
            }
            break;
        }
        if message.hwnd == hwnd && message.message == WM_TIMER {
            if let Some(total) = seconds {
                let left = total.saturating_sub(started.elapsed().as_secs());
                if left == 0 {
                    (*context).choice = Some(0);
                    break;
                }
                if remaining != Some(left) {
                    let value = original.replacen(&format!("{total} s"), &format!("{left} s"), 1);
                    super::set_text(GetDlgItem(hwnd, MESSAGE), &value);
                    remaining = Some(left);
                }
            }
        }
        if message.message == WM_KEYDOWN
            && (message.hwnd == hwnd || IsChild(hwnd, message.hwnd) != 0)
        {
            let key = message.wParam as u16;
            if key == VK_ESCAPE {
                (*context).done = true;
            } else if key == VK_RETURN {
                let selected = GetDlgCtrlID(GetFocus()) as usize;
                let id = if selected >= FIRST_BUTTON && selected < FIRST_LINK + links.len() {
                    selected
                } else {
                    FIRST_BUTTON + default
                };
                (*context).accept(hwnd, id);
            } else if IsDialogMessageW(hwnd, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        } else if IsDialogMessageW(hwnd, &message) == 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        if (*context).done {
            if wait.is_some() {
                (*context).choice = None;
            }
            break;
        }
        if wait.is_some_and(crate::release_ui::Check::is_finished) {
            (*context).choice = Some(0);
            break;
        }
    }
    if restore {
        EnableWindow(owner, 1);
    }
    let choice = modal.choice;
    let values = (choice == Some(0)).then(|| {
        modal.inputs.iter().map(|&(check, edit)| {
            (text(edit), (!check.is_null()).then(|| super::checked(check)))
        }).collect::<Vec<_>>()
    });
    DestroyWindow(hwnd);
    thaw_lists(&frozen);
    if restore {
        SetFocus(if old_focus.is_null() {
            owner
        } else {
            old_focus
        });
    }
    DeleteObject(fill);
    if let Some(card) = modal.card {
        DeleteObject(card.footer_fill);
        DeleteObject(card.outline);
        DeleteObject(card.region);
    }
    DeleteObject(modal.text_font);
    DeleteObject(modal.heading);
    if let Some(values) = values {
        for (field, (value, enabled)) in fields.iter_mut().zip(values) {
            field.value = value;
            field.enabled = enabled;
        }
    }
    Ok(choice)
}
