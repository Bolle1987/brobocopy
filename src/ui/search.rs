// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use std::sync::atomic::{AtomicIsize, AtomicU32};
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_UP};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub(super) const EDITOR_ESCAPE: u32 = WM_APP + 31;
pub(super) const SEARCH_STEP: u32 = WM_APP + 32;
pub(super) const SEARCH_PICK: u32 = WM_APP + 33;
pub(super) const VIEWPORT_PAINT: u32 = WM_APP + 34;

static ICON_FONT: AtomicIsize = AtomicIsize::new(0);
static ICON_COLOR: AtomicU32 = AtomicU32::new(0);
const ICON_SPACE: i32 = 26;

pub(super) struct Target {
    pub(super) title: String,
    pub(super) field: String,
    pub(super) flags: String,
    pub(super) section: usize,
    pub(super) focus: usize,
    pub(super) row: Vec<usize>,
}

pub(super) struct Hit {
    target: Target,
    found: Option<(usize, usize)>,
    lines: Vec<(usize, usize)>,
}

fn split_flag(text: &str) -> (String, String) {
    match text.trim().rsplit_once(' ') {
        Some((title, flag)) if flag.starts_with('/') => (title.trim().to_owned(), flag.to_owned()),
        _ => (text.trim().to_owned(), String::new()),
    }
}

fn find(text: &str, query: &str) -> Option<(usize, usize)> {
    let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
    let text: Vec<char> = text.chars().map(fold).collect();
    let query: Vec<char> = query.chars().map(fold).collect();
    if query.is_empty() || query.len() > text.len() {
        return None;
    }
    (0..=text.len() - query.len())
        .find(|&start| text[start..start + query.len()] == query[..])
        .map(|start| (start, query.len()))
}

fn flag_matches(flags: &str, query: &str) -> bool {
    let query = query.to_lowercase();
    !query.is_empty()
        && flags
            .split(" · ")
            .filter_map(|flag| flag.strip_prefix('/'))
            .any(|flag| flag.to_lowercase().starts_with(&query))
}

fn note(field: &str, flags: &str, section: &str) -> String {
    [field, flags, section]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn match_query(title: &str, flags: &str, query: &str) -> Option<Option<(usize, usize)>> {
    let query = query.trim();
    if let Some(switch) = query.strip_prefix('/') {
        return flag_matches(flags, switch).then_some(None);
    }
    match find(title, query) {
        Some(found) => Some(Some(found)),
        None => flag_matches(flags, query).then_some(None),
    }
}

impl Hit {
    fn found_units(&self) -> Option<(usize, usize)> {
        let (start, length) = self.found?;
        let title = &self.target.title;
        let begin: usize = title.chars().take(start).map(char::len_utf16).sum();
        let end = begin + title.chars().skip(start).take(length).map(char::len_utf16).sum::<usize>();
        Some((begin, end))
    }
}

impl App {
    pub(super) unsafe fn create_search(&mut self, window: HWND) {
        self.controls[SEARCH] = win::control(
            window,
            (CONTROL_ID + SEARCH) as i32,
            "Edit",
            "",
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            true,
        );
        SendMessageW(
            self.controls[SEARCH],
            EM_SETCUEBANNER,
            1,
            wide(self.tr("Suchen", "Search")).as_ptr() as isize,
        );
        SetWindowSubclass(self.controls[SEARCH], Some(search_proc), 6, 0);
        self.controls[HITS] = win::control(
            window,
            (CONTROL_ID + HITS) as i32,
            "ListBox",
            "",
            WS_VSCROLL | (LBS_OWNERDRAWVARIABLE | LBS_NOINTEGRALHEIGHT) as u32,
            false,
        );
        SetWindowSubclass(self.controls[HITS], Some(hits_proc), 7, 0);
    }

    pub(super) unsafe fn style_search(&self) {
        ICON_FONT.store(self.dialog_fonts.icon_font as isize, Ordering::Relaxed);
        ICON_COLOR.store(self.theme.muted, Ordering::Relaxed);
        let margin = (ICON_SPACE * self.dialog_fonts.dpi / 96) as usize;
        SendMessageW(self.controls[SEARCH], EM_SETMARGINS, EC_LEFTMARGIN as usize, margin as isize);
        let explorer = wide(if self.theme.dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        SetWindowTheme(self.controls[HITS], explorer.as_ptr(), null());
        InvalidateRect(self.controls[SEARCH], null(), 1);
        InvalidateRect(self.controls[HITS], null(), 1);
    }

    pub(super) unsafe fn searching(&self) -> bool {
        !win::text(self.controls[SEARCH]).trim().is_empty()
    }

    pub(super) unsafe fn focus_search(&self) {
        SetFocus(self.controls[SEARCH]);
        SendMessageW(self.controls[SEARCH], EM_SETSEL, 0, -1);
    }

    pub(super) unsafe fn reset_search(&mut self) {
        win::set_text(self.controls[SEARCH], "");
        self.search_hits.clear();
        self.search_mark.clear();
        SendMessageW(self.controls[HITS], LB_RESETCONTENT, 0, 0);
    }

    pub(super) unsafe fn clear_search(&mut self) -> bool {
        if win::text(self.controls[SEARCH]).is_empty() {
            return false;
        }
        win::set_text(self.controls[SEARCH], "");
        self.search_changed();
        true
    }

    pub(super) unsafe fn labeled(&self, section: usize, label: usize, focus: usize, extra: &[usize], flags: &str) -> Target {
        let (title, own) = split_flag(&win::text(self.controls[label]));
        let mut row = vec![label, focus];
        row.extend_from_slice(extra);
        Target {
            title,
            field: String::new(),
            flags: if own.is_empty() { flags.to_owned() } else { own },
            section,
            focus,
            row,
        }
    }

    pub(super) unsafe fn choices(&self, section: usize, label: usize, combo: usize, flags: &[Option<&str>]) -> Vec<Target> {
        let field = split_flag(&win::text(self.controls[label])).0;
        let control = self.controls[combo];
        let count = SendMessageW(control, CB_GETCOUNT, 0, 0).max(0) as usize;
        (0..count)
            .map(|index| {
                let length = SendMessageW(control, CB_GETLBTEXTLEN, index, 0).max(0) as usize;
                let mut units = vec![0u16; length + 1];
                SendMessageW(control, CB_GETLBTEXT, index, units.as_mut_ptr() as isize);
                let (title, own) = split_flag(&String::from_utf16_lossy(&units[..length]));
                let given = flags.get(index).copied().flatten().unwrap_or_default();
                Target {
                    title,
                    field: field.clone(),
                    flags: if own.is_empty() { given.to_owned() } else { own },
                    section,
                    focus: combo,
                    row: vec![label, combo],
                }
            })
            .collect()
    }

    pub(super) unsafe fn checked_row(&self, section: usize, check: usize, text: usize) -> Target {
        let (title, flags) = split_flag(&win::text(self.controls[text]));
        Target {
            title,
            field: String::new(),
            flags,
            section,
            focus: check,
            row: vec![check, text],
        }
    }

    unsafe fn targets(&self) -> Vec<Target> {
        let mut targets = vec![
            self.labeled(0, NAME_LABEL, NAME_EDIT, &[], ""),
            self.labeled(0, FROM_LABEL, FROM_EDIT, &[FROM_PICK], ""),
            self.labeled(0, TO_LABEL, TO_EDIT, &[TO_PICK], ""),
            self.checked_row(0, CREATE, CREATE_TEXT),
        ];
        if matches!(self.editing, Some(Edit::Monitor(_))) {
            targets.push(self.labeled(0, MODE_LABEL, MON_MINUTES, &[], "/MOT"));
            targets.push(self.labeled(0, MON_CHANGES_LABEL, MON_CHANGES, &[], "/MON"));
        } else {
            targets.push(self.labeled(0, MODE_LABEL, MODES[self.mode_choice], &MODES, "/MIR · /PURGE · /MOV"));
            let field = win::text(self.controls[MODE_LABEL]);
            for (mode, flags) in MODES.into_iter().zip(["", "/MIR · /PURGE", "/MOV · /MOVE"]) {
                let mut row = vec![MODE_LABEL];
                row.extend(MODES);
                targets.push(Target {
                    title: win::text(self.controls[mode]),
                    field: field.clone(),
                    flags: flags.to_owned(),
                    section: 0,
                    focus: mode,
                    row,
                });
            }
        }
        targets.push(self.checked_row(0, MOVE_TREE, MOVE_TREE_TEXT));
        targets.push(self.labeled(0, FOLDERS_LABEL, FOLDERS_EDIT, &[], "/S · /E"));
        targets.extend(self.choices(0, FOLDERS_LABEL, FOLDERS_EDIT, &[]));
        targets.push(self.labeled(0, NOTE_LABEL, NOTE_EDIT, &[], ""));
        for kind in [FileList::Patterns, FileList::Folders, FileList::ExcludedFiles] {
            let [label, summary, edit] = kind.ids();
            targets.push(self.labeled(1, label, edit, &[summary], ""));
        }
        targets.extend(self.advanced_targets());
        targets.extend([
            self.labeled(3, RETRIES_LABEL, RETRIES_EDIT, &[], "/R"),
            self.labeled(3, DELAY_LABEL, DELAY_EDIT, &[], "/W"),
        ]);
        targets.extend(self.switch_targets());
        targets.retain(|target| {
            target.section == 5
                || GetWindowLongW(self.controls[target.focus], GWL_STYLE) as u32 & WS_VISIBLE != 0
        });
        targets.sort_by_key(|target| target.section);
        targets
    }

    pub(super) unsafe fn search_changed(&mut self) {
        self.search_mark.clear();
        let query = win::text(self.controls[SEARCH]);
        self.search_hits = if query.trim().is_empty() {
            Vec::new()
        } else {
            self.targets()
                .into_iter()
                .filter_map(|target| {
                    match_query(&target.title, &target.flags, &query).map(|found| Hit {
                        target,
                        found,
                        lines: Vec::new(),
                    })
                })
                .collect()
        };
        self.fill_hits();
        self.layout_editor_window();
        RedrawWindow(
            self.controls[EDITOR_VIEWPORT],
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }

    pub(super) unsafe fn fill_hits(&mut self) {
        let list = self.controls[HITS];
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        if !self.searching() {
            return;
        }
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let dc = GetDC(list);
        let old = SelectObject(dc, self.dialog_fonts.normal_font);
        let mut metrics: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut metrics);
        let line = metrics.tmHeight;
        let width = px(NAV_WIDTH - 16 - 12 - 8) - GetSystemMetricsForDpi(SM_CXVSCROLL, self.dialog_fonts.dpi as u32);
        for hit in &mut self.search_hits {
            hit.lines = wrap(dc, &wide(&hit.target.title), width);
        }
        SelectObject(dc, self.dialog_fonts.job_font);
        GetTextMetricsW(dc, &mut metrics);
        let small = metrics.tmHeight;
        SelectObject(dc, old);
        ReleaseDC(list, dc);
        if self.search_hits.is_empty() {
            SendMessageW(list, LB_ADDSTRING, 0, 0);
            SendMessageW(list, LB_SETITEMHEIGHT, 0, (line + px(12)) as isize);
            SendMessageW(list, LB_SETCURSEL, usize::MAX, 0);
            return;
        }
        for (index, hit) in self.search_hits.iter().enumerate() {
            SendMessageW(list, LB_ADDSTRING, 0, index as isize);
            let height = px(6) + hit.lines.len().max(1) as i32 * line + small + px(8);
            SendMessageW(list, LB_SETITEMHEIGHT, index, height.min(255) as isize);
        }
        SendMessageW(list, LB_SETCURSEL, 0, 0);
    }

    pub(super) unsafe fn step_hit(&self, down: bool) {
        if self.search_hits.is_empty() {
            return;
        }
        let list = self.controls[HITS];
        let current = SendMessageW(list, LB_GETCURSEL, 0, 0);
        let last = self.search_hits.len() as isize - 1;
        let next = if current < 0 {
            0
        } else if down {
            (current + 1).min(last)
        } else {
            (current - 1).max(0)
        };
        SendMessageW(list, LB_SETCURSEL, next as usize, 0);
    }

    pub(super) unsafe fn open_selected_hit(&mut self) {
        let selected = SendMessageW(self.controls[HITS], LB_GETCURSEL, 0, 0);
        if selected >= 0 {
            self.open_hit(selected as usize);
        }
    }

    pub(super) unsafe fn open_hit(&mut self, index: usize) {
        let Some(hit) = self.search_hits.get(index) else {
            return;
        };
        let (focus, row) = (hit.target.focus, hit.target.row.clone());
        SendMessageW(self.controls[HITS], LB_SETCURSEL, index, 0);
        if self.reveal_more(focus) {
            self.layout_editor_window();
        }
        self.search_mark = row;
        let viewport = self.controls[EDITOR_VIEWPORT];
        if let Some(area) = self.mark_bounds() {
            self.section_jump.set(None);
            self.scroll_editor(self.editor_scroll.get() + area.top * 96 / self.dialog_fonts.dpi - 48);
            self.update_active_section();
        }
        SetFocus(self.controls[focus]);
        self.editor_focus.set(GetFocus());
        RedrawWindow(
            viewport,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }

    unsafe fn mark_bounds(&self) -> Option<RECT> {
        let viewport = self.controls[EDITOR_VIEWPORT];
        let mut origin = RECT::default();
        GetWindowRect(viewport, &mut origin);
        let mut bounds: Option<RECT> = None;
        for &id in &self.search_mark {
            let control = self.controls[id];
            if GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
                continue;
            }
            let mut item = RECT::default();
            GetWindowRect(control, &mut item);
            let (top, bottom) = (item.top - origin.top, item.bottom - origin.top);
            bounds = Some(match bounds {
                Some(area) => RECT {
                    top: area.top.min(top),
                    bottom: area.bottom.max(bottom),
                    ..area
                },
                None => RECT {
                    left: 0,
                    top,
                    right: origin.right - origin.left,
                    bottom,
                },
            });
        }
        bounds
    }

    pub(super) fn is_marked(&self, id: usize) -> bool {
        self.search_mark.contains(&id)
    }

    pub(super) unsafe fn paint_search_mark(&self, dc: HDC) {
        let Some(area) = self.mark_bounds() else {
            return;
        };
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let band = RECT {
            left: px(PADDING - 8),
            top: area.top - px(4),
            right: area.right - px(PADDING + 10),
            bottom: area.bottom + px(4),
        };
        FillRect(dc, &band, self.brushes[4]);
        let accent = CreateSolidBrush(self.theme.accent);
        let bar = RECT {
            right: band.left + px(3),
            ..band
        };
        FillRect(dc, &bar, accent);
        DeleteObject(accent);
    }

    pub(super) unsafe fn draw_hit(&self, item: &DRAWITEMSTRUCT) {
        let dc = item.hDC;
        let area = item.rcItem;
        let px = |n: i32| n * self.dialog_fonts.dpi / 96;
        let theme = &self.theme;
        if item.itemID == u32::MAX {
            return;
        }
        let Some(hit) = self.search_hits.get(item.itemID as usize) else {
            FillRect(dc, &area, self.brushes[1]);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, theme.muted);
            let old = SelectObject(dc, self.dialog_fonts.normal_font);
            let mut text = wide(self.tr("Nichts gefunden", "Nothing found"));
            let mut bounds = RECT {
                left: area.left + px(12),
                ..area
            };
            DrawTextW(
                dc,
                text.as_mut_ptr(),
                (text.len() - 1) as i32,
                &mut bounds,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            return;
        };
        let selected = item.itemState & ODS_SELECTED != 0;
        FillRect(dc, &area, self.brushes[if selected { 0 } else { 1 }]);
        if selected {
            let accent = CreateSolidBrush(theme.accent);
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
        let old = SelectObject(dc, self.dialog_fonts.normal_font);
        let mut metrics: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut metrics);
        let line = metrics.tmHeight;
        let title = wide(&hit.target.title);
        let found = hit.found_units();
        let highlight = CreateSolidBrush(theme.highlight);
        let left = area.left + px(12);
        let mut top = area.top + px(6);
        for &(start, end) in &hit.lines {
            let mut x = left;
            let pieces = match found {
                Some((begin, finish)) if begin < end && finish > start => {
                    let (begin, finish) = (begin.max(start), finish.min(end));
                    [(start, begin, false), (begin, finish, true), (finish, end, false)]
                }
                _ => [(start, end, false), (end, end, false), (end, end, false)],
            };
            for (from, to, marked) in pieces {
                if from >= to {
                    continue;
                }
                let mut extent = zeroed();
                GetTextExtentPoint32W(dc, title[from..].as_ptr(), (to - from) as i32, &mut extent);
                if marked {
                    let mark = RECT {
                        left: x,
                        top,
                        right: x + extent.cx,
                        bottom: top + line,
                    };
                    FillRect(dc, &mark, highlight);
                }
                SetTextColor(dc, if selected || marked { theme.ink } else { theme.muted });
                TextOutW(dc, x, top, title[from..].as_ptr(), (to - from) as i32);
                x += extent.cx;
            }
            top += line;
        }
        DeleteObject(highlight);
        let (_, de, en) = EDITOR_SECTIONS[hit.target.section];
        let section = self.tr(de, en);
        let note = note(&hit.target.field, &hit.target.flags, section);
        SelectObject(dc, self.dialog_fonts.job_font);
        SetTextColor(dc, theme.muted);
        let mut text = wide(&note);
        let mut bounds = RECT {
            left,
            top,
            right: area.right - px(6),
            bottom: area.bottom - px(4),
        };
        DrawTextW(
            dc,
            text.as_mut_ptr(),
            (text.len() - 1) as i32,
            &mut bounds,
            DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
}

unsafe fn wrap(dc: HDC, text: &[u16], width: i32) -> Vec<(usize, usize)> {
    let length = text.len().saturating_sub(1);
    let measure = |from: usize, to: usize| {
        let mut extent = zeroed();
        GetTextExtentPoint32W(dc, text[from..].as_ptr(), (to - from) as i32, &mut extent);
        extent.cx
    };
    let space = b' ' as u16;
    let hyphen = b'-' as u16;
    let mut lines = Vec::new();
    let mut start = 0;
    while start < length {
        let mut end = length;
        if measure(start, length) > width {
            let breaks = (start + 1..length).filter_map(|i| match text[i] {
                c if c == space => Some(i),
                c if c == hyphen => Some(i + 1),
                _ => None,
            });
            let mut fitting = None;
            let mut first = None;
            for at in breaks {
                first.get_or_insert(at);
                if measure(start, at) <= width {
                    fitting = Some(at);
                } else {
                    break;
                }
            }
            end = fitting.or(first).unwrap_or(length);
        }
        lines.push((start, end));
        start = end;
        while start < length && text[start] == space {
            start += 1;
        }
    }
    lines
}

unsafe extern "system" fn search_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match message {
        WM_KEYDOWN if w as u16 == VK_DOWN || w as u16 == VK_UP => {
            SendMessageW(GetParent(hwnd), SEARCH_STEP, usize::from(w as u16 == VK_DOWN), 0);
            0
        }
        WM_PAINT => {
            let result = DefSubclassProc(hwnd, message, w, l);
            let font = ICON_FONT.load(Ordering::Relaxed);
            if font != 0 {
                let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                let dc = GetDC(hwnd);
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client);
                let old = SelectObject(dc, font as HFONT);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, ICON_COLOR.load(Ordering::Relaxed));
                let mut glyph = wide("\u{e721}");
                let mut bounds = RECT {
                    left: 0,
                    right: ICON_SPACE * dpi / 96,
                    ..client
                };
                DrawTextW(
                    dc,
                    glyph.as_mut_ptr(),
                    1,
                    &mut bounds,
                    DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
                );
                SelectObject(dc, old);
                ReleaseDC(hwnd, dc);
            }
            result
        }
        _ => DefSubclassProc(hwnd, message, w, l),
    }
}

unsafe extern "system" fn hits_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_LBUTTONUP {
        let found = SendMessageW(hwnd, LB_ITEMFROMPOINT, 0, l);
        if found >> 16 == 0 {
            SendMessageW(GetParent(hwnd), SEARCH_PICK, (found & 0xffff) as usize, 0);
        }
    }
    DefSubclassProc(hwnd, message, w, l)
}
