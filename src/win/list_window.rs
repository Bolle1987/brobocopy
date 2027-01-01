// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::modal::Palette;
use super::{
    add_column, add_row, control, draw_button, fields, font, paste_lines, pick_paths,
    tooltip_theme, wide, ButtonFace, Field,
};
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus, VK_CONTROL, VK_DELETE,
    VK_ESCAPE, VK_F2, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct ListSpec<'a> {
    pub title: &'a str,
    pub pick: &'a str,
    pub enter: &'a str,
    pub edit: &'a str,
    pub remove: &'a str,
    pub apply: &'a str,
    pub cancel: &'a str,
    pub add: &'a str,
    pub change: &'a str,
    pub enter_title: &'a str,
    pub edit_title: &'a str,
    pub field: &'a str,
    pub hint: &'a str,
    pub folders: bool,
    pub names_only: bool,
    pub start: String,
    pub dark: bool,
}

const LIST: usize = 10;
const PICK: usize = 11;
const ENTER: usize = 12;
const EDIT: usize = 13;
const REMOVE: usize = 14;
const APPLY: usize = 15;
const CANCEL: usize = 16;
const HINT: usize = 17;

struct State<'a> {
    spec: &'a ListSpec<'a>,
    entries: Vec<String>,
    list: HWND,
    font: HFONT,
    color: Palette,
    paper: HBRUSH,
    line: HBRUSH,
    footer_top: i32,
    work_height: i32,
    saved_focus: HWND,
    positioning: bool,
    done: bool,
    applied: bool,
}

impl State<'_> {
    unsafe fn selected(&self) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&index| {
                SendMessageW(self.list, LVM_GETITEMSTATE, index, LVIS_SELECTED as isize) != 0
            })
            .collect()
    }

    unsafe fn fill(&self, hwnd: HWND, select: &[usize]) {
        SendMessageW(self.list, WM_SETREDRAW, 0, 0);
        SendMessageW(self.list, LVM_DELETEALLITEMS, 0, 0);
        for (index, entry) in self.entries.iter().enumerate() {
            add_row(self.list, index, &[entry]);
        }
        for (position, &index) in select.iter().enumerate() {
            let state = if position == 0 {
                LVIS_SELECTED | LVIS_FOCUSED
            } else {
                LVIS_SELECTED
            };
            let item = LVITEMW {
                stateMask: state,
                state,
                ..zeroed()
            };
            SendMessageW(
                self.list,
                LVM_SETITEMSTATE,
                index,
                (&item as *const LVITEMW) as isize,
            );
        }
        if let Some(&last) = select.last() {
            SendMessageW(self.list, LVM_ENSUREVISIBLE, last, 0);
        }
        SendMessageW(self.list, WM_SETREDRAW, 1, 0);
        InvalidateRect(self.list, null(), 1);
        self.refresh(hwnd);
    }

    unsafe fn refresh(&self, hwnd: HWND) {
        let selected = self.selected().len();
        for (id, enabled) in [(EDIT, selected == 1), (REMOVE, selected > 0)] {
            let button = GetDlgItem(hwnd, id as i32);
            if (IsWindowEnabled(button) != 0) != enabled {
                EnableWindow(button, i32::from(enabled));
                InvalidateRect(button, null(), 0);
            }
        }
    }

    unsafe fn add(&mut self, hwnd: HWND, values: Vec<String>) {
        let mut added = Vec::new();
        for value in values {
            let value = value.trim().to_owned();
            if !value.is_empty() && !self.entries.contains(&value) {
                self.entries.push(value);
                added.push(self.entries.len() - 1);
            }
        }
        if !added.is_empty() {
            self.fill(hwnd, &added);
        }
    }

    unsafe fn input(&self, hwnd: HWND, title: &str, button: &str, value: String) -> Option<String> {
        let mut input = [Field {
            label: self.spec.field,
            value,
            enabled: None,
        }];
        let accepted = fields(
            hwnd,
            title,
            "",
            &[button, self.spec.cancel],
            self.spec.dark,
            &mut input,
        );
        let value = input[0].value.trim().to_owned();
        (accepted && !value.is_empty()).then_some(value)
    }

    unsafe fn edit(&mut self, hwnd: HWND) {
        let [index] = self.selected()[..] else {
            return;
        };
        let current = self.entries[index].clone();
        if let Some(value) = self.input(hwnd, self.spec.edit_title, self.spec.change, current) {
            if let Some(existing) = self.entries.iter().position(|entry| *entry == value) {
                if existing != index {
                    self.entries.remove(index);
                    let existing = self.entries.iter().position(|entry| *entry == value);
                    self.fill(hwnd, &existing.into_iter().collect::<Vec<_>>());
                }
            } else {
                self.entries[index] = value;
                self.fill(hwnd, &[index]);
            }
        }
        SetFocus(self.list);
    }

    unsafe fn remove(&mut self, hwnd: HWND) {
        let selected = self.selected();
        let Some(&first) = selected.first() else {
            return;
        };
        for &index in selected.iter().rev() {
            self.entries.remove(index);
        }
        let next = first.min(self.entries.len().saturating_sub(1));
        let select: Vec<usize> = (!self.entries.is_empty()).then_some(next).into_iter().collect();
        self.fill(hwnd, &select);
        SetFocus(self.list);
    }

    unsafe fn command(&mut self, hwnd: HWND, id: usize) {
        match id {
            PICK => {
                let title = self.spec.pick.trim_end_matches(['…', '.']);
                if let Some(paths) = pick_paths(hwnd, title, &self.spec.start, self.spec.folders) {
                    let values = if self.spec.names_only {
                        paths
                            .into_iter()
                            .filter_map(|path| {
                                Path::new(&path).file_name()?.to_str().map(str::to_owned)
                            })
                            .collect()
                    } else {
                        paths
                    };
                    self.add(hwnd, values);
                }
            }
            ENTER => {
                if let Some(value) =
                    self.input(hwnd, self.spec.enter_title, self.spec.add, String::new())
                {
                    self.add(hwnd, vec![value]);
                }
            }
            EDIT => self.edit(hwnd),
            REMOVE => self.remove(hwnd),
            APPLY => {
                self.applied = true;
                self.done = true;
            }
            CANCEL => self.done = true,
            id if id == IDCANCEL as usize => self.done = true,
            _ => {}
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let context = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State<'_>;
    if msg == WM_ACTIVATE && !context.is_null() {
        return super::modal::activate_dialog(hwnd, w, l, &raw mut (*context).saved_focus);
    }
    if msg == WM_DPICHANGED && !context.is_null() && l != 0 {
        if !(*context).positioning {
            layout(hwnd, context, (w & 0xffff) as i32, Some(*(l as *const RECT)));
        }
        return 0;
    }
    if matches!(msg, WM_MOVE | WM_SETTINGCHANGE | WM_DISPLAYCHANGE)
        && !context.is_null() && !(*context).positioning
    {
        let mut bounds = RECT::default();
        GetWindowRect(hwnd, &mut bounds);
        let (work, _) = super::modal::dialog_bounds(hwnd, Some(bounds));
        if work.bottom - work.top != (*context).work_height {
            layout(hwnd, context, GetDpiForWindow(hwnd).max(96) as i32, Some(bounds));
        }
    }
    let Some(state) = context.as_mut() else {
        return DefWindowProcW(hwnd, msg, w, l);
    };
    match msg {
        WM_CLOSE => {
            state.done = true;
            0
        }
        WM_COMMAND => {
            state.command(hwnd, w & 0xffff);
            0
        }
        WM_NOTIFY if l != 0 => {
            let header = &*(l as *const NMHDR);
            if header.hwndFrom == state.list {
                match header.code {
                    LVN_ITEMCHANGED => state.refresh(hwnd),
                    NM_DBLCLK if (*(l as *const NMITEMACTIVATE)).iItem >= 0 => state.edit(hwnd),
                    LVN_KEYDOWN => {
                        let key = (*(l as *const NMLVKEYDOWN)).wVKey;
                        let control = GetKeyState(VK_CONTROL as i32) < 0;
                        if key == VK_DELETE {
                            state.remove(hwnd);
                        } else if key == VK_F2 {
                            state.edit(hwnd);
                        } else if control && key == b'V' as u16 {
                            let lines = paste_lines(hwnd);
                            state.add(hwnd, lines);
                        } else if control && key == b'A' as u16 {
                            let item = LVITEMW {
                                stateMask: LVIS_SELECTED,
                                state: LVIS_SELECTED,
                                ..zeroed()
                            };
                            SendMessageW(
                                state.list,
                                LVM_SETITEMSTATE,
                                usize::MAX,
                                (&item as *const LVITEMW) as isize,
                            );
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_ERASEBKGND => {
            let mut area = zeroed();
            GetClientRect(hwnd, &mut area);
            FillRect(w as HDC, &area, state.paper);
            let separator = RECT {
                top: state.footer_top,
                bottom: state.footer_top + 1,
                ..area
            };
            FillRect(w as HDC, &separator, state.line);
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hint = GetDlgCtrlID(l as HWND) as usize == HINT;
            SetTextColor(
                w as HDC,
                if hint {
                    state.color.muted
                } else {
                    state.color.ink
                },
            );
            SetBkColor(w as HDC, state.color.paper);
            state.paper as LRESULT
        }
        WM_DRAWITEM if l != 0 => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            let color = &state.color;
            let (ink, fill, border) = if IsWindowEnabled(item.hwndItem) == 0 {
                (color.muted, color.paper, color.line)
            } else if item.CtlID as usize == APPLY {
                (color.on_accent, color.accent, color.accent)
            } else {
                (color.ink, color.face, color.line)
            };
            draw_button(item, state.font, ink, fill, border, ButtonFace::Text);
            1
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

unsafe fn layout(hwnd: HWND, context: *mut State<'_>, dpi: i32, suggested: Option<RECT>) {
    let spec = (*context).spec;
    let scale = |value: i32| value * dpi / 96;
    let text_font = font(dpi, 15, 400);
    let screen = GetDC(null_mut());
    let old_font = SelectObject(screen, text_font);
    let extent = |value: &str| {
        let chars = wide(value);
        let mut size: SIZE = zeroed();
        GetTextExtentPoint32W(screen, chars.as_ptr(), (chars.len() - 1) as i32, &mut size);
        size.cx
    };
    let margin = scale(16);
    let gap = scale(8);
    let button_height = scale(30);
    let side = [spec.pick, spec.enter, spec.edit, spec.remove]
        .iter()
        .map(|label| extent(label) + scale(28))
        .max()
        .unwrap_or(0)
        .max(scale(150));
    let footer_buttons = [spec.apply, spec.cancel].map(|label| (extent(label) + scale(28)).max(scale(96)));
    let width = scale(560).max(side + scale(260) + 2 * margin + gap);
    let list_width = width - 2 * margin - gap - side;
    let mut hint_text = wide(spec.hint);
    let mut hint_area = RECT {
        right: width - 2 * margin,
        ..zeroed()
    };
    DrawTextW(
        screen,
        hint_text.as_mut_ptr(),
        (hint_text.len() - 1) as i32,
        &mut hint_area,
        DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
    );
    SelectObject(screen, old_font);
    ReleaseDC(null_mut(), screen);
    let (work, bounds) = super::modal::dialog_bounds(GetWindow(hwnd, GW_OWNER), suggested);
    (*context).work_height = work.bottom - work.top;
    let footer_height = 2 * scale(12) + button_height;
    let fixed = 2 * margin + gap + hint_area.bottom + footer_height;
    let available = (*context).work_height - super::modal::dialog_frame(hwnd, dpi).cy - fixed;
    let list_height = available.clamp(4 * button_height + 3 * gap, scale(236));
    let hint_top = margin + list_height + gap;
    let footer_top = hint_top + hint_area.bottom + margin;
    let height = footer_top + footer_height;

    let previous = std::mem::replace(&mut (*context).font, text_font);
    (*context).footer_top = footer_top;
    (*context).positioning = true;
    super::modal::position_dialog(hwnd, dpi, width, height, work, bounds, suggested.is_some());
    (*context).positioning = false;
    let place = |id: usize, class: &str, value: &str, style: u32, edge: bool, x, y, w, h| {
        let child = if previous.is_null() {
            control(hwnd, id as i32, class, value, style | WS_VISIBLE, edge)
        } else {
            GetDlgItem(hwnd, id as i32)
        };
        SendMessageW(child, WM_SETFONT, text_font as usize, 0);
        MoveWindow(child, x, y, w, h, 0);
        child
    };
    let list = place(
        LIST,
        "SysListView32",
        "",
        WS_TABSTOP | LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SHOWSELALWAYS,
        true,
        margin,
        margin,
        list_width,
        list_height,
    );
    if previous.is_null() {
        (*context).list = list;
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as isize,
        );
        tooltip_theme(SendMessageW(list, LVM_GETTOOLTIPS, 0, 0) as HWND, spec.dark);
        add_column(list, 0, "");
        super::frame_theme(list, spec.dark, "DarkMode_Explorer");
        let palette = &(*context).color;
        SendMessageW(list, LVM_SETBKCOLOR, 0, palette.face as isize);
        SendMessageW(list, LVM_SETTEXTBKCOLOR, 0, palette.face as isize);
        SendMessageW(list, LVM_SETTEXTCOLOR, 0, palette.ink as isize);
    }
    let mut client = RECT::default();
    GetClientRect(list, &mut client);
    if GetWindowLongW(list, GWL_STYLE) as u32 & WS_VSCROLL == 0 {
        client.right -= GetSystemMetricsForDpi(SM_CXVSCROLL, dpi as u32);
    }
    SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, client.right as isize);
    let button = WS_TABSTOP | BS_OWNERDRAW as u32;
    for (index, (id, label)) in [
        (PICK, spec.pick),
        (ENTER, spec.enter),
        (EDIT, spec.edit),
        (REMOVE, spec.remove),
    ]
    .into_iter()
    .enumerate()
    {
        place(
            id,
            "Button",
            label,
            button,
            false,
            margin + list_width + gap,
            margin + index as i32 * (button_height + gap),
            side,
            button_height,
        );
    }
    place(
        HINT,
        "Static",
        spec.hint,
        0x0080,
        false,
        margin,
        hint_top,
        width - 2 * margin,
        hint_area.bottom,
    );
    let mut left = width - margin - footer_buttons.iter().sum::<i32>() - gap;
    for ((id, label), button_width) in [(APPLY, spec.apply), (CANCEL, spec.cancel)]
        .into_iter()
        .zip(footer_buttons)
    {
        place(
            id,
            "Button",
            label,
            button,
            false,
            left,
            footer_top + scale(12),
            button_width,
            button_height,
        );
        left += button_width + gap;
    }
    if !previous.is_null() {
        DeleteObject(previous);
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
        );
    }
}

pub unsafe fn edit_list(owner: HWND, spec: &ListSpec<'_>, entries: &[String]) -> Option<Vec<String>> {
    let class = wide("brobocopy.list");
    let instance = GetModuleHandleW(null());
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    });
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let ex_style = WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT;
    let (work, _) = super::modal::dialog_bounds(owner, None);
    let hwnd = CreateWindowExW(
        ex_style,
        class.as_ptr(),
        wide(spec.title).as_ptr(),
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
        return None;
    }
    let color = Palette::new(spec.dark);
    let mut state = State {
        spec,
        entries: entries.to_vec(),
        list: null_mut(),
        font: null_mut(),
        paper: CreateSolidBrush(color.paper),
        line: CreateSolidBrush(color.line),
        color,
        footer_top: 0,
        work_height: 0,
        saved_focus: null_mut(),
        positioning: false,
        done: false,
        applied: false,
    };
    let context = std::ptr::addr_of_mut!(state);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, context as isize);
    let dark = i32::from(spec.dark);
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&dark as *const i32).cast(),
        size_of::<i32>() as u32,
    );
    layout(hwnd, context, GetDpiForWindow(hwnd).max(96) as i32, None);
    (*context).fill(hwnd, &[]);
    let restore = EnableWindow(owner, 0) == 0;
    ShowWindow(hwnd, SW_SHOW);
    SetFocus(state.list);
    let mut message: MSG = zeroed();
    loop {
        let received = GetMessageW(&mut message, null_mut(), 0, 0);
        if received <= 0 {
            if received == 0 {
                PostQuitMessage(message.wParam as i32);
            }
            break;
        }
        if message.message == WM_KEYDOWN
            && (message.hwnd == hwnd || IsChild(hwnd, message.hwnd) != 0)
            && matches!(message.wParam as u16, VK_ESCAPE | VK_RETURN)
        {
            if message.wParam as u16 == VK_ESCAPE {
                (*context).done = true;
            } else {
                let focus = GetDlgCtrlID(GetFocus()) as usize;
                let id = if (PICK..=CANCEL).contains(&focus) {
                    focus
                } else {
                    APPLY
                };
                (*context).command(hwnd, id);
            }
        } else if IsDialogMessageW(hwnd, &message) == 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        if (*context).done {
            break;
        }
    }
    if restore {
        EnableWindow(owner, 1);
    }
    DestroyWindow(hwnd);
    DeleteObject(state.paper);
    DeleteObject(state.line);
    DeleteObject(state.font);
    state.applied.then_some(state.entries)
}
