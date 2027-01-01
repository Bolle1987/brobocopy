// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::win::{self, rgb, wide};
use brobocopy::engine::{self, Action, Preview};
use brobocopy::export;
use brobocopy::job_options::{JobOptions, Switch};
use brobocopy::model::{
    Appearance, Folders, Job, Lang, Language, Mode, Outcome, Report,
};
use brobocopy::store::{State, Store, TakeOver};
use std::cell::{Cell, RefCell};
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetActiveWindow, GetFocus, GetKeyState, IsWindowEnabled, SetFocus, VK_CONTROL,
    VK_F, VK_F1,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

mod advanced;
mod collections;
mod dock;
mod editor;
mod file_lists;
mod formats;
mod help;
pub(crate) use help::has_https;
mod jobs;
mod menu;
mod monitoring;
mod more;
mod options;
mod run_options;
mod search;
mod updates;
use advanced::*;
use dock::Tone;
use editor::*;
use file_lists::FileList;
use formats::{FORMATS, SAVE_RCJ};
use jobs::{JobPointer, ICON_TOOLS, JOB_DRAG, JOB_LIST_INPUT, MARKS_CHANGED};
use monitoring::*;
use search::*;
use updates::UpdateTexts;

const TAB_DETAILS: usize = 2;
const NEW: usize = 4;
const TAB_RUN: usize = 5;
const JOB_LIST: usize = 6;
const UP: usize = 7;
const DOWN: usize = 8;
const REMOVE: usize = 9;
const EDIT: usize = 12;
const TAB_HISTORY: usize = 13;
const STATUS_LEFT: usize = 14;
const STATUS_RIGHT: usize = 16;
const HISTORY_FILTER: usize = 18;
const NAME_LABEL: usize = 19;
const NAME_EDIT: usize = 20;
const FROM_LABEL: usize = 21;
const FROM_EDIT: usize = 22;
const FROM_PICK: usize = 23;
const TO_LABEL: usize = 24;
const TO_EDIT: usize = 25;
const TO_PICK: usize = 26;
const MODE_LABEL: usize = 27;
const MODE_COPY: usize = 28;
const FOLDERS_LABEL: usize = 29;
const FOLDERS_EDIT: usize = 30;
const CREATE: usize = 35;
const RETRIES_LABEL: usize = 36;
const RETRIES_EDIT: usize = 37;
const DELAY_LABEL: usize = 38;
const DELAY_EDIT: usize = 39;
const SAVE: usize = 40;
const DISCARD: usize = 41;
const TOGGLE_CHECKED: usize = 1;
const CHECK_ALL: usize = 900;
const UNCHECK_ALL: usize = 901;
const MARKED_TARGETS: usize = 910;
const MARKED_OPTIONS: usize = 911;
const MARKED_CHECK: usize = 912;
const MARKED_UNCHECK: usize = 913;
const MARKED_PREVIEW: usize = 914;
const MARKED_RUN: usize = 915;
const PREVIEW_LIST: usize = 42;
const CHANGE_TITLE: usize = 43;
const CHANGE_LIST: usize = 44;
const PREVIEW_STATUS: usize = 45;
const HISTORY_LIST: usize = 46;
const PROGRESS: usize = 47;
const COUNT: usize = 48;
const PREVIEW: usize = 49;
const RUN: usize = 50;
const STOP: usize = 51;
const BACK: usize = 52;
const RUN_SUMMARY: usize = 53;
const CREATE_TEXT: usize = 54;
const TAB_COMMAND: usize = 103;
const COMMAND_HINT: usize = 104;
const COMMAND_TEXT: usize = 105;
const COPY_COMMAND: usize = 106;
const SAVE_CMD: usize = 107;
const MORE: usize = 118;
const DUPLICATE: usize = 119;
const NEW_MONITOR: usize = 120;
const RUN_LOG: usize = 121;
const MAIN_MENU: usize = 122;
const NOTE_LABEL: usize = 31;
const NOTE_EDIT: usize = 32;
const EDITOR_VIEWPORT: usize = 17;
const LAST: usize = options::END;
const CONTROL_ID: usize = 1000;
const STATIC_LITERAL: u32 = 0x0080;
const STATIC_NOTIFY: u32 = 0x0100;
const STATIC_ELLIPSIS: u32 = 0x4000;
const STATIC_RIGHT: u32 = 0x0002;
const TABS: [usize; 4] = [TAB_DETAILS, TAB_COMMAND, TAB_RUN, TAB_HISTORY];
const STATUS_HEIGHT: i32 = 26;
const TAB_HEIGHT: i32 = 33;
const JOBS_CHROME: i32 = 42;
const COMPACT_FOOTER: i32 = 44;
const CONTENT_MARGIN: i32 = 14;
const EDITOR_FIELD_HEIGHT: i32 = 26;
const EDITOR_ROW_GAP: i32 = 6;
const TOOL_GAP: i32 = 13;

struct Theme {
    dark: bool,
    surface: u32,
    panel: u32,
    chrome: u32,
    line: u32,
    ink: u32,
    muted: u32,
    accent: u32,
    on_accent: u32,
    warning_text: u32,
    ok: u32,
    error: u32,
    faint: u32,
    mark: u32,
    highlight: u32,
}

fn mix(front: u32, back: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        let (a, b) = ((front >> shift) & 0xff, (back >> shift) & 0xff);
        ((a * percent + b * (100 - percent)) / 100) << shift
    };
    channel(0) | channel(8) | channel(16)
}

impl Theme {
    unsafe fn resolve(appearance: Appearance) -> Self {
        let mut use_light_theme = 1u32;
        let mut bytes = size_of::<u32>() as u32;
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut use_light_theme as *mut u32).cast(),
            &mut bytes,
        );
        let dark = appearance == Appearance::Dark
            || (appearance == Appearance::Windows && status == 0 && use_light_theme == 0);
        let (accent, on_accent) = win::accent_colors(dark);
        if dark {
            Self {
                dark: true,
                surface: rgb(24, 29, 36),
                panel: rgb(32, 39, 49),
                chrome: rgb(32, 42, 56),
                line: rgb(55, 67, 83),
                ink: rgb(238, 243, 251),
                muted: rgb(175, 190, 210),
                accent,
                on_accent,
                warning_text: rgb(255, 192, 141),
                ok: rgb(125, 211, 160),
                error: rgb(255, 138, 128),
                faint: rgb(96, 110, 128),
                mark: mix(accent, rgb(24, 29, 36), 22),
                highlight: rgb(112, 92, 24),
            }
        } else {
            Self {
                dark: false,
                surface: rgb(255, 255, 255),
                panel: rgb(243, 246, 250),
                chrome: rgb(233, 239, 247),
                line: rgb(217, 225, 236),
                ink: rgb(23, 30, 45),
                muted: rgb(69, 84, 106),
                accent,
                on_accent,
                warning_text: rgb(138, 64, 13),
                ok: rgb(31, 122, 68),
                error: rgb(179, 38, 30),
                faint: rgb(160, 170, 184),
                mark: mix(accent, rgb(255, 255, 255), 14),
                highlight: rgb(255, 231, 140),
            }
        }
    }

    unsafe fn brushes(&self) -> [HBRUSH; 5] {
        [self.surface, self.panel, self.chrome, self.line, self.mark]
            .map(|color| CreateSolidBrush(color))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Jobs,
    Preview,
}

#[derive(Clone, Copy)]
enum Edit {
    New,
    Existing(usize),
    Monitor(Option<usize>),
}

enum Event {
    Status(String),
    MonitorError(String),
    Progress(usize, usize, String),
    Preview(Vec<Preview>),
    Report(Box<Report>, Option<mpsc::Sender<()>>),
    SaveHistory,
    Finished(std::io::Result<()>),
}

struct Work {
    cancel: Arc<AtomicBool>,
    events: mpsc::Receiver<Event>,
}

const DIALOG_DPI: u32 = WM_APP + 46;

unsafe fn apply_dpi_bounds(hwnd: HWND, l: LPARAM) {
    let bounds = &*(l as *const RECT);
    SetWindowPos(
        hwnd,
        null_mut(),
        bounds.left,
        bounds.top,
        bounds.right - bounds.left,
        bounds.bottom - bounds.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

unsafe fn resize_dialog(hwnd: HWND, owner: HWND, w: WPARAM, l: LPARAM) -> LRESULT {
    apply_dpi_bounds(hwnd, l);
    SendMessageW(owner, DIALOG_DPI, w & 0xffff, hwnd as LPARAM);
    0
}

struct WindowFonts {
    dpi: i32,
    font_height: i32,
    normal_font: HFONT,
    normal_line_height: i32,
    job_font: HFONT,
    group_font: HFONT,
    mono_font: HFONT,
    heading_font: HFONT,
    title_font: HFONT,
    icon_font: HFONT,
}

impl WindowFonts {
    unsafe fn new(hwnd: HWND, dpi: i32) -> Self {
        let normal_font = win::font(dpi, 15, 400);
        let dc = GetDC(hwnd);
        let previous_font = SelectObject(dc, normal_font);
        let mut metrics: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, previous_font);
        ReleaseDC(hwnd, dc);
        let font_height = metrics.tmHeight.max(18 * dpi / 96);
        Self {
            dpi,
            font_height,
            normal_font,
            normal_line_height: (font_height * 96 + dpi - 1) / dpi,
            job_font: win::font(dpi, 13, 400),
            group_font: win::font(dpi, 13, 600),
            mono_font: win::font_named(dpi, 13, 400, "Consolas"),
            heading_font: win::font(dpi, 16, 600),
            title_font: win::font(dpi, 22, 600),
            icon_font: win::font_named(dpi, 16, 400, "Segoe MDL2 Assets"),
        }
    }
}

impl Drop for WindowFonts {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.normal_font);
            DeleteObject(self.job_font);
            DeleteObject(self.group_font);
            DeleteObject(self.mono_font);
            DeleteObject(self.heading_font);
            DeleteObject(self.title_font);
            DeleteObject(self.icon_font);
        }
    }
}

struct App {
    hwnd: HWND,
    lang: Lang,
    store: Store,
    data: State,
    controls: [HWND; LAST],
    main_fonts: WindowFonts,
    dialog_fonts: WindowFonts,
    theme: Theme,
    brushes: [HBRUSH; 5],
    job_pointer: JobPointer,
    view: View,
    dock_tab: usize,
    dock_area: Cell<RECT>,
    marks_pending: bool,
    pending_marks: RefCell<Option<Vec<String>>>,
    shown_ids: RefCell<Vec<String>>,
    history_all: bool,
    history_rows: RefCell<Vec<usize>>,
    last_run_cells: RefCell<Vec<(String, Tone)>>,
    run_lines: Vec<String>,
    run_totals: [u64; 2],
    run_counts_unknown: bool,
    run_finished: Option<(u64, bool)>,
    group_title: RefCell<String>,
    popup: Option<Popup>,
    job_index: Option<usize>,
    monitor_index: Option<usize>,
    preview_index: usize,
    editing: Option<Edit>,
    editor_window: HWND,
    mode_choice: usize,
    file_tip: HWND,
    section_tops: Cell<[i32; 6]>,
    active_section: Cell<usize>,
    section_jump: Cell<Option<usize>>,
    section_notes: RefCell<[String; 6]>,
    command_error: Cell<bool>,
    label_width: Cell<i32>,
    command_copied_at: Cell<Option<std::time::Instant>>,
    editor_footer: Cell<i32>,
    editor_order: RefCell<Vec<usize>>,
    editor_id: String,
    editor_scroll: Cell<i32>,
    editor_focus: Cell<HWND>,
    search_hits: Vec<search::Hit>,
    search_mark: Vec<usize>,
    dropped_change: Option<usize>,
    initial_editor: Option<editor::Snapshot>,
    file_lists: [Vec<String>; 3],
    previews: Vec<Preview>,
    work: Option<Work>,
    progress: String,
    activity: run_options::Activity,
    tray: run_options::Tray,
    countdown: bool,
    updates: updates::Updates,
    preview_summaries: RefCell<Vec<[String; 6]>>,
    preview_shown: Cell<Option<usize>>,
    close_when_done: bool,
    unattended: bool,
    exit_code: i32,
    history_failed: bool,
    command_copied: bool,
    menu_bar: HMENU,
    menus: [HMENU; 5],
    alt_used: bool,
    options_window: HWND,
    options_scroll: Cell<i32>,
    options_footer: Cell<i32>,
    options_focus: Cell<HWND>,
    options_pieces: RefCell<Vec<options::Piece>>,
    options_console_open: Cell<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Job(usize),
    Monitor(usize),
}

#[derive(Clone, Copy)]
enum PopupKind {
    HistoryFilter,
    Menu,
    Lists,
}

struct Popup {
    kind: PopupKind,
    menu: HMENU,
    flags: u32,
    at: POINT,
}

struct Layout<'a> {
    app: &'a App,
    visible: [bool; LAST],
    order: Vec<usize>,
    editor_origin: Option<(i32, i32)>,
    editor_bottom: i32,
    widest_label: i32,
    scroll: i32,
}

impl<'a> Layout<'a> {
    fn new(app: &'a App) -> Self {
        Self {
            app,
            visible: [false; LAST],
            order: Vec::new(),
            editor_origin: None,
            editor_bottom: 0,
            widest_label: 0,
            scroll: 0,
        }
    }

    unsafe fn apply(&self, include: impl Fn(usize) -> bool) {
        for id in (1..LAST).filter(|&id| include(id)) {
            let control = self.app.controls[id];
            if control.is_null() {
                continue;
            }
            if self.visible[id] != (GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE != 0) {
                ShowWindow(control, if self.visible[id] { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    unsafe fn place(&mut self, id: usize, x: i32, y: i32, w: i32, h: i32) {
        self.visible[id] = true;
        self.order.push(id);
        let dpi = self.app.fonts_for(id).dpi;
        let scale = |n| n * dpi / 96;
        let (offset_x, offset_y, shift) = if let Some((left, top)) = self.editor_origin {
            let height = if self.app.is_editor_combo(id) {
                EDITOR_FIELD_HEIGHT
            } else {
                h
            };
            self.editor_bottom = self.editor_bottom.max(y + height - top);
            (left, top, scale(self.app.editor_scroll.get()))
        } else {
            (0, 0, scale(self.scroll))
        };
        let left = scale(x - offset_x);
        let top = scale(y - offset_y) - shift;
        MoveWindow(
            self.app.controls[id],
            left,
            top,
            (scale(x - offset_x + w) - left).max(1),
            (scale(y - offset_y + h) - shift - top).max(1),
            0,
        );
    }

    unsafe fn columns(&self, id: usize, widths: &[i32]) {
        for (column, width) in widths.iter().enumerate() {
            SendMessageW(
                self.app.controls[id],
                LVM_SETCOLUMNWIDTH,
                column,
                (width * self.app.main_fonts.dpi / 96) as isize,
            );
        }
    }

    unsafe fn text_bottom(&mut self, id: usize, x: i32, y: i32, width: i32) -> i32 {
        let height = self
            .app
            .wrapped_height(id, width)
            .max(self.app.dialog_fonts.normal_line_height);
        self.place(id, x, y, width, height);
        y + height
    }

    unsafe fn grid_label(&mut self, label: usize, x: i32, y: i32) -> i32 {
        let top = y + (EDITOR_FIELD_HEIGHT - self.app.dialog_fonts.normal_line_height).max(0) / 2;
        self.widest_label = self.widest_label.max(self.app.control_text_width(label));
        self.text_bottom(label, x, top, self.app.label_width.get())
    }

    unsafe fn check_row(&mut self, check: usize, text: usize, x: i32, y: i32, width: i32) -> i32 {
        self.place(check, x, y, 19, self.app.dialog_fonts.normal_line_height);
        self.text_bottom(text, x + 22, y, width - 22) + EDITOR_ROW_GAP
    }

    unsafe fn footer_actions(&mut self, width: i32, footer: i32, buttons: &[(usize, i32)]) {
        let mut right = width - CONTENT_MARGIN;
        for &(id, width) in buttons.iter().rev() {
            self.place(id, right - width, footer + 8, width, 28);
            right -= width + 8;
        }
    }
}

impl App {
    fn tr<'a>(&self, de: &'a str, en: &'a str) -> &'a str {
        self.lang.text(de, en)
    }

    unsafe fn new(hwnd: HWND, store: Store, data: State) -> Self {
        let theme = Theme::resolve(data.preferences.appearance);
        let lang = data.preferences.language.resolve();
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let mut app = Self {
            hwnd,
            lang,
            store,
            job_index: None,
            monitor_index: None,
            data,
            controls: [null_mut(); LAST],
            main_fonts: WindowFonts::new(hwnd, dpi),
            dialog_fonts: WindowFonts::new(hwnd, dpi),
            brushes: theme.brushes(),
            theme,
            job_pointer: JobPointer::default(),
            view: View::Jobs,
            dock_tab: TAB_DETAILS,
            dock_area: Cell::new(RECT::default()),
            marks_pending: false,
            pending_marks: Default::default(),
            shown_ids: Default::default(),
            history_all: false,
            history_rows: Default::default(),
            last_run_cells: Default::default(),
            run_lines: Vec::new(),
            run_totals: [0; 2],
            run_counts_unknown: false,
            run_finished: None,
            group_title: Default::default(),
            popup: None,
            preview_index: 0,
            editing: None,
            editor_window: null_mut(),
            mode_choice: 0,
            file_tip: null_mut(),
            section_tops: Cell::new([0; 6]),
            active_section: Cell::new(0),
            section_jump: Cell::new(None),
            section_notes: Default::default(),
            command_error: Cell::new(false),
            label_width: Cell::new(150),
            command_copied_at: Cell::new(None),
            editor_footer: Cell::new(0),
            editor_order: Default::default(),
            editor_id: String::new(),
            editor_scroll: Cell::new(0),
            editor_focus: Cell::new(null_mut()),
            search_hits: Vec::new(),
            search_mark: Vec::new(),
            dropped_change: None,
            initial_editor: None,
            file_lists: Default::default(),
            previews: Vec::new(),
            work: None,
            progress: String::new(),
            activity: Default::default(),
            tray: run_options::Tray::Absent,
            countdown: false,
            updates: Default::default(),
            preview_summaries: Default::default(),
            preview_shown: Cell::new(None),
            close_when_done: false,
            unattended: false,
            exit_code: 0,
            history_failed: false,
            command_copied: false,
            menu_bar: null_mut(),
            menus: [null_mut(); 5],
            alt_used: false,
            options_window: null_mut(),
            options_scroll: Cell::new(0),
            options_footer: Cell::new(0),
            options_focus: Cell::new(null_mut()),
            options_pieces: Default::default(),
            options_console_open: Cell::new(false),
        };
        app.create();
        app.create_menu_bar();
        app.apply_theme();
        app.apply_fonts();
        app.render();
        app
    }

    unsafe fn create(&mut self) {
        macro_rules! add {
            ($id:ident, $kind:expr, $de:literal, $en:literal, $style:expr, $edge:expr) => {
                self.controls[$id] = win::control(
                    self.hwnd,
                    (CONTROL_ID + $id) as i32,
                    $kind,
                    self.tr($de, $en),
                    $style,
                    $edge,
                )
            };
        }
        let label = STATIC_LITERAL;
        let button = WS_TABSTOP | BS_OWNERDRAW as u32;
        let edit = WS_TABSTOP | ES_AUTOHSCROLL as u32;
        let check = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
        let combo = WS_TABSTOP
            | (CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32
            | WS_VSCROLL;
        let list = WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER;
        add!(TAB_DETAILS, "Button", "Details", "Details", button, false);
        add!(TAB_COMMAND, "Button", "Befehl", "Command", button, false);
        add!(TAB_RUN, "Button", "Lauf", "Run", button, false);
        add!(TAB_HISTORY, "Button", "Verlauf", "History", button, false);
        add!(HISTORY_FILTER, "Button", "", "", button, false);
        add!(STATUS_LEFT, "Static", "", "", label | STATIC_ELLIPSIS, false);
        add!(
            STATUS_RIGHT,
            "Static",
            "",
            "",
            label | STATIC_RIGHT,
            false
        );
        add!(RUN_SUMMARY, "Static", "", "", label | STATIC_ELLIPSIS, false);
        add!(RUN_LOG, "Static", "", "", label, false);
        self.create_monitor_controls(button, edit);
        add!(FORMATS, "Button", "", "", button, false);
        add!(EDIT, "Button", "Bearbeiten…", "Edit…", button, false);
        add!(
            DUPLICATE,
            "Button",
            "Duplizieren",
            "Duplicate",
            button,
            false
        );
        add!(
            SAVE_CMD,
            "Button",
            "Als CMD speichern…",
            "Save as CMD…",
            button,
            false
        );
        add!(
            SAVE_RCJ,
            "Button",
            "Als RCJ speichern…",
            "Save as RCJ…",
            button,
            false
        );
        add!(UP, "Button", "Nach oben", "Move up", button, false);
        add!(DOWN, "Button", "Nach unten", "Move down", button, false);
        add!(REMOVE, "Button", "Entfernen…", "Remove…", button, false);
        add!(NEW, "Button", "Neu…", "New…", button, false);
        add!(
            JOB_LIST,
            "SysListView32",
            "",
            "",
            list & !LVS_SINGLESEL,
            false
        );
        self.create_editor_sections(button);
        self.create_more(check, edit, combo);
        add!(NAME_LABEL, "Static", "Name", "Name", label, false);
        add!(NAME_EDIT, "Edit", "", "", edit, true);
        add!(NOTE_LABEL, "Static", "Bemerkung", "Note", label, false);
        add!(NOTE_EDIT, "Edit", "", "", edit, true);
        add!(FROM_LABEL, "Static", "Quelle", "Source", label, false);
        add!(FROM_EDIT, "Edit", "", "", edit, true);
        add!(
            FROM_PICK,
            "Button",
            "Durchsuchen…",
            "Browse…",
            button,
            false
        );
        add!(TO_LABEL, "Static", "Ziel", "Destination", label, false);
        add!(TO_EDIT, "Edit", "", "", edit, true);
        add!(TO_PICK, "Button", "Durchsuchen…", "Browse…", button, false);
        add!(MODE_LABEL, "Static", "Modus", "Mode", label, false);
        add!(MODE_COPY, "Button", "Kopieren", "Copy", button, false);
        add!(MODE_MIRROR, "Button", "Spiegeln", "Mirror", button, false);
        add!(MODE_MOVE, "Button", "Verschieben", "Move", button, false);
        add!(MOVE_TREE, "Button", "", "", check, false);
        add!(
            MOVE_TREE_TEXT,
            "Static",
            "Ordner ebenfalls verschieben /MOVE",
            "Also move folders /MOVE",
            label | STATIC_NOTIFY,
            false
        );
        add!(
            FOLDERS_LABEL,
            "Static",
            "Unterordner",
            "Subfolders",
            label,
            false
        );
        add!(FOLDERS_EDIT, "ComboBox", "", "", combo, false);
        self.create_file_lists(button);
        add!(CREATE, "Button", "", "", check, false);
        add!(
            CREATE_TEXT,
            "Static",
            "Fehlendes Ziel beim Ausführen anlegen",
            "Create a missing destination when running",
            label | STATIC_NOTIFY,
            false
        );
        add!(
            RETRIES_LABEL,
            "Static",
            "Wiederholungen",
            "Retries",
            label,
            false
        );
        add!(RETRIES_EDIT, "Edit", "", "", edit | ES_NUMBER as u32, true);
        add!(
            DELAY_LABEL,
            "Static",
            "Wartezeit in Sekunden",
            "Wait time in seconds",
            label,
            false
        );
        add!(DELAY_EDIT, "Edit", "", "", edit | ES_NUMBER as u32, true);
        self.create_advanced(edit, check, combo);
        add!(SAVE, "Button", "Speichern", "Save", button, false);
        add!(DISCARD, "Button", "Abbrechen", "Cancel", button, false);
        add!(PREVIEW_LIST, "SysListView32", "", "", list, false);
        add!(CHANGE_TITLE, "Static", "", "", label, false);
        add!(CHANGE_LIST, "SysListView32", "", "", list | LVS_OWNERDATA, false);
        add!(PREVIEW_STATUS, "Static", "", "", label, false);
        add!(HISTORY_LIST, "SysListView32", "", "", list, false);
        add!(PROGRESS, "msctls_progress32", "", "", PBS_MARQUEE, false);
        add!(COUNT, "Static", "", "", label | STATIC_ELLIPSIS, false);
        add!(BACK, "Button", "Zurück", "Back", button, false);
        add!(PREVIEW, "Button", "Vorschau", "Preview", button, false);
        add!(RUN, "Button", "Ausführen", "Run", button, false);
        add!(STOP, "Button", "Abbrechen…", "Cancel…", button, false);
        add!(MAIN_MENU, "Button", "Menü", "Menu", button, false);
        add!(COMMAND_HINT, "Static", "", "", label, false);
        add!(
            COMMAND_TEXT,
            "RICHEDIT50W",
            "",
            "",
            WS_TABSTOP | WS_VSCROLL | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32,
            false
        );
        add!(COPY_COMMAND, "Button", "Kopieren", "Copy", button, false);
        win::pass_tab(self.controls[COMMAND_TEXT]);
        for (id, labels) in [
            (
                JOB_LIST,
                vec![
                    self.tr("Auftrag", "Job"),
                    self.tr("Modus", "Mode"),
                    self.tr("Quelle", "Source"),
                    self.tr("Ziel", "Destination"),
                    self.tr("Letzter Lauf", "Last run"),
                ],
            ),
            (
                PREVIEW_LIST,
                vec![
                    self.tr("Auftrag", "Job"),
                    self.tr("Kopieren", "Copy"),
                    self.tr("Ersetzen", "Replace"),
                    self.tr("Im Ziel löschen", "Delete at destination"),
                    self.tr("Aus Quelle entfernen", "Remove from source"),
                    self.tr("Ziel", "Destination"),
                ],
            ),
            (
                CHANGE_LIST,
                vec![
                    self.tr("Aktion", "Action"),
                    self.tr("Relativer Pfad", "Relative path"),
                ],
            ),
            (
                HISTORY_LIST,
                vec![
                    "",
                    self.tr("Zeit", "Time"),
                    self.tr("Auftrag", "Job"),
                    self.tr("Ergebnis", "Result"),
                    self.tr("Dauer", "Duration"),
                    self.tr("Protokoll", "Log"),
                ],
            ),
        ] {
            let mask = LVS_EX_FULLROWSELECT
                | LVS_EX_DOUBLEBUFFER
                | if id == JOB_LIST { LVS_EX_CHECKBOXES } else { 0 };
            SendMessageW(
                self.controls[id],
                LVM_SETEXTENDEDLISTVIEWSTYLE,
                0,
                mask as isize,
            );
            for (column, label) in labels.iter().enumerate() {
                win::add_column(self.controls[id], column, label);
            }
        }
        win::set_up_job_columns(self.controls[JOB_LIST]);
        SendMessageW(self.controls[JOB_LIST], LVM_ENABLEGROUPVIEW, 1, 0);
        let mut previous: HWND = null_mut();
        for id in [
            FORMATS,
            NEW,
            EDIT,
            DUPLICATE,
            UP,
            DOWN,
            REMOVE,
            PREVIEW_LIST,
            CHANGE_LIST,
            BACK,
            PREVIEW,
            RUN,
            STOP,
            MAIN_MENU,
            JOB_LIST,
            TAB_DETAILS,
            TAB_COMMAND,
            TAB_RUN,
            TAB_HISTORY,
            COMMAND_TEXT,
            COPY_COMMAND,
            MON_EXPORT,
            SAVE_CMD,
            SAVE_RCJ,
            HISTORY_FILTER,
        ] {
            SetWindowPos(
                self.controls[id],
                previous,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            previous = self.controls[id];
        }
        self.set_up_job_input();
        SendMessageW(
            self.controls[NOTE_EDIT],
            EM_SETCUEBANNER,
            0,
            wide("optional").as_ptr() as isize,
        );
        for option in Folders::OPTIONS {
            let label = match option {
                Folders::Top => option.label(self.lang).to_owned(),
                Folders::NonEmpty => format!("{} /S", option.label(self.lang)),
                Folders::All => format!("{} /E", option.label(self.lang)),
            };
            SendMessageW(
                self.controls[FOLDERS_EDIT],
                CB_ADDSTRING,
                0,
                wide(&label).as_ptr() as isize,
            );
        }
        self.create_editor_window();
        self.create_options(button, combo);
    }

    fn fonts_for(&self, id: usize) -> &WindowFonts {
        if self.in_editor(id) || options::contains(id) {
            &self.dialog_fonts
        } else {
            &self.main_fonts
        }
    }

    unsafe fn set_dialog_dpi(&mut self, dpi: i32) {
        if self.dialog_fonts.dpi != dpi {
            let _old = std::mem::replace(&mut self.dialog_fonts, WindowFonts::new(self.hwnd, dpi));
            self.apply_fonts();
        }
    }

    unsafe fn apply_fonts(&mut self) {
        for (id, hwnd) in self.controls.iter().enumerate().skip(1) {
            let fonts = self.fonts_for(id);
            let font = match id {
                id if self.is_heading(id) => fonts.heading_font,
                JOB_LIST | PREVIEW_LIST | CHANGE_LIST | HISTORY_LIST | STATUS_LEFT
                | STATUS_RIGHT | COMMAND_HINT | RUN_SUMMARY => fonts.job_font,
                COMMAND_TEXT | RUN_LOG | EDITOR_COMMAND => fonts.mono_font,
                _ => fonts.normal_font,
            };
            SendMessageW(*hwnd, WM_SETFONT, font as usize, 1);
        }
        self.style_search();
        self.fill_hits();
        let dpi = self.dialog_fonts.dpi;
        let font_height = self.dialog_fonts.font_height;
        let combo_selection = font_height + dpi / 96;
        let combo_row = (23 * dpi / 96).max(combo_selection + dpi / 96);
        for id in [FOLDERS_EDIT, FILE_INFO]
            .into_iter()
            .chain(more::COMBO_BOXES)
            .chain(options::COMBOS)
        {
            SendMessageW(
                self.controls[id],
                CB_SETITEMHEIGHT,
                usize::MAX,
                combo_selection as isize,
            );
            SendMessageW(self.controls[id], CB_SETITEMHEIGHT, 0, combo_row as isize);
        }
    }

    unsafe fn apply_theme(&self) {
        win::theme_menu(self.theme.dark);
        let dark = i32::from(self.theme.dark);
        DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let explorer = wide(if self.theme.dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        for id in [JOB_LIST, PREVIEW_LIST, CHANGE_LIST, HISTORY_LIST] {
            let list = self.controls[id];
            SetWindowTheme(list, explorer.as_ptr(), null());
            win::header_theme(list, self.theme.dark);
            SendMessageW(list, LVM_SETBKCOLOR, 0, self.theme.surface as isize);
            SendMessageW(list, LVM_SETTEXTBKCOLOR, 0, self.theme.surface as isize);
            SendMessageW(list, LVM_SETTEXTCOLOR, 0, self.theme.ink as isize);
            win::tooltip_theme(
                SendMessageW(list, LVM_GETTOOLTIPS, 0, 0) as HWND,
                self.theme.dark,
            );
        }
        win::tooltip_theme(self.file_tip, self.theme.dark);
        self.theme_job_tooltip();
        for id in [FOLDERS_EDIT, FILE_INFO, PROGRESS, COMMAND_TEXT] {
            SetWindowTheme(self.controls[id], explorer.as_ptr(), null());
        }
        win::detail_colors(
            self.controls[COMMAND_TEXT],
            self.theme.surface,
            self.theme.ink,
        );
        self.theme_editor();
        self.theme_options();
        self.theme_menu_bar();
        self.apply_check_accents();
    }

    unsafe fn apply_check_accents(&self) {
        let Theme {
            dark,
            accent,
            on_accent,
            ..
        } = self.theme;
        for id in [CREATE, MOVE_TREE]
            .into_iter()
            .chain(CHECKS.map(|(id, _, _)| id))
        {
            win::checks::tint_button(self.controls[id], dark, accent, on_accent);
        }
        for (i, spec) in brobocopy::job_options::SWITCHES.iter().enumerate() {
            if spec.kind == brobocopy::job_options::Kind::Toggle {
                win::checks::tint_button(self.controls[more::option_input(i)], dark, accent, on_accent);
            }
        }
        win::checks::tint_list(self.controls[JOB_LIST], self.main_fonts.dpi, dark, accent, on_accent);
    }

    unsafe fn update_theme(&mut self) {
        let theme = Theme::resolve(self.data.preferences.appearance);
        if theme.dark == self.theme.dark {
            if theme.accent != self.theme.accent {
                let old = std::mem::replace(&mut self.brushes, theme.brushes());
                for brush in old {
                    DeleteObject(brush);
                }
                self.theme = theme;
                self.apply_check_accents();
                RedrawWindow(
                    self.hwnd,
                    null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_ALLCHILDREN,
                );
            }
            return;
        }
        let old = std::mem::replace(&mut self.brushes, theme.brushes());
        self.theme = theme;
        self.apply_theme();
        self.render();
        for brush in old {
            DeleteObject(brush);
        }
    }

    fn client(&self) -> (i32, i32) {
        let mut area: RECT = unsafe { zeroed() };
        unsafe {
            GetClientRect(self.hwnd, &mut area);
        }
        (area.right * 96 / self.main_fonts.dpi, area.bottom * 96 / self.main_fonts.dpi)
    }

    fn main_view(&self) -> bool {
        self.view == View::Jobs
    }

    fn footer_height(&self) -> i32 {
        if self.main_view() {
            0
        } else {
            COMPACT_FOOTER
        }
    }

    fn dock_top(&self, height: i32) -> i32 {
        let status = height - STATUS_HEIGHT;
        let dock = (height * 2 / 5)
            .clamp(230, 330)
            .min(status - JOBS_CHROME - 120)
            .max(150);
        status - dock
    }

    unsafe fn layout(&self) {
        self.layout_main_window();
        self.layout_editor_window();
        self.layout_options();
    }

    unsafe fn layout_main_window(&self) {
        let (w, h) = self.client();
        let footer = h - self.footer_height();
        let mut l = Layout::new(self);
        self.layout_toolbar(&mut l, w);
        if self.view == View::Preview {
            l.place(COUNT, 22, footer + 11, (w - 345).max(180), 22);
            self.layout_preview(&mut l, w, footer);
        } else {
            self.layout_main(&mut l, w, h);
        }
        l.apply(|id| !self.in_editor(id) && !options::contains(id));
        for (id, fit) in [
            (JOB_LIST, win::fit_job_columns as unsafe fn(HWND, i32)),
            (PREVIEW_LIST, win::fit_preview_columns),
            (HISTORY_LIST, win::fit_history_columns),
        ] {
            if l.visible[id] {
                fit(self.controls[id], self.main_fonts.dpi);
                fit(self.controls[id], self.main_fonts.dpi);
            }
        }
        RedrawWindow(
            self.hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN,
        );
    }

    fn label_hidden(&self, id: usize) -> bool {
        ICON_TOOLS.contains(&id) || id == MAIN_MENU
    }

    unsafe fn button_width(&self, id: usize) -> i32 {
        self.control_text_width(id) + if jobs::toolbar_symbol(id).is_some() { 46 } else { 24 }
    }

    unsafe fn layout_toolbar(&self, l: &mut Layout<'_>, w: i32) {
        const TOP: i32 = 7;
        const HEIGHT: i32 = 28;
        let mut right = w - 10;
        if !self.data.preferences.menu_bar {
            l.place(MAIN_MENU, right - HEIGHT, TOP, HEIGHT, HEIGHT);
            right -= HEIGHT + 2 + TOOL_GAP;
        }
        if self.view == View::Jobs {
            let actions: &[usize] = if self.work.is_some() {
                &[STOP]
            } else {
                &[RUN, PREVIEW]
            };
            for &id in actions {
                let width = self.button_width(id);
                l.place(id, right - width, TOP, width, HEIGHT);
                right -= width + 6;
            }
        }
        let used = ICON_TOOLS.len() as i32 * (HEIGHT + 2) + TOOL_GAP;
        let picker = (self.control_text_width(FORMATS) + 40)
            .clamp(150, 260)
            .min(right - 8 - 27 - used)
            .max(110);
        l.place(FORMATS, 10, TOP, picker, HEIGHT);
        let mut x = 10 + picker + 17;
        for id in ICON_TOOLS {
            if id == UP {
                x += TOOL_GAP;
            }
            l.place(id, x, TOP, HEIGHT, HEIGHT);
            x += HEIGHT + 2;
        }
    }

    unsafe fn layout_main(&self, l: &mut Layout<'_>, w: i32, h: i32) {
        let status_top = h - STATUS_HEIGHT;
        let dock_top = self.dock_top(h);
        l.place(JOB_LIST, 0, JOBS_CHROME, w, dock_top - JOBS_CHROME);
        let mut x = 10;
        for id in TABS {
            let width = self.control_text_width(id) + 26;
            l.place(id, x, dock_top + 1, width, TAB_HEIGHT - 2);
            x += width + 2;
        }
        let body = RECT {
            left: 16,
            top: dock_top + TAB_HEIGHT + 10,
            right: w - 16,
            bottom: status_top - 10,
        };
        self.dock_area.set(body);
        match self.dock_tab {
            TAB_COMMAND => self.layout_command(l, body),
            TAB_RUN => self.layout_run(l, body),
            TAB_HISTORY => {
                let width = (self.control_text_width(HISTORY_FILTER) + 40)
                    .clamp(150, 320)
                    .min(w - x - 24);
                l.place(
                    HISTORY_FILTER,
                    w - 12 - width,
                    dock_top + 4,
                    width,
                    TAB_HEIGHT - 8,
                );
                l.place(
                    HISTORY_LIST,
                    6,
                    dock_top + TAB_HEIGHT + 1,
                    w - 12,
                    status_top - dock_top - TAB_HEIGHT - 5,
                );
            }
            _ => {}
        }
        let text_top = status_top + (STATUS_HEIGHT - 18) / 2;
        let left = (self.control_text_width(STATUS_LEFT) + 4).min(w / 2);
        l.place(STATUS_LEFT, 12, text_top, left, 18);
        l.place(STATUS_RIGHT, w - 232, text_top, 220, 18);
    }

    unsafe fn layout_command(&self, l: &mut Layout<'_>, body: RECT) {
        let width = body.right - body.left;
        let hint_height = self.wrapped_height(COMMAND_HINT, width).clamp(18, 54);
        l.place(COMMAND_HINT, body.left, body.top, width, hint_height);
        if self.job_index.is_none() && self.monitor_index.is_none() {
            return;
        }
        let buttons_top = body.bottom - 28;
        let text_top = body.top + hint_height + 6;
        l.place(
            COMMAND_TEXT,
            body.left,
            text_top,
            width,
            (buttons_top - 8 - text_top).max(30),
        );
        let actions: &[(usize, i32)] = if self.monitor_index.is_some() {
            &[(COPY_COMMAND, 112), (MON_EXPORT, 157)]
        } else {
            &[(COPY_COMMAND, 112), (SAVE_CMD, 174), (SAVE_RCJ, 174)]
        };
        let mut right = body.right;
        for &(id, width) in actions.iter().rev() {
            l.place(id, right - width, buttons_top, width, 28);
            right -= width + 8;
        }
        l.place(COUNT, body.left, buttons_top + 4, (right - body.left).max(1), 22);
    }

    unsafe fn layout_run(&self, l: &mut Layout<'_>, body: RECT) {
        let width = body.right - body.left;
        l.place(RUN_SUMMARY, body.left, body.top, width, 20);
        let mut top = body.top + 26;
        if self.work.is_some() {
            l.place(PROGRESS, body.left, top, width, 4);
            top += 12;
        }
        let rows = ((body.bottom - top) / 17).max(1) as usize;
        let shown = self.run_lines[self.run_lines.len().saturating_sub(rows)..].join("\r\n");
        if win::text(self.controls[RUN_LOG]) != shown {
            win::set_text(self.controls[RUN_LOG], &shown);
        }
        l.place(RUN_LOG, body.left, top, width, body.bottom - top);
    }

    unsafe fn wrapped_height(&self, id: usize, width: i32) -> i32 {
        let dpi = self.fonts_for(id).dpi;
        let mut text = wide(&win::text(self.controls[id]));
        let mut bounds = RECT {
            right: width.max(1) * dpi / 96,
            ..zeroed()
        };
        let dc = GetDC(self.hwnd);
        let old = SelectObject(dc, SendMessageW(self.controls[id], WM_GETFONT, 0, 0) as HFONT);
        let height = DrawTextW(
            dc,
            text.as_mut_ptr(),
            (text.len() - 1) as i32,
            &mut bounds,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        ReleaseDC(self.hwnd, dc);
        (height * 96 + dpi - 1) / dpi
    }

    unsafe fn control_text_width(&self, id: usize) -> i32 {
        let dpi = self.fonts_for(id).dpi;
        let text = wide(&win::text(self.controls[id]));
        let dc = GetDC(self.hwnd);
        let old = SelectObject(dc, SendMessageW(self.controls[id], WM_GETFONT, 0, 0) as HFONT);
        let mut extent = zeroed();
        GetTextExtentPoint32W(dc, text.as_ptr(), (text.len() - 1) as i32, &mut extent);
        SelectObject(dc, old);
        ReleaseDC(self.hwnd, dc);
        (extent.cx * 96 + dpi - 1) / dpi
    }

    unsafe fn layout_preview(&self, l: &mut Layout<'_>, w: i32, footer: i32) {
        let margin = CONTENT_MARGIN;
        let width = w - 2 * margin;
        let status_top = JOBS_CHROME + 13;
        let status_height = self.wrapped_height(PREVIEW_STATUS, width).max(22);
        let list_top = status_top + status_height + 8;
        let detail_height = self.wrapped_height(CHANGE_TITLE, width).max(22);
        let available = (footer - list_top - detail_height - 22).max(1);
        let has_changes = !self.previews.is_empty()
            && SendMessageW(self.controls[CHANGE_LIST], LVM_GETITEMCOUNT, 0, 0) != 0;
        let reserved = if has_changes {
            (available / 3).clamp(104, 180) + 8
        } else {
            0
        };
        let rows = self.previews.len().min(available as usize) as i32;
        let list_height =
            (self.list_height(PREVIEW_LIST, rows) + 4).min((available - reserved).max(1));
        let detail_top = list_top + list_height + 10;
        l.place(PREVIEW_STATUS, margin, status_top, width, status_height);
        if !self.previews.is_empty() {
            l.place(PREVIEW_LIST, margin, list_top, width, list_height);
        }
        l.place(CHANGE_TITLE, margin, detail_top, width, detail_height);
        if has_changes {
            let changes_top = detail_top + detail_height + 8;
            l.place(
                CHANGE_LIST,
                margin,
                changes_top,
                width,
                footer - changes_top - 12,
            );
            l.columns(CHANGE_LIST, &[163, (width - 182).max(1)]);
        }
        if self.work.is_some() {
            l.footer_actions(w, footer, &[(STOP, 112)]);
        } else {
            l.footer_actions(w, footer, &[(BACK, 106), (RUN, (self.control_text_width(RUN) + 32).max(112))]);
        }
    }

    unsafe fn list_height(&self, id: usize, rows: i32) -> i32 {
        let list = self.controls[id];
        let mut bounds: RECT = zeroed();
        GetWindowRect(win::list_header(list), &mut bounds);
        let logical_height = |height| (height * 96 + self.main_fonts.dpi - 1) / self.main_fonts.dpi;
        let header_height = logical_height(bounds.bottom - bounds.top).max(20);
        bounds.left = LVIR_BOUNDS as i32;
        let row_height = if SendMessageW(
            list,
            LVM_GETITEMRECT,
            0,
            (&mut bounds as *mut RECT) as isize,
        ) != 0
        {
            bounds.bottom - bounds.top
        } else {
            18 * self.main_fonts.dpi / 96
        };
        header_height + logical_height(rows * row_height)
    }

    fn count(&self) -> usize {
        self.data.jobs.iter().filter(|job| job.checked).count()
    }

    fn selected_row(&self) -> Option<Row> {
        self.job_index
            .map(Row::Job)
            .or(self.monitor_index.map(Row::Monitor))
    }

    fn row_index(&self, row: Row) -> usize {
        match row {
            Row::Job(index) => index,
            Row::Monitor(index) => self.data.jobs.len() + index,
        }
    }

    fn row_at(&self, index: usize) -> Option<Row> {
        let jobs = self.data.jobs.len();
        if index < jobs {
            Some(Row::Job(index))
        } else {
            (index - jobs < self.data.monitors.len()).then(|| Row::Monitor(index - jobs))
        }
    }

    fn select_row(&mut self, row: Option<Row>) {
        self.job_index = None;
        self.monitor_index = None;
        match row {
            Some(Row::Job(index)) => self.job_index = Some(index),
            Some(Row::Monitor(index)) => self.monitor_index = Some(index),
            None => {}
        }
    }

    fn running_batch(&self) -> bool {
        self.work.is_some() && self.activity.run
    }

    unsafe fn render(&self) {
        let working = self.work.is_some();
        let main = self.main_view();
        let idle = main && !working;
        let jobs = self.data.jobs.len();
        let count = self.count();
        let job = self.job_index.filter(|index| *index < jobs);
        let row = self.selected_row();
        let acted = self.acted_jobs();
        let marked = self.marked_jobs().len();
        let message = if self.view == View::Preview {
            let skipped = self
                .previews
                .iter()
                .filter(|item| item.plan.is_err())
                .count();
            if working {
                self.progress.clone()
            } else if skipped > 0 && skipped == self.previews.len() {
                self.tr(
                    "Kein Auftrag ausführbar, alle übersprungen",
                    "No job can run, all skipped",
                )
                .to_owned()
            } else {
                let mut text = format!(
                    "{} {}",
                    self.previews.len(),
                    if self.previews.len() == 1 {
                        self.tr("Auftrag in der Vorschau", "job in the preview")
                    } else {
                        self.tr("Aufträge in der Vorschau", "jobs in the preview")
                    }
                );
                if skipped > 0 {
                    text.push_str(&format!(
                        " · {skipped} {}",
                        self.tr("übersprungen", "skipped")
                    ));
                }
                text
            }
        } else if self.command_copied {
            self.tr("In die Zwischenablage kopiert.", "Copied to the clipboard.")
                .to_owned()
        } else {
            String::new()
        };
        win::set_text(self.controls[COUNT], &message);
        self.set_changed(RUN, if self.view == View::Preview && self.previews.len() > 1 {
            self.tr("Alle ausführen", "Run all")
        } else {
            self.tr("Ausführen", "Run")
        });
        for (id, enabled) in [
            (FORMATS, idle),
            (NEW, idle),
            (EDIT, idle && row.is_some()),
            (DUPLICATE, idle && job.is_some()),
            (UP, idle && job.is_some() && self.step_order(&acted, true).is_some()),
            (DOWN, idle && job.is_some() && self.step_order(&acted, false).is_some()),
            (REMOVE, idle && row.is_some()),
            (PREVIEW, idle && count > 0),
            (
                RUN,
                !working
                    && if self.view == View::Preview {
                        self.previews.iter().any(|item| item.plan.is_ok())
                    } else {
                        idle && (self.monitor_index.is_some() || count > 0)
                    },
            ),
        ] {
            EnableWindow(self.controls[id], enabled as i32);
        }
        win::set_text(self.controls[BACK], self.tr("Zurück", "Back"));
        win::set_text(
            self.controls[PREVIEW_STATUS],
            if working {
                &self.progress
            } else {
                self.tr(
                    "Momentaufnahme. Beim Ausführen zählt der aktuelle Stand.",
                    "This is a snapshot. Robocopy uses the current files when you run the job.",
                )
            },
        );
        let list_name = self
            .data
            .active_list
            .as_deref()
            .unwrap_or(self.tr("Standard", "Default"));
        self.set_changed(
            FORMATS,
            &format!("{} {list_name}", self.tr("Liste:", "List:")),
        );
        let caption = if self.running_batch() {
            format!(
                "{} {} {} {} – bRoboCopy",
                self.tr("Läuft", "Running"),
                self.activity.current + 1,
                self.tr("von", "of"),
                self.activity.total
            )
        } else {
            format!("{list_name} – bRoboCopy")
        };
        if win::text(self.hwnd) != caption {
            win::set_text(self.hwnd, &caption);
        }
        let status = if self.running_batch() {
            self.progress.clone()
        } else {
            let checked = match (self.lang, jobs) {
                (Lang::De, 0) => "Keine Aufträge".to_owned(),
                (Lang::En, 0) => "No jobs".to_owned(),
                (Lang::De, 1) => format!("{count} von 1 Auftrag angehakt"),
                (Lang::En, 1) => format!("{count} of 1 job checked"),
                (Lang::De, _) => format!("{count} von {jobs} Aufträgen angehakt"),
                (Lang::En, _) => format!("{count} of {jobs} jobs checked"),
            };
            if marked > 1 {
                format!("{checked} · {}", self.marked_text(marked))
            } else {
                checked
            }
        };
        self.set_changed(STATUS_LEFT, &status);
        if !working {
            self.set_changed(STATUS_RIGHT, "");
        }
        self.set_changed(
            TAB_RUN,
            &if self.running_batch() && self.activity.total > 1 {
                format!(
                    "{} {}/{}",
                    self.tr("Lauf", "Run"),
                    self.activity.current + 1,
                    self.activity.total
                )
            } else {
                self.tr("Lauf", "Run").to_owned()
            },
        );
        self.set_changed(HISTORY_FILTER, &self.history_filter_label());
        self.set_changed(RUN_SUMMARY, &self.run_summary());
        if self.view == View::Preview {
            self.preview_details();
        }
        self.editor_title();
        self.update_groups();
        if main {
            self.invalidate_dock();
        }
        self.layout();
        self.keep_focus();
    }

    unsafe fn keep_focus(&self) {
        if GetActiveWindow() != self.hwnd || self.editing.is_some() {
            return;
        }
        let focus = GetFocus();
        if !focus.is_null()
            && focus != self.hwnd
            && IsWindowVisible(focus) != 0
            && IsWindowEnabled(focus) != 0
        {
            return;
        }
        let target = if self.view == View::Preview {
            PREVIEW_LIST
        } else {
            JOB_LIST
        };
        SetFocus(self.controls[target]);
    }

    unsafe fn set_changed(&self, id: usize, text: &str) {
        let control = self.controls[id];
        if win::text(control) != text {
            let visible = GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE != 0;
            if visible {
                SendMessageW(control, WM_SETREDRAW, 0, 0);
            }
            win::set_text(control, text);
            if visible {
                SendMessageW(control, WM_SETREDRAW, 1, 0);
            }
            InvalidateRect(control, null(), 1);
        }
    }

    unsafe fn editor_title(&self) {
        let Some(edit) = self.editing else {
            return;
        };
        win::set_text(
            self.editor_window,
            match edit {
                Edit::New => self.tr("Neuer Auftrag", "New job"),
                Edit::Existing(_) => self.tr("Auftrag bearbeiten", "Edit job"),
                Edit::Monitor(None) => self.tr("Neuer Überwachungsauftrag", "New monitoring job"),
                Edit::Monitor(Some(_)) => {
                    self.tr("Überwachungsauftrag bearbeiten", "Edit monitoring job")
                }
            },
        );
    }

    fn marked_text(&self, marked: usize) -> String {
        match self.lang {
            Lang::De => format!("{marked} markiert"),
            Lang::En => format!("{marked} selected"),
        }
    }

    unsafe fn jobs_group_title(&self) -> String {
        let jobs = self.data.jobs.len();
        let count = self.count();
        let marked = self.marked_jobs().len();
        let title = match self.lang {
            Lang::De => format!("Aufträge · {count} von {jobs} angehakt"),
            Lang::En => format!("Jobs · {count} of {jobs} checked"),
        };
        if marked > 1 {
            format!("{title} · {}", self.marked_text(marked))
        } else {
            title
        }
    }

    unsafe fn update_groups(&self) {
        let title = self.jobs_group_title();
        if *self.group_title.borrow() != title {
            win::set_group_title(self.controls[JOB_LIST], 1, &title);
            *self.group_title.borrow_mut() = title;
        }
    }

    unsafe fn jobs_list(&self) {
        let list = self.controls[JOB_LIST];
        let keep = self.pending_marks.take().unwrap_or_else(|| {
            let shown = self.shown_ids.borrow();
            self.marked_rows()
                .into_iter()
                .filter_map(|index| shown.get(index).cloned())
                .collect()
        });
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
        SendMessageW(list, LVM_REMOVEALLGROUPS, 0, 0);
        let title = self.jobs_group_title();
        win::add_group(list, 1, &title);
        *self.group_title.borrow_mut() = title;
        if !self.data.monitors.is_empty() {
            win::add_group(list, 2, self.tr("Überwachung", "Monitoring"));
        }
        for (index, job) in self.data.jobs.iter().enumerate() {
            win::add_grouped_row(
                list,
                index,
                1,
                &[
                    &format!("\u{2003}\u{2002}{}", job.name),
                    self.mode_text(job),
                    &job.source,
                    &job.target,
                    "",
                ],
            );
            win::list_check(list, index, job.checked);
        }
        for (offset, watch) in self.data.monitors.iter().enumerate() {
            let index = self.data.jobs.len() + offset;
            win::add_grouped_row(
                list,
                index,
                2,
                &[
                    &format!("\u{2003}\u{2002}{}", watch.job.name),
                    self.mode_text(&watch.job),
                    &watch.job.source,
                    &watch.job.target,
                    "",
                ],
            );
            win::list_state(list, index, 0);
        }
        self.last_run_cells.borrow_mut().clear();
        self.sync_last_run_cells();
        *self.shown_ids.borrow_mut() = self.data.jobs.iter().map(|job| job.id.clone()).collect();
        if !matches!(self.selected_row(), Some(Row::Monitor(_))) {
            for (index, job) in self.data.jobs.iter().enumerate() {
                if keep.contains(&job.id) {
                    win::select(list, index);
                }
            }
        }
        if let Some(row) = self.selected_row() {
            win::select(list, self.row_index(row));
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
    }

    fn mode_text(&self, job: &Job) -> &'static str {
        if job.mode.moves_source() {
            self.tr("Verschieben", "Move")
        } else {
            job.mode.label(self.lang)
        }
    }

    unsafe fn job_context_menu(&mut self, position: LPARAM) -> Option<(HMENU, POINT, Option<Row>)> {
        if !self.main_view() {
            return None;
        }
        self.sync_marks();
        let list = self.controls[JOB_LIST];
        let (index, anchor) = if position == -1 {
            let index = self.selected_row().map(|row| self.row_index(row))?;
            let mut row = RECT {
                left: LVIR_LABEL as i32,
                ..zeroed()
            };
            if SendMessageW(
                list,
                LVM_GETITEMRECT,
                index,
                (&mut row as *mut RECT) as isize,
            ) == 0
            {
                return None;
            }
            let mut anchor = POINT {
                x: row.left,
                y: row.bottom,
            };
            ClientToScreen(list, &mut anchor);
            (Some(index), anchor)
        } else {
            let anchor = POINT {
                x: position as i16 as i32,
                y: (position >> 16) as i16 as i32,
            };
            let header = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
            let mut header_area = RECT::default();
            if GetWindowRect(header, &mut header_area) != 0 && PtInRect(&header_area, anchor) != 0 {
                return None;
            }
            let mut hit = LVHITTESTINFO {
                pt: anchor,
                ..zeroed()
            };
            ScreenToClient(list, &mut hit.pt);
            let mut client = RECT::default();
            if GetClientRect(list, &mut client) == 0 || PtInRect(&client, hit.pt) == 0 {
                return None;
            }
            let index = SendMessageW(
                list,
                LVM_SUBITEMHITTEST,
                0,
                (&mut hit as *mut LVHITTESTINFO) as isize,
            );
            (usize::try_from(index).ok(), anchor)
        };
        let idle = self.work.is_none();
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        let append = |id: usize, label: &str, enabled: bool| {
            AppendMenuW(
                menu,
                MF_STRING | if enabled { 0 } else { MF_GRAYED },
                id,
                wide(label).as_ptr(),
            );
        };
        let separator = || {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        };
        let jobs = self.data.jobs.len();
        let row = index.and_then(|index| self.row_at(index));
        let marked = self.marked_jobs();
        if let Some(Row::Job(index)) = row {
            if marked.len() > 1 && marked.contains(&index) {
                append(
                    MARKED_PREVIEW,
                    self.tr("Vorschau für markierte", "Preview selected"),
                    idle,
                );
                append(
                    MARKED_RUN,
                    self.tr("Markierte ausführen", "Run selected"),
                    idle,
                );
                separator();
                append(
                    MARKED_TARGETS,
                    self.tr("Zielpfade ändern…", "Change destinations…"),
                    idle,
                );
                append(
                    MARKED_OPTIONS,
                    self.tr("Optionen ändern…", "Change options…"),
                    idle,
                );
                append(DUPLICATE, self.tr("Duplizieren", "Duplicate"), idle);
                separator();
                append(MARKED_CHECK, self.tr("Anhaken", "Check"), true);
                append(MARKED_UNCHECK, self.tr("Abhaken", "Uncheck"), true);
                separator();
                append(REMOVE, self.tr("Entfernen…", "Remove…"), idle);
                return Some((menu, anchor, row));
            }
        }
        match row {
            None => {
                append(NEW, self.tr("Neuer Auftrag…", "New job…"), idle);
                append(
                    NEW_MONITOR,
                    self.tr("Neuer Überwachungsauftrag…", "New monitoring job…"),
                    idle,
                );
                separator();
                append(CHECK_ALL, self.tr("Alle anhaken", "Check all"), jobs > 0);
                append(UNCHECK_ALL, self.tr("Alle abhaken", "Uncheck all"), jobs > 0);
                return Some((menu, anchor, None));
            }
            Some(Row::Job(index)) => {
                let job = &self.data.jobs[index];
                let name = job.name.replace('&', "&&");
                let preview_label = format!("{} \"{name}\"", self.tr("Vorschau für", "Preview"));
                let run_label = match self.lang {
                    Lang::De => format!("\"{name}\" ausführen"),
                    Lang::En => format!("Run \"{name}\""),
                };
                append(EDIT, self.tr("Bearbeiten…", "Edit…"), idle);
                append(PREVIEW, &preview_label, idle);
                append(RUN, &run_label, idle);
                append(DUPLICATE, self.tr("Duplizieren", "Duplicate"), idle);
                append(
                    TOGGLE_CHECKED,
                    if job.checked {
                        self.tr("Deaktivieren", "Deactivate")
                    } else {
                        self.tr("Aktivieren", "Activate")
                    },
                    true,
                );
                append(REMOVE, self.tr("Entfernen…", "Remove…"), idle);
                separator();
                append(UP, self.tr("Nach oben", "Move up"), idle && index > 0);
                append(DOWN, self.tr("Nach unten", "Move down"), idle && index + 1 < jobs);
                separator();
                append(CHECK_ALL, self.tr("Alle anhaken", "Check all"), true);
                append(UNCHECK_ALL, self.tr("Alle abhaken", "Uncheck all"), true);
            }
            Some(Row::Monitor(index)) => {
                let name = self.data.monitors[index].job.name.replace('&', "&&");
                let start_label = match self.lang {
                    Lang::De => format!("\"{name}\" starten…"),
                    Lang::En => format!("Start \"{name}\"…"),
                };
                append(EDIT, self.tr("Bearbeiten…", "Edit…"), idle);
                append(RUN, &start_label, idle);
                append(
                    MON_EXPORT,
                    self.tr("Skript speichern…", "Save script…"),
                    true,
                );
                append(REMOVE, self.tr("Entfernen…", "Remove…"), idle);
            }
        }
        separator();
        append(
            TAB_COMMAND,
            self.tr("Befehl anzeigen", "Show command"),
            true,
        );
        let row = row?;
        self.mark_only(row);
        SetFocus(list);
        self.render();
        Some((menu, anchor, Some(row)))
    }

    unsafe fn job_menu_action(&mut self, row: Option<Row>, picked: usize) {
        match (row, picked) {
            (_, 0) => {}
            (_, CHECK_ALL | UNCHECK_ALL) => self.check_all(picked == CHECK_ALL),
            (_, MARKED_TARGETS) => self.change_targets(self.marked_jobs()),
            (_, MARKED_OPTIONS) => self.change_options(self.marked_jobs()),
            (_, MARKED_CHECK | MARKED_UNCHECK) => {
                self.set_checks(&self.marked_jobs(), picked == MARKED_CHECK)
            }
            (_, MARKED_PREVIEW) => self.make_preview(Some(self.marked_jobs())),
            (_, MARKED_RUN) => self.run(Some(self.marked_jobs())),
            (None, _) => self.command(picked, BN_CLICKED as i32),
            (Some(Row::Job(index)), TOGGLE_CHECKED) => {
                let checked = !self.data.jobs[index].checked;
                win::list_check(self.controls[JOB_LIST], index, checked);
                self.set_job_checked(index, checked);
                self.render();
            }
            (Some(Row::Job(index)), PREVIEW) => self.make_preview(Some(vec![index])),
            (Some(Row::Job(index)), RUN) => self.run(Some(vec![index])),
            (Some(Row::Monitor(_)), RUN) => self.start_monitor(),
            _ => self.command(picked, BN_CLICKED as i32),
        }
    }

    unsafe fn check_all(&mut self, checked: bool) {
        if self.data.jobs.is_empty() {
            return;
        }
        let mut jobs = self.data.jobs.clone();
        for job in &mut jobs {
            job.checked = checked;
        }
        self.replace_jobs(jobs, self.job_index);
    }

    unsafe fn set_job_checked(&mut self, index: usize, checked: bool) {
        let job = &mut self.data.jobs[index];
        let previous = std::mem::replace(&mut job.checked, checked);
        if let Err(error) = self.store.save(&self.data) {
            self.data.jobs[index].checked = previous;
            win::list_check(self.controls[JOB_LIST], index, previous);
            self.notice(
                self.tr("Speichern fehlgeschlagen", "Could not save"),
                &error.to_string(),
            );
        } else {
            self.previews.clear();
        }
    }

    unsafe fn preview_list(&self) {
        self.preview_shown.set(None);
        if self.previews.is_empty() {
            return;
        }
        let hwnd = self.controls[PREVIEW_LIST];
        let rows = self
            .previews
            .iter()
            .map(|item| {
                let job = &item.job;
                let Ok(plan) = &item.plan else {
                    return [
                        job.name.clone(),
                        "–".to_owned(),
                        "–".to_owned(),
                        "–".to_owned(),
                        "–".to_owned(),
                        self.tr("Auftrag überspringen", "Skip job").to_owned(),
                    ];
                };
                let count = |file, dir| {
                    let files = plan.count(file);
                    let dirs = plan.count(dir);
                    if dirs == 0 {
                        files.to_string()
                    } else {
                        let unit = self.tr("Ordner", if dirs == 1 { "folder" } else { "folders" });
                        format!("{files} + {dirs} {unit}")
                    }
                };
                let target = if plan.creates_target() {
                    format!(
                        "{} ({})",
                        job.target,
                        self.tr("wird angelegt", "will be created")
                    )
                } else {
                    job.target.clone()
                };
                [
                    job.name.clone(),
                    plan.count(Action::Copy).to_string(),
                    (plan.count(Action::Replace) + plan.count(Action::Attributes)).to_string(),
                    count(Action::Delete, Action::DeleteDir),
                    count(Action::RemoveSourceFile, Action::RemoveSourceDir),
                    target,
                ]
            })
            .collect();
        win::sync_rows(hwnd, &mut self.preview_summaries.borrow_mut(), rows);
        win::select(hwnd, self.preview_index);
    }

    unsafe fn preview_details(&self) {
        if self.preview_shown.get() == Some(self.preview_index) && !self.previews.is_empty() {
            return;
        }
        self.preview_shown.set(Some(self.preview_index));
        let Some(entry) = self.previews.get(self.preview_index) else {
            self.set_change_count(0);
            win::set_text(
                self.controls[CHANGE_TITLE],
                if self.work.is_some() {
                    ""
                } else {
                    self.tr("Keine Vorschau vorhanden.", "No preview available.")
                },
            );
            return;
        };
        match &entry.plan {
            Ok(plan) => {
                let status = if let Some(warning) = entry.job.mode.move_warning(self.lang) {
                    warning
                } else if entry.job.advanced.extra.has(Switch::Create) {
                    self.tr(
                        "Die Dateistruktur wird mit leeren Dateien angelegt.",
                        "The file structure is created with empty files.",
                    )
                } else if entry.job.changes_permissions() {
                    self.tr(
                        "Zugriffsrechte im Ziel können sich ändern.",
                        "Access permissions at the destination may change.",
                    )
                } else if entry.job.advanced.directory_times {
                    self.tr(
                        "Ordnerzeitstempel im Ziel können sich ändern.",
                        "Folder timestamps at the destination may change.",
                    )
                } else if plan.creates_target() {
                    self.tr(
                        "Der Zielordner würde beim Ausführen angelegt.",
                        "The destination folder would be created when running.",
                    )
                } else if plan.changes.is_empty() {
                    self.tr("Keine Dateiänderungen.", "No file changes.")
                } else {
                    ""
                };
                win::set_text(
                    self.controls[CHANGE_TITLE],
                    &format!("{}\r\n{status}", entry.job.name),
                );
                self.set_change_count(plan.changes.len());
            }
            Err(error) => {
                self.set_change_count(0);
                win::set_text(
                    self.controls[CHANGE_TITLE],
                    &format!("{}\r\n{error}", entry.job.name),
                );
            }
        }
    }

    unsafe fn open_popup(&mut self, kind: PopupKind, menu: HMENU, flags: u32, x: i32, y: i32) {
        if let Some(old) = self.popup.replace(Popup {
            kind,
            menu,
            flags,
            at: POINT { x, y },
        }) {
            DestroyMenu(old.menu);
        }
    }

    unsafe fn popup_picked(&mut self, kind: PopupKind, picked: usize) {
        match kind {
            PopupKind::HistoryFilter => self.history_filter_picked(picked),
            PopupKind::Menu => self.menu_command(picked),
            PopupKind::Lists => self.collection_command(picked as i32),
        }
    }

    unsafe fn apply_preferences(&mut self) {
        self.update_theme();
        let lang = self.data.preferences.language.resolve();
        if lang != self.lang {
            self.lang = lang;
            self.preview_summaries.borrow_mut().clear();
            self.preview_shown.set(None);
            for control in self.controls.iter().skip(1) {
                DestroyWindow(*control);
            }
            self.create();
            self.create_menu_bar();
            self.apply_theme();
            self.apply_fonts();
        }
        self.jobs_list();
        self.history_list();
        self.refresh_command();
        self.render();
        if !self.options_open() {
            SetFocus(self.controls[JOB_LIST]);
        }
    }

    unsafe fn open_storage_folder(&self) {
        if !win::open_path(self.dialog_owner(), &self.store.dir) {
            self.notice(
                self.tr("Speicherort", "Storage location"),
                self.tr(
                    "Der Ordner konnte nicht geöffnet werden.",
                    "Could not open the folder.",
                ),
            );
        }
    }

    unsafe fn switch_storage(&mut self) {
        let failure = self.tr(
            "Speicherort nicht gewechselt",
            "Storage location could not be changed",
        );
        let location = match self.store.other_location() {
            Ok(location) => location,
            Err(error) => {
                self.notice(failure, &error.to_string());
                return;
            }
        };
        let target = location.dir.display();
        let question = self.tr("Speicherort wechseln?", "Switch storage location?");
        let cancel = self.tr("Abbrechen", "Cancel");
        let carry = if location.has_settings() {
            let message = format!(
                "{}\r\n{target}",
                self.tr(
                    "Am Ziel gibt es bereits bRoboCopy-Einstellungen.",
                    "The destination already has bRoboCopy settings."
                )
            );
            match win::dialog(
                self.dialog_owner(),
                question,
                &message,
                &[
                    self.tr("Aktuelle übernehmen", "Use current settings"),
                    self.tr("Vorhandene verwenden", "Use existing settings"),
                    cancel,
                ],
                2,
                self.theme.dark,
            ) {
                Some(0) => true,
                Some(1) => false,
                _ => return,
            }
        } else {
            let message = format!(
                "{}\r\n{target}",
                self.tr(
                    "Aufträge, Verlauf und Einstellungen werden in diesen Ordner kopiert.",
                    "Jobs, history, and settings will be copied to this folder."
                )
            );
            if win::dialog(
                self.dialog_owner(),
                question,
                &message,
                &[self.tr("Wechseln", "Switch"), cancel],
                0,
                self.theme.dark,
            ) != Some(0)
            {
                return;
            }
            true
        };
        match self
            .store
            .switch_location(location, carry.then_some(&self.data), self.lang)
        {
            Ok((store, state)) => {
                self.updates = updates::Updates::new(&self.store.dir, &store.dir, carry);
                self.store = store;
                self.data = state;
                self.job_index = None;
                self.monitor_index = None;
                self.previews.clear();
                self.view = View::Jobs;
                self.apply_preferences();
                self.refresh_options();
                self.layout_options();
            }
            Err(error) => self.notice(failure, &error.to_string()),
        }
    }

    unsafe fn begin_edit(&mut self, edit: Edit) {
        let job = match edit {
            Edit::New => Job::default(),
            Edit::Existing(index) => self.data.jobs[index].clone(),
            Edit::Monitor(_) => unreachable!(),
        };
        self.open_editor(edit, job);
    }

    unsafe fn open_editor(&mut self, edit: Edit, job: Job) {
        self.set_dialog_dpi(self.main_fonts.dpi);
        self.editing = Some(edit);
        self.reset_search();
        self.editor_scroll.set(0);
        self.section_jump.set(None);
        self.editor_focus.set(null_mut());
        self.editor_id = job.id.clone();
        self.load_switches(&job.advanced.extra);
        win::set_text(
            self.controls[MODE_LABEL],
            if matches!(edit, Edit::Monitor(_)) {
                self.tr("Wartezeit in Minuten (/MOT)", "Wait time in minutes (/MOT)")
            } else {
                self.tr("Modus", "Mode")
            },
        );
        self.open_file_lists(&job);
        for (id, value) in [
            (NAME_EDIT, job.name),
            (NOTE_EDIT, job.note),
            (FROM_EDIT, job.source),
            (TO_EDIT, job.target),
            (RETRIES_EDIT, job.retries.to_string()),
            (DELAY_EDIT, job.delay.to_string()),
        ] {
            win::set_text(self.controls[id], &value);
        }
        self.mode_choice = match job.mode {
            Mode::Copy => 0,
            Mode::Mirror | Mode::Purge => 1,
            Mode::MoveFiles | Mode::MoveTree => 2,
        };
        win::checkbox(self.controls[MOVE_TREE], job.mode == Mode::MoveTree);
        win::combo_choose(
            self.controls[FOLDERS_EDIT],
            Folders::OPTIONS
                .iter()
                .position(|choice| *choice == job.folders)
                .unwrap_or(2),
        );
        win::checkbox(self.controls[CREATE], job.create_target);
        self.set_advanced(&job.advanced);
        self.initial_editor = Some(self.editor_snapshot());
        self.show_editor_window();
        self.render();
        self.refresh_editor_draft();
        SetFocus(self.controls[NAME_EDIT]);
    }

    unsafe fn mode_changed(&self) {
        self.refresh_advanced();
        for id in MODES {
            InvalidateRect(self.controls[id], null(), 0);
        }
        self.layout_editor_window();
    }

    unsafe fn confirm_drive(&self, job: &mut Job) -> bool {
        let confirmation = match engine::root_confirmation(job, self.lang) {
            Ok(value) => value,
            Err(error) => {
                let message = format!("{}\r\n{}\r\n\r\n{error}", job.name, job.target);
                self.notice(self.tr("Ziel prüfen", "Check destination"), &message);
                return false;
            }
        };
        if !confirmation.is_empty() && job.root_approval != confirmation {
            let message = format!(
                "{}\r\n{}\r\n\r\n{}\r\n{}\r\n\r\n{}",
                self.tr("Quelle", "Source"), job.source,
                self.tr("Ziel", "Destination"), job.target,
                self.tr(
                    "Robocopy kann auf dem gesamten Laufwerk Dateien und Ordner endgültig löschen, die in der Quelle fehlen.\r\n\r\nDas gilt auch für andere Datenträger, die beim Ausführen diesen Laufwerksbuchstaben haben.",
                    "Robocopy can permanently delete files and folders missing from the source anywhere on this drive.\r\n\r\nThis also applies to any other volume assigned this drive letter when the job runs.",
                )
            );
            if !self.confirm(
                self.tr("Gesamtes Laufwerk als Ziel?", "Use the entire drive as the destination?"),
                &message,
                self.tr("Auftrag speichern", "Save job"),
            ) {
                return false;
            }
        }
        job.root_approval = confirmation;
        true
    }

    unsafe fn save_edit(&mut self) -> bool {
        let Some(edit) = self.editing else {
            return true;
        };
        if matches!(edit, Edit::Monitor(_)) {
            self.apply_monitor_minimum(MON_MINUTES);
            self.apply_monitor_minimum(MON_CHANGES);
            self.refresh_monitor_hint();
        }
        let mut job = match self.editor_job() {
            Ok(job) => job,
            Err((control, error)) => {
                self.reject(Some(control), &error);
                return false;
            }
        };
        if let Edit::Monitor(index) = edit {
            return self.save_monitor(index, job);
        }
        if let Err(error) = job.validate(self.lang) {
            self.reject(Self::validation_field(&job), &error);
            return false;
        }
        if !self.confirm_drive(&mut job) {
            return false;
        }
        let mut jobs = self.data.jobs.clone();
        let index = match edit {
            Edit::New => {
                *self.pending_marks.borrow_mut() = Some(Vec::new());
                jobs.push(job);
                jobs.len() - 1
            }
            Edit::Existing(index) => {
                jobs[index] = job;
                index
            }
            Edit::Monitor(_) => unreachable!(),
        };
        if !self.replace_jobs(jobs, Some(index)) {
            return false;
        }
        self.close_editor();
        true
    }

    unsafe fn replace_jobs(&mut self, jobs: Vec<Job>, index: Option<usize>) -> bool {
        let previous = std::mem::replace(&mut self.data.jobs, jobs);
        if let Err(error) = self.store.save(&self.data) {
            self.data.jobs = previous;
            self.jobs_list();
            self.render();
            self.notice(
                self.tr("Speichern fehlgeschlagen", "Could not save"),
                &error.to_string(),
            );
            return false;
        }
        self.job_index = index;
        if index.is_some() {
            self.monitor_index = None;
        }
        self.previews.clear();
        self.jobs_list();
        self.history_list();
        self.refresh_command();
        self.render();
        true
    }

    unsafe fn notice(&self, title: &str, message: &str) {
        win::dialog(
            self.dialog_owner(),
            title,
            message,
            &[self.tr("Schließen", "Close")],
            0,
            self.theme.dark,
        );
    }

    unsafe fn confirm(&self, title: &str, message: &str, action: &str) -> bool {
        win::dialog(
            self.dialog_owner(),
            title,
            message,
            &[action, self.tr("Abbrechen", "Cancel")],
            1,
            self.theme.dark,
        ) == Some(0)
    }

    fn append_other_run_effects(&self, message: &mut String, jobs: &[&Job]) {
        for (switch, de, en) in [
            (
                Switch::ArchiveReset,
                "Kopierte Quelldateien verlieren ihr Archivkennzeichen.",
                "Copied source files have their archive attribute cleared.",
            ),
            (
                Switch::SaveRetries,
                "Robocopy speichert Anzahl und Wartezeit der Wiederholungen als Standard für das aktuelle Windows-Konto.",
                "Robocopy saves the retry count and wait time as defaults for your Windows account.",
            ),
        ] {
            if jobs.iter().any(|job| job.advanced.extra.has(switch)) {
                message.push_str("\r\n");
                message.push_str(self.tr(de, en));
            }
        }
    }

    unsafe fn spawn(
        &mut self,
        task: impl FnOnce(mpsc::Sender<Event>, Arc<AtomicBool>) + Send + 'static,
    ) -> bool {
        let (sender, events) = mpsc::channel();
        let cancel = self.work.as_ref().map_or_else(
            || Arc::new(AtomicBool::new(false)),
            |work| work.cancel.clone(),
        );
        let flag = cancel.clone();
        match thread::Builder::new().spawn(move || task(sender, flag)) {
            Ok(_) => {
                self.work = Some(Work { cancel, events });
                true
            }
            Err(error) => {
                if self.unattended {
                    eprintln!("{error}");
                    return false;
                }
                self.notice(
                    self.tr(
                        "Aufträge konnten nicht gestartet werden",
                        "Jobs could not be started",
                    ),
                    &error.to_string(),
                );
                false
            }
        }
    }

    fn action_jobs(&self, only: Option<&[usize]>) -> Vec<Job> {
        if let Some(indices) = only {
            indices
                .iter()
                .filter_map(|&index| self.data.jobs.get(index).cloned())
                .collect()
        } else {
            self.data
                .jobs
                .iter()
                .filter(|job| job.checked)
                .cloned()
                .collect()
        }
    }

    fn console_settings(&self) -> engine::Console {
        let preferences = self.data.preferences;
        engine::Console {
            minimized: preferences.console_minimized,
            background: preferences.console_background,
            text: preferences.console_text,
        }
    }

    unsafe fn make_preview(&mut self, only: Option<Vec<usize>>) {
        let console = self.console_settings();
        let jobs = self.action_jobs(only.as_deref());
        let lang = self.lang;
        if jobs.is_empty() {
            return;
        }
        if !self.spawn(move |out, cancel| {
            let total = jobs.len();
            let mut previews = Vec::with_capacity(total);
            for (index, job) in jobs.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let _ = out.send(Event::Progress(index, total, job.name.clone()));
                let started = std::time::Instant::now();
                let plan = engine::plan_with_status(&job, lang, &cancel, Some(console), &|text| {
                    let _ = out.send(Event::Status(text.to_owned()));
                });
                if !cancel.load(Ordering::Relaxed) {
                    let seconds = started.elapsed().as_secs();
                    let report = engine::preview_report(&job, &plan, seconds);
                    let _ = out.send(Event::Report(Box::new(report), None));
                }
                previews.push(Preview { job, plan });
            }
            if !cancel.load(Ordering::Relaxed) {
                let _ = out.send(Event::Preview(previews));
            }
            let _ = out.send(Event::SaveHistory);
        }) {
            return;
        }
        self.activity = Default::default();
        self.view = View::Preview;
        self.previews.clear();
        self.preview_index = 0;
        self.progress = self
            .tr("Vorschau wird erstellt …", "Preparing preview…")
            .to_owned();
        self.preview_list();
        self.render();
    }

    unsafe fn run(&mut self, only: Option<Vec<usize>>) {
        self.run_selected(only, false);
    }

    unsafe fn run_selected(&mut self, only: Option<Vec<usize>>, automatic: bool) {
        let from_preview = self.view == View::Preview;
        let mut jobs = if from_preview {
            self.previews.iter().map(|item| item.job.clone()).collect()
        } else {
            self.previews.clear();
            self.action_jobs(only.as_deref())
        };
        if jobs.is_empty() {
            return;
        }
        self.activity = Default::default();
        let previews = std::mem::take(&mut self.previews);
        let lang = self.lang;
        let data = self.store.dir.clone();
        let console = self.console_settings();
        let queue = jobs.iter().map(|job| job.id.clone()).collect();
        let hwnd = self.hwnd as usize;
        if !self.spawn(move |out, cancel| {
            let total = jobs.len();
            let mut results = previews.into_iter();
            for (index, job) in jobs.drain(..).enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let _ = out.send(Event::Progress(index, total, job.name.clone()));
                let expected = results.next();
                let status = |text: &str| {
                    let _ = out.send(Event::Status(text.to_owned()));
                };
                let report = match expected.as_ref().map(|item| &item.plan) {
                    Some(Err(error)) => engine::report(&job, Outcome::Skipped, error.clone(), 0),
                    Some(Ok(_)) | None => engine::execute_with_status(
                        &job, lang, &cancel, &data, Some(console), &status,
                    ),
                };
                let aborted = report.outcome == Outcome::Aborted;
                let (saved, confirmation) = mpsc::channel();
                if out.send(Event::Report(Box::new(report), Some(saved))).is_err() {
                    return;
                }
                PostMessageW(hwnd as HWND, WM_TIMER, 1, 0);
                if confirmation.recv().is_err() {
                    return;
                }
                if aborted {
                    break;
                }
            }
            let _ = out.send(Event::Finished(Ok(())));
        }) {
            self.view = View::Jobs;
            self.render();
            return;
        }
        self.activity.automatic = automatic;
        self.activity.run = true;
        self.activity.queue = queue;
        self.view = View::Jobs;
        self.show_tab(TAB_RUN);
        self.run_lines.clear();
        self.run_totals = [0; 2];
        self.run_counts_unknown = false;
        self.run_finished = None;
        self.progress = self
            .tr("Aufträge werden gestartet …", "Starting jobs…")
            .to_owned();
        self.sync_last_run_cells();
        self.render();
        if automatic && self.data.preferences.auto_start && self.data.preferences.auto_minimized
        {
            self.minimize();
        }
    }

    unsafe fn poll(&mut self) {
        let events: Vec<_> = self
            .work
            .as_ref()
            .map(|work| work.events.try_iter().take(128).collect())
            .unwrap_or_default();
        let changed = !events.is_empty();
        for event in events {
            match event {
                Event::Status(text) => {
                    if self.view == View::Jobs {
                        self.run_line(&text);
                    }
                    self.activity.stage = text;
                    self.activity.displayed = None;
                }
                Event::MonitorError(error) => {
                    self.notice(
                        self.tr(
                            "Überwachung konnte nicht starten",
                            "Could not start monitoring",
                        ),
                        &error,
                    );
                }
                Event::Progress(index, total, name) => {
                    self.activity.completed = index;
                    self.activity.current = index;
                    self.activity.start(total);
                    if self.view == View::Jobs {
                        self.run_line(&name);
                    }
                    self.activity.name = name.clone();
                    self.progress = format!(
                        "{} {} {} {total}  ·  {name}",
                        self.tr("Auftrag", "Job"),
                        index + 1,
                        self.tr("von", "of")
                    );
                    SendMessageW(self.controls[PROGRESS], PBM_SETMARQUEE, 1, 50);
                }
                Event::Preview(items) => {
                    let preferred = self.job_index.and_then(|index| self.data.jobs.get(index));
                    self.preview_index = items
                        .iter()
                        .position(|entry| Some(&entry.job) == preferred)
                        .unwrap_or(0);
                    self.previews = items;
                    self.preview_list();
                }
                Event::Report(report, saved) => {
                    if !report.dry_run {
                        self.activity.completed += 1;
                        self.activity.all_ok &= report.outcome == Outcome::Completed;
                        self.run_counts_unknown |= report.counts_unknown
                            || matches!(report.outcome, Outcome::Skipped | Outcome::Aborted);
                        self.run_totals[0] += report.copied;
                        self.run_totals[1] += report.failed;
                        self.run_line(&format!("{}: {}", report.name, self.result_text(&report)));
                    }
                    self.data.history.push(*report);
                    if let Some(saved) = saved {
                        self.data.trim_history();
                        if let Err(error) = self.store.save(&self.data) {
                            self.history_list();
                            self.finish_work(Err(error));
                            return;
                        }
                        let _ = saved.send(());
                        self.history_list();
                    }
                }
                Event::SaveHistory => {
                    self.data.trim_history();
                    self.history_list();
                    let state = self.data.clone();
                    let dir = self.store.dir.clone();
                    if self.spawn(move |out, _| {
                        let _ = out.send(Event::Finished(Store::save_in(&dir, &state)));
                    }) {
                        continue;
                    }
                    self.finish_work(self.store.save(&self.data));
                    return;
                }
                Event::Finished(result) => {
                    self.finish_work(result);
                    return;
                }
            }
        }
        if changed {
            self.render();
        }
        self.update_elapsed();
    }

    unsafe fn finish_work(&mut self, result: std::io::Result<()>) {
        let canceled = self.work.as_ref().is_some_and(|w| w.cancel.load(Ordering::Relaxed));
        if !self.unattended {
            self.history_failed = false;
        }
        if let Err(error) = result {
            self.history_failed = true;
            if self.unattended {
                eprintln!("{error}");
            } else {
                self.notice(
                    self.tr("Verlauf konnte nicht gespeichert werden", "Could not save history"),
                    &error.to_string(),
                );
            }
        }
        self.work = None;
        self.progress.clear();
        SendMessageW(self.controls[PROGRESS], PBM_SETMARQUEE, 0, 0);
        if self.activity.run {
            self.run_line(if canceled {
                self.tr("Lauf abgebrochen.", "Run canceled.")
            } else {
                self.tr("Lauf beendet.", "Run finished.")
            });
            self.run_finished = Some((self.activity.batch_seconds(), canceled));
        }
        self.sync_last_run_cells();
        let success = self.successful_run(canceled);
        if self.unattended && success {
            self.exit_code = 0;
        }
        if self.unattended || self.close_when_done
            || (success && self.data.preferences.close_after_run
                && (!self.data.preferences.close_only_automatic || self.activity.automatic))
        {
            DestroyWindow(self.hwnd);
            return;
        }
        if self.view == View::Preview && (canceled || self.previews.is_empty()) {
            self.previews.clear();
            self.view = View::Jobs;
        }
        self.render();
    }

    unsafe fn command(&mut self, id: usize, notification: i32) {
        if self.options_command(id, notification) {
            return;
        }
        if matches!(id, MON_MINUTES | MON_CHANGES)
            && matches!(self.editing, Some(Edit::Monitor(_)))
        {
            if notification == EN_KILLFOCUS as i32 {
                self.apply_monitor_minimum(id);
            } else if notification != EN_CHANGE as i32 {
                return;
            }
            self.refresh_monitor_hint();
            self.layout_editor_window();
            return;
        }
        if id == SEARCH {
            if notification == EN_CHANGE as i32 && self.editing.is_some() {
                self.search_changed();
            }
            return;
        }
        if self.editing.is_some()
            && (self.file_list_command(id, notification) || self.more_command(id, notification))
        {
            return;
        }
        if notification == CBN_SELCHANGE as i32 {
            match id {
                FOLDERS_EDIT => self.mode_changed(),
                FILE_INFO => {
                    self.refresh_advanced();
                    self.layout_editor_window();
                }
                _ => {}
            }
            return;
        }
        if notification != BN_CLICKED as i32 {
            return;
        }
        self.hide_job_tooltip();
        if self.editing.is_some() && self.advanced_click(id) {
            return;
        }
        match id {
            id if TABS.contains(&id) => self.show_tab(id),
            NEW_MONITOR => self.begin_monitor_edit(None),
            MON_EXPORT => self.export_monitor(),
            FORMATS => self.formats_menu(),
            SAVE_RCJ => self.export_rcj(),
            SAVE_CMD => self.export_selected_cmd(),
            HISTORY_FILTER => self.history_filter_menu(),
            MAIN_MENU => self.main_menu(),
            BACK => {
                self.view = View::Jobs;
                self.render();
            }
            NEW => {
                if self.monitor_index.is_some() {
                    self.begin_monitor_edit(None);
                } else {
                    self.begin_edit(Edit::New);
                }
            }
            EDIT => match self.selected_row() {
                Some(Row::Job(index)) => self.begin_edit(Edit::Existing(index)),
                Some(Row::Monitor(index)) => self.begin_monitor_edit(Some(index)),
                None => {}
            },
            DUPLICATE => {
                let marked = self.marked_jobs();
                if marked.len() > 1 {
                    self.duplicate_marked(&marked);
                } else if let Some(index) = self.job_index {
                    self.duplicate_job(index);
                }
            }
            SAVE => {
                self.save_edit();
            }
            EDITOR_COPY => self.copy_editor_command(),
            id if self.editing.is_some() && self.section_index(id).is_some() => {
                if let Some(index) = self.section_index(id) {
                    self.jump_to_section(index);
                }
            }
            id if self.editing.is_some() && MODES.contains(&id) => {
                self.mode_choice = MODES.iter().position(|&mode| mode == id).unwrap_or(0);
                self.mode_changed();
            }
            MOVE_TREE => self.mode_changed(),
            MOVE_TREE_TEXT => {
                win::checkbox(self.controls[MOVE_TREE], !win::checked(self.controls[MOVE_TREE]));
                self.mode_changed();
            }
            DISCARD => self.cancel_edit(),
            FROM_PICK | TO_PICK => {
                if let Some(path) = win::pick_folder(self.dialog_owner()) {
                    win::set_text(
                        self.controls[if id == FROM_PICK { FROM_EDIT } else { TO_EDIT }],
                        &path,
                    );
                }
            }
            CREATE_TEXT => {
                win::checkbox(self.controls[CREATE], !win::checked(self.controls[CREATE]));
            }
            UP | DOWN => {
                if self.job_index.is_some() {
                    if let Some(order) = self.step_order(&self.acted_jobs(), id == UP) {
                        self.apply_job_order(&order);
                    }
                }
            }
            REMOVE if self.monitor_index.is_some() => self.remove_monitor(),
            REMOVE if self.marked_jobs().len() > 1 => self.remove_marked(),
            REMOVE => {
                if let Some(index) = self.job_index {
                    let name = &self.data.jobs[index].name;
                    if self.confirm(
                        self.tr("Auftrag entfernen", "Remove job"),
                        &format!(
                            "\"{name}\"\r\n\r\n{}",
                            self.tr(
                                "Der Auftrag wird aus der Liste entfernt.",
                                "The job will be removed from the list."
                            )
                        ),
                        self.tr("Auftrag entfernen", "Remove job"),
                    ) {
                        let mut jobs = self.data.jobs.clone();
                        jobs.remove(index);
                        let selected = jobs.len().checked_sub(1).map(|last| index.min(last));
                        self.replace_jobs(jobs, selected);
                    }
                }
            }
            PREVIEW => self.make_preview(None),
            RUN => self.run_shortcut(),
            COPY_COMMAND => self.copy_command(),
            STOP => {
                let preview = self.view == View::Preview;
                if self.confirm(
                    if preview { self.tr("Vorschau abbrechen", "Cancel preview") } else { self.tr("Lauf abbrechen", "Cancel run") },
                    if preview { self.tr("Die Vorschau wird beendet.", "The preview will stop.") }
                    else { self.tr("Der laufende Auftrag wird beendet.\r\nBereits ausgeführte Dateiänderungen bleiben bestehen.", "The current job will stop.\r\nFile changes already made will remain.") },
                    if preview { self.tr("Vorschau abbrechen", "Cancel preview") } else { self.tr("Lauf abbrechen", "Cancel run") },
                ) {
                    if let Some(work) = &self.work { work.cancel.store(true, Ordering::Relaxed); }
                }
            }
            _ => {}
        }
    }

    unsafe fn notify(&mut self, pointer: LPARAM) {
        let header = &*(pointer as *const NMHDR);
        if header.idFrom == CONTROL_ID + CHANGE_LIST && header.code == LVN_GETDISPINFOW {
            self.change_text(&mut (*(pointer as *mut NMLVDISPINFOW)).item);
        } else if header.idFrom == CONTROL_ID + JOB_LIST && self.editing.is_none() {
            if header.code == LVN_ITEMCHANGED {
                let item = &*(pointer as *const NMLISTVIEW);
                let index = item.iItem as usize;
                if item.uChanged & LVIF_STATE != 0 {
                    let before = item.uOldState & LVIS_STATEIMAGEMASK;
                    let after = item.uNewState & LVIS_STATEIMAGEMASK;
                    if item.iItem >= 0 && before != after && after != 0 {
                        if index < self.data.jobs.len() {
                            self.set_job_checked(index, after == 0x2000);
                        } else {
                            win::list_state(self.controls[JOB_LIST], index, 0);
                        }
                        self.render();
                    }
                    if (item.uOldState ^ item.uNewState) & (LVIS_SELECTED | LVIS_FOCUSED) != 0 {
                        self.marks_changed();
                    }
                }
            } else if header.code == LVN_BEGINDRAG {
                let item = &*(pointer as *const NMLISTVIEW);
                if let Ok(index) = usize::try_from(item.iItem) {
                    PostMessageW(self.hwnd, JOB_DRAG, index, 0);
                }
            } else if header.code == NM_DBLCLK && self.work.is_none() {
                let item = &*(pointer as *const NMITEMACTIVATE);
                match usize::try_from(item.iItem)
                    .ok()
                    .and_then(|index| self.row_at(index))
                {
                    Some(Row::Job(index)) => self.begin_edit(Edit::Existing(index)),
                    Some(Row::Monitor(index)) => self.begin_monitor_edit(Some(index)),
                    None => {}
                }
            }
        } else if header.idFrom == CONTROL_ID + PREVIEW_LIST && header.code == LVN_ITEMCHANGED {
            if let Some(index) = win::selection(self.controls[PREVIEW_LIST]) {
                if index != self.preview_index {
                    self.preview_index = index;
                    self.preview_details();
                    self.layout();
                    SendMessageW(self.controls[PREVIEW_LIST], LVM_ENSUREVISIBLE, index, 0);
                }
            }
        } else if header.idFrom == CONTROL_ID + HISTORY_LIST {
            self.history_notify(header.code, pointer);
        }
    }

    unsafe fn close(&mut self) {
        if let Some(work) = &self.work {
            if self.confirm(
                self.tr("bRoboCopy schließen", "Close bRoboCopy"),
                self.tr(
                    "Der laufende Vorgang wird abgebrochen.",
                    "The current operation will be canceled.",
                ),
                self.tr("Abbrechen und schließen", "Cancel and close"),
            ) {
                work.cancel.store(true, Ordering::Relaxed);
                self.close_when_done = true;
            }
            return;
        }
        if self.editing.is_some() {
            self.cancel_edit();
            if self.editing.is_some() {
                return;
            }
        }
        DestroyWindow(self.hwnd);
    }

    unsafe fn paint(&self) {
        let mut paint: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(self.hwnd, &mut paint);
        let mut area: RECT = zeroed();
        GetClientRect(self.hwnd, &mut area);
        let px = |n| n * self.main_fonts.dpi / 96;
        FillRect(dc, &area, self.brushes[0]);
        let band = |top: i32, bottom: i32, brush: HBRUSH| {
            if top < bottom {
                let rect = RECT {
                    left: 0,
                    top,
                    right: area.right,
                    bottom,
                };
                FillRect(dc, &rect, brush);
            }
        };
        let chrome = px(JOBS_CHROME);
        band(0, chrome - 1, self.brushes[2]);
        band(chrome - 1, chrome, self.brushes[3]);
        let picker = self.controls[FORMATS];
        if GetWindowLongW(picker, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
            let mut bounds: RECT = zeroed();
            GetWindowRect(picker, &mut bounds);
            let mut corner = POINT {
                x: bounds.right,
                y: bounds.top,
            };
            ScreenToClient(self.hwnd, &mut corner);
            let x = corner.x + px(8);
            let line = RECT {
                left: x,
                top: px(10),
                right: x + px(1).max(1),
                bottom: px(32),
            };
            FillRect(dc, &line, self.brushes[3]);
            let mut tool: RECT = zeroed();
            GetWindowRect(self.controls[UP], &mut tool);
            let mut corner = POINT {
                x: tool.left,
                y: tool.top,
            };
            ScreenToClient(self.hwnd, &mut corner);
            let x = corner.x - px(TOOL_GAP / 2 + 2);
            let line = RECT {
                left: x,
                right: x + px(1).max(1),
                ..line
            };
            FillRect(dc, &line, self.brushes[3]);
        }
        if self.main_view() {
            let dock = px(self.dock_top(self.client().1));
            let tabs = dock + px(TAB_HEIGHT);
            let status = area.bottom - px(STATUS_HEIGHT);
            band(dock, dock + 1, self.brushes[3]);
            band(dock + 1, status, self.brushes[1]);
            band(tabs, tabs + 1, self.brushes[3]);
            band(status, status + 1, self.brushes[3]);
            band(status + 1, area.bottom, self.brushes[2]);
            if self.dock_tab == TAB_DETAILS {
                self.paint_details(dc);
            }
            let command = self.controls[COMMAND_TEXT];
            if GetWindowLongW(command, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
                let mut frame: RECT = zeroed();
                GetWindowRect(command, &mut frame);
                MapWindowPoints(null_mut(), self.hwnd, (&mut frame as *mut RECT).cast(), 2);
                InflateRect(&mut frame, 1, 1);
                FrameRect(dc, &frame, self.brushes[3]);
            }
        } else {
            let footer = area.bottom - px(self.footer_height());
            band(footer, footer + 1, self.brushes[3]);
            band(footer + 1, area.bottom, self.brushes[1]);
        }
        EndPaint(self.hwnd, &paint);
    }

    unsafe fn color(&self, dc: HDC, control: HWND, message: u32) -> LRESULT {
        let id = (GetDlgCtrlID(control) as usize).saturating_sub(CONTROL_ID);
        if id == HITS {
            return self.brushes[1] as LRESULT;
        }
        if matches!(message, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) {
            SetTextColor(dc, self.theme.ink);
            SetBkColor(dc, self.theme.surface);
            return self.brushes[0] as LRESULT;
        }
        if id == EDITOR_COMMAND {
            SetTextColor(
                dc,
                if self.command_error.get() {
                    self.theme.warning_text
                } else {
                    self.theme.ink
                },
            );
            SetBkColor(dc, self.theme.surface);
            return self.brushes[0] as LRESULT;
        }
        let (fg, brush) = match id {
            STATUS_LEFT | STATUS_RIGHT => (self.theme.muted, self.brushes[2]),
            RUN_SUMMARY | RUN_LOG => (self.theme.ink, self.brushes[1]),
            COMMAND_HINT | COUNT => (self.theme.muted, self.brushes[1]),
            PREVIEW_STATUS => (self.theme.muted, self.brushes[0]),
            ADVANCED_HINT if self.editor_mode() != Mode::Copy => {
                (self.theme.warning_text, self.brushes[0])
            }
            ADVANCED_HINT => (self.theme.muted, self.brushes[0]),
            id if self.is_rule(id) => (self.theme.line, self.brushes[3]),
            id if self.file_list_empty(id) => (self.theme.muted, self.brushes[0]),
            _ => (
                if self.advanced_muted(id) {
                    self.theme.muted
                } else {
                    self.theme.ink
                },
                self.brushes[0],
            ),
        };
        SetTextColor(dc, fg);
        SetBkMode(dc, TRANSPARENT as i32);
        if self.is_marked(id) {
            return self.brushes[4] as LRESULT;
        }
        brush as LRESULT
    }

    unsafe fn draw_control(&self, item: &DRAWITEMSTRUCT) {
        let id = (item.CtlID as usize).saturating_sub(CONTROL_ID);
        let fonts = self.fonts_for(id);
        if id == HITS {
            self.draw_hit(item);
            return;
        }
        if item.CtlType == ODT_COMBOBOX {
            let index = item.itemID as usize;
            let count = SendMessageW(item.hwndItem, CB_GETLBTEXTLEN, index, 0).max(0) as usize;
            let mut text = vec![0; count + 1];
            if count != 0 {
                SendMessageW(
                    item.hwndItem,
                    CB_GETLBTEXT,
                    index,
                    text.as_mut_ptr() as isize,
                );
            }
            let selected = item.itemState & ODS_SELECTED != 0;
            let (foreground, background) = if IsWindowEnabled(item.hwndItem) == 0 {
                (self.theme.muted, self.theme.panel)
            } else if selected {
                (self.theme.on_accent, self.theme.accent)
            } else {
                (self.theme.ink, self.theme.surface)
            };
            if options::is_color_combo(id) {
                text.splice(0..0, "      ".encode_utf16());
            }
            win::draw_cell(item, &mut text, fonts.normal_font, foreground, background);
            if options::is_color_combo(id) {
                self.draw_color_chip(item);
            }
            return;
        }
        if self.draw_toggle(item) {
            return;
        }
        let theme = &self.theme;
        if id == EDITOR_COPY {
            self.draw_copy_button(item);
            return;
        }
        if let Some(index) = self.section_index(id).filter(|_| self.editing.is_some()) {
            self.draw_section(item, index);
            return;
        }
        if let Some(index) = MODES.iter().position(|&mode| mode == id) {
            let selected = index == self.mode_choice;
            win::draw_button(
                item,
                fonts.normal_font,
                if selected { theme.on_accent } else { theme.ink },
                if selected { theme.accent } else { theme.surface },
                if selected { theme.accent } else { theme.line },
                win::ButtonFace::Text,
            );
            return;
        }
        if TABS.contains(&id) {
            win::draw_tab(
                item,
                fonts.normal_font,
                if self.dock_tab == id {
                    theme.ink
                } else {
                    theme.muted
                },
                theme.panel,
                (self.dock_tab == id).then_some(theme.accent),
            );
            return;
        }
        let disabled = IsWindowEnabled(item.hwndItem) == 0 || item.itemState & ODS_DISABLED != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let flat = matches!(id, NEW | EDIT | DUPLICATE | UP | DOWN | REMOVE | MAIN_MENU);
        let primary = id == RUN || matches!(id, SAVE | COPY_COMMAND);
        let colors = if disabled {
            if flat {
                (theme.faint, theme.chrome, theme.chrome)
            } else {
                (theme.faint, theme.panel, theme.line)
            }
        } else if primary {
            (theme.on_accent, theme.accent, theme.accent)
        } else if flat {
            if pressed {
                (theme.ink, theme.line, theme.line)
            } else {
                (theme.ink, theme.chrome, theme.chrome)
            }
        } else if pressed {
            (theme.ink, theme.chrome, theme.line)
        } else {
            (theme.ink, theme.surface, theme.line)
        };
        let glyph = jobs::toolbar_symbol(id).filter(|_| self.main_view() || id != RUN);
        let chevron = match id {
            FORMATS | HISTORY_FILTER => win::Chevron::Menu,
            _ => win::Chevron::None,
        };
        if id == REMOVE || id == COPY_COMMAND || (glyph.is_none() && matches!(chevron, win::Chevron::None)) {
            win::draw_button(
                item,
                fonts.normal_font,
                colors.0,
                colors.1,
                colors.2,
                match id {
                    EDIT => win::ButtonFace::Edit,
                    REMOVE => win::ButtonFace::Delete,
                    COPY_COMMAND => win::ButtonFace::Copy,
                    _ => win::ButtonFace::Text,
                },
            );
            return;
        }
        win::draw_command(
            item,
            win::CommandFace {
                font: fonts.normal_font,
                icon_font: fonts.icon_font,
                glyph,
                label: !self.label_hidden(id),
                chevron,
            },
            colors.0,
            colors.1,
            colors.2,
        );
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            self.remove_tray();
            for brush in self.brushes {
                DeleteObject(brush);
            }
        }
    }
}

static STALE_LISTS: AtomicBool = AtomicBool::new(false);
static STALE_CONTROLS: AtomicBool = AtomicBool::new(false);
static STALE_TRAY: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>;
    if message != 0 && message == TASKBAR_CREATED.load(Ordering::Relaxed) {
        STALE_TRAY.store(true, Ordering::Relaxed);
        return 0;
    }
    if message == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if let Some(result) = menu::paint_bar(hwnd, message, w, l) {
        return result;
    }
    if let Some(app) = ptr.as_ref().and_then(|holder| holder.try_borrow_mut().ok()) {
        let mut app = app;
        match message {
            help::OPEN_FAILED => {
                app.notice(app.tr("Handbuch", "Manual"), &help::open_error(app.lang));
                return 0;
            }
            run_options::TRAY_MESSAGE => {
                app.tray_click(l);
                return 0;
            }
            WM_SIZE => {
                if w == SIZE_MINIMIZED as usize {
                    if app.data.preferences.minimize_to_tray {
                        app.hide_to_tray();
                    }
                } else {
                    app.layout();
                }
                return 0;
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(l as *mut MINMAXINFO);
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut screen = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..zeroed()
                };
                if GetMonitorInfoW(monitor, &mut screen) != 0 {
                    info.ptMinTrackSize.x =
                        (850 * app.main_fonts.dpi / 96).min(screen.rcWork.right - screen.rcWork.left);
                    info.ptMinTrackSize.y =
                        (650 * app.main_fonts.dpi / 96).min(screen.rcWork.bottom - screen.rcWork.top);
                }
                return 0;
            }
            WM_DPICHANGED => {
                let dpi = (w & 0xffff) as i32;
                let _old = std::mem::replace(&mut app.main_fonts, WindowFonts::new(hwnd, dpi));
                apply_dpi_bounds(hwnd, l);
                app.apply_fonts();
                app.apply_check_accents();
                app.layout();
                return 0;
            }
            DIALOG_DPI => {
                app.set_dialog_dpi(w as i32);
                if l as HWND == app.editor_window {
                    app.layout_editor_window();
                } else {
                    app.layout_options();
                }
                return 0;
            }
            WM_SYSCOMMAND if w & 0xfff0 == SC_KEYMENU as usize && l != b' ' as isize => {
                app.reveal_menu_bar();
                drop(app);
                menu::keyboard_cues(true);
                let result = DefWindowProcW(hwnd, message, w, l);
                menu::keyboard_cues(false);
                if let Ok(app) = (*ptr).try_borrow() {
                    app.conceal_menu_bar();
                }
                return result;
            }
            WM_INITMENUPOPUP if (l as u32) >> 16 == 0 => {
                if app.fill_menu(w as HMENU) {
                    return 0;
                }
            }
            WM_COMMAND if l == 0 && w >> 16 == 0 && w & 0xffff >= menu::MENU_FIRST => {
                app.menu_command(w & 0xffff);
                return 0;
            }
            options::OPTIONS_PAINT => {
                app.paint_options(w != 0);
                return 1;
            }
            options::OPTIONS_SCROLL => {
                app.options_scroll_message(l as u32, w);
                return 0;
            }
            options::OPTIONS_LAYOUT => {
                app.layout_options();
                return 0;
            }
            options::OPTIONS_CLOSE => {
                app.close_options();
                return 0;
            }
            options::OPTIONS_APPLY => {
                app.options_apply(w, l as usize);
                return 0;
            }
            WM_COMMAND => {
                if let Some(id) = (w & 0xffff).checked_sub(CONTROL_ID) {
                    let mut notification = ((w >> 16) & 0xffff) as i32;
                    if notification == CBN_SELCHANGE as i32
                        && SendMessageW(l as HWND, CB_GETDROPPEDSTATE, 0, 0) != 0
                    {
                        app.dropped_change = Some(id);
                        return 0;
                    }
                    if notification == CBN_CLOSEUP as i32 && app.dropped_change == Some(id) {
                        app.dropped_change = None;
                        notification = CBN_SELCHANGE as i32;
                    }
                    app.command(id, notification);
                    app.refresh_editor_draft();
                }
                if let Some(popup) = app.popup.take() {
                    drop(app);
                    let picked = TrackPopupMenu(
                        popup.menu,
                        TPM_RETURNCMD | popup.flags,
                        popup.at.x,
                        popup.at.y,
                        0,
                        hwnd,
                        null(),
                    ) as usize;
                    DestroyMenu(popup.menu);
                    if let Ok(mut app) = (*ptr).try_borrow_mut() {
                        app.popup_picked(popup.kind, picked);
                    }
                }
                return 0;
            }
            WM_NOTIFY if l != 0 => {
                let note = &*(l as *const NMHDR);
                if note.hwndFrom == app.controls[JOB_LIST] && note.code == NM_CUSTOMDRAW {
                    return app.draw_jobs(l as *mut NMLVCUSTOMDRAW);
                }
                if note.hwndFrom == app.controls[HISTORY_LIST] && note.code == NM_CUSTOMDRAW {
                    return app.draw_history(l as *mut NMLVCUSTOMDRAW);
                }
                if (note.hwndFrom == app.controls[PREVIEW_LIST]
                    || note.hwndFrom == app.controls[CHANGE_LIST])
                    && note.code == NM_CUSTOMDRAW
                {
                    return app.draw_plain_list(note.hwndFrom, l as *mut NMLVCUSTOMDRAW);
                }
                app.notify(l);
                return 0;
            }
            JOB_LIST_INPUT => return app.job_input(w as u32, l).into(),
            MARKS_CHANGED => {
                app.sync_marks();
                return 0;
            }
            JOB_DRAG => {
                app.begin_job_drag(w);
                return 0;
            }
            WM_CONTEXTMENU if w == app.controls[JOB_LIST] as usize => {
                if let Some((menu, anchor, index)) = app.job_context_menu(l) {
                    drop(app);
                    let picked = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        anchor.x,
                        anchor.y,
                        0,
                        hwnd,
                        null(),
                    ) as usize;
                    DestroyMenu(menu);
                    if let Ok(mut app) = (*ptr).try_borrow_mut() {
                        app.job_menu_action(index, picked);
                    }
                }
                return 0;
            }
            SCROLL_EDITOR => {
                app.section_jump.set(None);
                app.scroll_editor(w as i32);
                app.update_active_section();
                return 0;
            }
            EDITOR_PAINT => {
                app.paint_editor();
                return 1;
            }
            EDITOR_LAYOUT => {
                app.layout_editor_window();
                return 0;
            }
            EDITOR_ENTER => {
                app.editor_enter();
                app.refresh_editor_draft();
                return 0;
            }
            EDITOR_ESCAPE => {
                if !app.clear_search() {
                    app.cancel_edit();
                }
                app.refresh_editor_draft();
                return 0;
            }
            SEARCH_STEP => {
                app.step_hit(w == 1);
                return 0;
            }
            SEARCH_PICK => {
                app.open_hit(w);
                return 0;
            }
            VIEWPORT_PAINT => {
                app.paint_search_mark(w as HDC);
                return 0;
            }
            WM_TIMER => {
                app.refresh_tray(STALE_TRAY.swap(false, Ordering::Relaxed));
                if STALE_LISTS.swap(false, Ordering::Relaxed) {
                    InvalidateRect(app.controls[JOB_LIST], null(), 0);
                    InvalidateRect(app.controls[HISTORY_LIST], null(), 0);
                }
                if STALE_CONTROLS.swap(false, Ordering::Relaxed) {
                    for window in [hwnd, app.editor_window, app.options_window] {
                        RedrawWindow(
                            window,
                            null(),
                            null_mut(),
                            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
                        );
                    }
                }
                app.follow_editor_focus();
                app.follow_options_focus();
                app.expire_command_copied();
                app.poll();
                app.update_job_pointer();
                return 0;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                return app.color(w as HDC, l as HWND, message)
            }
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | WM_ACTIVATE => {
                app.update_theme();
            }
            WM_SETFOCUS if app.editing.is_none() => {
                let target = if app.view == View::Preview {
                    PREVIEW_LIST
                } else {
                    JOB_LIST
                };
                SetFocus(app.controls[target]);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                app.paint();
                return 0;
            }
            WM_DRAWITEM => {
                app.draw_control(&*(l as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_CLOSE => {
                app.close();
                return 0;
            }
            _ => {}
        }
    } else if message == WM_NOTIFY && l != 0 && (*(l as *const NMHDR)).code == NM_CUSTOMDRAW {
        STALE_LISTS.store(true, Ordering::Relaxed);
    } else if matches!(
        message,
        WM_DRAWITEM
            | WM_CTLCOLORSTATIC
            | WM_CTLCOLORBTN
            | WM_CTLCOLOREDIT
            | EDITOR_PAINT
            | VIEWPORT_PAINT
            | options::OPTIONS_PAINT
    ) {
        STALE_CONTROLS.store(true, Ordering::Relaxed);
    }
    DefWindowProcW(hwnd, message, w, l)
}

unsafe fn activate_existing(class_name: &[u16]) -> i32 {
    for _ in 0..40 {
        let hwnd = FindWindowW(class_name.as_ptr(), null());
        if !hwnd.is_null() {
            if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(hwnd, run_options::TRAY_MESSAGE, 0, WM_LBUTTONUP as LPARAM);
            } else {
                SetForegroundWindow(GetLastActivePopup(hwnd));
            }
            return 0;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    2
}

unsafe fn take_over(unattended: bool) -> bool {
    let report = |message: &str, lang: Lang, dark| {
        if unattended {
            return;
        }
        let title = lang.text("bRoboCopy konnte nicht starten", "bRoboCopy could not start");
        if win::try_dialog(title, message, &[lang.text("Schließen", "Close")], dark).is_err() {
            MessageBoxW(null_mut(), wide(message).as_ptr(), wide("bRoboCopy").as_ptr(), MB_OK | MB_ICONWARNING);
        }
    };
    let pending = match TakeOver::pending() {
        Ok(Some(pending)) => pending,
        Ok(None) => return true,
        Err(error) => {
            report(&error.to_string(), Lang::system(), Theme::resolve(Appearance::Windows).dark);
            return false;
        }
    };
    let preferences = pending.preferences();
    let lang = preferences.language.resolve();
    let dark = Theme::resolve(preferences.appearance).dark;
    let ask = || {
        if unattended {
            return Err(std::io::ErrorKind::WouldBlock.into());
        }
        let message = format!(
            "{}\r\n\r\n{}\r\n{}\r\n{}\r\n{}\r\n\r\n{}",
            lang.text("bRoboCopy ist jetzt installiert.", "bRoboCopy is installed now."),
            lang.text("Aufträge, Verlauf und Einstellungen übernehmen von", "Import jobs, history and settings from"),
            pending.program.display(),
            lang.text("nach", "to"),
            pending.target.display(),
            lang.text("Vorhandene werden gesichert und ersetzt.", "Existing ones will be backed up and replaced."),
        );
        let buttons = [lang.text("Übernehmen", "Import"), lang.text("Ohne Übernahme starten", "Start without importing")];
        win::try_dialog(lang.text("Einstellungen übernehmen?", "Import settings?"), &message, &buttons, dark)
            .map(|choice| choice == Some(0))
    };
    let apply = |accept| {
        pending.apply(accept, lang)?;
        if accept {
            crate::release_ui::carry_check(&pending.program, &pending.target);
        }
        Ok::<_, std::io::Error>(())
    };
    let Err(failed) = crate::takeover::run(pending.has_settings(), ask, apply) else { return true };
    report(&failed.message("bRoboCopy", &failed.error.to_string(), |de, en| lang.text(de, en)), lang, dark);
    false
}

pub fn open(unattended: bool) -> i32 {
    unsafe {
        let lang = Lang::system();
        let class_name = wide("brobocopy.window");
        let _instance_lock = match brobocopy::instance_lock("instance") {
            Ok(Some(lock)) => lock,
            Ok(None) if unattended => return 2,
            Ok(None) => return activate_existing(&class_name),
            Err(error) => {
                if !unattended {
                    win::dialog(null_mut(), lang.text("bRoboCopy konnte nicht starten", "bRoboCopy could not start"),
                        &error.to_string(), &[lang.text("Schließen", "Close")], 0,
                        Theme::resolve(Appearance::Windows).dark);
                }
                return 2;
            }
        };
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let common = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES
                | ICC_PROGRESS_CLASS
                | ICC_STANDARD_CLASSES
                | ICC_BAR_CLASSES,
        };
        InitCommonControlsEx(&common);
        LoadLibraryExW(
            wide("Msftedit.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if !take_over(unattended) {
            CoUninitialize();
            return 2;
        }
        let (store, data) = match Store::open() {
            Ok(opened) => opened,
            Err(_) if unattended => {
                CoUninitialize();
                return 2;
            }
            Err(error) => {
                let message = match error.kind() {
                    std::io::ErrorKind::InvalidData => lang.text("Die Auftragsdatei ist beschädigt oder hat ein unbekanntes Format.\r\nVor Änderungen an der Datei bitte eine Kopie aufbewahren.", "The job file is damaged or has an unknown format.\r\nKeep a copy of the file before you change anything."),
                    std::io::ErrorKind::PermissionDenied => lang.text("Kein Zugriff auf die Auftragsdatei.\r\nBitte die Berechtigungen der Datei und ihres Ordners prüfen.", "No access to the job file.\r\nCheck the permissions of the file and its folder."),
                    _ => lang.text("Aufträge konnten nicht geladen werden.\r\nBitte prüfen, ob bRoboCopy bereits geöffnet ist.", "Jobs could not be loaded.\r\nCheck whether bRoboCopy is already open."),
                };
                win::dialog(null_mut(), lang.text("bRoboCopy konnte nicht starten", "bRoboCopy could not start"),
                    &format!("{message}\r\n\r\n{error}"),
                    &[lang.text("Schließen", "Close")], 0, Theme::resolve(Appearance::Windows).dark);
                CoUninitialize();
                return 2;
            }
        };
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, win::APP_ICON);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: icon,
            ..zeroed()
        };
        RegisterClassW(&class);
        let mut work: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForSystem() as i32;
        let width = (1035 * dpi / 96).min((work.right - work.left - 28).max(1));
        let height = (690 * dpi / 96).min((work.bottom - work.top - 28).max(1));
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class_name.as_ptr(),
            wide("bRoboCopy").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            CoUninitialize();
            return 2;
        }
        let app = Box::new(RefCell::new(App::new(hwnd, store, data)));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&*app as *const RefCell<App>) as isize);
        {
            let mut inner = app.borrow_mut();
            inner.jobs_list();
            inner.history_list();
            inner.refresh_command();
            inner.render();
        }
        let taskbar = RegisterWindowMessageW(windows_sys::w!("TaskbarCreated"));
        if SetTimer(hwnd, 1, 130, None) != 0 && taskbar != 0
            && ChangeWindowMessageFilterEx(hwnd, taskbar, MSGFLT_ALLOW, null_mut()) != 0
        {
            TASKBAR_CREATED.store(taskbar, Ordering::Relaxed);
        }
        if unattended {
            let mut app = app.borrow_mut();
            if app.count() == 0 {
                DestroyWindow(hwnd);
                drop(app);
                CoUninitialize();
                return 2;
            }
            app.unattended = true;
            app.exit_code = 1;
            if app.data.preferences.auto_start && app.data.preferences.auto_minimized {
                ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
                app.minimize();
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            app.startup();
            app.run_selected(None, true);
            if app.work.is_none() {
                DestroyWindow(hwnd);
                drop(app);
                CoUninitialize();
                return 1;
            }
        } else {
            ShowWindow(hwnd, SW_SHOW);
            app.borrow_mut().startup();
        }
        let mut message: MSG = zeroed();
        loop {
            run_options::show_countdown(&app);
            updates::show_updates(&app);
            if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                break;
            }
            let (editor, options) = app
                .try_borrow()
                .map_or((null_mut(), null_mut()), |app| (app.editor_window, app.options_window));
            let dialog = [editor, options]
                .into_iter()
                .find(|&window| {
                    !window.is_null()
                        && (message.hwnd == window || IsChild(window, message.hwnd) != 0)
                })
                .unwrap_or(hwnd);
            if dialog == editor
                && message.message == WM_KEYDOWN
                && message.wParam == VK_F as usize
                && GetKeyState(VK_CONTROL as i32) < 0
            {
                if let Ok(app) = app.try_borrow() {
                    app.focus_search();
                    continue;
                }
            }
            if message.message == WM_KEYDOWN && message.wParam == VK_F1 as usize {
                if let Ok(app) = app.try_borrow() {
                    app.open_manual(dialog);
                    continue;
                }
            }
            if dialog == hwnd {
                if let Ok(mut app) = app.try_borrow_mut() {
                    if app.shortcut(&message) {
                        continue;
                    }
                }
            }
            if IsDialogMessageW(dialog, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        let code = app.borrow().exit_code;
        drop(app);
        CoUninitialize();
        code
    }
}
