// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use brobocopy::monitor::{Trigger, WatchJob};

pub(super) const MON_EXPORT: usize = 126;
pub(super) const MON_MINUTES: usize = 127;
pub(super) const MON_CHANGES: usize = 128;

fn monitoring_text(trigger: Trigger, lang: Lang) -> String {
    if let Some(error) = trigger.input_error(lang) {
        return error.into();
    }
    let (changes, minutes) = trigger.thresholds();
    match lang {
        Lang::De => {
            let interval = if minutes == 1 { "jede Minute".into() } else { format!("alle {minutes} Minuten") };
            let condition = if changes == 1 {
                "eine Änderung erkannt wurde".into()
            } else {
                format!("{changes} Änderungen erkannt wurden")
            };
            format!("Robocopy kopiert sofort und führt den Auftrag danach {interval} erneut aus, sofern in der Quelle mindestens {condition}.")
        }
        Lang::En => {
            let interval = if minutes == 1 { "every minute".into() } else { format!("every {minutes} minutes") };
            let count = if changes == 1 { "one change".into() } else { format!("{changes} changes") };
            format!("Robocopy copies immediately and runs the job again {interval} if it detects at least {count} in the source.")
        }
    }
}

impl App {
    pub(super) unsafe fn apply_monitor_minimum(&self, id: usize) {
        let field = self.controls[id];
        if win::text(field).bytes().all(|c| c == b'0') {
            win::set_text(field, "1");
        }
    }

    pub(super) unsafe fn refresh_monitor_hint(&self) {
        self.set_changed(ADVANCED_HINT, &monitoring_text(self.editor_trigger(), self.lang));
    }

    pub(super) unsafe fn create_monitor_controls(&mut self, button: u32, edit: u32) {
        for (id, class, text, style, edge) in [
            (
                MON_EXPORT,
                "Button",
                self.tr("Skript speichern…", "Save script…"),
                button,
                false,
            ),
            (MON_MINUTES, "Edit", "", edit | ES_NUMBER as u32, true),
            (
                MON_CHANGES_LABEL,
                "Static",
                self.tr("Anzahl der Änderungen (/MON)", "Number of changes (/MON)"),
                STATIC_LITERAL,
                false,
            ),
            (MON_CHANGES, "Edit", "", edit | ES_NUMBER as u32, true),
        ] {
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                class,
                text,
                style,
                edge,
            );
        }
    }

    fn monitor_hint(&self) -> &'static str {
        self.tr(
            "Das Konsolenfenster muss geöffnet bleiben.\r\nRobocopy überwacht die Quelle eigenständig und läuft auch nach dem Schließen von bRoboCopy weiter.",
            "Keep the console window open.\r\nRobocopy monitors the source independently and continues after you close bRoboCopy.",
        )
    }

    pub(super) fn trigger_text(&self, watch: &WatchJob) -> String {
        let (changes, minutes) = watch.trigger.thresholds();
        let unit = if changes == 1 { self.tr("Änderung", "change") } else { self.tr("Änderungen", "changes") };
        format!("{minutes} min · {changes} {unit}")
    }

    pub(super) fn selected_monitor(&self) -> Option<&WatchJob> {
        self.monitor_index
            .and_then(|index| self.data.monitors.get(index))
    }

    pub(super) unsafe fn begin_monitor_edit(&mut self, index: Option<usize>) {
        let (job, trigger) = match index.and_then(|i| self.data.monitors.get(i)) {
            Some(watch) => (watch.job.clone(), watch.trigger),
            None => (Job::default(), Trigger::Both { minutes: 1, changes: 1 }),
        };
        let (changes, minutes) = trigger.thresholds();
        for (id, value) in [(MON_MINUTES, minutes), (MON_CHANGES, changes)] {
            win::set_text(self.controls[id], &value.to_string());
        }
        self.open_editor(Edit::Monitor(index), job);
    }

    pub(super) unsafe fn save_monitor(&mut self, index: Option<usize>, job: Job) -> bool {
        let mut watch = self.editor_watch(job);
        if let Err(error) = watch.validate(self.lang) {
            let field = if watch.job.validate(self.lang).is_err() {
                Self::validation_field(&watch.job)
            } else if watch.trigger.input_error(self.lang).is_some() {
                let (_, minutes) = watch.trigger.thresholds();
                Some(if (1..=i32::MAX as u32).contains(&minutes) { MON_CHANGES } else { MON_MINUTES })
            } else {
                None
            };
            self.reject(field, &error);
            return false;
        }
        if !self.confirm_drive(&mut watch.job) {
            return false;
        }
        let mut monitors = self.data.monitors.clone();
        let selected = index.unwrap_or(monitors.len());
        if index.is_some() {
            monitors[selected] = watch;
        } else {
            monitors.push(watch);
        }
        if !self.replace_monitors(monitors, Some(selected)) {
            return false;
        }
        self.close_editor();
        true
    }

    pub(super) unsafe fn replace_monitors(&mut self, monitors: Vec<WatchJob>, index: Option<usize>) -> bool {
        let previous = std::mem::replace(&mut self.data.monitors, monitors);
        if let Err(error) = self.store.save(&self.data) {
            self.data.monitors = previous;
            self.notice(
                self.tr("Speichern fehlgeschlagen", "Could not save"),
                &error.to_string(),
            );
            return false;
        }
        self.select_row(index.map(Row::Monitor));
        self.jobs_list();
        self.history_list();
        self.refresh_command();
        self.render();
        true
    }

    pub(super) unsafe fn remove_monitor(&mut self) {
        let Some(index) = self.monitor_index else {
            return;
        };
        let name = &self.data.monitors[index].job.name;
        let label = self.tr("Auftrag entfernen", "Remove job");
        if self.confirm(label, &format!("\"{name}\""), label) {
            let mut monitors = self.data.monitors.clone();
            monitors.remove(index);
            let next = monitors.len().checked_sub(1).map(|last| last.min(index));
            self.replace_monitors(monitors, next);
        }
    }

    pub(super) unsafe fn start_monitor(&mut self) {
        let Some(watch) = self.selected_monitor().cloned() else {
            return;
        };
        let title = self.tr("Überwachung starten", "Start monitoring");
        let message = format!(
            "{}\r\n{} → {}\r\n\r\n{}\r\n\r\n{}",
            watch.job.name,
            watch.job.source,
            watch.job.target,
            self.tr(
                "Robocopy beginnt mit einem Kopierlauf.\r\nVorhandene Dateien können ersetzt werden.",
                "Robocopy starts with a copy pass.\r\nExisting files may be replaced."
            ),
            self.monitor_hint(),
        );
        if self.confirm(title, &message, self.tr("Starten", "Start")) {
            let lang = self.lang;
            self.activity = Default::default();
            self.progress = title.to_owned();
            if self.spawn(move |out, cancel| {
                let _ = out.send(Event::Progress(0, 1, watch.job.name.clone()));
                if let Err(error) = watch.start(lang, &cancel, &|text| {
                    let _ = out.send(Event::Status(text.to_owned()));
                }) {
                    if !cancel.load(Ordering::Relaxed) {
                        let _ = out.send(Event::MonitorError(error));
                    }
                }
                let _ = out.send(Event::Finished(Ok(())));
            }) {
                self.run_lines.clear();
                self.run_totals = [0; 2];
                self.run_counts_unknown = false;
                self.run_finished = None;
                self.show_tab(TAB_RUN);
                self.render();
            }
        }
    }

    pub(super) unsafe fn export_monitor(&self) {
        let Some(watch) = self.selected_monitor() else {
            return;
        };
        let title = self.tr("Überwachungsskript speichern", "Save monitoring script");
        let kind = self.tr("Windows-Befehlsskript (*.cmd)", "Windows command script (*.cmd)");
        let Some(path) = win::save_cmd(self.hwnd, title, kind, "brobocopy-monitor.cmd") else {
            return;
        };
        let path = Path::new(&path);
        if self.check_extension(path, &["cmd"], title) {
            if let Err(error) = export::write_monitor(path, watch, self.lang) {
                self.notice(title, &error);
            }
        }
    }
}
