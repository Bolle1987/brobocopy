// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use brobocopy::store::HISTORY_ROWS;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Normal,
    Muted,
    Accent,
    Ok,
    Warning,
    Error,
}

const FILTER_SELECTED: usize = 1;
const FILTER_ALL: usize = 2;

fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year
}

fn parse_time(time: &str) -> Option<[i64; 5]> {
    let (date, clock) = time.split_once(' ')?;
    let mut date = date.split('-').map(|part| part.parse().ok());
    let mut clock = clock.split(':').map(|part| part.parse().ok());
    Some([
        date.next()??,
        date.next()??,
        date.next()??,
        clock.next()??,
        clock.next()??,
    ])
}

fn duration(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

impl App {
    pub(super) fn tone_color(&self, tone: Tone) -> u32 {
        match tone {
            Tone::Normal => self.theme.ink,
            Tone::Muted => self.theme.muted,
            Tone::Accent => self.theme.accent,
            Tone::Ok => self.theme.ok,
            Tone::Warning => self.theme.warning_text,
            Tone::Error => self.theme.error,
        }
    }

    pub(super) unsafe fn show_tab(&mut self, id: usize) {
        self.dock_tab = id;
        self.history_list();
        self.render();
    }

    pub(super) unsafe fn invalidate_dock(&self) {
        let area = self.dock_area.get();
        let px = |n| n * self.main_fonts.dpi / 96;
        let rect = RECT {
            left: px(area.left),
            top: px(area.top),
            right: px(area.right),
            bottom: px(area.bottom),
        };
        InvalidateRect(self.hwnd, &rect, 0);
    }

    pub(super) fn when_text(&self, time: &str, with_clock: bool) -> String {
        let Some([year, month, day, hour, minute]) = parse_time(time) else {
            return time.to_owned();
        };
        let mut now = unsafe { zeroed() };
        unsafe { GetLocalTime(&mut now) };
        let today = day_number(now.wYear.into(), now.wMonth.into(), now.wDay.into());
        let days = today - day_number(year, month, day);
        let clock = format!("{hour:02}:{minute:02}");
        let date = match days {
            0 => return format!("{} {clock}", self.tr("heute", "today")),
            1 => self.tr("gestern", "yesterday").to_owned(),
            _ => {
                let short = match self.lang {
                    Lang::De => format!("{day:02}.{month:02}."),
                    Lang::En => {
                        let name = [
                            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
                            "Nov", "Dec",
                        ]
                        .get((month - 1).clamp(0, 11) as usize)
                        .copied()
                        .unwrap_or_default();
                        format!("{name} {day}")
                    }
                };
                if year == i64::from(now.wYear) {
                    short
                } else if self.lang == Lang::De {
                    format!("{short}{year}")
                } else {
                    format!("{short}, {year}")
                }
            }
        };
        if with_clock {
            format!("{date} {clock}")
        } else {
            date
        }
    }

    pub(super) fn result_text(&self, report: &Report) -> String {
        let counts: Vec<(u64, &str)> = [
            (report.copied, self.tr("kopiert", "copied")),
            (report.replaced.unwrap_or(0), self.tr("ersetzt", "replaced")),
            (report.deleted, self.tr("gelöscht", "deleted")),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .collect();
        let joined = |would: bool| {
            counts
                .iter()
                .enumerate()
                .map(|(index, (count, word))| {
                    if would && index == 0 {
                        format!(
                            "{count} {} {word}",
                            self.tr(if *count == 1 { "würde" } else { "würden" }, "would be")
                        )
                    } else {
                        format!("{count} {word}")
                    }
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let detail = report.detail.lines().next().unwrap_or_default().trim();
        let with_detail = |label: &str| {
            if detail.is_empty() {
                label.to_owned()
            } else {
                format!("{label} · {detail}")
            }
        };
        if report.dry_run {
            return match report.outcome {
                Outcome::Completed if counts.is_empty() => self
                    .tr("Probelauf: Keine Änderungen", "Dry run: No changes")
                    .to_owned(),
                Outcome::Completed => {
                    format!("{}: {}", self.tr("Probelauf", "Dry run"), joined(true))
                }
                _ => with_detail(self.tr("Probelauf übersprungen", "Dry run skipped")),
            };
        }
        match report.outcome {
            Outcome::Completed if report.counts_unknown => {
                with_detail(self.tr("Anzahl unbekannt", "Counts unavailable"))
            }
            Outcome::Completed if report.code.is_some_and(|code| code & 4 != 0) => {
                with_detail(report.outcome.label(self.lang))
            }
            Outcome::Completed if !counts.is_empty() => joined(false),
            Outcome::Completed => match report.code {
                Some(code) if code & 3 != 0 => report.outcome.label(self.lang).to_owned(),
                Some(_) => with_detail(report.outcome.label(self.lang)),
                None if !detail.is_empty() => detail.to_owned(),
                None => report.outcome.label(self.lang).to_owned(),
            },
            Outcome::Failed if report.failed > 0 => with_detail(&format!(
                "{} {}",
                report.failed,
                self.tr(
                    "Fehler",
                    if report.failed == 1 { "error" } else { "errors" }
                )
            )),
            Outcome::Aborted => report.outcome.label(self.lang).to_owned(),
            _ => with_detail(report.outcome.label(self.lang)),
        }
    }

    fn last_run_cell(&self, job: &Job) -> (String, Tone) {
        if self.running_batch() {
            if let Some(position) = self.activity.queue.iter().position(|id| *id == job.id) {
                if position == self.activity.current && self.activity.completed <= position {
                    return (
                        format!(
                            "{} · {}",
                            self.tr("läuft", "running"),
                            run_options::clock(self.activity.job_seconds())
                        ),
                        Tone::Accent,
                    );
                }
                if position > self.activity.current {
                    return (
                        format!("{} ({})", self.tr("wartet", "waiting"), position + 1),
                        Tone::Muted,
                    );
                }
            } else if !job.checked {
                return (
                    self.tr("nicht angehakt", "not checked").to_owned(),
                    Tone::Muted,
                );
            }
        }
        let Some(report) = self
            .data
            .history
            .iter()
            .rev()
            .find(|report| report.job_id == job.id && !report.dry_run)
        else {
            return (self.tr("noch nie", "never").to_owned(), Tone::Muted);
        };
        let (symbol, tone) = match report.outcome {
            Outcome::Completed => ("✓", Tone::Normal),
            Outcome::Failed => ("✕", Tone::Error),
            Outcome::Skipped | Outcome::Aborted => ("–", Tone::Muted),
        };
        let result = self.result_text(report);
        let short = result.split(" · ").next().unwrap_or_default();
        (
            format!("{symbol} {} · {short}", self.when_text(&report.time, false)),
            tone,
        )
    }

    pub(super) unsafe fn sync_last_run_cells(&self) {
        let cells: Vec<(String, Tone)> = self
            .data
            .jobs
            .iter()
            .map(|job| self.last_run_cell(job))
            .chain(
                self.data
                    .monitors
                    .iter()
                    .map(|watch| (self.trigger_text(watch), Tone::Muted)),
            )
            .collect();
        let mut previous = self.last_run_cells.borrow_mut();
        for (index, cell) in cells.iter().enumerate() {
            if previous.get(index) != Some(cell) {
                win::set_cell(self.controls[JOB_LIST], index, 4, &cell.0);
            }
        }
        *previous = cells;
    }

    pub(super) unsafe fn run_line(&mut self, text: &str) {
        let mut now = zeroed();
        GetLocalTime(&mut now);
        self.run_lines.push(format!(
            "{:02}:{:02}:{:02}  {text}",
            now.wHour, now.wMinute, now.wSecond
        ));
        let excess = self.run_lines.len().saturating_sub(300);
        self.run_lines.drain(..excess);
    }

    pub(super) fn run_summary(&self) -> String {
        let [copied, failed] = self.run_totals;
        let counts = if self.run_counts_unknown {
            self.tr("Anzahl unbekannt", "Counts unavailable").to_owned()
        } else {
            format!(
                "{} {copied} · {} {failed}",
                self.tr("Kopiert", "Copied"),
                self.tr("Fehler", "Errors"),
            )
        };
        if self.running_batch() {
            format!(
                "{} · {counts} · {} {}",
                self.activity.name,
                self.tr("Stapel", "Batch"),
                run_options::clock(self.activity.batch_seconds())
            )
        } else if let Some((seconds, canceled)) = self.run_finished {
            format!(
                "{} · {counts} · {} {}",
                if canceled {
                    self.tr("Abgebrochen", "Canceled")
                } else {
                    self.tr("Abgeschlossen", "Completed")
                },
                self.tr("Dauer", "Duration"),
                run_options::clock(seconds)
            )
        } else if self.work.is_some() {
            self.progress.clone()
        } else {
            self.tr(
                "Noch kein Lauf in dieser Sitzung.",
                "No run in this session yet.",
            )
            .to_owned()
        }
    }

    pub(super) unsafe fn paint_details(&self, dc: HDC) {
        let area = self.dock_area.get();
        let px = |n: i32| n * self.main_fonts.dpi / 96;
        let left = px(area.left);
        let top = px(area.top);
        let right = px(area.right);
        let bottom = px(area.bottom);
        let previous = SelectObject(dc, self.main_fonts.job_font);
        let mode = SetBkMode(dc, TRANSPARENT as i32);
        let draw = |text: &str, rect: RECT, color: u32, flags: u32| {
            let mut text = wide(text);
            let mut rect = rect;
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                text.as_mut_ptr(),
                (text.len() - 1) as i32,
                &mut rect,
                DT_LEFT | DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | flags,
            );
        };
        let row_height = px(21);
        let job = match self.selected_row() {
            Some(Row::Job(index)) => self.data.jobs.get(index),
            Some(Row::Monitor(index)) => self.data.monitors.get(index).map(|watch| &watch.job),
            None => None,
        };
        let Some(job) = job else {
            if !self.data.jobs.is_empty() || !self.data.monitors.is_empty() {
                draw(
                    self.tr("Bitte einen Auftrag aus der Liste wählen.", "Select a job from the list."),
                    RECT {
                        left,
                        top,
                        right,
                        bottom: top + row_height,
                    },
                    self.theme.muted,
                    DT_END_ELLIPSIS,
                );
            }
            SetBkMode(dc, mode);
            SelectObject(dc, previous);
            return;
        };
        let (follow, follow_tone) = match job.mode {
            Mode::Copy => (
                self.tr(
                    "zusätzliche Dateien im Ziel bleiben",
                    "extra files at the destination stay",
                ),
                Tone::Normal,
            ),
            Mode::Mirror | Mode::Purge => (
                self.tr(
                    "löscht zusätzliche Dateien im Ziel",
                    "deletes extra files at the destination",
                ),
                Tone::Warning,
            ),
            Mode::MoveFiles | Mode::MoveTree => (
                self.tr(
                    "entfernt kopierte Dateien aus der Quelle",
                    "removes copied files from the source",
                ),
                Tone::Warning,
            ),
        };
        let patterns = job.patterns.join(", ");
        let mut rows = vec![
            (self.tr("Quelle", "Source"), job.source.clone(), Tone::Normal, DT_PATH_ELLIPSIS),
            (self.tr("Ziel", "Destination"), job.target.clone(), Tone::Normal, DT_PATH_ELLIPSIS),
            (
                self.tr("Modus", "Mode"),
                format!("{} · {follow}", job.mode.label(self.lang)),
                follow_tone,
                DT_END_ELLIPSIS,
            ),
            (
                self.tr("Unterordner", "Subfolders"),
                job.folders.label(self.lang).to_owned(),
                Tone::Normal,
                DT_END_ELLIPSIS,
            ),
            (
                self.tr("Dateien", "Files"),
                if patterns.is_empty() {
                    self.tr("Alle Dateien", "All files").to_owned()
                } else {
                    patterns
                },
                Tone::Normal,
                DT_END_ELLIPSIS,
            ),
            if job.note.is_empty() {
                (self.tr("Bemerkung", "Note"), "–".to_owned(), Tone::Muted, DT_END_ELLIPSIS)
            } else {
                (self.tr("Bemerkung", "Note"), job.note.clone(), Tone::Normal, DT_END_ELLIPSIS)
            },
        ];
        if let Some(watch) = self.selected_monitor() {
            rows.push((
                self.tr("Auslöser", "Trigger"),
                self.trigger_text(watch),
                Tone::Normal,
                DT_END_ELLIPSIS,
            ));
        }
        let split = left + (right - left) * 52 / 100;
        let label_width = px(if self.lang == Lang::De { 96 } else { 88 });
        for (index, (label, value, tone, flags)) in rows.iter().enumerate() {
            let y = top + index as i32 * row_height;
            if y + row_height > bottom + px(4) {
                break;
            }
            let line = RECT {
                left,
                top: y,
                right: left + label_width,
                bottom: y + row_height,
            };
            draw(label, line, self.theme.muted, DT_END_ELLIPSIS);
            draw(
                value,
                RECT {
                    left: left + label_width + px(10),
                    right: split,
                    ..line
                },
                self.tone_color(*tone),
                *flags,
            );
        }
        let column = split + px(28);
        draw(
            self.tr("Abweichend vom Standard", "Changed from the defaults"),
            RECT {
                left: column,
                top,
                right,
                bottom: top + row_height,
            },
            self.theme.muted,
            DT_END_ELLIPSIS,
        );
        let switches = engine::custom_switches(job);
        if switches.is_empty() {
            draw(
                self.tr("Keine", "None"),
                RECT {
                    left: column,
                    top: top + row_height + px(4),
                    right,
                    bottom: top + 2 * row_height + px(4),
                },
                self.theme.ink,
                DT_END_ELLIPSIS,
            );
        }
        let chip_height = px(20);
        let mut x = column;
        let mut y = top + row_height + px(4);
        let pen = CreatePen(PS_SOLID, 1, self.theme.line);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, self.brushes[0]);
        for switch in &switches {
            let text = wide(switch);
            let mut extent = zeroed();
            GetTextExtentPoint32W(dc, text.as_ptr(), (text.len() - 1) as i32, &mut extent);
            let width = (extent.cx + px(16)).min(right - column);
            if x > column && x + width > right {
                x = column;
                y += chip_height + px(5);
            }
            if y + chip_height > bottom + px(4) {
                break;
            }
            RoundRect(dc, x, y, x + width, y + chip_height, px(10), px(10));
            draw(
                switch,
                RECT {
                    left: x + px(8),
                    top: y,
                    right: x + width - px(8),
                    bottom: y + chip_height,
                },
                self.theme.ink,
                DT_END_ELLIPSIS,
            );
            x += width + px(5);
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
        SetBkMode(dc, mode);
        SelectObject(dc, previous);
    }

    fn history_job(&self) -> Option<&Job> {
        self.job_index
            .filter(|_| !self.history_all)
            .and_then(|index| self.data.jobs.get(index))
    }

    pub(super) fn history_filter_label(&self) -> String {
        match self.history_job() {
            Some(job) => format!("{} \"{}\"", self.tr("Nur", "Only"), job.name),
            None => self.tr("Alle Aufträge", "All jobs").to_owned(),
        }
    }

    pub(super) unsafe fn history_filter_menu(&mut self) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let selected = self.job_index.and_then(|index| self.data.jobs.get(index));
        let only = selected.map_or_else(
            || self.tr("Nur markierter Auftrag", "Only the selected job").to_owned(),
            |job| format!("{} \"{}\"", self.tr("Nur", "Only"), job.name.replace('&', "&&")),
        );
        AppendMenuW(
            menu,
            MF_STRING | if selected.is_some() { 0 } else { MF_GRAYED },
            FILTER_SELECTED,
            wide(&only).as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            FILTER_ALL,
            wide(self.tr("Alle Aufträge", "All jobs")).as_ptr(),
        );
        CheckMenuRadioItem(
            menu,
            FILTER_SELECTED as u32,
            FILTER_ALL as u32,
            if self.history_job().is_some() {
                FILTER_SELECTED
            } else {
                FILTER_ALL
            } as u32,
            MF_BYCOMMAND,
        );
        let mut anchor: RECT = zeroed();
        GetWindowRect(self.controls[HISTORY_FILTER], &mut anchor);
        self.open_popup(
            PopupKind::HistoryFilter,
            menu,
            TPM_RIGHTALIGN | TPM_TOPALIGN,
            anchor.right,
            anchor.bottom,
        );
    }

    pub(super) unsafe fn history_filter_picked(&mut self, picked: usize) {
        if matches!(picked, FILTER_SELECTED | FILTER_ALL) {
            self.history_all = picked == FILTER_ALL;
            self.history_list();
            self.render();
        }
    }

    pub(super) unsafe fn history_list(&self) {
        if self.dock_tab != TAB_HISTORY {
            return;
        }
        let filter = self.history_job().map(|job| job.id.as_str());
        let rows: Vec<usize> = (0..self.data.history.len())
            .rev()
            .filter(|&index| filter.is_none_or(|id| self.data.history[index].job_id == id))
            .take(HISTORY_ROWS)
            .collect();
        if *self.history_rows.borrow() == rows && rows.is_empty() {
            return;
        }
        let list = self.controls[HISTORY_LIST];
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
        for (row, &index) in rows.iter().enumerate() {
            let report = &self.data.history[index];
            let symbol = if report.dry_run {
                "◌"
            } else {
                match report.outcome {
                    Outcome::Completed => "✓",
                    Outcome::Failed => "✕",
                    Outcome::Skipped | Outcome::Aborted => "–",
                }
            };
            win::add_row(
                list,
                row,
                &[
                    symbol,
                    &self.when_text(&report.time, true),
                    &report.name,
                    &self.result_text(report),
                    &if report.outcome == Outcome::Skipped {
                        "–".to_owned()
                    } else {
                        duration(report.seconds)
                    },
                    if report.log.is_some() {
                        self.tr("Protokoll", "Log")
                    } else {
                        ""
                    },
                ],
            );
        }
        *self.history_rows.borrow_mut() = rows;
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
    }

    fn history_report(&self, row: usize) -> Option<&Report> {
        self.data
            .history
            .get(*self.history_rows.borrow().get(row)?)
    }

    pub(super) unsafe fn history_tooltip(&self, row: usize) -> Option<String> {
        let report = self.history_report(row)?;
        let mut text = report.name.clone();
        if report.dry_run {
            text.push_str(self.tr(" · Probelauf", " · Dry run"));
        }
        if let Some(code) = report.code {
            text.push_str(&format!("\r\n{} {code}", self.tr("Robocopy-Code", "Robocopy code")));
        }
        if !report.detail.is_empty() {
            text.push_str("\r\n");
            text.push_str(&report.detail);
        }
        text.push_str(&format!(
            "\r\n{}: {}\r\n{}: {}",
            self.tr("Quelle", "Source"),
            report.source,
            self.tr("Ziel", "Destination"),
            report.target
        ));
        Some(text)
    }

    unsafe fn open_history_log(&self, row: usize) {
        let Some(name) = self
            .history_report(row)
            .and_then(|report| report.log.as_deref())
        else {
            return;
        };
        if self
            .store
            .log_path(name)
            .is_some_and(|path| path.is_file() && win::open_path(self.hwnd, &path))
        {
            return;
        }
        self.notice(
            self.tr(
                "Protokoll konnte nicht geöffnet werden",
                "Could not open log",
            ),
            self.tr(
                "Bitte prüfen, ob die Protokolldatei noch vorhanden ist und sich öffnen lässt.",
                "Check that the log file still exists and can be opened.",
            ),
        );
    }

    pub(super) unsafe fn history_notify(&mut self, code: u32, pointer: LPARAM) {
        if code == NM_CLICK {
            let item = &*(pointer as *const NMITEMACTIVATE);
            if item.iSubItem == 5 && item.iItem >= 0 {
                self.hide_job_tooltip();
                self.open_history_log(item.iItem as usize);
            }
        } else if code == NM_DBLCLK {
            let item = &*(pointer as *const NMITEMACTIVATE);
            if item.iItem >= 0 {
                let name = self
                    .history_report(item.iItem as usize)
                    .map(|report| report.name.clone());
                if let (Some(name), Some(text)) =
                    (name, self.history_tooltip(item.iItem as usize))
                {
                    self.hide_job_tooltip();
                    self.notice(&name, &text);
                }
            }
        }
    }

    pub(super) unsafe fn draw_empty_hint(&self, list: HWND, dc: HDC, text: &str) {
        let mut area = RECT::default();
        GetClientRect(list, &mut area);
        let mut header = RECT::default();
        GetWindowRect(win::list_header(list), &mut header);
        area.top += header.bottom - header.top;
        let old = SelectObject(dc, self.main_fonts.normal_font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, self.theme.muted);
        let mut units = wide(text);
        DrawTextW(
            dc,
            units.as_mut_ptr(),
            (units.len() - 1) as i32,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }

    pub(super) unsafe fn mark_inactive_selection(&self, list: HWND, target: *mut NMLVCUSTOMDRAW) {
        if !self.theme.dark
            || windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == list
            || SendMessageW(
                list,
                LVM_GETITEMSTATE,
                (*target).nmcd.dwItemSpec,
                LVIS_SELECTED as isize,
            ) == 0
        {
            return;
        }
        (*target).nmcd.uItemState &= !(CDIS_SELECTED | CDIS_FOCUS);
    }

    pub(super) unsafe fn draw_plain_list(&self, list: HWND, target: *mut NMLVCUSTOMDRAW) -> LRESULT {
        match (*target).nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as isize,
            CDDS_ITEMPREPAINT => {
                self.mark_inactive_selection(list, target);
                CDRF_NEWFONT as isize
            }
            _ => CDRF_DODEFAULT as isize,
        }
    }

    pub(super) unsafe fn draw_history(&self, target: *mut NMLVCUSTOMDRAW) -> LRESULT {
        let draw = &*target;
        let paint = &draw.nmcd;
        match paint.dwDrawStage {
            CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize,
            CDDS_POSTPAINT => {
                if self.history_rows.borrow().is_empty() {
                    self.draw_empty_hint(
                        self.controls[HISTORY_LIST],
                        paint.hdc,
                        self.tr("Noch keine Läufe.", "No runs yet."),
                    );
                }
                CDRF_DODEFAULT as isize
            }
            CDDS_ITEMPREPAINT => {
                self.mark_inactive_selection(self.controls[HISTORY_LIST], target);
                (CDRF_NOTIFYSUBITEMDRAW | CDRF_NEWFONT) as isize
            }
            stage if stage == CDDS_ITEMPREPAINT | CDDS_SUBITEM => {
                self.mark_inactive_selection(self.controls[HISTORY_LIST], target);
                let tone = self.history_report(paint.dwItemSpec).map_or(Tone::Normal, |report| {
                    if report.dry_run {
                        return Tone::Muted;
                    }
                    match (draw.iSubItem, report.outcome) {
                        (0, Outcome::Completed) => Tone::Ok,
                        (0 | 3, Outcome::Failed) => Tone::Error,
                        (0 | 3, Outcome::Skipped | Outcome::Aborted) => Tone::Muted,
                        (5, _) => Tone::Accent,
                        _ => Tone::Normal,
                    }
                });
                (*target).clrText = self.tone_color(tone);
                CDRF_NEWFONT as isize
            }
            _ => CDRF_DODEFAULT as isize,
        }
    }

    pub(super) unsafe fn refresh_command(&mut self) {
        self.command_copied = false;
        let (hint, command) = match self.selected_row() {
            None => (
                self.tr("Bitte einen Auftrag aus der Liste wählen.", "Select a job from the list.")
                    .to_owned(),
                String::new(),
            ),
            Some(Row::Job(index)) => {
                let job = &self.data.jobs[index];
                match export::command(job, self.lang) {
                    Ok(command) => {
                        let mut hint = format!("{} · CMD", job.name);
                        if job.mode.removes_extras() || job.changes_permissions() {
                            hint.push_str(self.tr(
                                "\r\nDirekte Ausführung kann Dateien oder Zugriffsrechte im Ziel ändern.",
                                "\r\nRunning this command directly can change destination files or access permissions.",
                            ));
                        }
                        if let Some(warning) = job.mode.move_warning(self.lang) {
                            hint.push_str("\r\n");
                            hint.push_str(warning);
                        }
                        self.append_other_run_effects(&mut hint, &[job]);
                        (hint, command)
                    }
                    Err(error) => (error, String::new()),
                }
            }
            Some(Row::Monitor(index)) => {
                let watch = &self.data.monitors[index];
                match export::monitor_command(watch, self.lang) {
                    Ok(command) => (format!("{} · CMD", watch.job.name), command),
                    Err(error) => (error, String::new()),
                }
            }
        };
        win::set_text(self.controls[COMMAND_HINT], &hint);
        win::set_text(self.controls[COMMAND_TEXT], &command);
        win::detail_colors(
            self.controls[COMMAND_TEXT],
            self.theme.surface,
            self.theme.ink,
        );
        for id in [COPY_COMMAND, SAVE_CMD, SAVE_RCJ, MON_EXPORT] {
            EnableWindow(self.controls[id], i32::from(!command.is_empty()));
        }
    }

    pub(super) unsafe fn copy_command(&mut self) {
        match win::copy_text(self.hwnd, &win::text(self.controls[COMMAND_TEXT])) {
            Ok(()) => {
                self.command_copied = true;
                self.render();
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
}
