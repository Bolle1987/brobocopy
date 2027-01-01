// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use brobocopy::monitor::{Trigger, WatchJob};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetActiveWindow};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

pub(super) const SCROLL_EDITOR: u32 = WM_APP + 27;
pub(super) const EDITOR_PAINT: u32 = WM_APP + 28;
pub(super) const EDITOR_LAYOUT: u32 = WM_APP + 29;
pub(super) const EDITOR_ENTER: u32 = WM_APP + 30;

pub(super) const FOLDERS_SECTION: usize = 55;
pub(super) const FILTERS: usize = 57;
pub(super) const COMPARE: usize = 58;
pub(super) const TRANSFER: usize = 60;
pub(super) const LOGGING: usize = 61;
pub(super) const EDITOR_SECTIONS: [(usize, &str, &str); 6] = [
    (FOLDERS_SECTION, "Ordner und Modus", "Folders and mode"),
    (FILTERS, "Dateien und Filter", "Files and filters"),
    (COMPARE, "Vergleich und Metadaten", "Comparison and metadata"),
    (TRANSFER, "Übertragung", "Transfer"),
    (LOGGING, "Protokoll", "Logging"),
    (MORE, "Weitere Schalter", "More switches"),
];
pub(super) const MODE_MIRROR: usize = 64;
pub(super) const MODE_MOVE: usize = 65;
pub(super) const MOVE_TREE: usize = 66;
pub(super) const MOVE_TREE_TEXT: usize = 109;
pub(super) const EDITOR_COMMAND: usize = 111;
pub(super) const EDITOR_COPY: usize = 3;
pub(super) const MODES: [usize; 3] = [MODE_COPY, MODE_MIRROR, MODE_MOVE];
pub(super) const MON_CHANGES_LABEL: usize = more::END;
const HEADINGS: usize = MON_CHANGES_LABEL + 1;
const RULES: usize = HEADINGS + EDITOR_SECTIONS.len();
pub(super) const SEARCH: usize = RULES + EDITOR_SECTIONS.len();
pub(super) const HITS: usize = SEARCH + 1;
pub(super) const END: usize = HITS + 1;
pub(super) const NAV_WIDTH: i32 = 214;
pub(super) const PADDING: i32 = 20;
pub(super) const FIELD_GAP: i32 = 10;
const MIN_FIELD: i32 = 300;

#[derive(PartialEq)]
pub(super) struct Snapshot {
    fields: Vec<String>,
    files: [Vec<String>; 3],
    mode: usize,
}

impl App {
    pub(super) fn is_editor_child(&self, id: usize) -> bool {
        (NAME_LABEL..=DELAY_EDIT).contains(&id)
            || matches!(id, CREATE_TEXT | MOVE_TREE_TEXT)
            || (62..=100).contains(&id)
            || matches!(id, 108 | 115..=117 | MON_MINUTES | MON_CHANGES)
            || (file_lists::FIRST..END).contains(&id)
    }

    pub(super) fn in_editor(&self, id: usize) -> bool {
        self.is_editor_child(id)
            || EDITOR_SECTIONS.iter().any(|section| section.0 == id)
            || matches!(
                id,
                SAVE | DISCARD | EDITOR_COMMAND | EDITOR_COPY | EDITOR_VIEWPORT | SEARCH | HITS
            )
    }

    pub(super) fn is_editor_combo(&self, id: usize) -> bool {
        matches!(id, FOLDERS_EDIT | FILE_INFO) || more::COMBO_BOXES.contains(&id)
    }

    pub(super) fn is_heading(&self, id: usize) -> bool {
        (HEADINGS..RULES).contains(&id)
    }

    pub(super) fn is_rule(&self, id: usize) -> bool {
        (RULES..END).contains(&id)
    }

    pub(super) fn section_index(&self, id: usize) -> Option<usize> {
        EDITOR_SECTIONS.iter().position(|section| section.0 == id)
    }

    pub(super) unsafe fn create_editor_sections(&mut self, button: u32) {
        for (id, de, en) in EDITOR_SECTIONS {
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                "Button",
                self.tr(de, en),
                button,
                false,
            );
        }
    }

    pub(super) unsafe fn create_editor_window(&mut self) {
        let instance = GetModuleHandleW(null());
        let class = wide("brobocopy.editor");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(editor_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(instance, win::APP_ICON),
            ..zeroed()
        });
        let window = CreateWindowExW(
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
        self.editor_window = window;
        let viewport = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            wide("Static").as_ptr(),
            null(),
            WS_CHILD | WS_VSCROLL | WS_CLIPCHILDREN,
            0,
            0,
            1,
            1,
            window,
            (CONTROL_ID + EDITOR_VIEWPORT) as HMENU,
            instance,
            null(),
        );
        self.controls[EDITOR_VIEWPORT] = viewport;
        SetWindowSubclass(viewport, Some(viewport_proc), 1, 0);
        self.controls[EDITOR_COMMAND] = win::control(
            window,
            (CONTROL_ID + EDITOR_COMMAND) as i32,
            "Edit",
            "",
            WS_TABSTOP | (ES_MULTILINE | ES_READONLY | ES_AUTOHSCROLL) as u32,
            true,
        );
        SetWindowSubclass(self.controls[EDITOR_COMMAND], Some(command_proc), 4, 0);
        self.controls[EDITOR_COPY] = win::control(
            window,
            (CONTROL_ID + EDITOR_COPY) as i32,
            "Button",
            "",
            BS_OWNERDRAW as u32,
            false,
        );
        for id in EDITOR_SECTIONS
            .map(|section| section.0)
            .into_iter()
            .chain([SAVE, DISCARD])
        {
            SetParent(self.controls[id], window);
        }
        for (id, &control) in self.controls.iter().enumerate() {
            if !control.is_null() && self.is_editor_child(id) {
                SetParent(control, viewport);
            }
        }
        for (index, (_, de, en)) in EDITOR_SECTIONS.into_iter().enumerate() {
            for (id, text) in [(HEADINGS + index, self.tr(de, en)), (RULES + index, "")] {
                self.controls[id] = win::control(
                    viewport,
                    (CONTROL_ID + id) as i32,
                    "Static",
                    text,
                    STATIC_LITERAL,
                    false,
                );
            }
        }
        self.create_search(window);
        self.set_up_file_tips();
    }

    pub(super) unsafe fn theme_editor(&self) {
        let dark = i32::from(self.theme.dark);
        DwmSetWindowAttribute(
            self.editor_window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        SetWindowLongPtrW(self.editor_window, GWLP_USERDATA, self.theme.panel as isize);
        SetWindowLongPtrW(
            self.controls[EDITOR_VIEWPORT],
            GWLP_USERDATA,
            self.theme.surface as isize,
        );
        for id in [FOLDERS_EDIT, FILE_INFO]
            .into_iter()
            .chain(more::COMBO_BOXES)
        {
            let combo = self.controls[id];
            let theme = wide(if self.theme.dark {
                "DarkMode_CFD"
            } else {
                "Explorer"
            });
            SetWindowTheme(combo, theme.as_ptr(), null());
            SetWindowSubclass(combo, Some(wheel_to_parent), 5, 0);
            if self.theme.dark {
                SetWindowSubclass(combo, Some(combo_proc), 3, self.theme.chrome as usize);
            } else {
                RemoveWindowSubclass(combo, Some(combo_proc), 3);
            }
            InvalidateRect(combo, null(), 1);
        }
        for (id, &control) in self.controls.iter().enumerate() {
            if !control.is_null() && win::class_name(control) == "Edit" {
                let class = if id == EDITOR_COMMAND { "DarkMode_Explorer" } else { "DarkMode_CFD" };
                win::frame_theme(control, self.theme.dark, class);
            }
        }
        let explorer = wide(if self.theme.dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        SetWindowTheme(self.controls[EDITOR_VIEWPORT], explorer.as_ptr(), null());
        self.style_search();
    }

    pub(super) unsafe fn show_editor_window(&mut self) {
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
        let width = (840 * self.dialog_fonts.dpi / 96).min(work.right - work.left - 2 * margin);
        let height = (620 * self.dialog_fonts.dpi / 96).min(work.bottom - work.top - 2 * margin);
        let x = ((owner.left + owner.right - width) / 2)
            .min(work.right - margin - width)
            .max(work.left + margin);
        let y = ((owner.top + owner.bottom - height) / 2)
            .min(work.bottom - margin - height)
            .max(work.top + margin);
        SetWindowPos(
            self.editor_window,
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        EnableWindow(self.hwnd, 0);
        ShowWindow(self.editor_window, SW_SHOW);
    }

    pub(super) unsafe fn close_editor(&mut self) {
        self.editing = None;
        if !self.file_tip.is_null() {
            SendMessageW(self.file_tip, TTM_POP, 0, 0);
        }
        EnableWindow(self.hwnd, 1);
        ShowWindow(self.editor_window, SW_HIDE);
        SetActiveWindow(self.hwnd);
        self.render();
        SetFocus(self.controls[JOB_LIST]);
    }

    pub(super) unsafe fn cancel_edit(&mut self) {
        if self.editing.is_none() {
            return;
        }
        if self.initial_editor.as_ref() == Some(&self.editor_snapshot()) {
            self.close_editor();
            return;
        }
        match win::dialog(
            self.editor_window,
            self.tr("Auftrag speichern?", "Save job?"),
            self.tr(
                "Die Änderungen am Auftrag sind noch nicht gespeichert.",
                "Changes to the job have not been saved.",
            ),
            &[
                self.tr("Speichern", "Save"),
                self.tr("Verwerfen", "Discard"),
                self.tr("Abbrechen", "Cancel"),
            ],
            2,
            self.theme.dark,
        ) {
            Some(0) => {
                self.save_edit();
            }
            Some(1) => self.close_editor(),
            _ => {}
        }
    }

    pub(super) unsafe fn editor_enter(&mut self) {
        let focus = GetFocus();
        if focus == self.controls[SEARCH] {
            self.open_selected_hit();
            return;
        }
        let id = (GetDlgCtrlID(focus) as usize).wrapping_sub(CONTROL_ID);
        if id < LAST
            && self.controls[id] == focus
            && GetWindowLongW(focus, GWL_STYLE) as u32 & BS_TYPEMASK as u32 == BS_OWNERDRAW as u32
        {
            self.command(id, BN_CLICKED as i32);
        } else {
            self.save_edit();
        }
    }

    pub(super) fn dialog_owner(&self) -> HWND {
        if self.editing.is_some() {
            self.editor_window
        } else if self.options_open() {
            self.options_window
        } else {
            self.hwnd
        }
    }

    fn editor_client(&self) -> (i32, i32) {
        let mut area: RECT = unsafe { zeroed() };
        unsafe {
            GetClientRect(self.editor_window, &mut area);
        }
        (area.right * 96 / self.dialog_fonts.dpi, area.bottom * 96 / self.dialog_fonts.dpi)
    }

    pub(super) unsafe fn layout_editor_window(&self) {
        if self.editing.is_none() {
            return;
        }
        let (w, h) = self.editor_client();
        let mut l = Layout::new(self);
        let footer_height = 28 + 24;
        let footer = (h - footer_height).max(60);
        l.place(SEARCH, 8, 12, NAV_WIDTH - 16, EDITOR_FIELD_HEIGHT + 2);
        let mut nav_top = 12 + EDITOR_FIELD_HEIGHT + 2 + 10;
        if self.searching() {
            l.place(HITS, 8, nav_top, NAV_WIDTH - 16, (footer - nav_top - 8).max(40));
        } else {
            for (index, (id, _, _)) in EDITOR_SECTIONS.into_iter().enumerate() {
                let height = if self.section_notes.borrow()[index].is_empty() {
                    32
                } else {
                    46
                };
                l.place(id, 8, nav_top, NAV_WIDTH - 16, height);
                nav_top += height + 4;
            }
        }
        self.editor_footer.set(footer);
        let viewport_width = w - NAV_WIDTH;
        l.place(EDITOR_VIEWPORT, NAV_WIDTH, 0, viewport_width, footer);
        l.editor_origin = Some((0, 0));
        let width = (viewport_width - 2 * PADDING - 18).max(240);
        let tops = self.layout_editor_content(&mut l, PADDING, width);
        l.editor_origin = None;
        let label_width = (l.widest_label + 4)
            .min(260)
            .min(width - FIELD_GAP - MIN_FIELD)
            .max(150);
        let (save, discard) = (99, 102);
        let save_left = w - 14 - discard - 8 - save;
        let buttons_top = footer + 12;
        let command_width = (save_left - 28).max(40);
        l.place(EDITOR_COPY, 14 + command_width - 30, buttons_top + 2, 28, 24);
        l.place(EDITOR_COMMAND, 14, buttons_top, command_width, 28);
        l.place(SAVE, save_left, buttons_top, save, 28);
        l.place(DISCARD, w - 14 - discard, buttons_top, discard, 28);
        if self.label_width.replace(label_width) != label_width
            || self.update_editor_range(footer, l.editor_bottom + PADDING)
        {
            self.layout_editor_window();
            return;
        }
        self.fit_command_text();
        self.section_tops.set(tops);
        self.update_active_section();
        l.apply(|id| self.in_editor(id));
        let order: Vec<usize> = l
            .order
            .iter()
            .copied()
            .filter(|&id| self.in_editor(id))
            .collect();
        if *self.editor_order.borrow() != order {
            for &id in &order {
                SetWindowPos(
                    self.controls[id],
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            *self.editor_order.borrow_mut() = order;
        }
        RedrawWindow(
            self.editor_window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN,
        );
    }

    unsafe fn layout_editor_content(&self, l: &mut Layout<'_>, x: i32, width: i32) -> [i32; 6] {
        let mut tops = [0; 6];
        let mut y = PADDING;
        for (index, top) in tops.iter_mut().enumerate() {
            if index > 0 {
                y += 16;
            }
            *top = y;
            let bottom = l.text_bottom(HEADINGS + index, x, y, width);
            l.place(RULES + index, x, bottom + 4, width, 1);
            y = bottom + 15;
            y = match index {
                0 => self.layout_folders_section(l, x, y, width),
                1 => self.layout_filters(l, x, y, width),
                2 => self.layout_compare(l, x, y, width),
                3 => self.layout_transfer(l, x, y, width),
                4 => self.layout_logging(l, x, y, width),
                _ => self.layout_more(l, x, y, width),
            };
        }
        tops
    }

    unsafe fn layout_folders_section(&self, l: &mut Layout<'_>, x: i32, y: i32, width: i32) -> i32 {
        let field_x = x + self.label_width.get() + FIELD_GAP;
        let field_width = width - self.label_width.get() - FIELD_GAP;
        let mut y = y;
        for (label, edit, picker) in [
            (NAME_LABEL, NAME_EDIT, None),
            (FROM_LABEL, FROM_EDIT, Some(FROM_PICK)),
            (TO_LABEL, TO_EDIT, Some(TO_PICK)),
        ] {
            let bottom = l.grid_label(label, x, y);
            let reserve = if picker.is_some() { 116 } else { 0 };
            l.place(edit, field_x, y, field_width - reserve, EDITOR_FIELD_HEIGHT);
            if let Some(picker) = picker {
                l.place(picker, x + width - 108, y - 1, 108, 28);
            }
            y = bottom.max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP + 2;
        }
        y = l.check_row(CREATE, CREATE_TEXT, field_x, y, field_width) + 2;
        let bottom = l.grid_label(MODE_LABEL, x, y);
        if matches!(self.editing, Some(Edit::Monitor(_))) {
            l.place(MON_MINUTES, field_x, y, 108, EDITOR_FIELD_HEIGHT);
            y = bottom.max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP + 2;
            let bottom = l.grid_label(MON_CHANGES_LABEL, x, y);
            l.place(MON_CHANGES, field_x, y, 108, EDITOR_FIELD_HEIGHT);
            y = bottom.max(y + EDITOR_FIELD_HEIGHT) + 5;
            y = l.text_bottom(ADVANCED_HINT, field_x, y, field_width) + EDITOR_ROW_GAP + 2;
        } else {
            let mut left = field_x;
            for id in MODES {
                let segment = self.control_text_width(id) + 32;
                l.place(id, left, y - 1, segment, 28);
                left += segment - 1;
            }
            y = bottom.max(y + 27) + 5;
            y = l.text_bottom(ADVANCED_HINT, field_x, y, field_width) + EDITOR_ROW_GAP;
            if self.mode_choice == 2 {
                y = l.check_row(MOVE_TREE, MOVE_TREE_TEXT, field_x, y, field_width);
            }
            y += 2;
        }
        for (label, field) in [(FOLDERS_LABEL, FOLDERS_EDIT), (NOTE_LABEL, NOTE_EDIT)] {
            let bottom = l.grid_label(label, x, y);
            if field == FOLDERS_EDIT {
                l.place(field, field_x, y, field_width.min(320), 130);
            } else {
                l.place(field, field_x, y, field_width, EDITOR_FIELD_HEIGHT);
            }
            y = bottom.max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP + 2;
        }
        y
    }

    unsafe fn update_editor_range(&self, height: i32, bottom: i32) -> bool {
        let limit = (bottom - height).max(0);
        let position = self.editor_scroll.get().min(limit);
        SetScrollInfo(
            self.controls[EDITOR_VIEWPORT],
            SB_VERT,
            &SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
                nMin: 0,
                nMax: bottom.max(1) - 1,
                nPage: height.max(1) as u32,
                nPos: position,
                ..zeroed()
            },
            1,
        );
        position != self.editor_scroll.replace(position)
    }

    pub(super) unsafe fn update_active_section(&self) {
        let scroll = self.editor_scroll.get();
        let tops = self.section_tops.get();
        let active = self.section_jump.get().unwrap_or_else(|| {
            (0..tops.len())
                .rev()
                .find(|&index| tops[index] - PADDING <= scroll + 4)
                .unwrap_or(0)
        });
        if self.active_section.replace(active) != active {
            for (id, _, _) in EDITOR_SECTIONS {
                InvalidateRect(self.controls[id], null(), 0);
            }
        }
    }

    pub(super) unsafe fn jump_to_section(&self, index: usize) {
        self.section_jump.set(Some(index));
        self.scroll_editor((self.section_tops.get()[index] - PADDING).max(0));
        self.update_active_section();
    }

    pub(super) unsafe fn scroll_editor(&self, position: i32) {
        let mut info = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..zeroed()
        };
        GetScrollInfo(self.controls[EDITOR_VIEWPORT], SB_VERT, &mut info);
        let clamped = position.clamp(0, (1 + info.nMax - info.nPage as i32).max(0));
        let previous = self.editor_scroll.replace(clamped);
        if previous == clamped {
            return;
        }
        let viewport = self.controls[EDITOR_VIEWPORT];
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        if !self.file_tip.is_null() {
            SendMessageW(self.file_tip, TTM_POP, 0, 0);
        }
        SetScrollPos(viewport, SB_VERT, clamped, 1);
        ScrollWindowEx(
            viewport,
            0,
            px(previous) - px(clamped),
            null(),
            null(),
            null_mut(),
            null_mut(),
            SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE,
        );
    }

    pub(super) unsafe fn focus_editor_control(&self, id: usize) {
        SetFocus(self.controls[id]);
        self.editor_focus.set(null_mut());
        self.follow_editor_focus();
    }

    pub(super) unsafe fn follow_editor_focus(&self) {
        if self.editing.is_none() {
            return;
        }
        let focus = GetFocus();
        if focus == self.editor_focus.replace(focus) || focus.is_null() {
            return;
        }
        let viewport = self.controls[EDITOR_VIEWPORT];
        if GetParent(focus) != viewport {
            return;
        }
        let mut item = RECT::default();
        let mut area = RECT::default();
        GetWindowRect(focus, &mut item);
        GetWindowRect(viewport, &mut area);
        let delta = if item.top < area.top {
            item.top - area.top
        } else if item.bottom > area.bottom {
            item.bottom - area.bottom
        } else {
            return;
        };
        self.section_jump.set(None);
        self.scroll_editor(self.editor_scroll.get() + delta * 96 / self.dialog_fonts.dpi + delta.signum() * 4);
    }

    pub(super) unsafe fn editor_snapshot(&self) -> Snapshot {
        let mut fields = Vec::new();
        for (id, &control) in self.controls.iter().enumerate() {
            if control.is_null() || !self.is_editor_child(id) || id == more::MORE_GROUP {
                continue;
            }
            match win::class_name(control).as_str() {
                "Edit" => fields.push(win::text(control)),
                "ComboBox" => fields.push(win::combo_selected(control).to_string()),
                "Button"
                    if GetWindowLongW(control, GWL_STYLE) as u32 & BS_TYPEMASK as u32
                        == BS_AUTOCHECKBOX as u32 =>
                {
                    fields.push(win::checked(control).to_string())
                }
                _ => {}
            }
        }
        Snapshot {
            fields,
            files: self.file_lists.clone(),
            mode: self.mode_choice,
        }
    }

    pub(super) unsafe fn editor_mode(&self) -> Mode {
        match self.mode_choice {
            0 => Mode::Copy,
            1 if self.editor_folders() == Folders::All => Mode::Mirror,
            1 => Mode::Purge,
            _ if win::checked(self.controls[MOVE_TREE]) => Mode::MoveTree,
            _ => Mode::MoveFiles,
        }
    }

    pub(super) unsafe fn editor_folders(&self) -> Folders {
        Folders::OPTIONS[win::combo_selected(self.controls[FOLDERS_EDIT]).min(2)]
    }

    pub(super) unsafe fn editor_job(&self) -> Result<Job, (usize, String)> {
        let mut advanced = self
            .advanced_options()
            .map_err(|(control, error)| (control, error.to_owned()))?;
        advanced.extra = self.switch_options()?;
        let get = |id: usize| win::text(self.controls[id]).trim().to_owned();
        Ok(Job {
            id: self.editor_id.clone(),
            root_approval: match self.editing {
                Some(Edit::Existing(index)) => self.data.jobs[index].root_approval.clone(),
                _ => String::new(),
            },
            note: get(NOTE_EDIT),
            name: get(NAME_EDIT),
            source: get(FROM_EDIT),
            target: get(TO_EDIT),
            mode: self.editor_mode(),
            folders: self.editor_folders(),
            patterns: self.file_entries(FileList::Patterns),
            excluded_folders: self.file_entries(FileList::Folders),
            create_target: win::checked(self.controls[CREATE]),
            retries: get(RETRIES_EDIT).parse().unwrap_or(u32::MAX),
            delay: get(DELAY_EDIT).parse().unwrap_or(u32::MAX),
            checked: match self.editing {
                Some(Edit::Existing(index)) => self.data.jobs[index].checked,
                _ => false,
            },
            advanced,
        })
    }

    pub(super) unsafe fn editor_trigger(&self) -> Trigger {
        let value = |id: usize| {
            let text = win::text(self.controls[id]);
            if text.is_empty() { 0 } else { text.parse().unwrap_or(u32::MAX) }
        };
        Trigger::Both { minutes: value(MON_MINUTES), changes: value(MON_CHANGES) }
    }

    pub(super) unsafe fn editor_watch(&self, job: Job) -> WatchJob {
        WatchJob { job, trigger: self.editor_trigger() }
    }

    pub(super) fn validation_field(job: &Job) -> Option<usize> {
        let advanced = &job.advanced;
        let invalid_list = |entries: &[String], path: &dyn Fn(&str) -> bool| {
            entries
                .iter()
                .any(|entry| !brobocopy::model::valid_pattern(entry) && !path(entry))
        };
        let edit_button = |kind: FileList| Some(kind.ids()[2]);
        if job.name.trim().is_empty() {
            Some(NAME_EDIT)
        } else if !engine::is_folder_path(&job.source) {
            Some(FROM_EDIT)
        } else if !engine::is_folder_path(&job.target) {
            Some(TO_EDIT)
        } else if invalid_list(&job.patterns, &|_| false) {
            edit_button(FileList::Patterns)
        } else if invalid_list(&advanced.excluded_files, &|entry| {
            engine::is_folder_path(entry) && Path::new(entry).file_name().is_some()
        }) {
            edit_button(FileList::ExcludedFiles)
        } else if invalid_list(&job.excluded_folders, &|entry| engine::is_folder_path(entry)) {
            edit_button(FileList::Folders)
        } else if job.retries > i32::MAX as u32 {
            Some(RETRIES_EDIT)
        } else if job.delay > i32::MAX as u32 {
            Some(DELAY_EDIT)
        } else if advanced.levels.is_some_and(|levels| {
            levels == 0 || levels > i32::MAX as u32 || job.mode == Mode::Mirror || job.folders == Folders::Top
        }) {
            Some(LEVEL_EDIT)
        } else if advanced.threads.is_some() && advanced.extra.has(Switch::PacketGap) {
            Some(THREAD_EDIT)
        } else {
            None
        }
    }

    pub(super) unsafe fn reject(&mut self, control: Option<usize>, message: &str) {
        let switch = control.is_some_and(|id| self.reveal_switch(id));
        self.notice(
            if switch {
                self.tr("Schalter prüfen", "Check switch")
            } else {
                self.tr("Auftrag prüfen", "Check job")
            },
            message,
        );
        self.layout_editor_window();
        if let Some(id) = control {
            self.focus_editor_control(id);
        }
    }

    pub(super) unsafe fn refresh_editor_draft(&self) {
        if self.editing.is_none() {
            return;
        }
        let Ok(job) = self.editor_job() else {
            return;
        };
        let notes = self.section_notes(&job);
        let mut relayout = false;
        if *self.section_notes.borrow() != notes {
            let shape = |notes: &[String; 6]| notes.clone().map(|note| note.is_empty());
            relayout = shape(&self.section_notes.borrow()) != shape(&notes);
            *self.section_notes.borrow_mut() = notes;
            for (id, _, _) in EDITOR_SECTIONS {
                InvalidateRect(self.controls[id], null(), 0);
            }
        }
        let draft = self.draft_command(job);
        let command = match &draft {
            Ok(line) | Err(line) => line.as_str(),
        };
        let control = self.controls[EDITOR_COMMAND];
        if self.command_error.replace(draft.is_err()) != draft.is_err()
            || win::text(control) != command
        {
            win::set_text(control, command);
            self.fit_command_text();
            InvalidateRect(control, null(), 1);
        }
        EnableWindow(self.controls[EDITOR_COPY], i32::from(draft.is_ok()));
        if relayout {
            self.layout_editor_window();
        }
    }

    unsafe fn fit_command_text(&self) {
        let control = self.controls[EDITOR_COMMAND];
        let mut client = RECT::default();
        GetClientRect(control, &mut client);
        let dc = GetDC(control);
        let old = SelectObject(dc, self.dialog_fonts.mono_font);
        let mut metrics: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(control, dc);
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let top = ((client.bottom - metrics.tmHeight) / 2).max(0);
        let area = RECT {
            left: px(5),
            top,
            right: (client.right - px(32)).max(px(5) + 1),
            bottom: top + metrics.tmHeight,
        };
        SendMessageW(control, EM_SETRECTNP, 0, (&area as *const RECT) as isize);
    }

    pub(super) unsafe fn copy_editor_command(&self) {
        if self.command_error.get() {
            return;
        }
        match win::copy_text(
            self.editor_window,
            &win::text(self.controls[EDITOR_COMMAND]),
        ) {
            Ok(()) => {
                self.command_copied_at.set(Some(std::time::Instant::now()));
                self.copy_tip(self.tr("Kopiert", "Copied"));
                SendMessageW(self.file_tip, TTM_POPUP, 0, 0);
                InvalidateRect(self.controls[EDITOR_COPY], null(), 0);
            }
            Err(error) => self.notice(
                self.tr(
                    "Befehl konnte nicht kopiert werden",
                    "Could not copy command",
                ),
                &error.to_string(),
            ),
        }
    }

    pub(super) unsafe fn expire_command_copied(&self) {
        if self
            .command_copied_at
            .get()
            .is_some_and(|at| at.elapsed() >= std::time::Duration::from_millis(1500))
        {
            self.command_copied_at.set(None);
            self.copy_tip(self.tr("Befehl kopieren", "Copy command"));
            InvalidateRect(self.controls[EDITOR_COPY], null(), 0);
        }
    }

    pub(super) unsafe fn copy_tip(&self, text: &str) {
        let mut text = wide(text);
        let tool = self.copy_tool(text.as_mut_ptr());
        SendMessageW(
            self.file_tip,
            TTM_UPDATETIPTEXTW,
            0,
            (&tool as *const TTTOOLINFOW) as isize,
        );
    }

    pub(super) fn copy_tool(&self, text: *mut u16) -> TTTOOLINFOW {
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: self.editor_window,
            uId: self.controls[EDITOR_COPY] as usize,
            lpszText: text,
            ..Default::default()
        }
    }

    pub(super) unsafe fn draw_copy_button(&self, item: &DRAWITEMSTRUCT) {
        let enabled = IsWindowEnabled(item.hwndItem) != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let theme = &self.theme;
        let background = if pressed { theme.chrome } else { theme.surface };
        win::draw_command(
            item,
            win::CommandFace {
                font: self.dialog_fonts.normal_font,
                icon_font: self.dialog_fonts.icon_font,
                glyph: Some(if self.command_copied_at.get().is_some() {
                    "\u{e73e}"
                } else {
                    "\u{e8c8}"
                }),
                label: false,
                chevron: win::Chevron::None,
            },
            if enabled { theme.ink } else { theme.faint },
            background,
            background,
        );
    }

    unsafe fn draft_command(&self, mut job: Job) -> Result<String, String> {
        if !engine::is_folder_path(&job.source) || !engine::is_folder_path(&job.target) {
            return Err(self.tr("Bitte beide Pfade vollständig eingeben.", "Enter both paths in full.").into());
        }
        if job.name.is_empty() {
            job.name = self.tr("Auftrag", "Job").to_owned();
        }
        let mut line = if matches!(self.editing, Some(Edit::Monitor(_))) {
            export::monitor_command(&self.editor_watch(job), self.lang)?
        } else {
            export::command(&job, self.lang)?
        };
        let program = "robocopy.exe\"";
        if let Some(end) = line.to_ascii_lowercase().find(program) {
            if let Some(start) = line[..end].rfind('"') {
                line.replace_range(start..end + program.len(), "robocopy");
            }
        }
        Ok(line)
    }

    pub(super) fn mode_flag(mode: Mode) -> Option<&'static str> {
        match mode {
            Mode::Copy => None,
            Mode::Mirror => Some("/MIR"),
            Mode::Purge => Some("/PURGE"),
            Mode::MoveFiles => Some("/MOV"),
            Mode::MoveTree => Some("/MOVE"),
        }
    }

    fn section_notes(&self, job: &Job) -> [String; 6] {
        let advanced = &job.advanced;
        let extra = &advanced.extra;
        let flag = |on: bool, text: &str| on.then(|| text.to_owned());
        let mut folders: Vec<String> = Vec::new();
        folders.extend(Self::mode_flag(job.mode).map(str::to_owned));
        if job.mode != Mode::Mirror {
            folders.extend(match job.folders {
                Folders::Top => Some(self.tr("Nur oberster Ordner", "Top folder only").to_owned()),
                Folders::NonEmpty => Some("/S".to_owned()),
                Folders::All => None,
            });
        }
        let filters = [
            !job.patterns.is_empty(),
            !job.excluded_folders.is_empty(),
            !advanced.excluded_files.is_empty(),
            advanced.min_bytes.is_some(),
            advanced.max_bytes.is_some(),
            advanced.max_age_days.is_some(),
            advanced.levels.is_some(),
        ]
        .into_iter()
        .filter(|set| *set)
        .count();
        let filters = match (filters, self.lang) {
            (0, _) => String::new(),
            (count, Lang::De) => format!("{count} Filter"),
            (1, Lang::En) => "1 filter".to_owned(),
            (count, Lang::En) => format!("{count} filters"),
        };
        let compare = [
            flag(advanced.skip_older, "/XO"),
            flag(advanced.fat_times, "/FFT"),
            flag(advanced.dst, "/DST"),
            flag(advanced.file_security, "/COPY:DATS"),
            flag(advanced.directory_times, "/DCOPY:DAT"),
        ];
        let standard = Job::default();
        let transfer = [
            flag(advanced.restartable, "/Z"),
            advanced.threads.map(|threads| format!("/MT:{threads}")),
            flag(advanced.unbuffered, "/J"),
            flag(advanced.compress, "/COMPRESS"),
            (job.retries != standard.retries).then(|| format!("/R:{}", job.retries)),
            (job.delay != standard.delay).then(|| format!("/W:{}", job.delay)),
        ];
        let mut logging: Vec<String> = [
            flag(advanced.detail_log, "/UNILOG"),
            flag(advanced.verbose_log, "/V"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let mut more: Vec<String> = Vec::new();
        if extra.junctions != JobOptions::default().junctions {
            more.extend(extra.junctions.argument().map(str::to_owned));
        }
        for spec in brobocopy::job_options::SWITCHES {
            if extra.value(spec.key).is_some() {
                if spec.group == brobocopy::job_options::Group::Logging {
                    logging.push(spec.flag.to_owned());
                } else {
                    more.push(spec.flag.to_owned());
                }
            }
        }
        let join = |parts: Vec<String>| parts.join(" · ");
        [
            join(folders),
            filters,
            join(compare.into_iter().flatten().collect()),
            join(transfer.into_iter().flatten().collect()),
            join(logging),
            join(more),
        ]
    }

    pub(super) unsafe fn paint_editor(&self) {
        let window = self.editor_window;
        let mut paint: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(window, &mut paint);
        let mut area = RECT::default();
        GetClientRect(window, &mut area);
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        FillRect(dc, &area, self.brushes[1]);
        let footer = px(self.editor_footer.get());
        let nav = RECT {
            left: px(NAV_WIDTH) - 1,
            top: 0,
            right: px(NAV_WIDTH),
            bottom: footer,
        };
        FillRect(dc, &nav, self.brushes[3]);
        let line = RECT {
            left: 0,
            top: footer,
            right: area.right,
            bottom: footer + 1,
        };
        FillRect(dc, &line, self.brushes[3]);
        EndPaint(window, &paint);
    }

    pub(super) unsafe fn draw_section(&self, item: &DRAWITEMSTRUCT, index: usize) {
        let dc = item.hDC;
        let area = item.rcItem;
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let active = self.active_section.get() == index;
        FillRect(dc, &area, self.brushes[if active { 0 } else { 1 }]);
        if active {
            let accent = CreateSolidBrush(self.theme.accent);
            let bar = RECT {
                left: area.left,
                top: area.top + px(8),
                right: area.left + px(3),
                bottom: area.bottom - px(8),
            };
            FillRect(dc, &bar, accent);
            DeleteObject(accent);
        }
        SetBkMode(dc, TRANSPARENT as i32);
        let note = self.section_notes.borrow()[index].clone();
        let title_bottom = if note.is_empty() {
            area.bottom
        } else {
            area.top + px(5) + px(self.dialog_fonts.normal_line_height)
        };
        let title_top = if note.is_empty() {
            area.top
        } else {
            area.top + px(5)
        };
        for (text, font, color, top, bottom) in [
            (
                win::text(item.hwndItem),
                if active { self.dialog_fonts.group_font } else { self.dialog_fonts.normal_font },
                if active { self.theme.ink } else { self.theme.muted },
                title_top,
                title_bottom,
            ),
            (
                note,
                self.dialog_fonts.job_font,
                self.theme.muted,
                title_bottom,
                area.bottom - px(3),
            ),
        ] {
            let old = SelectObject(dc, font);
            SetTextColor(dc, color);
            let mut units = wide(&text);
            let mut bounds = RECT {
                left: area.left + px(12),
                top,
                right: area.right - px(6),
                bottom,
            };
            DrawTextW(
                dc,
                units.as_mut_ptr(),
                (units.len() - 1) as i32,
                &mut bounds,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(dc, old);
        }
        if item.itemState & ODS_FOCUS != 0 {
            let mut focus = area;
            InflateRect(&mut focus, -2, -2);
            DrawFocusRect(dc, &focus);
        }
    }
}

unsafe extern "system" fn editor_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let owner = GetWindow(hwnd, GW_OWNER);
    match message {
        WM_COMMAND if l == 0 && (w & 0xffff) as i32 == IDCANCEL => {
            SendMessageW(owner, EDITOR_ESCAPE, 0, 0);
            0
        }
        WM_COMMAND if l == 0 && (w & 0xffff) as i32 == IDOK => {
            SendMessageW(owner, EDITOR_ENTER, 0, 0);
            0
        }
        WM_CLOSE => {
            SendMessageW(owner, WM_COMMAND, CONTROL_ID + DISCARD, 0);
            0
        }
        WM_COMMAND | WM_NOTIFY | WM_DRAWITEM | WM_MEASUREITEM | WM_CTLCOLOREDIT
        | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC | SCROLL_EDITOR | SEARCH_STEP
        | SEARCH_PICK | VIEWPORT_PAINT => SendMessageW(owner, message, w, l),
        WM_DPICHANGED if IsWindowVisible(hwnd) != 0 => resize_dialog(hwnd, owner, w, l),
        WM_SIZE => {
            SendMessageW(owner, EDITOR_LAYOUT, 0, 0);
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(l as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut screen = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..zeroed()
            };
            if GetMonitorInfoW(monitor, &mut screen) != 0 {
                info.ptMinTrackSize.x =
                    (600 * dpi / 96).min(screen.rcWork.right - screen.rcWork.left);
                info.ptMinTrackSize.y =
                    (420 * dpi / 96).min(screen.rcWork.bottom - screen.rcWork.top);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            if SendMessageW(owner, EDITOR_PAINT, 0, 0) == 0 {
                let mut paint: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(hwnd, &mut paint);
                let brush = CreateSolidBrush(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32);
                FillRect(dc, &paint.rcPaint, brush);
                DeleteObject(brush);
                EndPaint(hwnd, &paint);
            }
            0
        }
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}

unsafe extern "system" fn viewport_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let parent = GetParent(hwnd);
    match message {
        WM_COMMAND | WM_NOTIFY | WM_DRAWITEM | WM_MEASUREITEM | WM_CTLCOLOREDIT
        | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC => {
            SendMessageW(parent, message, w, l)
        }
        WM_NCHITTEST => match DefWindowProcW(hwnd, message, w, l) {
            hit if hit == HTTRANSPARENT as LRESULT || hit == HTNOWHERE as LRESULT => {
                HTCLIENT as LRESULT
            }
            hit => hit,
        },
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCMOUSEMOVE | WM_SYSCOMMAND => {
            DefWindowProcW(hwnd, message, w, l)
        }
        WM_ERASEBKGND | WM_PAINT | WM_PRINTCLIENT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = if message == WM_PAINT {
                BeginPaint(hwnd, &mut paint)
            } else {
                w as HDC
            };
            let mut area = RECT::default();
            GetClientRect(hwnd, &mut area);
            let brush = CreateSolidBrush(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32);
            FillRect(dc, &area, brush);
            DeleteObject(brush);
            SendMessageW(parent, VIEWPORT_PAINT, dc as usize, 0);
            if message == WM_PAINT {
                EndPaint(hwnd, &paint);
            }
            1
        }
        WM_VSCROLL | WM_MOUSEWHEEL => {
            let mut info = SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_ALL,
                ..zeroed()
            };
            GetScrollInfo(hwnd, SB_VERT, &mut info);
            let target = if message == WM_MOUSEWHEEL {
                info.nPos - (w as i32 >> 16) * 54 / 120
            } else {
                match (w & 0xffff) as i32 {
                    SB_LINEUP => info.nPos - 24,
                    SB_LINEDOWN => info.nPos + 24,
                    SB_PAGEUP => info.nPos - info.nPage as i32,
                    SB_PAGEDOWN => info.nPos + info.nPage as i32,
                    SB_THUMBPOSITION | SB_THUMBTRACK => info.nTrackPos,
                    SB_TOP => 0,
                    SB_BOTTOM => info.nMax,
                    _ => return 0,
                }
            };
            SendMessageW(parent, SCROLL_EDITOR, target as usize, 0);
            0
        }
        _ => DefSubclassProc(hwnd, message, w, l),
    }
}

unsafe extern "system" fn command_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = (w >> 16) as i16 as i32;
            let step = if message == WM_MOUSEWHEEL { -delta } else { delta };
            let chars = match step * 8 / 120 {
                0 => step.signum(),
                chars => chars,
            };
            SendMessageW(hwnd, EM_LINESCROLL, chars as isize as usize, 0);
            0
        }
        _ => DefSubclassProc(hwnd, message, w, l),
    }
}

pub(super) unsafe extern "system" fn wheel_to_parent(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if matches!(message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL)
        && SendMessageW(hwnd, CB_GETDROPPEDSTATE, 0, 0) == 0
    {
        return SendMessageW(GetParent(hwnd), message, w, l);
    }
    DefSubclassProc(hwnd, message, w, l)
}

pub(super) unsafe extern "system" fn combo_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    color: usize,
) -> LRESULT {
    let result = DefSubclassProc(hwnd, message, w, l);
    if matches!(message, WM_PAINT | WM_PRINTCLIENT) {
        let mut info = COMBOBOXINFO {
            cbSize: size_of::<COMBOBOXINFO>() as u32,
            ..zeroed()
        };
        if GetComboBoxInfo(hwnd, &mut info) != 0 {
            let dc = if message == WM_PAINT {
                GetDC(hwnd)
            } else {
                w as HDC
            };
            let area = info.rcButton;
            let brush = CreateSolidBrush(color as u32);
            FillRect(dc, &area, brush);
            DeleteObject(brush);
            let cx = (area.left + area.right) / 2;
            let cy = (area.top + area.bottom) / 2;
            let radius = (4 * GetDpiForWindow(hwnd) as i32 / 96).max(3);
            let pen = CreatePen(
                PS_SOLID,
                (radius / 3).max(1),
                if IsWindowEnabled(hwnd) != 0 {
                    rgb(238, 243, 251)
                } else {
                    rgb(137, 150, 168)
                },
            );
            let old = SelectObject(dc, pen);
            MoveToEx(dc, cx - radius, cy - radius / 2, null_mut());
            LineTo(dc, cx, cy + radius / 2);
            LineTo(dc, cx + radius + 1, cy - radius / 2 - 1);
            SelectObject(dc, old);
            DeleteObject(pen);
            if message == WM_PAINT {
                ReleaseDC(hwnd, dc);
            }
        }
    }
    result
}
