// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::core::{GUID, HRESULT, PWSTR};
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{
    Common::COMDLG_FILTERSPEC, DefSubclassProc, FileOpenDialog, FileSaveDialog,
    SHCreateItemFromParsingName, SetWindowSubclass, ShellExecuteW, FOS_ALLOWMULTISELECT,
    FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub mod checks;
mod list_window;
mod modal;
pub use list_window::{edit_list, ListSpec};
pub use modal::Field;

pub const APP_ICON: *const u16 = std::ptr::without_provenance(1);

pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

pub const fn rgb(red: u32, green: u32, blue: u32) -> u32 {
    red | (green << 8) | (blue << 16)
}

pub unsafe fn accent_colors(dark: bool) -> (u32, u32) {
    let mut palette = [0u8; 32];
    let mut size = palette.len() as u32;
    let status = RegGetValueW(
        HKEY_CURRENT_USER,
        wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent").as_ptr(),
        wide("AccentPalette").as_ptr(),
        RRF_RT_REG_BINARY,
        null_mut(),
        palette.as_mut_ptr().cast(),
        &mut size,
    );
    let fallback = if dark {
        rgb(169, 198, 255)
    } else {
        rgb(36, 88, 181)
    };
    let foreground = if dark { 0 } else { rgb(255, 255, 255) };
    if status != 0 || size < 28 {
        return (fallback, foreground);
    }
    let shade = if dark { 4 } else { 16 };
    let channels = &palette[shade..shade + 3];
    let toward = if dark { 255 } else { 0 };
    let background = if dark {
        luminance(rgb(32, 39, 49))
    } else {
        1.0
    };
    let accent = (0..=50)
        .map(|step| {
            let channel =
                |index: usize| (u32::from(channels[index]) * (50 - step) + toward * step) / 50;
            rgb(channel(0), channel(1), channel(2))
        })
        .find(|&color| {
            let value = luminance(color);
            (value.max(background) + 0.05) / (value.min(background) + 0.05) >= 4.5
        })
        .unwrap_or(fallback);
    (accent, foreground)
}

fn luminance(color: u32) -> f64 {
    let channel = |shift: u32| {
        let value = f64::from((color >> shift) & 255) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(0) + 0.7152 * channel(8) + 0.0722 * channel(16)
}

pub unsafe fn control(
    owner: HWND,
    id: i32,
    class: &str,
    text: &str,
    flags: u32,
    edge: bool,
) -> HWND {
    CreateWindowExW(
        if edge { WS_EX_CLIENTEDGE } else { 0 },
        wide(class).as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_CLIPSIBLINGS | flags,
        0,
        0,
        0,
        0,
        owner,
        id as _,
        GetModuleHandleW(null()),
        null(),
    )
}

pub unsafe fn set_text(hwnd: HWND, text: &str) {
    SetWindowTextW(hwnd, wide(text).as_ptr());
}

const EM_SETBKGNDCOLOR: u32 = WM_USER + 67;
const EM_SETCHARFORMAT: u32 = WM_USER + 68;
const CFM_COLOR: u32 = 0x40000000;
const SCF_ALL: usize = 4;

#[repr(C)]
struct CharFormat {
    size: u32,
    mask: u32,
    effects: u32,
    height: i32,
    offset: i32,
    color: u32,
    charset: u8,
    pitch: u8,
    face: [u16; 32],
}

pub unsafe fn detail_colors(hwnd: HWND, background: u32, foreground: u32) {
    SendMessageW(hwnd, EM_SETBKGNDCOLOR, 0, background as isize);
    let format = CharFormat {
        size: size_of::<CharFormat>() as u32,
        mask: CFM_COLOR,
        color: foreground,
        ..zeroed()
    };
    SendMessageW(
        hwnd,
        EM_SETCHARFORMAT,
        SCF_ALL,
        (&format as *const CharFormat) as isize,
    );
}

pub unsafe fn text(hwnd: HWND) -> String {
    let mut value = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
    let len = GetWindowTextW(hwnd, value.as_mut_ptr(), value.len() as i32);
    String::from_utf16_lossy(&value[..len as usize])
}

pub unsafe fn font(dpi: i32, size: i32, weight: i32) -> HFONT {
    font_named(dpi, size, weight, "Segoe UI")
}

pub unsafe fn font_named(dpi: i32, size: i32, weight: i32, face: &str) -> HFONT {
    CreateFontW(
        -size * dpi / 96,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        DEFAULT_PITCH as u32,
        wide(face).as_ptr(),
    )
}

pub unsafe fn theme_menu(dark: bool) {
    let module = GetModuleHandleW(wide("uxtheme.dll").as_ptr());
    if module.is_null() {
        return;
    }
    if let Some(address) = GetProcAddress(module, 135usize as *const u8) {
        let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(address);
        mode(if dark { 2 } else { 3 });
    }
    if let Some(address) = GetProcAddress(module, 136usize as *const u8) {
        let refresh: unsafe extern "system" fn() = std::mem::transmute(address);
        refresh();
    }
}

pub unsafe fn add_column(list: HWND, index: usize, name: &str) {
    let mut name = wide(name);
    let mut column: LVCOLUMNW = zeroed();
    column.mask = LVCF_TEXT | LVCF_WIDTH;
    column.cx = 100;
    column.pszText = name.as_mut_ptr();
    SendMessageW(
        list,
        LVM_INSERTCOLUMNW,
        index,
        (&column as *const LVCOLUMNW) as isize,
    );
}

pub unsafe fn set_up_job_columns(list: HWND) {
    let header = list_header(list);
    let style = GetWindowLongW(header, GWL_STYLE);
    SetWindowLongW(header, GWL_STYLE, style | HDS_NOSIZING as i32);
}

pub unsafe fn list_header(list: HWND) -> HWND {
    SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND
}

unsafe fn set_list_column_widths<const N: usize>(list: HWND, widths: [i32; N]) {
    let previous: [i32; N] =
        std::array::from_fn(|i| SendMessageW(list, LVM_GETCOLUMNWIDTH, i, 0) as i32);
    for grow in [false, true] {
        for (index, (old, new)) in previous.into_iter().zip(widths).enumerate() {
            if old != new && (new > old) == grow {
                SendMessageW(list, LVM_SETCOLUMNWIDTH, index, new as isize);
            }
        }
    }
}

unsafe fn client_width(list: HWND) -> i32 {
    let mut client: RECT = zeroed();
    GetClientRect(list, &mut client);
    client.right
}

pub unsafe fn fit_job_columns(list: HWND, dpi: i32) {
    let available = client_width(list);
    let mode = (112 * dpi / 96).min(available / 6);
    let last = (230 * dpi / 96).min(available / 4);
    let flexible = (available - mode - last).max(3);
    let name = flexible * 34 / 100;
    let source = (flexible - name) / 2;
    set_list_column_widths(list, [name, mode, source, flexible - name - source, last]);
}

pub unsafe fn fit_history_columns(list: HWND, dpi: i32) {
    let available = client_width(list);
    let [symbol, time, length, log] = [40, 150, 76, 104].map(|width| width * dpi / 96);
    let flexible = (available - symbol - time - length - log).max(2);
    let name = flexible * 38 / 100;
    set_list_column_widths(
        list,
        [symbol, time, name, flexible - name, length, log],
    );
}

pub unsafe fn fit_preview_columns(list: HWND, dpi: i32) {
    let available = client_width(list);
    let [copy, replace, delete, remove] = [76, 76, 142, 154].map(|width| width * dpi / 96);
    let flexible = available - copy - replace - delete - remove;
    if flexible > 1 {
        let name = flexible * 3 / 5;
        set_list_column_widths(list, [name, copy, replace, delete, remove, flexible - name]);
    }
}

pub fn mouse_point(position: LPARAM) -> POINT {
    POINT {
        x: position as i16 as i32,
        y: (position >> 16) as i16 as i32,
    }
}

pub unsafe fn tooltip_theme(tooltip: HWND, dark: bool) {
    if tooltip.is_null() {
        return;
    }
    SetWindowTheme(
        tooltip,
        wide(if dark { "DarkMode_Explorer" } else { "Explorer" }).as_ptr(),
        null(),
    );
}

pub unsafe fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 32];
    let length = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
    String::from_utf16_lossy(&name[..length as usize])
}

// The sunken edge has no dark variant and stays white, the thin border follows the dark theme.
pub unsafe fn frame_theme(hwnd: HWND, dark: bool, dark_class: &str) {
    let toggle = |index, flag: u32, on: bool| {
        let flags = GetWindowLongW(hwnd, index) as u32;
        SetWindowLongW(hwnd, index, if on { flags | flag } else { flags & !flag } as i32);
    };
    toggle(GWL_EXSTYLE, WS_EX_CLIENTEDGE, !dark);
    toggle(GWL_STYLE, WS_BORDER, dark);
    SetWindowTheme(hwnd, wide(if dark { dark_class } else { "Explorer" }).as_ptr(), null());
    SetWindowPos(
        hwnd,
        null_mut(),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
}

pub unsafe fn header_theme(list: HWND, dark: bool) {
    let header = list_header(list);
    SetWindowTheme(
        header,
        wide(if dark {
            "DarkMode_ItemsView"
        } else {
            "ItemsView"
        })
        .as_ptr(),
        null(),
    );
    SetWindowSubclass(list, Some(list_message), 1, 0);
    let columns = SendMessageW(header, HDM_GETITEMCOUNT, 0, 0);
    for index in 0..columns {
        let mut item: HDITEMW = zeroed();
        item.mask = HDI_FORMAT;
        if SendMessageW(
            header,
            HDM_GETITEMW,
            index as usize,
            (&mut item as *mut HDITEMW) as isize,
        ) != 0
        {
            if dark {
                item.fmt |= HDF_OWNERDRAW;
            } else {
                item.fmt &= !HDF_OWNERDRAW;
            }
            SendMessageW(
                header,
                HDM_SETITEMW,
                index as usize,
                (&item as *const HDITEMW) as isize,
            );
        }
    }
}

pub unsafe fn pass_tab(hwnd: HWND) {
    SetWindowSubclass(hwnd, Some(tab_message), 7, 0);
}

unsafe extern "system" fn tab_message(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let result = DefSubclassProc(hwnd, message, w, l);
    if message != WM_GETDLGCODE {
        return result;
    }
    let tab = l != 0 && (*(l as *const MSG)).wParam == windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_TAB as usize;
    if tab {
        result & !((DLGC_WANTTAB | DLGC_WANTALLKEYS | DLGC_WANTMESSAGE) as LRESULT)
    } else {
        result & !(DLGC_WANTTAB as LRESULT)
    }
}

unsafe extern "system" fn list_message(
    list: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_DRAWITEM && l != 0 {
        let draw = &*(l as *const DRAWITEMSTRUCT);
        if draw.CtlType == ODT_HEADER {
            let mut label = [0u16; 256];
            let mut header = HDITEMW {
                mask: HDI_TEXT,
                pszText: label.as_mut_ptr(),
                cchTextMax: label.len() as i32,
                ..zeroed()
            };
            SendMessageW(
                draw.hwndItem,
                HDM_GETITEMW,
                draw.itemID as usize,
                (&mut header as *mut HDITEMW) as isize,
            );
            let font = SendMessageW(list, WM_GETFONT, 0, 0) as HFONT;
            draw_cell(draw, &mut label, font, rgb(238, 243, 251), rgb(32, 39, 49));
            return 1;
        }
    }
    DefSubclassProc(list, message, w, l)
}

pub unsafe fn draw_cell(
    draw: &DRAWITEMSTRUCT,
    label: &mut [u16],
    font: HFONT,
    foreground: u32,
    background: u32,
) {
    let brush = CreateSolidBrush(background);
    FillRect(draw.hDC, &draw.rcItem, brush);
    DeleteObject(brush);
    let previous = SelectObject(draw.hDC, font);
    SetBkMode(draw.hDC, TRANSPARENT as i32);
    SetTextColor(draw.hDC, foreground);
    let mut rect = RECT {
        left: draw.rcItem.left + 5,
        right: draw.rcItem.right - 4,
        ..draw.rcItem
    };
    let len = label
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(label.len());
    DrawTextW(
        draw.hDC,
        label.as_mut_ptr(),
        len as i32,
        &mut rect,
        DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
    if draw.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(draw.hDC, &draw.rcItem);
    }
    SelectObject(draw.hDC, previous);
}

pub unsafe fn add_row(list: HWND, index: usize, values: &[&str]) {
    for (column, value) in values.iter().enumerate() {
        let mut value = wide(value);
        let mut item: LVITEMW = zeroed();
        item.mask = LVIF_TEXT;
        item.iItem = index as i32;
        item.iSubItem = column as i32;
        item.pszText = value.as_mut_ptr();
        if column == 0 {
            SendMessageW(list, LVM_INSERTITEMW, 0, (&item as *const LVITEMW) as isize);
        } else {
            SendMessageW(
                list,
                LVM_SETITEMTEXTW,
                index,
                (&item as *const LVITEMW) as isize,
            );
        }
    }
}

pub unsafe fn add_group(list: HWND, id: i32, title: &str) {
    let mut title = wide(title);
    let group = LVGROUP {
        cbSize: size_of::<LVGROUP>() as u32,
        mask: LVGF_HEADER | LVGF_GROUPID,
        pszHeader: title.as_mut_ptr(),
        iGroupId: id,
        ..zeroed()
    };
    SendMessageW(
        list,
        LVM_INSERTGROUP,
        usize::MAX,
        (&group as *const LVGROUP) as isize,
    );
}

pub unsafe fn set_group_title(list: HWND, id: i32, title: &str) {
    let mut title = wide(title);
    let group = LVGROUP {
        cbSize: size_of::<LVGROUP>() as u32,
        mask: LVGF_HEADER,
        pszHeader: title.as_mut_ptr(),
        ..zeroed()
    };
    SendMessageW(
        list,
        LVM_SETGROUPINFO,
        id as usize,
        (&group as *const LVGROUP) as isize,
    );
}

pub unsafe fn add_grouped_row(list: HWND, index: usize, group: i32, values: &[&str]) {
    let mut name = wide(values[0]);
    let item = LVITEMW {
        mask: LVIF_TEXT | LVIF_GROUPID,
        iItem: index as i32,
        pszText: name.as_mut_ptr(),
        iGroupId: group,
        ..zeroed()
    };
    SendMessageW(list, LVM_INSERTITEMW, 0, (&item as *const LVITEMW) as isize);
    for (column, value) in values.iter().enumerate().skip(1) {
        set_cell(list, index, column, value);
    }
}

pub unsafe fn set_cell(list: HWND, index: usize, column: usize, value: &str) {
    let mut text = wide(value);
    let item = LVITEMW {
        iSubItem: column as i32,
        pszText: text.as_mut_ptr(),
        ..zeroed()
    };
    SendMessageW(
        list,
        LVM_SETITEMTEXTW,
        index,
        (&item as *const LVITEMW) as isize,
    );
}

pub unsafe fn sync_rows<const N: usize>(
    list: HWND,
    old: &mut Vec<[String; N]>,
    rows: Vec<[String; N]>,
) {
    for index in (rows.len()..old.len()).rev() {
        SendMessageW(list, LVM_DELETEITEM, index, 0);
    }
    for (index, row) in rows.iter().enumerate() {
        let Some(previous) = old.get(index) else {
            let values: [&str; N] = std::array::from_fn(|column| row[column].as_str());
            add_row(list, index, &values);
            continue;
        };
        for (column, value) in row.iter().enumerate() {
            if previous[column] != *value {
                set_cell(list, index, column, value);
            }
        }
    }
    *old = rows;
}

pub unsafe fn select(list: HWND, index: usize) {
    let item = LVITEMW {
        stateMask: LVIS_SELECTED | LVIS_FOCUSED,
        state: LVIS_SELECTED | LVIS_FOCUSED,
        ..zeroed()
    };
    SendMessageW(
        list,
        LVM_SETITEMSTATE,
        index,
        (&item as *const LVITEMW) as isize,
    );
    SendMessageW(list, LVM_ENSUREVISIBLE, index, 0);
}

pub unsafe fn selection(list: HWND) -> Option<usize> {
    let item = SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    (item >= 0).then_some(item as usize)
}

pub unsafe fn list_check(list: HWND, index: usize, checked: bool) {
    list_state(list, index, if checked { 2 } else { 1 });
}

pub unsafe fn list_state(list: HWND, index: usize, image: u32) {
    let item = LVITEMW {
        stateMask: LVIS_STATEIMAGEMASK,
        state: image << 12,
        ..zeroed()
    };
    SendMessageW(
        list,
        LVM_SETITEMSTATE,
        index,
        (&item as *const LVITEMW) as isize,
    );
}

pub unsafe fn checkbox(hwnd: HWND, checked: bool) {
    SendMessageW(
        hwnd,
        BM_SETCHECK,
        if checked {
            BST_CHECKED as usize
        } else {
            BST_UNCHECKED as usize
        },
        0,
    );
}

pub unsafe fn checked(hwnd: HWND) -> bool {
    SendMessageW(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}

pub unsafe fn combo_choose(hwnd: HWND, index: usize) {
    SendMessageW(hwnd, CB_SETCURSEL, index, 0);
}

pub unsafe fn combo_selected(hwnd: HWND) -> usize {
    SendMessageW(hwnd, CB_GETCURSEL, 0, 0).max(0) as usize
}

pub unsafe fn countdown(
    owner: HWND,
    title: &str,
    message: &str,
    buttons: &[&str],
    dark: bool,
    seconds: u64,
) -> bool {
    modal::show(
        owner,
        title,
        message,
        buttons,
        dark,
        modal::Kind::Countdown(seconds),
        &mut [],
    ) == Some(0)
}

pub unsafe fn dialog(
    owner: HWND,
    title: &str,
    message: &str,
    buttons: &[&str],
    default: usize,
    dark: bool,
) -> Option<usize> {
    modal::show(
        owner, title, message, buttons, dark, modal::Kind::Buttons(default), &mut [],
    )
}

pub unsafe fn try_dialog(
    title: &str,
    message: &str,
    buttons: &[&str],
    dark: bool,
) -> std::io::Result<Option<usize>> {
    modal::try_show(null_mut(), title, message, buttons, dark, modal::Kind::Buttons(0), &mut [])
}

pub unsafe fn warning_with_link(
    owner: HWND,
    title: &str,
    message: &str,
    buttons: &[&str],
    dark: bool,
    lang: brobocopy::model::Lang,
    (label, url): (&str, &str),
) -> Option<usize> {
    let links = [("", label, url)];
    modal::show(owner, title, message, buttons, dark, modal::Kind::Warning(lang, &links), &mut [])
}

pub unsafe fn wait(
    owner: HWND,
    title: &str,
    message: &str,
    buttons: &[&str],
    dark: bool,
    check: &crate::release_ui::Check,
) -> Option<usize> {
    modal::show(owner, title, message, buttons, dark, modal::Kind::Waiting(check), &mut [])
}

pub unsafe fn fields(
    owner: HWND,
    title: &str,
    message: &str,
    buttons: &[&str],
    dark: bool,
    fields: &mut [Field<'_>],
) -> bool {
    modal::show(owner, title, message, buttons, dark, modal::Kind::Buttons(0), fields) == Some(0)
}

unsafe fn shell_open(owner: HWND, value: *const u16) -> bool {
    ShellExecuteW(
        owner,
        wide("open").as_ptr(),
        value,
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as isize
        > 32
}

pub unsafe fn open_link(owner: HWND, address: &str) -> bool {
    crate::ui::has_https() && shell_open(owner, wide(address).as_ptr())
}

pub fn link_failed(lang: brobocopy::model::Lang) -> &'static str {
    lang.text("Der Link konnte nicht geöffnet werden.", "Could not open the link.")
}

pub unsafe fn open_path(owner: HWND, path: &Path) -> bool {
    let text: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    shell_open(owner, text.as_ptr())
}

pub unsafe fn about(owner: HWND, lang: brobocopy::model::Lang, dark: bool) {
    let links = [
        (
            "",
            lang.text("Quellcode und Updates", "Source code and updates"),
            "https://github.com/Bolle1987/brobocopy/releases",
        ),
        ("© 2027 ", "Bolle", "https://github.com/Bolle1987"),
        (
            "\u{2615} ",
            lang.text("Danke sagen", "Say thanks"),
            lang.text(
                "https://chris-boll.de/danke",
                "https://chris-boll.de/donate",
            ),
        ),
    ];
    let version = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ".",
        env!("CARGO_PKG_VERSION_MINOR")
    );
    modal::show(
        owner,
        &format!("bRoboCopy {version}"),
        lang.text(
            "Ordner kopieren, spiegeln und verschieben",
            "Copy, mirror, and move folders",
        ),
        &[lang.text("Schließen", "Close")],
        dark,
        modal::Kind::About(modal::Card {
            caption: lang.text("Über bRoboCopy", "About bRoboCopy"),
            links: &links,
            lang,
        }),
        &mut [],
    );
}

struct Com(*mut c_void);

impl Com {
    unsafe fn method<T>(&self, index: usize) -> T {
        let vtable = *self.0.cast::<*const *const c_void>();
        std::mem::transmute_copy(&*vtable.add(index))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { self.method::<unsafe extern "system" fn(*mut c_void) -> u32>(2)(self.0) };
    }
}

unsafe fn file_dialog(class: &GUID, iid: &GUID, flags: u32) -> Option<Com> {
    let mut pointer = null_mut();
    let status = CoCreateInstance(class, null_mut(), CLSCTX_INPROC_SERVER, iid, &mut pointer);
    if status < 0 || pointer.is_null() {
        return None;
    }
    let dialog = Com(pointer);
    let mut options = 0;
    dialog.method::<unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT>(10)(
        dialog.0,
        &mut options,
    );
    dialog.method::<unsafe extern "system" fn(*mut c_void, u32) -> HRESULT>(9)(
        dialog.0,
        options | flags | FOS_DONTADDTORECENT | FOS_FORCEFILESYSTEM,
    );
    Some(dialog)
}

pub unsafe fn pick_folder(owner: HWND) -> Option<String> {
    const IID: GUID = GUID::from_u128(0x42f85136_db7e_439c_85f1_e4075d135fc8);
    file_dialog(&FileOpenDialog, &IID, FOS_PICKFOLDERS)?.path(owner)
}

pub unsafe fn pick_paths(
    owner: HWND,
    title: &str,
    start: &str,
    folders: bool,
) -> Option<Vec<String>> {
    const IID: GUID = GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);
    const SHELL_ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
    let flags = if folders {
        FOS_PICKFOLDERS
    } else {
        FOS_FILEMUSTEXIST
    };
    let dialog = file_dialog(
        &FileOpenDialog,
        &IID,
        flags | FOS_ALLOWMULTISELECT | FOS_PATHMUSTEXIST,
    )?;
    dialog.string(17, title)?;
    let mut folder = null_mut();
    if !start.is_empty()
        && SHCreateItemFromParsingName(wide(start).as_ptr(), null_mut(), &SHELL_ITEM, &mut folder)
            >= 0
        && !folder.is_null()
    {
        let folder = Com(folder);
        dialog.method::<unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT>(12)(
            dialog.0, folder.0,
        );
    }
    dialog.show(owner)?;
    let items = dialog.object(27)?;
    let mut count = 0;
    (items.method::<unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT>(7)(
        items.0, &mut count,
    ) >= 0)
        .then_some(())?;
    let get =
        items.method::<unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT>(8);
    (0..count)
        .map(|index| {
            let mut item = null_mut();
            (get(items.0, index, &mut item) >= 0 && !item.is_null()).then_some(())?;
            Com(item).file_system_path()
        })
        .collect()
}

pub unsafe fn save_cmd(owner: HWND, title: &str, kind: &str, name: &str) -> Option<String> {
    save_file(owner, title, kind, name, "cmd", []).map(|(path, _)| path)
}

pub unsafe fn open_file(owner: HWND, title: &str, kind: &str, pattern: &str) -> Option<String> {
    const IID: GUID = GUID::from_u128(0x42f85136_db7e_439c_85f1_e4075d135fc8);
    let dialog = file_dialog(&FileOpenDialog, &IID, FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST)?;
    dialog.filter(kind, pattern)?;
    dialog.string(17, title)?;
    dialog.path(owner)
}

pub unsafe fn save_file<const N: usize>(
    owner: HWND,
    title: &str,
    kind: &str,
    name: &str,
    extension: &str,
    options: [&str; N],
) -> Option<(String, [bool; N])> {
    const IID: GUID = GUID::from_u128(0x84bccd23_5fde_4cdb_aea4_af64b83d78ab);
    let dialog = file_dialog(
        &FileSaveDialog,
        &IID,
        FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST,
    )?;
    dialog.filter(kind, &format!("*.{extension}"))?;
    for (slot, text) in [(15, name), (17, title), (22, extension)] {
        dialog.string(slot, text)?;
    }
    let mut checked = [false; N];
    let customize = if N == 0 {
        None
    } else {
        Some(dialog.customize(&options)?)
    };
    let path = dialog.path(owner)?;
    if let Some(customize) = customize {
        let state = customize
            .method::<unsafe extern "system" fn(*mut c_void, u32, *mut i32) -> HRESULT>(17);
        for (index, value) in checked.iter_mut().enumerate() {
            let mut selected = 0;
            (state(customize.0, index as u32 + 100, &mut selected) >= 0).then_some(())?;
            *value = selected != 0;
        }
    }
    Some((path, checked))
}

impl Com {
    unsafe fn filter(&self, kind: &str, pattern: &str) -> Option<()> {
        let kind = wide(kind);
        let pattern = wide(pattern);
        let filter = COMDLG_FILTERSPEC {
            pszName: kind.as_ptr(),
            pszSpec: pattern.as_ptr(),
        };
        let method = self.method::<unsafe extern "system" fn(
            *mut c_void,
            u32,
            *const COMDLG_FILTERSPEC,
        ) -> HRESULT>(4);
        (method(self.0, 1, &filter) >= 0).then_some(())
    }

    unsafe fn string(&self, slot: usize, value: &str) -> Option<()> {
        let method =
            self.method::<unsafe extern "system" fn(*mut c_void, *const u16) -> HRESULT>(slot);
        (method(self.0, wide(value).as_ptr()) >= 0).then_some(())
    }

    unsafe fn customize(&self, options: &[&str]) -> Option<Com> {
        const IID: GUID = GUID::from_u128(0xe6fdd21a_163f_4975_9c8c_a69f1ba37034);
        let mut pointer = null_mut();
        let query = self.method::<unsafe extern "system" fn(
            *mut c_void,
            *const GUID,
            *mut *mut c_void,
        ) -> HRESULT>(0);
        (query(self.0, &IID, &mut pointer) >= 0 && !pointer.is_null()).then_some(())?;
        let customize = Com(pointer);
        let add = customize
            .method::<unsafe extern "system" fn(*mut c_void, u32, *const u16, i32) -> HRESULT>(8);
        for (index, label) in options.iter().enumerate() {
            (add(pointer, index as u32 + 100, wide(label).as_ptr(), 1) >= 0).then_some(())?;
        }
        Some(customize)
    }

    unsafe fn show(&self, owner: HWND) -> Option<()> {
        (self.method::<unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT>(3)(self.0, owner)
            >= 0)
            .then_some(())
    }

    unsafe fn object(&self, slot: usize) -> Option<Com> {
        let mut pointer = null_mut();
        let get = self
            .method::<unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT>(slot);
        (get(self.0, &mut pointer) >= 0 && !pointer.is_null()).then(|| Com(pointer))
    }

    unsafe fn path(&self, owner: HWND) -> Option<String> {
        self.show(owner)?;
        self.object(20)?.file_system_path()
    }

    unsafe fn file_system_path(&self) -> Option<String> {
        let mut name: PWSTR = null_mut();
        let status = self
            .method::<unsafe extern "system" fn(*mut c_void, i32, *mut PWSTR) -> HRESULT>(5)(
            self.0,
            SIGDN_FILESYSPATH,
            &mut name,
        );
        if status < 0 || name.is_null() {
            return None;
        }
        let len = (0..).find(|index| *name.add(*index) == 0)?;
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
        CoTaskMemFree(name.cast());
        Some(path)
    }
}

pub unsafe fn copy_text(owner: HWND, value: &str) -> std::io::Result<()> {
    let units = wide(value);
    let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * size_of::<u16>());
    if memory.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let pointer = GlobalLock(memory).cast::<u16>();
    if pointer.is_null() {
        let error = std::io::Error::last_os_error();
        GlobalFree(memory);
        return Err(error);
    }
    std::ptr::copy_nonoverlapping(units.as_ptr(), pointer, units.len());
    GlobalUnlock(memory);
    if OpenClipboard(owner) == 0 {
        let error = std::io::Error::last_os_error();
        GlobalFree(memory);
        return Err(error);
    }
    let result =
        if EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT as u32, memory).is_null() {
            Ok(())
        } else {
            let error = std::io::Error::last_os_error();
            GlobalFree(memory);
            Err(error)
        };
    CloseClipboard();
    result
}

pub unsafe fn paste_lines(owner: HWND) -> Vec<String> {
    if IsClipboardFormatAvailable(CF_UNICODETEXT as u32) == 0 || OpenClipboard(owner) == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let memory = GetClipboardData(CF_UNICODETEXT as u32);
    let pointer = if memory.is_null() {
        null_mut()
    } else {
        GlobalLock(memory).cast::<u16>()
    };
    if !pointer.is_null() {
        let length = (0..).take_while(|&index| *pointer.add(index) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
        GlobalUnlock(memory);
        lines = text
            .lines()
            .map(|line| line.trim().trim_matches('"').trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();
    }
    CloseClipboard();
    lines
}

pub enum ButtonFace {
    Text,
    Copy,
    Edit,
    Delete,
}

unsafe fn draw_mask(dc: HDC, area: RECT, foreground: u32, background: u32, mask: &[u8; 64 * 64], size: i32) {
    const WIDTH: usize = 64;
    let foreground = foreground.to_le_bytes();
    let background = background.to_le_bytes();
    let pixels = mask.map(|coverage| {
        let coverage = u32::from(coverage);
        let channel = |index: usize| {
            (u32::from(foreground[index]) * coverage
                + u32::from(background[index]) * (255 - coverage)
                + 127)
                / 255
        };
        (channel(0) << 16) | (channel(1) << 8) | channel(2)
    });
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: WIDTH as i32,
            biHeight: -(WIDTH as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let saved = SaveDC(dc);
    if saved != 0 {
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
    }
    StretchDIBits(
        dc,
        (area.left + area.right - size) / 2,
        (area.top + area.bottom - size) / 2,
        size,
        size,
        0,
        0,
        WIDTH as i32,
        WIDTH as i32,
        pixels.as_ptr().cast(),
        &bitmap,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
    if saved != 0 {
        RestoreDC(dc, saved);
    }
}

pub unsafe fn draw_button(
    item: &DRAWITEMSTRUCT,
    font: HFONT,
    foreground: u32,
    background: u32,
    border: u32,
    face: ButtonFace,
) {
    let dc = item.hDC;
    let area = item.rcItem;
    let fill = CreateSolidBrush(background);
    let edge = CreateSolidBrush(border);
    FillRect(dc, &area, fill);
    FrameRect(dc, &area, edge);
    DeleteObject(edge);
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, foreground);
    let mut inside = RECT {
        left: area.left + 5,
        top: area.top + 2,
        right: area.right - 5,
        bottom: area.bottom - 2,
    };
    if matches!(face, ButtonFace::Copy) {
        let size = (area.bottom - area.top) / 3;
        let left = area.left + size;
        let top = (area.top + area.bottom - size) / 2;
        let rear = RECT {
            left,
            top: top - 2,
            right: left + size,
            bottom: top - 2 + size,
        };
        let front = RECT {
            left: left + 3,
            top: top + 2,
            right: left + size + 3,
            bottom: top + size + 2,
        };
        let ink = CreateSolidBrush(foreground);
        FrameRect(dc, &rear, ink);
        FillRect(dc, &front, fill);
        FrameRect(dc, &front, ink);
        DeleteObject(ink);
        inside.left = front.right + 2;
    }
    DeleteObject(fill);
    if matches!(face, ButtonFace::Edit | ButtonFace::Delete) {
        let (mask, width) = if matches!(face, ButtonFace::Edit) {
            (include_bytes!("../res/edit-64.mask"), 16)
        } else {
            (include_bytes!("../res/fluent/delete-64.mask"), 18)
        };
        let size = (area.right - area.left).min(area.bottom - area.top) * width / 28;
        draw_mask(dc, area, foreground, background, mask, size);
    } else {
        let mut caption = wide(&text(item.hwndItem));
        DrawTextW(
            dc,
            caption.as_mut_ptr(),
            (caption.len() - 1) as i32,
            &mut inside,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }
    if item.itemState & ODS_FOCUS != 0 {
        let mut focus = area;
        InflateRect(&mut focus, -3, -3);
        DrawFocusRect(dc, &focus);
    }
    SelectObject(dc, old);
}

pub enum Chevron {
    None,
    Menu,
}

pub const STOP_GLYPH: &str = "\u{e71a}";

pub struct CommandFace<'a> {
    pub font: HFONT,
    pub icon_font: HFONT,
    pub glyph: Option<&'a str>,
    pub label: bool,
    pub chevron: Chevron,
}

unsafe fn text_width(dc: HDC, font: HFONT, text: &[u16]) -> i32 {
    let old = SelectObject(dc, font);
    let mut extent = zeroed();
    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut extent);
    SelectObject(dc, old);
    extent.cx
}

unsafe fn draw_line(dc: HDC, mut text: Vec<u16>, font: HFONT, mut area: RECT, flags: u32) {
    let old = SelectObject(dc, font);
    DrawTextW(
        dc,
        text.as_mut_ptr(),
        text.len() as i32,
        &mut area,
        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | flags,
    );
    SelectObject(dc, old);
}

pub unsafe fn draw_command(
    item: &DRAWITEMSTRUCT,
    face: CommandFace<'_>,
    foreground: u32,
    background: u32,
    border: u32,
) {
    let dc = item.hDC;
    let area = item.rcItem;
    let dpi = GetDpiForWindow(item.hwndItem) as i32;
    let px = |n: i32| n * dpi / 96;
    let fill = CreateSolidBrush(background);
    let edge = CreateSolidBrush(border);
    FillRect(dc, &area, fill);
    FrameRect(dc, &area, edge);
    DeleteObject(edge);
    DeleteObject(fill);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, foreground);
    let mut content = RECT {
        left: area.left + px(10),
        right: area.right - px(10),
        ..area
    };
    let chevron: Vec<u16> = "\u{e70d}".encode_utf16().collect();
    match face.chevron {
        Chevron::None => {}
        Chevron::Menu => {
            let arrow = RECT {
                left: area.right - px(28),
                ..area
            };
            draw_line(dc, chevron, face.icon_font, arrow, DT_CENTER);
            content.right = arrow.left;
        }
    }
    let glyph: Vec<u16> = face.glyph.unwrap_or_default().encode_utf16().collect();
    let label: Vec<u16> = if face.label {
        text(item.hwndItem).encode_utf16().collect()
    } else {
        Vec::new()
    };
    let glyph_width = text_width(dc, face.icon_font, &glyph);
    let label_width = text_width(dc, face.font, &label);
    let gap = if glyph.is_empty() || label.is_empty() {
        0
    } else {
        px(7)
    };
    let total = glyph_width + gap + label_width;
    let mut x = if matches!(face.chevron, Chevron::Menu) {
        content.left
    } else if label.is_empty() {
        area.left + (area.right - area.left - total) / 2
    } else {
        content.left + ((content.right - content.left - total) / 2).max(0)
    };
    if face.glyph == Some(STOP_GLYPH) {
        let side = px(11);
        let top = (area.top + area.bottom - side) / 2;
        let left = x + (glyph_width - side) / 2;
        let ink = CreateSolidBrush(foreground);
        let square = RECT {
            left,
            top,
            right: left + side,
            bottom: top + side,
        };
        FillRect(dc, &square, ink);
        DeleteObject(ink);
        x += glyph_width + gap;
    } else if !glyph.is_empty() {
        let place = RECT {
            left: x,
            right: x + glyph_width,
            ..area
        };
        draw_line(dc, glyph, face.icon_font, place, DT_LEFT);
        x += glyph_width + gap;
    }
    if !label.is_empty() {
        let place = RECT {
            left: x,
            right: content.right,
            ..area
        };
        draw_line(dc, label, face.font, place, DT_LEFT);
    }
    draw_focus(item);
}

unsafe fn draw_focus(item: &DRAWITEMSTRUCT) {
    if item.itemState & ODS_FOCUS != 0
        && SendMessageW(item.hwndItem, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0
    {
        let mut focus = item.rcItem;
        InflateRect(&mut focus, -3, -3);
        DrawFocusRect(item.hDC, &focus);
    }
}

pub unsafe fn draw_tab(
    item: &DRAWITEMSTRUCT,
    font: HFONT,
    foreground: u32,
    background: u32,
    marker: Option<u32>,
) {
    let dc = item.hDC;
    let area = item.rcItem;
    let dpi = GetDpiForWindow(item.hwndItem) as i32;
    let fill = CreateSolidBrush(background);
    FillRect(dc, &area, fill);
    DeleteObject(fill);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, foreground);
    draw_line(
        dc,
        text(item.hwndItem).encode_utf16().collect(),
        font,
        area,
        DT_CENTER,
    );
    if let Some(color) = marker {
        let brush = CreateSolidBrush(color);
        let line = RECT {
            top: area.bottom - (2 * dpi / 96).max(2),
            ..area
        };
        FillRect(dc, &line, brush);
        DeleteObject(brush);
    }
    draw_focus(item);
}
