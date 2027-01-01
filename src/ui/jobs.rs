// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, GetKeyState, ReleaseCapture, SetCapture, VK_A, VK_CONTROL,
    VK_D, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F5, VK_HOME, VK_LBUTTON, VK_MENU, VK_N,
    VK_OEM_COMMA, VK_PRIOR, VK_RETURN, VK_S, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub(super) const JOB_LIST_INPUT: u32 = WM_APP + 1;
pub(super) const MARKS_CHANGED: u32 = WM_APP + 2;
pub(super) const JOB_DRAG: u32 = WM_APP + 3;
pub(super) const ICON_TOOLS: [usize; 6] = [NEW, EDIT, DUPLICATE, UP, DOWN, REMOVE];

pub(super) fn toolbar_symbol(id: usize) -> Option<&'static str> {
    match id {
        NEW => Some("\u{e710}"),
        DUPLICATE => Some("\u{e8c8}"),
        UP => Some("\u{e74a}"),
        DOWN => Some("\u{e74b}"),
        PREVIEW => Some("\u{e890}"),
        RUN => Some("\u{e768}"),
        STOP => Some(win::STOP_GLYPH),
        MAIN_MENU => Some("\u{e712}"),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Button(usize),
    Grip,
    History(usize),
}

struct Drag {
    monitors: bool,
    rows: Vec<usize>,
    slot: Option<usize>,
}

#[derive(Default)]
pub(super) struct JobPointer {
    drag: Option<Drag>,
    hover: Option<(Tool, Instant, bool)>,
    tooltip: HWND,
    tooltip_text: Vec<u16>,
}

impl App {
    pub(super) unsafe fn theme_job_tooltip(&self) {
        win::tooltip_theme(self.job_pointer.tooltip, self.theme.dark);
    }

    pub(super) unsafe fn set_up_job_input(&mut self) {
        if !self.job_pointer.tooltip.is_null() {
            DestroyWindow(self.job_pointer.tooltip);
        }
        let tooltip = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            null(),
            WS_POPUP | TTS_NOPREFIX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            self.hwnd,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        win::tooltip_theme(tooltip, self.theme.dark);
        self.job_pointer = JobPointer {
            tooltip,
            tooltip_text: vec![0],
            ..JobPointer::default()
        };
        let tool = self.job_tool_info();
        SendMessageW(
            tooltip,
            TTM_ADDTOOLW,
            0,
            (&tool as *const TTTOOLINFOW) as isize,
        );
        SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, 0, (520 * self.main_fonts.dpi / 96) as isize);
        SetWindowSubclass(self.controls[JOB_LIST], Some(job_list_message), 2, 0);
    }

    fn job_tool_info(&mut self) -> TTTOOLINFOW {
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_TRACK | TTF_ABSOLUTE,
            hwnd: self.hwnd,
            uId: 1,
            lpszText: self.job_pointer.tooltip_text.as_mut_ptr(),
            ..Default::default()
        }
    }

    pub(super) unsafe fn hide_job_tooltip(&mut self) {
        if self
            .job_pointer
            .hover
            .take()
            .is_some_and(|(_, _, shown)| shown)
        {
            let tool = self.job_tool_info();
            SendMessageW(
                self.job_pointer.tooltip,
                TTM_TRACKACTIVATE,
                0,
                (&tool as *const TTTOOLINFOW) as isize,
            );
        }
    }

    fn job_input_enabled(&self) -> bool {
        self.main_view() && self.work.is_none()
    }

    unsafe fn tool_at(&self, point: POINT) -> Option<Tool> {
        let window = WindowFromPoint(point);
        let list = self.controls[JOB_LIST];
        let history = self.controls[HISTORY_LIST];
        if window == list {
            let mut local = point;
            ScreenToClient(list, &mut local);
            self.grip_at(local).map(|_| Tool::Grip)
        } else if window == history {
            let mut local = point;
            ScreenToClient(history, &mut local);
            job_at(history, local).map(Tool::History)
        } else {
            ICON_TOOLS
                .into_iter()
                .chain([MAIN_MENU])
                .find(|id| self.controls[*id] == window)
                .map(Tool::Button)
        }
    }

    unsafe fn toolbar_tip(&self, id: usize) -> String {
        let (action, key) = match id {
            NEW => (self.tr("Neu…", "New…"), self.tr("Strg+N", "Ctrl+N")),
            EDIT => (self.tr("Bearbeiten…", "Edit…"), self.tr("Eingabe", "Enter")),
            DUPLICATE => (
                self.tr("Duplizieren", "Duplicate"),
                self.tr("Strg+D", "Ctrl+D"),
            ),
            UP => (self.tr("Nach oben", "Move up"), self.tr("Alt+↑", "Alt+Up")),
            DOWN => (
                self.tr("Nach unten", "Move down"),
                self.tr("Alt+↓", "Alt+Down"),
            ),
            REMOVE => (self.tr("Entfernen…", "Remove…"), self.tr("Entf", "Del")),
            MAIN_MENU => (self.tr("Menü", "Menu"), "Alt"),
            _ => return win::text(self.controls[id]),
        };
        format!("{action} ({key})")
    }

    unsafe fn tool_text(&self, tool: Tool) -> Option<String> {
        match tool {
            Tool::Button(id) => Some(self.toolbar_tip(id)),
            Tool::Grip => Some(self.tr("Reihenfolge ändern", "Reorder").to_owned()),
            Tool::History(row) => self.history_tooltip(row),
        }
    }

    pub(super) unsafe fn update_job_pointer(&mut self) {
        let mut gui: GUITHREADINFO = zeroed();
        gui.cbSize = size_of::<GUITHREADINFO>() as u32;
        let in_menu = GetGUIThreadInfo(0, &mut gui) != 0
            && gui.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE) != 0;
        if !self.main_view() || in_menu || GetForegroundWindow() != self.hwnd {
            self.hide_job_tooltip();
            return;
        }
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        if self.job_pointer.drag.is_some() {
            ScreenToClient(self.controls[JOB_LIST], &mut point);
            self.update_job_drag(point, true);
            return;
        }
        let tool = self
            .tool_at(point)
            .filter(|tool| *tool != Tool::Grip || self.job_input_enabled());
        if self.job_pointer.hover.map(|(tool, _, _)| tool) != tool {
            self.hide_job_tooltip();
            self.job_pointer.hover = tool.map(|tool| (tool, Instant::now(), false));
        }
        if let Some((tool, started, false)) = self.job_pointer.hover {
            if started.elapsed() < Duration::from_millis(400) {
                return;
            }
            let Some(text) = self.tool_text(tool) else {
                return;
            };
            self.job_pointer.tooltip_text = wide(&text);
            let info = self.job_tool_info();
            let tooltip = self.job_pointer.tooltip;
            let position = i32::from(point.x as u16) | (i32::from((point.y + 19) as u16) << 16);
            SendMessageW(
                tooltip,
                TTM_UPDATETIPTEXTW,
                0,
                (&info as *const TTTOOLINFOW) as isize,
            );
            SendMessageW(tooltip, TTM_TRACKPOSITION, 0, position as isize);
            SendMessageW(
                tooltip,
                TTM_TRACKACTIVATE,
                1,
                (&info as *const TTTOOLINFOW) as isize,
            );
            self.job_pointer.hover = Some((tool, started, true));
        }
    }

    unsafe fn grip_rect(&self, index: usize) -> RECT {
        let mut grip = job_row_rect(self.controls[JOB_LIST], index, LVIR_LABEL);
        grip.right = grip.left + 17 * self.main_fonts.dpi / 96;
        grip
    }

    unsafe fn grip_at(&self, point: POINT) -> Option<usize> {
        let index = job_at(self.controls[JOB_LIST], point)?;
        (index < self.data.jobs.len() + self.data.monitors.len()
            && PtInRect(&self.grip_rect(index), point) != 0)
            .then_some(index)
    }

    pub(super) unsafe fn marked_rows(&self) -> Vec<usize> {
        let list = self.controls[JOB_LIST];
        let mut rows = Vec::new();
        let mut index = usize::MAX;
        loop {
            let next = SendMessageW(list, LVM_GETNEXTITEM, index, LVNI_SELECTED as isize);
            if next < 0 {
                return rows;
            }
            index = next as usize;
            rows.push(index);
        }
    }

    pub(super) unsafe fn marked_jobs(&self) -> Vec<usize> {
        let jobs = self.data.jobs.len();
        self.marked_rows()
            .into_iter()
            .filter(|&index| index < jobs)
            .collect()
    }

    pub(super) unsafe fn acted_jobs(&self) -> Vec<usize> {
        let marked = self.marked_jobs();
        if marked.is_empty() {
            self.job_index.into_iter().collect()
        } else {
            marked
        }
    }

    pub(super) unsafe fn marks_changed(&mut self) {
        if !self.marks_pending {
            self.marks_pending = true;
            PostMessageW(self.hwnd, MARKS_CHANGED, 0, 0);
        }
    }

    pub(super) unsafe fn sync_marks(&mut self) {
        self.marks_pending = false;
        let list = self.controls[JOB_LIST];
        let marked = self.marked_rows();
        let focused = SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
        let anchor = usize::try_from(focused)
            .ok()
            .filter(|index| marked.contains(index))
            .or(marked.first().copied());
        let row = anchor.and_then(|index| self.row_at(index));
        let monitor = matches!(row, Some(Row::Monitor(_)));
        for &index in &marked {
            if Some(index) != anchor && (monitor || index >= self.data.jobs.len()) {
                set_mark(list, index, false);
            }
        }
        if row != self.selected_row() {
            self.select_row(row);
            self.history_list();
            self.refresh_command();
        }
        self.render();
    }

    pub(super) unsafe fn mark_all(&mut self) {
        let list = self.controls[JOB_LIST];
        if self.data.jobs.is_empty() {
            return;
        }
        set_mark(list, usize::MAX, false);
        for index in 0..self.data.jobs.len() {
            set_mark(list, index, true);
        }
        if self.job_index.is_none() {
            win::select(list, 0);
        }
        self.sync_marks();
    }

    pub(super) unsafe fn mark_only(&mut self, row: Row) {
        let list = self.controls[JOB_LIST];
        set_mark(list, usize::MAX, false);
        win::select(list, self.row_index(row));
        if Some(row) != self.selected_row() {
            self.select_row(Some(row));
            self.history_list();
            self.refresh_command();
        }
    }

    pub(super) unsafe fn set_checks(&mut self, indices: &[usize], checked: bool) {
        if indices.is_empty() {
            return;
        }
        let mut jobs = self.data.jobs.clone();
        for &index in indices {
            jobs[index].checked = checked;
        }
        let previous = std::mem::replace(&mut self.data.jobs, jobs);
        if let Err(error) = self.store.save(&self.data) {
            self.data.jobs = previous;
            self.notice(
                self.tr("Speichern fehlgeschlagen", "Could not save"),
                &error.to_string(),
            );
        } else {
            self.previews.clear();
        }
        for &index in indices {
            win::list_check(self.controls[JOB_LIST], index, self.data.jobs[index].checked);
        }
        self.render();
    }

    unsafe fn toggle_marked_checks(&mut self) {
        let marked = self.acted_jobs();
        let Some(first) = self
            .job_index
            .filter(|index| marked.contains(index))
            .or(marked.first().copied())
        else {
            return;
        };
        let checked = !self.data.jobs[first].checked;
        self.set_checks(&marked, checked);
    }

    pub(super) unsafe fn shortcut(&mut self, message: &MSG) -> bool {
        if self.job_pointer.drag.is_some()
            && message.message == WM_KEYDOWN
            && message.wParam as u16 == VK_ESCAPE
        {
            self.cancel_job_drag();
            return true;
        }
        let key = message.wParam as u16;
        if message.message == WM_SYSKEYUP && key == VK_MENU {
            return std::mem::take(&mut self.alt_used);
        }
        if message.message == WM_SYSKEYDOWN && key == VK_MENU && message.lParam & (1 << 30) == 0 {
            self.alt_used = false;
        }
        if key == VK_RETURN
            && message.message == WM_KEYDOWN
            && self.editing.is_none()
            && self.job_pointer.drag.is_none()
            && GetKeyState(VK_CONTROL as i32) >= 0
            && GetKeyState(VK_SHIFT as i32) >= 0
        {
            if let Some(id) = self.controls.iter().position(|&control| control == message.hwnd) {
                let mut class = [0u16; 16];
                let length = GetClassNameW(message.hwnd, class.as_mut_ptr(), class.len() as i32);
                let style = GetWindowLongW(message.hwnd, GWL_STYLE) as u32;
                if String::from_utf16_lossy(&class[..length.max(0) as usize]) == "Button"
                    && style & BS_TYPEMASK as u32 == BS_OWNERDRAW as u32
                {
                    if IsWindowEnabled(message.hwnd) != 0 {
                        self.hide_job_tooltip();
                        if id == RUN {
                            self.run_shortcut();
                        } else {
                            PostMessageW(
                                self.hwnd,
                                WM_COMMAND,
                                ((BN_CLICKED as usize) << 16) | (CONTROL_ID + id),
                                message.hwnd as isize,
                            );
                        }
                    }
                    return true;
                }
            }
        }
        if !self.main_view()
            || self.editing.is_some()
            || IsWindowEnabled(self.hwnd) == 0
            || self.job_pointer.drag.is_some()
            || !matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN)
        {
            return false;
        }
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let shift = GetKeyState(VK_SHIFT as i32) < 0;
        let alt = message.message == WM_SYSKEYDOWN;
        let in_list = message.hwnd == self.controls[JOB_LIST];
        if in_list
            && matches!(key, VK_UP | VK_DOWN | VK_HOME | VK_PRIOR)
            && !ctrl
            && !shift
            && !alt
            && SendMessageW(message.hwnd, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize) < 0
        {
            if let Some(row) = self.row_at(0) {
                self.mark_only(row);
                self.render();
            }
            return true;
        }
        let idle = self.work.is_none();
        let id = match (key, ctrl, alt, shift) {
            (VK_S, true, false, true) => {
                if idle {
                    self.collection_command(collections::SAVE_LIST);
                }
                return true;
            }
            (VK_OEM_COMMA, true, false, false) => {
                if idle {
                    self.open_options();
                }
                return true;
            }
            (VK_N, true, false, false) => NEW,
            (VK_D, true, false, false) => DUPLICATE,
            (VK_UP, false, true, false) => UP,
            (VK_DOWN, false, true, false) => DOWN,
            (VK_F5, false, false, false) => PREVIEW,
            (VK_F5, true, false, false) => RUN,
            (VK_RETURN, false, false, false) if in_list => EDIT,
            (VK_DELETE, false, false, false) if in_list => REMOVE,
            (VK_A, true, false, false) if in_list => {
                self.mark_all();
                return true;
            }
            (VK_SPACE, false, false, false) if in_list => {
                self.toggle_marked_checks();
                return true;
            }
            _ => return false,
        };
        self.alt_used |= alt;
        if IsWindowEnabled(self.controls[id]) == 0 {
            return true;
        }
        self.hide_job_tooltip();
        if id == RUN {
            self.run_shortcut();
        } else {
            self.command(id, BN_CLICKED as i32);
        }
        true
    }

    pub(super) unsafe fn run_shortcut(&mut self) {
        if self.view == View::Jobs && self.monitor_index.is_some() {
            self.start_monitor();
        } else {
            self.run(None);
        }
    }

    pub(super) unsafe fn draw_jobs(&self, target: *mut NMLVCUSTOMDRAW) -> LRESULT {
        let draw = &*target;
        let paint = &draw.nmcd;
        if draw.dwItemType == LVCDI_GROUP {
            if paint.dwDrawStage == CDDS_PREPAINT {
                self.draw_group(draw);
                return CDRF_SKIPDEFAULT as isize;
            }
            return CDRF_DODEFAULT as isize;
        }
        match paint.dwDrawStage {
            CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize,
            CDDS_ITEMPREPAINT => {
                self.mark_inactive_selection(self.controls[JOB_LIST], target);
                (CDRF_NOTIFYSUBITEMDRAW | CDRF_NOTIFYPOSTPAINT | CDRF_NEWFONT) as isize
            }
            stage if stage == CDDS_ITEMPREPAINT | CDDS_SUBITEM => {
                self.mark_inactive_selection(self.controls[JOB_LIST], target);
                let index = paint.dwItemSpec;
                let tone = match draw.iSubItem {
                    1 => self
                        .data
                        .jobs
                        .get(index)
                        .filter(|job| job.mode.removes_extras() || job.mode.moves_source())
                        .map_or(Tone::Normal, |_| Tone::Warning),
                    4 => self
                        .last_run_cells
                        .borrow()
                        .get(index)
                        .map_or(Tone::Normal, |cell| cell.1),
                    _ => Tone::Normal,
                };
                (*target).clrText = self.tone_color(tone);
                CDRF_NEWFONT as isize
            }
            CDDS_ITEMPOSTPAINT => {
                if paint.dwItemSpec >= self.data.jobs.len() + self.data.monitors.len() {
                    return CDRF_DODEFAULT as isize;
                }
                let grip = self.grip_rect(paint.dwItemSpec);
                let x = (grip.left + grip.right) / 2;
                let y = (grip.top + grip.bottom) / 2;
                let dot = (2 * self.main_fonts.dpi / 96).max(1);
                let brush = CreateSolidBrush(self.theme.muted);
                for dx in [-dot * 2, 0] {
                    for dy in [-dot * 2, 0, dot * 2] {
                        let area = RECT {
                            left: x + dx,
                            right: x + dx + dot,
                            top: y + dy,
                            bottom: y + dy + dot,
                        };
                        FillRect(paint.hdc, &area, brush);
                    }
                }
                DeleteObject(brush);
                CDRF_DODEFAULT as isize
            }
            CDDS_POSTPAINT => {
                if self.data.jobs.is_empty() && self.data.monitors.is_empty() {
                    self.draw_empty_hint(
                        self.controls[JOB_LIST],
                        paint.hdc,
                        self.tr(
                            "Einen Auftrag zum Kopieren oder Spiegeln anlegen.",
                            "Create a job to copy or mirror folders.",
                        ),
                    );
                }
                if let Some(&Drag {
                    slot: Some(slot),
                    monitors,
                    ..
                }) = self.job_pointer.drag.as_ref()
                {
                    let list = self.controls[JOB_LIST];
                    let (first, count) = self.drag_group(monitors);
                    let y = if slot == count {
                        job_row_rect(list, first + slot - 1, LVIR_BOUNDS).bottom
                    } else {
                        job_row_rect(list, first + slot, LVIR_BOUNDS).top
                    };
                    let view = job_viewport(list);
                    if y >= view.top && y <= view.bottom {
                        let area = RECT {
                            top: (y - 1).max(view.top),
                            bottom: (y + 2).min(view.bottom),
                            ..view
                        };
                        let line = CreateSolidBrush(self.theme.accent);
                        FillRect(paint.hdc, &area, line);
                        DeleteObject(line);
                    }
                }
                CDRF_DODEFAULT as isize
            }
            _ => CDRF_DODEFAULT as isize,
        }
    }

    unsafe fn draw_group(&self, draw: &NMLVCUSTOMDRAW) {
        let paint = &draw.nmcd;
        let list = self.controls[JOB_LIST];
        let mut client: RECT = zeroed();
        GetClientRect(list, &mut client);
        let area = RECT {
            left: client.left,
            right: client.right,
            ..draw.rcText
        };
        FillRect(paint.hdc, &area, self.brushes[0]);
        let title = if paint.dwItemSpec == 1 {
            self.group_title.borrow().clone()
        } else {
            self.tr("Überwachung", "Monitoring").to_owned()
        };
        let mut text = wide(&title);
        let mut bounds = RECT {
            left: area.left + 8 * self.main_fonts.dpi / 96,
            ..area
        };
        let previous = SelectObject(paint.hdc, self.main_fonts.group_font);
        let mode = SetBkMode(paint.hdc, TRANSPARENT as i32);
        let color = SetTextColor(paint.hdc, self.theme.accent);
        DrawTextW(
            paint.hdc,
            text.as_mut_ptr(),
            (text.len() - 1) as i32,
            &mut bounds,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SetTextColor(paint.hdc, color);
        SetBkMode(paint.hdc, mode);
        SelectObject(paint.hdc, previous);
        let line = RECT {
            top: area.bottom - 1,
            ..area
        };
        FillRect(paint.hdc, &line, self.brushes[3]);
    }

    pub(super) unsafe fn job_input(&mut self, message: u32, position: LPARAM) -> bool {
        let point = win::mouse_point(position);
        match message {
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                self.cancel_job_drag();
                false
            }
            WM_MOUSEMOVE if self.job_pointer.drag.is_some() => {
                self.update_job_drag(point, false);
                true
            }
            WM_LBUTTONUP if self.job_pointer.drag.is_some() => {
                self.update_job_drag(point, false);
                let drag = self.job_pointer.drag.take();
                self.release_job_drag();
                if let Some(Drag {
                    monitors,
                    rows,
                    slot: Some(slot),
                }) = drag
                {
                    self.drop_rows(monitors, &rows, slot);
                }
                true
            }
            _ => false,
        }
    }

    pub(super) unsafe fn begin_job_drag(&mut self, index: usize) {
        if !self.job_input_enabled() || GetAsyncKeyState(VK_LBUTTON as i32) >= 0 {
            return;
        }
        let (monitors, rows) = match self.row_at(index) {
            Some(Row::Job(index)) => {
                let marked = self.marked_jobs();
                (
                    false,
                    if marked.contains(&index) {
                        marked
                    } else {
                        vec![index]
                    },
                )
            }
            Some(Row::Monitor(index)) => (true, vec![index]),
            None => return,
        };
        self.hide_job_tooltip();
        let list = self.controls[JOB_LIST];
        SetFocus(list);
        SetCapture(list);
        self.job_pointer.drag = Some(Drag {
            monitors,
            rows,
            slot: None,
        });
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        ScreenToClient(list, &mut point);
        self.update_job_drag(point, false);
    }

    fn drag_group(&self, monitors: bool) -> (usize, usize) {
        let jobs = self.data.jobs.len();
        if monitors {
            (jobs, self.data.monitors.len())
        } else {
            (0, jobs)
        }
    }

    unsafe fn cancel_job_drag(&mut self) {
        if self.job_pointer.drag.take().is_some() {
            self.release_job_drag();
        }
    }

    unsafe fn release_job_drag(&self) {
        let list = self.controls[JOB_LIST];
        if GetCapture() == list {
            ReleaseCapture();
        }
        InvalidateRect(list, null(), 0);
    }

    unsafe fn update_job_drag(&mut self, point: POINT, scroll: bool) {
        let Some(drag) = &self.job_pointer.drag else {
            return;
        };
        let (first, count) = self.drag_group(drag.monitors);
        let list = self.controls[JOB_LIST];
        let view = job_viewport(list);
        let next = if point.x < view.left || point.x >= view.right || count == 0 {
            None
        } else {
            let height = {
                let row = job_row_rect(list, 0, LVIR_BOUNDS);
                (row.bottom - row.top).max(1)
            };
            if scroll && point.y < view.top + height {
                SendMessageW(list, LVM_SCROLL, 0, -height as isize);
            } else if scroll && point.y >= view.bottom - height {
                SendMessageW(list, LVM_SCROLL, 0, height as isize);
            }
            let y = point.y.clamp(view.top, view.bottom - 1);
            Some(
                (0..count)
                    .find(|&offset| {
                        let row = job_row_rect(list, first + offset, LVIR_BOUNDS);
                        y < (row.top + row.bottom) / 2
                    })
                    .unwrap_or(count),
            )
        };
        if let Some(drag) = &mut self.job_pointer.drag {
            if drag.slot != next {
                drag.slot = next;
                InvalidateRect(list, null(), 0);
            }
        }
    }

    unsafe fn drop_rows(&mut self, monitors: bool, rows: &[usize], slot: usize) {
        let (_, count) = self.drag_group(monitors);
        let mut moving = rows.to_vec();
        moving.sort_unstable();
        let rest: Vec<usize> = (0..count).filter(|index| !moving.contains(index)).collect();
        let at = slot - moving.iter().filter(|&&index| index < slot).count();
        let order: Vec<usize> = rest[..at]
            .iter()
            .chain(&moving)
            .chain(&rest[at..])
            .copied()
            .collect();
        if monitors {
            self.apply_monitor_order(&order);
        } else {
            self.apply_job_order(&order);
        }
    }

    pub(super) fn step_order(&self, marked: &[usize], up: bool) -> Option<Vec<usize>> {
        let count = self.data.jobs.len();
        let mut order: Vec<usize> = (0..count).collect();
        let moved = |index: usize| marked.contains(&index);
        if up {
            for i in 1..count {
                if moved(order[i]) && !moved(order[i - 1]) {
                    order.swap(i - 1, i);
                }
            }
        } else {
            for i in (0..count.saturating_sub(1)).rev() {
                if moved(order[i]) && !moved(order[i + 1]) {
                    order.swap(i, i + 1);
                }
            }
        }
        order
            .iter()
            .enumerate()
            .any(|(index, &from)| index != from)
            .then_some(order)
    }

    pub(super) unsafe fn apply_job_order(&mut self, order: &[usize]) {
        if order.iter().enumerate().all(|(index, &from)| index == from) {
            return;
        }
        let jobs: Vec<Job> = order.iter().map(|&from| self.data.jobs[from].clone()).collect();
        let focus = self
            .job_index
            .and_then(|index| order.iter().position(|&from| from == index));
        self.replace_jobs(jobs, focus);
    }

    unsafe fn apply_monitor_order(&mut self, order: &[usize]) {
        if order.iter().enumerate().all(|(index, &from)| index == from) {
            return;
        }
        let monitors = order
            .iter()
            .map(|&from| self.data.monitors[from].clone())
            .collect();
        let focus = self
            .monitor_index
            .and_then(|index| order.iter().position(|&from| from == index));
        self.replace_monitors(monitors, focus);
    }
}

unsafe extern "system" fn job_list_message(
    list: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if matches!(
        message,
        WM_LBUTTONUP | WM_MOUSEMOVE | WM_CANCELMODE | WM_CAPTURECHANGED
    ) && SendMessageW(GetParent(list), JOB_LIST_INPUT, message as usize, l) != 0
    {
        return 0;
    }
    DefSubclassProc(list, message, w, l)
}

unsafe fn set_mark(list: HWND, index: usize, marked: bool) {
    let item = LVITEMW {
        stateMask: LVIS_SELECTED,
        state: if marked { LVIS_SELECTED } else { 0 },
        ..zeroed()
    };
    SendMessageW(
        list,
        LVM_SETITEMSTATE,
        index,
        (&item as *const LVITEMW) as isize,
    );
}

pub(super) unsafe fn job_at(list: HWND, point: POINT) -> Option<usize> {
    let mut hit = LVHITTESTINFO {
        pt: point,
        ..zeroed()
    };
    let index = SendMessageW(
        list,
        LVM_SUBITEMHITTEST,
        0,
        (&mut hit as *mut LVHITTESTINFO) as isize,
    );
    (index >= 0).then_some(index as usize)
}

unsafe fn job_row_rect(list: HWND, index: usize, part: u32) -> RECT {
    let mut rect = RECT {
        left: part as i32,
        ..zeroed()
    };
    if SendMessageW(
        list,
        LVM_GETITEMRECT,
        index,
        (&mut rect as *mut RECT) as isize,
    ) == 0
    {
        return zeroed();
    }
    rect
}

unsafe fn job_viewport(list: HWND) -> RECT {
    let mut view: RECT = zeroed();
    let mut header: RECT = zeroed();
    GetClientRect(list, &mut view);
    GetWindowRect(win::list_header(list), &mut header);
    let mut top = POINT {
        x: header.left,
        y: header.bottom,
    };
    ScreenToClient(list, &mut top);
    view.top = top.y;
    view
}
