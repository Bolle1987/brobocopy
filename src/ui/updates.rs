// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use crate::release_ui::{self, Check, CheckError, Outcome, Program, Texts};
use crate::release_note::ReleaseNote;
use std::sync::mpsc::{Receiver, channel};

const PROGRAM: Program = Program {
    name: "bRoboCopy",
    repository: "brobocopy",
    version: env!("CARGO_PKG_VERSION"),
};

#[derive(Default)]
pub(super) struct Updates {
    pub(super) requested: bool,
    last: i64,
    background: Option<Check>,
    note: Option<(ReleaseNote, Receiver<Outcome>)>,
}

pub(super) unsafe fn show_updates(state: &RefCell<App>) {
    let mut app = state.borrow_mut();
    if app.unattended || app.close_when_done || IsWindow(app.hwnd) == 0 {
        app.updates = Updates::default();
        return;
    }
    if std::mem::take(&mut app.updates.requested) {
        app.updates.note = None;
        drop(app);
        return check_now(state);
    }
    if !app.data.preferences.update_auto {
        app.updates.background = None;
        app.updates.note = None;
        return;
    }
    if let Some(clicked) = app.updates.note.as_ref().and_then(|(_, click)| click.try_recv().ok()) {
        app.updates.note = None;
        drop(app);
        match clicked {
            Ok(Some(_)) => open_releases(state),
            Err(error @ CheckError::OtherKey(_, true)) => {
                state.borrow_mut().restore_from_tray();
                show_key_warning(state, error);
            }
            _ => {}
        }
        return;
    }
    if app.countdown || app.work.is_some() {
        return;
    }
    if !app.updates.background.as_ref().is_some_and(Check::is_finished) {
        return;
    }
    let Some(outcome) = app.updates.background.take().and_then(|check| check.take()) else { return };
    let tx = app.lang.text_set();
    let (title, text) = match &outcome {
        Ok(Some(version)) => (tx.offer_title, tx.note(PROGRAM, version)),
        Err(CheckError::OtherKey(_, true)) => (tx.other_key_title, tx.other_key_note.to_owned()),
        _ => return,
    };
    let (sender, click) = channel();
    app.updates.note = ReleaseNote::show(PROGRAM.name, title, &text, move || {
        let _ = sender.send(outcome);
    }).map(|note| (note, click));
}

unsafe fn show(
    state: &RefCell<App>, title: &str, message: &str, buttons: &[&str],
    wait: Option<&Check>, link: Option<(&str, &str)>,
) -> Option<usize> {
    let (hwnd, dark, lang) = {
        let app = state.borrow();
        if app.unattended || app.close_when_done || IsWindow(app.hwnd) == 0 {
            return None;
        }
        (app.dialog_owner(), app.theme.dark, app.lang)
    };
    match (wait, link) {
        (Some(check), _) => win::wait(hwnd, title, message, buttons, dark, check),
        (None, Some(link)) => win::warning_with_link(hwnd, title, message, buttons, dark, lang, link),
        (None, None) => win::dialog(hwnd, title, message, buttons, 0, dark),
    }
}

unsafe fn show_key_warning(state: &RefCell<App>, error: CheckError) {
    let tx = state.borrow().lang.text_set();
    let Some(link) = tx.fingerprint_link(error) else { return };
    let (title, message) = tx.failure(error);
    show(state, title, &message.replace('\n', "\r\n"), &[tx.close], None, Some(link));
}

unsafe fn offer(state: &RefCell<App>, version: &str) {
    let tx = state.borrow().lang.text_set();
    let message = tx.offer(PROGRAM, version);
    if show(state, tx.offer_title, &message, &[tx.open, tx.later], None, None) == Some(0) {
        open_releases(state);
    }
}

unsafe fn open_releases(state: &RefCell<App>) {
    let Ok((hwnd, lang)) = state.try_borrow().map(|app| (app.hwnd, app.lang)) else { return };
    let address = PROGRAM.releases_url();
    if !win::open_link(hwnd, &address) {
        let message = format!("{}\r\n\r\n{address}", win::link_failed(lang));
        show(state, PROGRAM.name, &message, &[lang.text_set().close], None, None);
    }
}

unsafe fn check_now(state: &RefCell<App>) {
    let tx = state.borrow().lang.text_set();
    loop {
        let check = {
            let mut app = state.borrow_mut();
            app.updates.background.take().filter(|check| !check.is_finished()).unwrap_or_else(|| {
                app.updates.last = release_ui::now();
                release_ui::remember(&app.store.dir, app.updates.last);
                Check::start(PROGRAM, || {})
            })
        };
        if show(state, tx.check, tx.searching, &[tx.cancel], Some(&check), None).is_none() {
            return;
        }
        let Some(outcome) = check.take() else { return };
        match outcome {
            Ok(Some(version)) => return offer(state, &version),
            Ok(None) => {
                show(state, tx.latest_title, &tx.latest(PROGRAM), &[tx.close], None, None);
                return;
            }
            Err(error @ CheckError::OtherKey(..)) => return show_key_warning(state, error),
            Err(error) => {
                let (title, message) = tx.failure(error);
                let message = message.replace('\n', "\r\n");
                if show(state, title, &message, &[tx.retry, tx.close], None, None) != Some(0) {
                    return;
                }
            }
        }
    }
}

pub(super) trait UpdateTexts {
    fn text_set(self) -> &'static Texts;
}

impl UpdateTexts for Lang {
    fn text_set(self) -> &'static Texts {
        release_ui::texts(self == Lang::De)
    }
}

impl App {
    pub(super) fn check_updates_if_due(&mut self) {
        if self.unattended {
            return;
        }
        let now = release_ui::now();
        if !self.data.preferences.update_auto {
            self.updates.note = None;
            self.updates.background = None;
        } else if self.updates.background.is_none() && release_ui::reserve(&self.store.dir, now) {
            self.updates.note = None;
            self.updates.last = now;
            self.updates.background = Some(Check::start(PROGRAM, || {}));
            return;
        }
        self.updates.last = release_ui::last_check(&self.store.dir);
    }
}

impl Updates {
    pub(super) fn new(source: &Path, target: &Path, carry: bool) -> Self {
        if carry {
            release_ui::carry_check(source, target);
        }
        Self { last: release_ui::last_check(target), ..Self::default() }
    }

    pub(super) fn description(&self, lang: Lang) -> String {
        let version = PROGRAM.version.strip_suffix(".0").unwrap_or(PROGRAM.version);
        let prefix = lang.text("Höchstens einmal am Tag. Version", "At most once a day. Version");
        let Some(time) = local_time(self.last) else {
            return format!("{prefix} {version}, {}", lang.text("noch nie gesucht", "never checked"));
        };
        let (y, m, d, h, min) = (time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute);
        match lang {
            Lang::De => format!("{prefix} {version}, zuletzt gesucht {d:02}.{m:02}.{y:04} {h:02}:{min:02}"),
            Lang::En => format!("{prefix} {version}, last checked {y:04}-{m:02}-{d:02} {h:02}:{min:02}"),
        }
    }
}

fn local_time(seconds: i64) -> Option<windows_sys::Win32::Foundation::SYSTEMTIME> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    if seconds <= 0 {
        return None;
    }
    let ticks = (seconds as u64).checked_add(11_644_473_600)?.checked_mul(10_000_000)?;
    let value = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&value, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) == 0 {
            return None;
        }
    }
    Some(local)
}
