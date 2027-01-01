// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use brobocopy::model::Preferences;
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetActiveWindow};
use windows_sys::Win32::UI::Shell::{RemoveWindowSubclass, SetWindowSubclass};

pub(super) const OPTIONS_PAINT: u32 = WM_APP + 40;
pub(super) const OPTIONS_SCROLL: u32 = WM_APP + 41;
pub(super) const OPTIONS_LAYOUT: u32 = WM_APP + 42;
pub(super) const OPTIONS_CLOSE: u32 = WM_APP + 43;
pub(super) const OPTIONS_APPLY: u32 = WM_APP + 44;

const FIRST: usize = editor::END;
const PAGE: usize = FIRST;
const CLOSE: usize = FIRST + 1;
const AUTO_START: usize = FIRST + 2;
const AUTO_MINIMIZED: usize = FIRST + 3;
const TRAY: usize = FIRST + 4;
const MENU_BAR: usize = FIRST + 5;
const CLOSE_AFTER_RUN: usize = FIRST + 6;
const LOGS: usize = FIRST + 7;
const THEME: usize = FIRST + 8;
const LANGUAGE: usize = FIRST + 9;
const OPEN_FOLDER: usize = FIRST + 10;
const SWITCH_STORE: usize = FIRST + 11;
const CONSOLE: usize = FIRST + 12;
const CONSOLE_EXPAND: usize = FIRST + 13;
const CONSOLE_BACK: usize = FIRST + 14;
const CONSOLE_TEXT: usize = FIRST + 15;
const CLOSE_ONLY_AUTOMATIC: usize = FIRST + 16;
const UPDATE_AUTO: usize = FIRST + 17;
pub(super) const END: usize = FIRST + 18;
pub(super) const COMBOS: [usize; 5] = [LOGS, THEME, LANGUAGE, CONSOLE_BACK, CONSOLE_TEXT];
const CONSOLE_COLORS: [(u32, &str, &str); 16] = [
    (0x0C0C0C, "Schwarz", "Black"),
    (0xDA3700, "Dunkelblau", "Dark blue"),
    (0x0EA113, "Dunkelgrün", "Dark green"),
    (0xDD963A, "Dunkeltürkis", "Dark cyan"),
    (0x1F0FC5, "Dunkelrot", "Dark red"),
    (0x981788, "Dunkelviolett", "Dark magenta"),
    (0x009CC1, "Dunkelgelb", "Dark yellow"),
    (0xCCCCCC, "Grau", "Gray"),
    (0x767676, "Dunkelgrau", "Dark gray"),
    (0xFF783B, "Blau", "Blue"),
    (0x0CC616, "Grün", "Green"),
    (0xD6D661, "Türkis", "Cyan"),
    (0x5648E7, "Rot", "Red"),
    (0x9E00B4, "Violett", "Magenta"),
    (0xA5F1F9, "Gelb", "Yellow"),
    (0xF2F2F2, "Weiß", "White"),
];
const TOGGLES: [usize; 8] = [
    CONSOLE,
    AUTO_START,
    AUTO_MINIMIZED,
    CLOSE_AFTER_RUN,
    CLOSE_ONLY_AUTOMATIC,
    TRAY,
    MENU_BAR,
    UPDATE_AUTO,
];
const MARGIN: i32 = 20;
const FOOTER: i32 = 52;
const TOGGLE_WIDTH: i32 = 92;
const FIELD_HEIGHT: i32 = 28;

pub(super) enum Piece {
    Heading(String, i32, bool),
    Card {
        area: RECT,
        icon: &'static str,
        title: String,
        title_top: i32,
        note: String,
        mono: bool,
        sample: bool,
        text_left: i32,
        text_width: i32,
    },
}

struct Entry {
    group: Option<(&'static str, &'static str)>,
    icon: &'static str,
    title: String,
    note: String,
    mono: bool,
    sample: bool,
    controls: Vec<(usize, i32)>,
}

pub(super) fn contains(id: usize) -> bool {
    (FIRST..END).contains(&id)
}

pub(super) fn is_color_combo(id: usize) -> bool {
    matches!(id, CONSOLE_BACK | CONSOLE_TEXT)
}

impl App {
    pub(super) fn options_open(&self) -> bool {
        unsafe { !self.options_window.is_null() && IsWindowVisible(self.options_window) != 0 }
    }

    pub(super) unsafe fn create_options(&mut self, button: u32, combo: u32) {
        let instance = GetModuleHandleW(null());
        if self.options_window.is_null() {
            let class = wide("brobocopy.options");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(options_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: LoadIconW(instance, win::APP_ICON),
                ..zeroed()
            });
            self.options_window = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                class.as_ptr(),
                null(),
                WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                self.hwnd,
                null_mut(),
                instance,
                null(),
            );
        }
        let window = self.options_window;
        win::set_text(window, self.tr("Optionen", "Options"));
        let page_class = wide("brobocopy.options.page");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(page_proc),
            hInstance: instance,
            lpszClassName: page_class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        });
        let page = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            page_class.as_ptr(),
            null(),
            WS_CHILD | WS_VSCROLL | WS_CLIPCHILDREN,
            0,
            0,
            1,
            1,
            window,
            (CONTROL_ID + PAGE) as HMENU,
            instance,
            null(),
        );
        self.controls[PAGE] = page;
        self.controls[CLOSE] = win::control(
            window,
            (CONTROL_ID + CLOSE) as i32,
            "Button",
            self.tr("Schließen", "Close"),
            button,
            false,
        );
        for id in [
            CONSOLE,
            CONSOLE_EXPAND,
            CONSOLE_BACK,
            CONSOLE_TEXT,
            AUTO_START,
            AUTO_MINIMIZED,
            CLOSE_AFTER_RUN,
            CLOSE_ONLY_AUTOMATIC,
            THEME,
            LANGUAGE,
            MENU_BAR,
            TRAY,
            LOGS,
            OPEN_FOLDER,
            SWITCH_STORE,
            UPDATE_AUTO,
        ] {
            let (class, style) = if COMBOS.contains(&id) {
                ("ComboBox", combo)
            } else {
                ("Button", button)
            };
            self.controls[id] = win::control(page, (CONTROL_ID + id) as i32, class, "", style, false);
        }
        win::set_text(self.controls[OPEN_FOLDER], self.tr("Ordner öffnen", "Open folder"));
        let follow = self.tr("Wie Windows", "Follow Windows");
        for (id, items) in [
            (THEME, vec![follow, self.tr("Hell", "Light"), self.tr("Dunkel", "Dark")]),
            (LANGUAGE, vec![follow, "Deutsch", "English"]),
            (CONSOLE_BACK, self.color_names()),
            (CONSOLE_TEXT, self.color_names()),
        ] {
            for item in items {
                SendMessageW(
                    self.controls[id],
                    CB_ADDSTRING,
                    0,
                    wide(item).as_ptr() as isize,
                );
            }
        }
        for days in Preferences::LOG_DAYS {
            let label = if days == 0 {
                self.tr("Unbegrenzt", "Unlimited").to_owned()
            } else {
                format!("{days} {}", self.tr("Tage", "days"))
            };
            SendMessageW(self.controls[LOGS], CB_ADDSTRING, 0, wide(&label).as_ptr() as isize);
        }
    }

    fn color_names(&self) -> Vec<&'static str> {
        CONSOLE_COLORS
            .iter()
            .map(|&(_, de, en)| self.tr(de, en))
            .collect()
    }

    pub(super) unsafe fn theme_options(&self) {
        let dark = i32::from(self.theme.dark);
        DwmSetWindowAttribute(
            self.options_window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        SetWindowTheme(
            self.controls[PAGE],
            wide(if self.theme.dark {
                "DarkMode_Explorer"
            } else {
                "Explorer"
            })
            .as_ptr(),
            null(),
        );
        for id in COMBOS {
            let combo = self.controls[id];
            let theme = wide(if self.theme.dark {
                "DarkMode_CFD"
            } else {
                "Explorer"
            });
            SetWindowTheme(combo, theme.as_ptr(), null());
            SetWindowSubclass(combo, Some(editor::wheel_to_parent), 5, 0);
            if self.theme.dark {
                SetWindowSubclass(combo, Some(editor::combo_proc), 3, self.theme.chrome as usize);
            } else {
                RemoveWindowSubclass(combo, Some(editor::combo_proc), 3);
            }
        }
        RedrawWindow(
            self.options_window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME,
        );
    }

    pub(super) unsafe fn open_options(&mut self) {
        if self.options_open() || !self.main_view() || self.editing.is_some() {
            return;
        }
        self.set_dialog_dpi(self.main_fonts.dpi);
        let monitor = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..zeroed()
        };
        GetMonitorInfoW(monitor, &mut screen);
        let work = screen.rcWork;
        let mut owner = RECT::default();
        GetWindowRect(self.hwnd, &mut owner);
        let margin = 12 * self.dialog_fonts.dpi / 96;
        let width = (700 * self.dialog_fonts.dpi / 96).min(work.right - work.left - 2 * margin);
        let height = (760 * self.dialog_fonts.dpi / 96).min(work.bottom - work.top - 2 * margin);
        let x = ((owner.left + owner.right - width) / 2)
            .min(work.right - margin - width)
            .max(work.left + margin);
        let y = ((owner.top + owner.bottom - height) / 2)
            .min(work.bottom - margin - height)
            .max(work.top + margin);
        self.options_scroll.set(0);
        self.refresh_options();
        SetWindowPos(
            self.options_window,
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        EnableWindow(self.hwnd, 0);
        ShowWindow(self.options_window, SW_SHOW);
        self.layout_options();
        SetFocus(self.controls[CONSOLE]);
    }

    pub(super) unsafe fn close_options(&mut self) {
        if !self.options_open() {
            return;
        }
        EnableWindow(self.hwnd, 1);
        ShowWindow(self.options_window, SW_HIDE);
        SetActiveWindow(self.hwnd);
        SetFocus(self.controls[JOB_LIST]);
    }

    pub(super) unsafe fn refresh_options(&self) {
        let preferences = self.data.preferences;
        for (id, current) in [
            (
                THEME,
                Appearance::OPTIONS
                    .iter()
                    .position(|&value| value == preferences.appearance),
            ),
            (
                LANGUAGE,
                Language::OPTIONS
                    .iter()
                    .position(|&value| value == preferences.language),
            ),
            (
                LOGS,
                Preferences::LOG_DAYS.iter().position(|&days| days == preferences.log_days),
            ),
            (
                CONSOLE_BACK,
                Some(usize::from(preferences.console_background)),
            ),
            (CONSOLE_TEXT, Some(usize::from(preferences.console_text))),
        ] {
            win::combo_choose(self.controls[id], current.unwrap_or(0));
        }
        InvalidateRect(self.controls[CONSOLE_EXPAND], null(), 0);
        EnableWindow(
            self.controls[AUTO_MINIMIZED],
            i32::from(preferences.auto_start),
        );
        win::set_text(
            self.controls[SWITCH_STORE],
            if self.store.is_portable() {
                self.tr("Nach AppData wechseln…", "Switch to AppData…")
            } else {
                self.tr(
                    "In den Programmordner wechseln…",
                    "Switch to the program folder…",
                )
            },
        );
        for id in TOGGLES {
            InvalidateRect(self.controls[id], null(), 0);
        }
    }

    fn toggle_value(&self, id: usize) -> bool {
        let preferences = &self.data.preferences;
        match id {
            CONSOLE => preferences.console_minimized,
            AUTO_START => preferences.auto_start,
            AUTO_MINIMIZED => preferences.auto_start && preferences.auto_minimized,
            CLOSE_AFTER_RUN => preferences.close_after_run,
            CLOSE_ONLY_AUTOMATIC => preferences.close_only_automatic,
            TRAY => preferences.minimize_to_tray,
            UPDATE_AUTO => preferences.update_auto,
            _ => preferences.menu_bar,
        }
    }

    unsafe fn save_preferences(&mut self, previous: Preferences) -> bool {
        if let Err(error) = self.store.save(&self.data) {
            self.data.preferences = previous;
            self.refresh_options();
            self.notice(
                self.tr("Speichern fehlgeschlagen", "Could not save"),
                &error.to_string(),
            );
            return false;
        }
        true
    }

    pub(super) unsafe fn options_command(&mut self, id: usize, notification: i32) -> bool {
        if !contains(id) {
            return false;
        }
        let previous = self.data.preferences;
        let preferences = &mut self.data.preferences;
        if notification == CBN_SELCHANGE as i32 {
            let index = win::combo_selected(self.controls[id]);
            match id {
                LOGS => {
                    let Some(&days) = Preferences::LOG_DAYS.get(index) else {
                        self.refresh_options();
                        return true;
                    };
                    self.data.preferences.log_days = days;
                    if self.save_preferences(previous) && days != previous.log_days {
                        self.expire_logs();
                    }
                    self.refresh_options();
                    return true;
                }
                THEME | LANGUAGE => {
                    PostMessageW(self.hwnd, OPTIONS_APPLY, id, index as isize);
                    return true;
                }
                CONSOLE_BACK | CONSOLE_TEXT => {
                    let color = index.min(15) as u8;
                    if id == CONSOLE_BACK {
                        self.data.preferences.console_background = color;
                    } else {
                        self.data.preferences.console_text = color;
                    }
                    if self.save_preferences(previous) {
                        InvalidateRect(self.controls[PAGE], null(), 0);
                    }
                    return true;
                }
                _ => return true,
            }
        }
        if notification != BN_CLICKED as i32 {
            return true;
        }
        match id {
            CLOSE => {
                self.close_options();
                return true;
            }
            OPEN_FOLDER => {
                self.open_storage_folder();
                return true;
            }
            SWITCH_STORE => {
                self.switch_storage();
                return true;
            }
            CONSOLE_EXPAND => {
                self.options_console_open.set(!self.options_console_open.get());
                self.layout_options();
                SetFocus(self.controls[CONSOLE_EXPAND]);
                return true;
            }
            CONSOLE => preferences.console_minimized = !previous.console_minimized,
            AUTO_START => preferences.auto_start = !previous.auto_start,
            AUTO_MINIMIZED if previous.auto_start => {
                preferences.auto_minimized = !previous.auto_minimized
            }
            CLOSE_AFTER_RUN => preferences.close_after_run = !previous.close_after_run,
            CLOSE_ONLY_AUTOMATIC if previous.close_after_run => {
                preferences.close_only_automatic = !previous.close_only_automatic
            }
            TRAY => preferences.minimize_to_tray = !previous.minimize_to_tray,
            MENU_BAR => preferences.menu_bar = !previous.menu_bar,
            UPDATE_AUTO => preferences.update_auto = !previous.update_auto,
            _ => return true,
        }
        if self.save_preferences(previous) {
            if id == MENU_BAR {
                self.show_menu_bar(self.data.preferences.menu_bar);
            }
            if id == UPDATE_AUTO {
                self.check_updates_if_due();
            }
            self.refresh_options();
            if matches!(id, CLOSE_AFTER_RUN | UPDATE_AUTO) {
                self.layout_options();
                SetFocus(self.controls[id]);
            }
        }
        true
    }

    pub(super) unsafe fn options_apply(&mut self, id: usize, index: usize) {
        let previous = self.data.preferences;
        match id {
            THEME => self.data.preferences.appearance = Appearance::OPTIONS[index.min(2)],
            _ => self.data.preferences.language = Language::OPTIONS[index.min(2)],
        }
        if self.data.preferences == previous || !self.save_preferences(previous) {
            return;
        }
        self.apply_preferences();
        if self.options_open() {
            win::set_text(self.options_window, self.tr("Optionen", "Options"));
            self.refresh_options();
            self.layout_options();
            SetFocus(self.controls[id]);
        }
    }

    fn options_entries(&self) -> Vec<Entry> {
        let entry = |group, icon, title: &str, note: &str, controls: Vec<(usize, i32)>| Entry {
            group,
            icon,
            title: title.to_owned(),
            note: note.to_owned(),
            mono: false,
            sample: false,
            controls,
        };
        let toggle = |id| vec![(id, TOGGLE_WIDTH)];
        let portable = self.store.is_portable();
        let mut entries = vec![
            entry(
                Some(("Ausführen", "Run")),
                "\u{e756}",
                self.tr("Robocopy-Fenster minimiert starten", "Start Robocopy windows minimized"),
                self.tr(
                    "Das Fenster lässt sich jederzeit über die Taskleiste öffnen.",
                    "You can open the window from the taskbar at any time.",
                ),
                vec![(CONSOLE, TOGGLE_WIDTH), (CONSOLE_EXPAND, 32)],
            ),
            entry(
                None,
                "\u{e768}",
                self.tr("Nach 10 Sekunden starten", "Start after 10 seconds"),
                self.tr(
                    "Führt beim Programmstart die angehakten Aufträge aus, abbrechbar während des Countdowns.",
                    "Runs the checked jobs when the program starts.\r\nThe countdown can be canceled.",
                ),
                toggle(AUTO_START),
            ),
            entry(
                None,
                "\u{e921}",
                self.tr("Minimiert starten", "Start minimized"),
                self.tr(
                    "Gilt nur für den automatischen Lauf.",
                    "Applies only to the automatic run.",
                ),
                toggle(AUTO_MINIMIZED),
            ),
            entry(
                None,
                "\u{e7e8}",
                self.tr("bRoboCopy beenden", "Exit bRoboCopy"),
                self.tr(
                    "Nach einem Stapel ohne Fehler.",
                    "After a batch finishes without errors.",
                ),
                toggle(CLOSE_AFTER_RUN),
            ),
            entry(
                Some(("Fenster", "Window")),
                "\u{e790}",
                self.tr("Farbmodus", "Theme"),
                "",
                vec![(THEME, 0)],
            ),
            entry(
                None,
                "\u{e8c1}",
                self.tr("Sprache / Language", "Language / Sprache"),
                "",
                vec![(LANGUAGE, 0)],
            ),
            entry(
                None,
                "\u{e700}",
                self.tr("Menüleiste immer zeigen", "Always show the menu bar"),
                self.tr("Sonst blendet Alt sie ein.", "Otherwise Alt shows it."),
                toggle(MENU_BAR),
            ),
            entry(
                None,
                "\u{e80f}",
                self.tr(
                    "In den Infobereich minimieren",
                    "Minimize to notification area",
                ),
                self.tr(
                    "Minimiert verschwindet das Fenster aus der Taskleiste.",
                    "When minimized, the window leaves the taskbar.",
                ),
                toggle(TRAY),
            ),
            entry(
                Some(("Daten", "Data")),
                "\u{e8fd}",
                self.tr(
                    "Eigene Detailprotokolle aufbewahren",
                    "Keep internal detail logs",
                ),
                self.tr(
                    "Ältere Protokolle löscht bRoboCopy beim Start.",
                    "bRoboCopy deletes older logs at startup.",
                ),
                vec![(LOGS, 0)],
            ),
            Entry {
                mono: true,
                ..entry(
                    None,
                    "\u{e8b7}",
                    if portable {
                        self.tr(
                            "Einstellungen im Programmordner (portabel)",
                            "Settings in the program folder (portable)",
                        )
                    } else {
                        self.tr("Einstellungen in AppData", "Settings in AppData")
                    },
                    &self.store.dir.display().to_string(),
                    vec![(OPEN_FOLDER, 0), (SWITCH_STORE, 0)],
                )
            },
            entry(
                Some(("Updates", "Updates")),
                "\u{e896}",
                self.lang.text_set().automatic,
                &self.updates.description(self.lang),
                toggle(UPDATE_AUTO),
            ),
        ];
        if self.data.preferences.close_after_run {
            entries.insert(4, entry(
                None,
                "",
                self.tr("Nur im automatischen Modus", "Only in automatic mode"),
                self.tr(
                    "Nach einem manuellen Lauf bleibt bRoboCopy geöffnet.",
                    "After a manual run, bRoboCopy stays open.",
                ),
                toggle(CLOSE_ONLY_AUTOMATIC),
            ));
        }
        if self.options_console_open.get() {
            let sub =
                |title: &str, controls: Vec<(usize, i32)>| entry(None, "", title, "", controls);
            entries.splice(
                1..1,
                [
                    sub(
                        self.tr("Hintergrund", "Background"),
                        vec![(CONSOLE_BACK, 0)],
                    ),
                    sub(self.tr("Schrift", "Text"), vec![(CONSOLE_TEXT, 0)]),
                    Entry {
                        sample: true,
                        ..sub(self.tr("Probe", "Sample"), Vec::new())
                    },
                ],
            );
        }
        entries
    }

    unsafe fn measure(&self, font: HFONT, text: &str, width: i32) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let dc = GetDC(self.options_window);
        let previous = SelectObject(dc, font);
        let chars = wide(text);
        let mut area = RECT {
            right: width * self.dialog_fonts.dpi / 96,
            ..zeroed()
        };
        let flags = if width == 0 {
            DT_SINGLELINE
        } else {
            DT_WORDBREAK | DT_EDITCONTROL
        };
        DrawTextW(
            dc,
            chars.as_ptr(),
            (chars.len() - 1) as i32,
            &mut area,
            DT_CALCRECT | DT_NOPREFIX | flags,
        );
        let size = if width == 0 { area.right } else { area.bottom };
        SelectObject(dc, previous);
        ReleaseDC(self.options_window, dc);
        (size * 96 + self.dialog_fonts.dpi - 1) / self.dialog_fonts.dpi
    }

    unsafe fn combo_width(&self, id: usize) -> i32 {
        let count = SendMessageW(self.controls[id], CB_GETCOUNT, 0, 0).max(0) as usize;
        let mut widest = 0;
        for index in 0..count {
            let length = SendMessageW(self.controls[id], CB_GETLBTEXTLEN, index, 0).max(0) as usize;
            let mut text = vec![0u16; length + 1];
            SendMessageW(
                self.controls[id],
                CB_GETLBTEXT,
                index,
                text.as_mut_ptr() as isize,
            );
            let label = String::from_utf16_lossy(&text[..length]);
            widest = widest.max(self.measure(self.dialog_fonts.normal_font, &label, 0));
        }
        (widest + 44 + if is_color_combo(id) { 24 } else { 0 }).max(190)
    }

    pub(super) unsafe fn layout_options(&self) {
        if !self.options_open() {
            return;
        }
        let mut area = RECT::default();
        GetClientRect(self.options_window, &mut area);
        let fonts = &self.dialog_fonts;
        let dpi = fonts.dpi;
        let (w, h) = (area.right * 96 / dpi, area.bottom * 96 / dpi);
        let footer = (h - FOOTER).max(80);
        self.options_footer.set(footer);
        let mut l = Layout::new(self);
        l.place(PAGE, 0, 0, w, footer);
        let close = (self.measure(fonts.normal_font, &win::text(self.controls[CLOSE]), 0) + 28).max(104);
        l.place(CLOSE, w - 16 - close, footer + 12, close, FIELD_HEIGHT);
        let page_width =
            w - (GetSystemMetricsForDpi(SM_CXVSCROLL, dpi as u32) * 96 + dpi - 1) / dpi;
        l.scroll = self.options_scroll.get();
        let mut pieces = Vec::new();
        let mut y = 18;
        let title = self.tr("Optionen", "Options").to_owned();
        pieces.push(Piece::Heading(title, y, true));
        y += 34;
        let card_width = page_width - 2 * MARGIN;
        for entry in self.options_entries() {
            if let Some((de, en)) = entry.group {
                y += 14;
                pieces.push(Piece::Heading(self.tr(de, en).to_owned(), y, false));
                y += 26;
            }
            let widths: Vec<i32> = entry
                .controls
                .iter()
                .map(|&(id, width)| {
                    if width > 0 {
                        width
                    } else if COMBOS.contains(&id) {
                        self.combo_width(id)
                    } else {
                        self.measure(fonts.normal_font, &win::text(self.controls[id]), 0) + 26
                    }
                })
                .collect();
            let controls_width =
                widths.iter().sum::<i32>() + 8 * (widths.len() as i32 - 1).max(0);
            let text_left = MARGIN + 16 + 24 + 14;
            let stacked = entry.controls.len() > 1
                && !entry.controls.iter().any(|&(id, _)| id == CONSOLE_EXPAND);
            let text_width = if stacked {
                card_width + MARGIN - 16 - text_left
            } else {
                (card_width + MARGIN - 16 - controls_width - 16 - text_left).max(120)
            };
            let note_font = if entry.mono { fonts.mono_font } else { fonts.job_font };
            let note_height = self.measure(note_font, &entry.note, text_width);
            let text_height =
                fonts.normal_line_height + if note_height > 0 { 2 + note_height } else { 0 };
            let (height, controls_top, text_top) = if stacked {
                let height = text_height + 10 + FIELD_HEIGHT + 24;
                (height, y + 12 + text_height + 10, y + 12)
            } else {
                let height = text_height.max(FIELD_HEIGHT).max(32) + 24;
                (height, y + (height - FIELD_HEIGHT) / 2, y + (height - text_height) / 2)
            };
            let mut x = MARGIN + card_width - 16 - controls_width;
            for (&(id, _), &width) in entry.controls.iter().zip(&widths) {
                let field = if COMBOS.contains(&id) { 220 } else { FIELD_HEIGHT };
                l.place(id, x, controls_top, width, field);
                x += width + 8;
            }
            pieces.push(Piece::Card {
                area: RECT {
                    left: MARGIN,
                    top: y,
                    right: MARGIN + card_width,
                    bottom: y + height,
                },
                icon: entry.icon,
                title: entry.title,
                title_top: text_top,
                note: entry.note,
                mono: entry.mono,
                sample: entry.sample,
                text_left,
                text_width,
            });
            y += height + 6;
        }
        let bottom = y + 18;
        let range = footer.max(1);
        let limit = (bottom - range).max(0);
        let position = self.options_scroll.get().min(limit);
        SetScrollInfo(
            self.controls[PAGE],
            SB_VERT,
            &SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
                nMin: 0,
                nMax: bottom.max(1) - 1,
                nPage: range as u32,
                nPos: position,
                ..zeroed()
            },
            1,
        );
        *self.options_pieces.borrow_mut() = pieces;
        if self.options_scroll.replace(position) != position {
            self.layout_options();
            return;
        }
        l.apply(contains);
        RedrawWindow(
            self.options_window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN,
        );
    }

    pub(super) unsafe fn scroll_options(&self, position: i32) {
        let page = self.controls[PAGE];
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..zeroed()
        };
        GetScrollInfo(page, SB_VERT, &mut info);
        let clamped = position.clamp(0, (1 + info.nMax - info.nPage as i32).max(0));
        let previous = self.options_scroll.replace(clamped);
        if previous == clamped {
            return;
        }
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        SetScrollPos(page, SB_VERT, clamped, 1);
        ScrollWindowEx(
            page,
            0,
            px(previous) - px(clamped),
            null(),
            null(),
            null_mut(),
            null_mut(),
            SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE,
        );
    }

    pub(super) unsafe fn options_scroll_message(&self, message: u32, w: WPARAM) {
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..zeroed()
        };
        GetScrollInfo(self.controls[PAGE], SB_VERT, &mut info);
        let target = if message == WM_MOUSEWHEEL {
            info.nPos - (w as u32 >> 16) as i16 as i32 * 60 / 120
        } else {
            match (w & 0xffff) as i32 {
                SB_LINEUP => info.nPos - 24,
                SB_LINEDOWN => info.nPos + 24,
                SB_PAGEUP => info.nPos - info.nPage as i32,
                SB_PAGEDOWN => info.nPos + info.nPage as i32,
                SB_THUMBPOSITION | SB_THUMBTRACK => info.nTrackPos,
                SB_TOP => 0,
                SB_BOTTOM => info.nMax,
                _ => return,
            }
        };
        self.scroll_options(target);
    }

    pub(super) unsafe fn follow_options_focus(&self) {
        if !self.options_open() {
            return;
        }
        let focus = GetFocus();
        if focus == self.options_focus.replace(focus) || focus.is_null() {
            return;
        }
        let page = self.controls[PAGE];
        if GetParent(focus) != page {
            return;
        }
        let mut item = RECT::default();
        let mut area = RECT::default();
        GetWindowRect(focus, &mut item);
        GetWindowRect(page, &mut area);
        let margin = 12 * self.dialog_fonts.dpi / 96;
        let delta = if item.top - margin < area.top {
            item.top - margin - area.top
        } else if item.bottom + margin > area.bottom {
            item.bottom + margin - area.bottom
        } else {
            return;
        };
        self.scroll_options(self.options_scroll.get() + delta * 96 / self.dialog_fonts.dpi);
    }

    fn page_colors(&self) -> (u32, u32) {
        if self.theme.dark {
            (self.theme.surface, self.theme.panel)
        } else {
            (self.theme.panel, self.theme.surface)
        }
    }

    pub(super) unsafe fn paint_options(&self, frame: bool) {
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let (paper, card) = self.page_colors();
        if frame {
            let window = self.options_window;
            let mut paint: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(window, &mut paint);
            let mut area = RECT::default();
            GetClientRect(window, &mut area);
            let footer = px(self.options_footer.get());
            area.top = footer;
            FillRect(dc, &area, self.brushes[2]);
            area.bottom = footer + 1;
            FillRect(dc, &area, self.brushes[3]);
            EndPaint(window, &paint);
            return;
        }
        let page = self.controls[PAGE];
        let mut paint: PAINTSTRUCT = zeroed();
        let target = BeginPaint(page, &mut paint);
        let mut area = RECT::default();
        GetClientRect(page, &mut area);
        let dc = CreateCompatibleDC(target);
        let bitmap = CreateCompatibleBitmap(target, area.right.max(1), area.bottom.max(1));
        let old_bitmap = SelectObject(dc, bitmap);
        let paper_brush = CreateSolidBrush(paper);
        let card_brush = CreateSolidBrush(card);
        FillRect(dc, &area, paper_brush);
        SetBkMode(dc, TRANSPARENT as i32);
        let shift = px(self.options_scroll.get());
        let old_font = SelectObject(dc, self.dialog_fonts.normal_font);
        let text = |font: HFONT, value: &str, color: u32, mut rect: RECT, flags: u32| {
            SelectObject(dc, font);
            SetTextColor(dc, color);
            let chars = wide(value);
            DrawTextW(
                dc,
                chars.as_ptr(),
                (chars.len() - 1) as i32,
                &mut rect,
                flags | DT_NOPREFIX,
            );
        };
        let pen = CreatePen(PS_SOLID, 1, self.theme.line);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, card_brush);
        for piece in self.options_pieces.borrow().iter() {
            match piece {
                Piece::Heading(value, top, title) => {
                    let rect = RECT {
                        left: px(MARGIN + 2),
                        top: px(*top) - shift,
                        right: area.right - px(MARGIN),
                        bottom: px(top + if *title { 32 } else { 22 }) - shift,
                    };
                    text(
                        if *title { self.dialog_fonts.title_font } else { self.dialog_fonts.group_font },
                        value,
                        self.theme.ink,
                        rect,
                        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                    );
                }
                Piece::Card {
                    area: card_area,
                    icon,
                    title,
                    title_top,
                    note,
                    mono,
                    sample,
                    text_left,
                    text_width,
                } => {
                    let rect = RECT {
                        left: px(card_area.left),
                        top: px(card_area.top) - shift,
                        right: px(card_area.right),
                        bottom: px(card_area.bottom) - shift,
                    };
                    if rect.bottom < 0 || rect.top > area.bottom {
                        continue;
                    }
                    RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, px(12), px(12));
                    let icon_rect = RECT {
                        left: px(card_area.left + 16),
                        right: px(card_area.left + 40),
                        ..rect
                    };
                    text(
                        self.dialog_fonts.icon_font,
                        icon,
                        self.theme.ink,
                        icon_rect,
                        DT_SINGLELINE | DT_VCENTER | DT_CENTER,
                    );
                    let left = px(*text_left);
                    let right = px(text_left + text_width);
                    let top = px(*title_top) - shift;
                    let line = px(self.dialog_fonts.normal_line_height);
                    text(
                        self.dialog_fonts.normal_font,
                        title,
                        self.theme.ink,
                        RECT {
                            left,
                            top,
                            right,
                            bottom: top + line,
                        },
                        DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                    if !note.is_empty() {
                        text(
                            if *mono { self.dialog_fonts.mono_font } else { self.dialog_fonts.job_font },
                            note,
                            self.theme.muted,
                            RECT {
                                left,
                                top: top + line + px(2),
                                right,
                                bottom: rect.bottom,
                            },
                            DT_WORDBREAK | DT_EDITCONTROL,
                        );
                    }
                    if *sample {
                        let preferences = &self.data.preferences;
                        let box_rect = RECT {
                            left: rect.right - px(16 + 220),
                            top: (rect.top + rect.bottom) / 2 - px(14),
                            right: rect.right - px(16),
                            bottom: (rect.top + rect.bottom) / 2 + px(14),
                        };
                        let fill = CreateSolidBrush(
                            CONSOLE_COLORS[usize::from(preferences.console_background & 15)].0,
                        );
                        FillRect(dc, &box_rect, fill);
                        DeleteObject(fill);
                        text(
                            self.dialog_fonts.mono_font,
                            "Robocopy",
                            CONSOLE_COLORS[usize::from(preferences.console_text & 15)].0,
                            box_rect,
                            DT_SINGLELINE | DT_VCENTER | DT_CENTER,
                        );
                    }
                }
            }
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_font);
        DeleteObject(pen);
        BitBlt(
            target,
            0,
            0,
            area.right,
            area.bottom,
            dc,
            0,
            0,
            SRCCOPY,
        );
        SelectObject(dc, old_bitmap);
        DeleteObject(bitmap);
        DeleteDC(dc);
        DeleteObject(paper_brush);
        DeleteObject(card_brush);
        EndPaint(page, &paint);
    }

    pub(super) fn options_card_color(&self) -> u32 {
        self.page_colors().1
    }

    pub(super) unsafe fn draw_color_chip(&self, item: &DRAWITEMSTRUCT) {
        let Some(&(color, _, _)) = CONSOLE_COLORS.get(item.itemID as usize) else {
            return;
        };
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let area = item.rcItem;
        let middle = (area.top + area.bottom) / 2;
        let chip = RECT {
            left: area.left + px(6),
            top: middle - px(7),
            right: area.left + px(20),
            bottom: middle + px(7),
        };
        let brush = CreateSolidBrush(color);
        FillRect(item.hDC, &chip, brush);
        DeleteObject(brush);
        let frame = CreateSolidBrush(self.theme.muted);
        FrameRect(item.hDC, &chip, frame);
        DeleteObject(frame);
    }

    unsafe fn draw_expand(&self, item: &DRAWITEMSTRUCT) {
        let dc = item.hDC;
        let mut area = item.rcItem;
        let card = CreateSolidBrush(self.options_card_color());
        FillRect(dc, &area, card);
        DeleteObject(card);
        let old_font = SelectObject(dc, self.dialog_fonts.icon_font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, self.theme.ink);
        let glyph = wide(if self.options_console_open.get() {
            "\u{e70e}"
        } else {
            "\u{e70d}"
        });
        DrawTextW(
            dc,
            glyph.as_ptr(),
            (glyph.len() - 1) as i32,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old_font);
        if item.itemState & ODS_FOCUS != 0
            && SendMessageW(item.hwndItem, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0
        {
            DrawFocusRect(dc, &item.rcItem);
        }
    }

    pub(super) unsafe fn draw_toggle(&self, item: &DRAWITEMSTRUCT) -> bool {
        let id = (item.CtlID as usize).saturating_sub(CONTROL_ID);
        if id == CONSOLE_EXPAND {
            self.draw_expand(item);
            return true;
        }
        if !TOGGLES.contains(&id) {
            return false;
        }
        let dc = item.hDC;
        let area = item.rcItem;
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let card = CreateSolidBrush(self.options_card_color());
        FillRect(dc, &area, card);
        DeleteObject(card);
        let on = self.toggle_value(id);
        let enabled = IsWindowEnabled(item.hwndItem) != 0;
        let theme = &self.theme;
        let track = RECT {
            left: area.right - px(4) - px(40),
            top: (area.top + area.bottom - px(20)) / 2,
            right: area.right - px(4),
            bottom: (area.top + area.bottom + px(20)) / 2,
        };
        let line = if enabled { theme.muted } else { theme.faint };
        let (fill, edge, knob) = if on {
            let accent = if enabled { theme.accent } else { theme.faint };
            (accent, accent, theme.on_accent)
        } else {
            (self.options_card_color(), line, line)
        };
        let pen = CreatePen(PS_SOLID, px(1).max(1), edge);
        let brush = CreateSolidBrush(fill);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, brush);
        let height = track.bottom - track.top;
        RoundRect(dc, track.left, track.top, track.right, track.bottom, height, height);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(brush);
        DeleteObject(pen);
        let radius = px(6);
        let center_x = if on {
            track.right - height / 2
        } else {
            track.left + height / 2
        };
        let center_y = (track.top + track.bottom) / 2;
        let knob_brush = CreateSolidBrush(knob);
        let knob_pen = CreatePen(PS_SOLID, 1, knob);
        let old_pen = SelectObject(dc, knob_pen);
        let old_brush = SelectObject(dc, knob_brush);
        Ellipse(
            dc,
            center_x - radius,
            center_y - radius,
            center_x + radius + 1,
            center_y + radius + 1,
        );
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(knob_brush);
        DeleteObject(knob_pen);
        if item.itemState & ODS_FOCUS != 0
            && SendMessageW(item.hwndItem, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS as isize == 0
        {
            let ring = CreatePen(PS_SOLID, px(2).max(2), theme.ink);
            let old_pen = SelectObject(dc, ring);
            let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let gap = px(3);
            RoundRect(
                dc,
                track.left - gap,
                track.top - gap,
                track.right + gap,
                track.bottom + gap,
                height + 2 * gap,
                height + 2 * gap,
            );
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            DeleteObject(ring);
        }
        let old_font = SelectObject(dc, self.dialog_fonts.normal_font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, if enabled { theme.ink } else { theme.muted });
        let label = wide(if on {
            self.tr("Ein", "On")
        } else {
            self.tr("Aus", "Off")
        });
        let mut text_area = RECT {
            right: track.left - px(10),
            ..area
        };
        DrawTextW(
            dc,
            label.as_ptr(),
            (label.len() - 1) as i32,
            &mut text_area,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old_font);
        true
    }
}

unsafe extern "system" fn options_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let owner = GetWindow(hwnd, GW_OWNER);
    match message {
        WM_COMMAND if l == 0 && matches!((w & 0xffff) as i32, IDCANCEL | IDOK) => {
            SendMessageW(owner, OPTIONS_CLOSE, 0, 0);
            0
        }
        WM_CLOSE => {
            SendMessageW(owner, OPTIONS_CLOSE, 0, 0);
            0
        }
        WM_COMMAND | WM_NOTIFY | WM_DRAWITEM | WM_MEASUREITEM | WM_CTLCOLOREDIT
        | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
            SendMessageW(owner, message, w, l)
        }
        WM_DPICHANGED if IsWindowVisible(hwnd) != 0 => resize_dialog(hwnd, owner, w, l),
        WM_SIZE => {
            SendMessageW(owner, OPTIONS_LAYOUT, 0, 0);
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(l as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            info.ptMinTrackSize.x = 520 * dpi / 96;
            info.ptMinTrackSize.y = 360 * dpi / 96;
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            if SendMessageW(owner, OPTIONS_PAINT, 1, 0) == 0 {
                let mut paint: PAINTSTRUCT = zeroed();
                BeginPaint(hwnd, &mut paint);
                EndPaint(hwnd, &paint);
            }
            0
        }
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}

unsafe extern "system" fn page_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let owner = GetWindow(GetParent(hwnd), GW_OWNER);
    match message {
        WM_COMMAND | WM_NOTIFY | WM_DRAWITEM | WM_MEASUREITEM | WM_CTLCOLOREDIT
        | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
            SendMessageW(owner, message, w, l)
        }
        WM_VSCROLL | WM_MOUSEWHEEL => {
            SendMessageW(owner, OPTIONS_SCROLL, w, message as isize);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            if SendMessageW(owner, OPTIONS_PAINT, 0, 0) == 0 {
                let mut paint: PAINTSTRUCT = zeroed();
                BeginPaint(hwnd, &mut paint);
                EndPaint(hwnd, &paint);
            }
            0
        }
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}
