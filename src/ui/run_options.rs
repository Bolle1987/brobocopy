// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use std::os::windows::fs::MetadataExt;
use std::time::{Duration, Instant, SystemTime};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::UI::Shell::*;

pub(super) const TRAY_MESSAGE: u32 = WM_APP + 10;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Tray {
    Absent,
    Present,
    RetryAt(Instant),
}

impl Tray {
    fn refresh(&mut self, created: bool, now: Instant, mut notify: impl FnMut(u32) -> bool) -> bool {
        match self {
            Self::Absent => return false,
            Self::Present if !created => return false,
            Self::RetryAt(due) if now < *due => return false,
            _ => {}
        }
        if notify(NIM_ADD) || notify(NIM_MODIFY) {
            *self = Self::Present;
        } else if *self == Self::Present {
            *self = Self::RetryAt(now + Duration::from_secs(1));
        } else {
            notify(NIM_DELETE);
            *self = Self::Absent;
            return true;
        }
        false
    }
}

pub(super) unsafe fn show_countdown(state: &RefCell<App>) {
    let (hwnd, lang, dark, message) = {
        let mut app = state.borrow_mut();
        if !std::mem::take(&mut app.countdown) {
            return;
        }
        let names = app
            .data
            .jobs
            .iter()
            .filter(|j| j.checked)
            .map(|j| j.name.as_str())
            .collect::<Vec<_>>()
            .join("\r\n");
        let message = format!(
            "{}\r\n\r\n{names}",
            app.tr("Start in 10 s", "Starting in 10 s")
        );
        (app.hwnd, app.lang, app.theme.dark, message)
    };
    if win::countdown(
        hwnd,
        lang.text("Automatischer Start", "Automatic start"),
        &message,
        &[
            lang.text("Jetzt starten", "Start now"),
            lang.text("Abbrechen", "Cancel"),
        ],
        dark,
        10,
    ) {
        state.borrow_mut().run_selected(None, true);
    }
}

#[derive(Default)]
pub(super) struct Activity {
    started: Option<Instant>,
    batch_started: Option<Instant>,
    pub(super) total: usize,
    pub(super) current: usize,
    pub completed: usize,
    pub all_ok: bool,
    pub(super) run: bool,
    pub(super) queue: Vec<String>,
    pub(super) name: String,
    pub(super) automatic: bool,
    pub(super) stage: String,
    pub(super) displayed: Option<u64>,
}

impl Activity {
    pub(super) fn start(&mut self, total: usize) {
        self.stage.clear();
        self.started = Some(Instant::now());
        self.batch_started.get_or_insert_with(Instant::now);
        self.displayed = None;
        if self.completed == 0 {
            self.all_ok = true;
        }
        self.total = total;
    }

    pub(super) fn job_seconds(&self) -> u64 {
        self.started.map_or(0, |started| started.elapsed().as_secs())
    }

    pub(super) fn batch_seconds(&self) -> u64 {
        self.batch_started
            .map_or(0, |started| started.elapsed().as_secs())
    }
}

pub(super) fn clock(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

impl App {
    pub(super) unsafe fn set_change_count(&self, count: usize) {
        let list = self.controls[CHANGE_LIST];
        SendMessageW(list, LVM_SETITEMCOUNT, count, 0);
        InvalidateRect(list, null(), 1);
    }

    pub(super) unsafe fn change_text(&self, item: &mut LVITEMW) {
        if item.mask & LVIF_TEXT == 0 || item.pszText.is_null() || item.cchTextMax <= 0 {
            return;
        }
        *item.pszText = 0;
        let Some(entry) = self.previews.get(self.preview_index) else {
            return;
        };
        let Some(change) = entry.plan.as_ref().ok()
            .and_then(|plan| plan.changes.get(item.iItem as usize))
        else {
            return;
        };
        let value = match item.iSubItem {
            0 => std::borrow::Cow::Borrowed(change.action.label(self.lang)),
            1 if change.path.as_os_str().is_empty() => {
                std::borrow::Cow::Borrowed(entry.job.source.as_str())
            }
            1 => change.path.to_string_lossy(),
            _ => return,
        };
        let text = wide(&value);
        let len = text.len().min(item.cchTextMax as usize) - 1;
        std::ptr::copy_nonoverlapping(text.as_ptr(), item.pszText, len);
        *item.pszText.add(len) = 0;
    }

    pub(super) unsafe fn update_elapsed(&mut self) {
        if self.work.is_none() {
            return;
        }
        let Some(started) = self.activity.started else {
            return;
        };
        let seconds = started.elapsed().as_secs();
        if self.activity.displayed == Some(seconds) {
            return;
        }
        self.activity.displayed = Some(seconds);
        if self.view == View::Jobs {
            self.set_changed(
                STATUS_RIGHT,
                &format!(
                    "{} {}",
                    self.tr("Läuft seit", "Elapsed"),
                    clock(self.activity.batch_seconds())
                ),
            );
            self.set_changed(RUN_SUMMARY, &self.run_summary());
            self.sync_last_run_cells();
            return;
        }
        let mut status = format!(
            "{}  ·  {} {}",
            self.progress,
            self.tr("Läuft seit", "Elapsed"),
            clock(seconds)
        );
        if self.activity.total > 1 {
            status.push_str(&format!(
                "  ·  {} {}",
                self.activity.completed,
                self.tr("abgeschlossen", "completed")
            ));
        }
        if !self.activity.stage.is_empty() {
            status.push_str("  ·  ");
            status.push_str(&self.activity.stage);
        }
        win::set_text(self.controls[PREVIEW_STATUS], &status);
    }

    pub(super) unsafe fn expire_logs(&mut self) {
        let days = self.data.preferences.log_days;
        if days == 0 {
            return;
        }
        let logs = self.store.dir.join("logs");
        let missing = match std::fs::symlink_metadata(&logs) {
            Ok(m) if m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => false,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
            _ => return,
        };
        let lifetime = Duration::from_secs(u64::from(days) * 86400);
        let now = SystemTime::now();
        let mut changed = false;
        for entry in &mut self.data.history {
            let Some(file) = entry
                .log
                .as_deref()
                .and_then(|name| self.store.log_path(name))
            else {
                continue;
            };
            let expired = missing || match std::fs::symlink_metadata(&file) {
                Ok(meta) => {
                    meta.is_file()
                        && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                        && meta
                            .modified()
                            .ok()
                            .and_then(|t| now.duration_since(t).ok())
                            .is_some_and(|age| age >= lifetime)
                        && std::fs::remove_file(&file).is_ok()
                }
                Err(error) => error.kind() == std::io::ErrorKind::NotFound,
            };
            if expired {
                entry.log = None;
                changed = true;
            }
        }
        if changed {
            self.data.trim_history();
            self.history_list();
            if let Err(e) = self.store.save(&self.data) {
                if self.unattended {
                    eprintln!("{e}");
                    self.history_failed = true;
                } else {
                    self.notice(self.tr("Verlauf speichern", "Save history"), &e.to_string());
                }
            }
        }
    }

    pub(super) unsafe fn startup(&mut self) {
        self.expire_logs();
        self.check_updates_if_due();
        if self.unattended || !self.data.preferences.auto_start || self.count() == 0 {
            return;
        }
        self.countdown = true;
    }

    pub(super) fn successful_run(&self, canceled: bool) -> bool {
        self.activity.run
            && !canceled
            && !self.history_failed
            && self.activity.all_ok
            && self.activity.completed == self.activity.total
    }

    pub(super) unsafe fn run_marked(&mut self) {
        match self.selected_row() {
            Some(Row::Job(_)) => self.run(Some(self.acted_jobs())),
            Some(Row::Monitor(_)) => self.start_monitor(),
            None => {}
        }
    }

    unsafe fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = LoadIconW(GetModuleHandleW(null()), win::APP_ICON);
        let tip = wide("bRoboCopy");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }

    pub(super) unsafe fn hide_to_tray(&mut self) {
        if self.tray == Tray::Absent && TASKBAR_CREATED.load(Ordering::Relaxed) != 0
            && Shell_NotifyIconW(NIM_ADD, &Self::tray_data(self.hwnd)) != 0
        {
            self.tray = Tray::Present;
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub(super) unsafe fn refresh_tray(&mut self, created: bool) {
        let hwnd = self.hwnd;
        if self.tray.refresh(created, Instant::now(), |action| {
            Shell_NotifyIconW(action, &Self::tray_data(hwnd)) != 0
        }) {
            ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        }
    }

    pub(super) unsafe fn remove_tray(&mut self) {
        if self.tray != Tray::Absent {
            Shell_NotifyIconW(NIM_DELETE, &Self::tray_data(self.hwnd));
            self.tray = Tray::Absent;
        }
    }

    pub(super) unsafe fn minimize(&mut self) {
        ShowWindow(self.hwnd, SW_MINIMIZE);
        if self.data.preferences.minimize_to_tray {
            self.hide_to_tray();
        }
    }

    pub(super) unsafe fn restore_from_tray(&mut self) {
        if self.tray != Tray::Absent || IsIconic(self.hwnd) != 0 {
            self.remove_tray();
            ShowWindow(self.hwnd, SW_RESTORE);
            self.layout();
        }
        SetForegroundWindow(self.hwnd);
    }

    pub(super) unsafe fn tray_click(&mut self, event: LPARAM) {
        if matches!(event as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
            self.restore_from_tray();
        }
    }
}
