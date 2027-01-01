// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};

pub(super) const SAVE_LIST: i32 = 201;
pub(super) const EMPTY_LIST: i32 = 202;
pub(super) const FIRST_LIST: i32 = 1000;

fn same_component(left: &OsStr, right: &OsStr) -> bool {
    let left: Vec<_> = left.encode_wide().collect();
    let right: Vec<_> = right.encode_wide().collect();
    unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left.len() as i32,
            right.as_ptr(),
            right.len() as i32,
            1,
        ) == CSTR_EQUAL
    }
}

fn suffix<'a>(path: &'a Path, prefix: &Path) -> Option<&'a Path> {
    let mut parts = path.components();
    for expected in prefix.components() {
        if !same_component(parts.next()?.as_os_str(), expected.as_os_str()) {
            return None;
        }
    }
    Some(parts.as_path())
}

impl App {
    pub(super) unsafe fn duplicate_job(&mut self, index: usize) {
        let mut job = self.data.jobs[index].duplicate();
        job.name = format!("{} – {}", job.name, self.tr("Kopie", "Copy"));
        job.checked = false;
        self.open_editor(Edit::New, job);
    }

    pub(super) unsafe fn duplicate_marked(&mut self, marked: &[usize]) {
        let Some(&last) = marked.iter().max() else {
            return;
        };
        let mut copies: Vec<Job> = marked
            .iter()
            .map(|&index| {
                let mut job = self.data.jobs[index].duplicate();
                job.name = format!("{} – {}", job.name, self.tr("Kopie", "Copy"));
                job.checked = false;
                job
            })
            .collect();
        if !copies.iter_mut().all(|job| self.confirm_drive(job)) {
            return;
        }
        *self.pending_marks.borrow_mut() = Some(copies.iter().map(|job| job.id.clone()).collect());
        let mut jobs = self.data.jobs.clone();
        jobs.splice(last + 1..last + 1, copies);
        self.replace_jobs(jobs, Some(last + 1));
    }

    pub(super) unsafe fn remove_marked(&mut self) {
        let marked = self.marked_jobs();
        let Some(&first) = marked.first() else {
            return;
        };
        let shown = 8;
        let mut names: Vec<String> = marked
            .iter()
            .take(shown)
            .map(|&index| format!("\"{}\"", self.data.jobs[index].name))
            .collect();
        if marked.len() > shown {
            names.push(match self.lang {
                Lang::De => format!("… und {} weitere", marked.len() - shown),
                Lang::En => format!("… and {} more", marked.len() - shown),
            });
        }
        let title = self.tr("Aufträge entfernen", "Remove jobs");
        let message = format!(
            "{}\r\n\r\n{}",
            names.join("\r\n"),
            match self.lang {
                Lang::De => format!(
                    "Die {} Aufträge werden aus der Liste entfernt.",
                    marked.len()
                ),
                Lang::En => format!("The {} jobs will be removed from the list.", marked.len()),
            }
        );
        if !self.confirm(title, &message, title) {
            return;
        }
        let jobs: Vec<Job> = self
            .data
            .jobs
            .iter()
            .enumerate()
            .filter(|(index, _)| !marked.contains(index))
            .map(|(_, job)| job.clone())
            .collect();
        let selected = jobs.len().checked_sub(1).map(|last| first.min(last));
        self.replace_jobs(jobs, selected);
    }

    pub(super) unsafe fn fill_list_menu(&self, lists: HMENU, first: i32) {
        if let Some(active) = &self.data.active_list {
            AppendMenuW(
                lists,
                MF_STRING | MF_CHECKED | MF_GRAYED,
                0,
                wide(&active.replace('&', "&&")).as_ptr(),
            );
        }
        for (index, name) in self.data.lists.keys().enumerate() {
            AppendMenuW(
                lists,
                MF_STRING,
                first as usize + index,
                wide(&name.replace('&', "&&")).as_ptr(),
            );
        }
    }

    pub(super) unsafe fn collection_command(&mut self, command: i32) {
        match command {
            SAVE_LIST => self.save_named(false),
            EMPTY_LIST => self.save_named(true),
            key if key >= FIRST_LIST => {
                if let Some(name) = self
                    .data
                    .lists
                    .keys()
                    .nth((key - FIRST_LIST) as usize)
                    .cloned()
                {
                    let mut state = self.data.clone();
                    if state.activate_list(&name) {
                        self.apply_collection(state);
                    }
                }
            }
            _ => {}
        }
    }

    unsafe fn list_name(&self, title: &str, existing: &State) -> Option<String> {
        let mut fields = [win::Field {
            label: self.tr("Listenname", "List name"),
            value: String::new(),
            enabled: None,
        }];
        loop {
            let ok = win::fields(
                self.hwnd,
                title,
                "",
                &[self.tr("Speichern", "Save"), self.tr("Abbrechen", "Cancel")],
                self.theme.dark,
                &mut fields,
            );
            if !ok {
                return None;
            }
            let name = fields[0].value.trim();
            if name.is_empty() || name.chars().any(char::is_control) {
                self.notice(
                    title,
                    self.tr(
                        "Bitte einen Namen für die Liste eingeben.",
                        "Enter a name for the list.",
                    ),
                );
            } else if existing
                .lists
                .keys()
                .chain(existing.active_list.iter())
                .any(|other| same_component(OsStr::new(other), OsStr::new(name)))
            {
                self.notice(
                    title,
                    self.tr(
                        "Es gibt bereits eine Liste mit diesem Namen.",
                        "A list with this name already exists.",
                    ),
                );
            } else {
                return Some(name.to_owned());
            }
        }
    }

    unsafe fn save_named(&mut self, empty: bool) {
        let mut state = self.data.clone();
        if empty && !state.jobs.is_empty() && state.active_list.is_none() {
            let Some(name) = self.list_name(
                self.tr("Aktuelle Liste speichern", "Save current list"),
                &state,
            ) else {
                return;
            };
            state.active_list = Some(name);
        }
        let title = if empty {
            self.tr("Neue leere Liste", "New empty list")
        } else {
            self.tr("Liste speichern unter", "Save list as")
        };
        let Some(name) = self.list_name(title, &state) else {
            return;
        };
        if let Some(previous) = state.active_list.replace(name) {
            let copied = if empty {
                Vec::new()
            } else {
                state.jobs.iter().map(Job::duplicate).collect()
            };
            state
                .lists
                .insert(previous, std::mem::replace(&mut state.jobs, copied));
        }
        self.apply_collection(state);
    }

    unsafe fn apply_collection(&mut self, state: State) {
        if let Err(error) = self.store.save(&state) {
            self.notice(
                self.tr("Speichern fehlgeschlagen", "Could not save"),
                &error.to_string(),
            );
            return;
        }
        self.data = state;
        self.previews.clear();
        self.job_index = None;
        self.monitor_index = None;
        self.jobs_list();
        self.render();
        SetFocus(self.controls[JOB_LIST]);
    }

    pub(super) unsafe fn change_targets(&mut self, marked: Vec<usize>) {
        let mut chosen = marked.iter().map(|&index| &self.data.jobs[index]);
        let Some(first) = chosen.next() else { return };
        let mut common = PathBuf::from(&first.target);
        for job in chosen {
            while suffix(Path::new(&job.target), &common).is_none() {
                if !common.pop() {
                    common.clear();
                    break;
                }
            }
        }
        let single = marked.len() == 1;
        let title = if single {
            self.tr("Zielpfad ändern", "Change destination path")
        } else {
            self.tr("Zielpfade ändern", "Change destination paths")
        };
        let mut fields = [
            win::Field {
                label: self.tr("Bisheriger Pfadanfang", "Current path prefix"),
                value: common.to_string_lossy().into_owned(),
                enabled: None,
            },
            win::Field {
                label: self.tr("Neuer Pfadanfang", "New path prefix"),
                value: String::new(),
                enabled: None,
            },
        ];
        loop {
            if !win::fields(
                self.hwnd,
                title,
                if single {
                    self.tr(
                        "Die Unterordner des markierten Auftrags bleiben erhalten.",
                        "Subfolders of the selected job are preserved.",
                    )
                } else {
                    self.tr(
                        "Die Unterordner der markierten Aufträge bleiben erhalten.",
                        "Subfolders of the selected jobs are preserved.",
                    )
                },
                &[
                    self.tr("Vorschau", "Preview"),
                    self.tr("Abbrechen", "Cancel"),
                ],
                self.theme.dark,
                &mut fields,
            ) {
                return;
            }
            let from = fields[0].value.trim();
            let to = fields[1].value.trim();
            if !engine::is_folder_path(from) || !engine::is_folder_path(to) {
                self.notice(
                    title,
                    self.tr(
                        "Bitte zwei vollständige Ordnerpfade eingeben.",
                        "Enter two absolute folder paths.",
                    ),
                );
                continue;
            }
            let mut jobs = self.data.jobs.clone();
            let mut preview = Vec::new();
            let mut error = None;
            for &index in &marked {
                let job = &mut jobs[index];
                let Some(rest) = suffix(Path::new(&job.target), Path::new(from)) else {
                    error = Some(format!(
                        "{}\r\n{}",
                        job.target,
                        self.tr(
                            "Dieser Zielpfad hat einen anderen Anfang.",
                            "This destination has a different prefix."
                        )
                    ));
                    break;
                };
                let new = if rest.as_os_str().is_empty() {
                    PathBuf::from(to)
                } else {
                    Path::new(to).join(rest)
                };
                preview.push(format!(
                    "{}\r\n{}\r\n→ {}",
                    job.name,
                    job.target,
                    new.display()
                ));
                job.target = new.to_string_lossy().into_owned();
                if let Err(message) = job.validate(self.lang) {
                    error = Some(format!("{}\r\n{message}", job.name));
                    break;
                }
            }
            if let Some(message) = error {
                self.notice(title, &message);
                continue;
            }
            if self.confirm(
                title,
                &preview.join("\r\n\r\n"),
                self.tr("Änderungen speichern", "Save changes"),
            ) && marked.iter().all(|&index| self.confirm_drive(&mut jobs[index])) {
                self.replace_jobs(jobs, self.job_index);
            }
            return;
        }
    }

    pub(super) unsafe fn change_options(&mut self, marked: Vec<usize>) {
        let Some(first) = marked.first().map(|&index| &self.data.jobs[index]) else {
            return;
        };
        let title = self.tr("Optionen der markierten Aufträge", "Selected jobs’ options");
        let mut fields = [
            win::Field {
                label: self.tr("Wiederholungen ändern", "Change retries"),
                value: first.retries.to_string(),
                enabled: Some(false),
            },
            win::Field {
                label: self.tr(
                    "Wartezeit in Sekunden ändern",
                    "Change wait time in seconds",
                ),
                value: first.delay.to_string(),
                enabled: Some(false),
            },
        ];
        let summary = format!(
            "{} {}",
            self.tr("Markierte Aufträge:", "Selected jobs:"),
            marked.len()
        );
        loop {
            if !win::fields(
                self.hwnd,
                title,
                &summary,
                &[self.tr("Speichern", "Save"), self.tr("Abbrechen", "Cancel")],
                self.theme.dark,
                &mut fields,
            ) {
                return;
            }
            let mut jobs = self.data.jobs.clone();
            let mut invalid = false;
            if fields.iter().all(|field| field.enabled != Some(true)) {
                self.notice(
                    title,
                    self.tr(
                        "Bitte mindestens eine Option anhaken.",
                        "Check at least one option.",
                    ),
                );
                continue;
            }
            for (index, field) in fields
                .iter()
                .enumerate()
                .filter(|(_, field)| field.enabled == Some(true))
            {
                let Some(value) = field
                    .value
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|v| *v <= i32::MAX as u32)
                else {
                    invalid = true;
                    break;
                };
                for &marked_index in &marked {
                    let job = &mut jobs[marked_index];
                    if index == 0 {
                        job.retries = value;
                    } else {
                        job.delay = value;
                    }
                }
            }
            if invalid {
                self.notice(title, self.tr("Für jede angehakte Option bitte eine ganze Zahl zwischen 0 und 2147483647 eingeben.", "For each checked option, enter a whole number from 0 to 2147483647."));
                continue;
            }
            self.replace_jobs(jobs, self.job_index);
            return;
        }
    }
}
