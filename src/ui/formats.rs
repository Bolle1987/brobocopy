// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use brobocopy::{cmd_import, rcj};

pub(super) const FORMATS: usize = 129;
pub(super) const SAVE_RCJ: usize = 130;

impl App {
    pub(super) unsafe fn formats_menu(&mut self) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        self.fill_list_menu(menu, collections::FIRST_LIST);
        if GetMenuItemCount(menu) == 0 {
            AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                wide(self.tr("Keine gespeicherten Listen", "No saved lists")).as_ptr(),
            );
        }
        let mut anchor: RECT = zeroed();
        GetWindowRect(self.controls[FORMATS], &mut anchor);
        self.open_popup(
            PopupKind::Lists,
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN,
            anchor.left,
            anchor.bottom,
        );
    }

    pub(super) unsafe fn import_cmd(&mut self) {
        let title = self.tr("Robocopy-Aufträge importieren", "Import Robocopy jobs");
        let Some(path) = win::open_file(
            self.hwnd,
            title,
            self.tr(
                "Windows-Skripte (*.cmd, *.bat)",
                "Windows scripts (*.cmd, *.bat)",
            ),
            "*.cmd;*.bat",
        ) else {
            return;
        };
        let path = Path::new(&path);
        if !self.check_extension(path, &["cmd", "bat"], title) {
            return;
        }
        let import = match cmd_import::read(path, self.lang) {
            Ok(import) => import,
            Err(error) => {
                self.notice(title, &error);
                return;
            }
        };
        let count = import.jobs.len();
        let mut message = if count == 0 {
            self.tr(
                "Keine importierbaren Robocopy-Aufträge gefunden.",
                "No importable Robocopy jobs found.",
            )
            .to_owned()
        } else {
            format!(
                "{count} {}\r\n\r\n{}",
                self.tr(
                    if count == 1 {
                        "Auftrag gefunden."
                    } else {
                        "Aufträge gefunden."
                    },
                    if count == 1 {
                        "job found."
                    } else {
                        "jobs found."
                    },
                ),
                import
                    .jobs
                    .iter()
                    .map(|job| job.name.as_str())
                    .collect::<Vec<_>>()
                    .join("\r\n")
            )
        };
        if !import.skipped.is_empty() {
            message.push_str(self.tr(
                "\r\n\r\nÜbersprungene Zeilen\r\n",
                "\r\n\r\nSkipped lines\r\n",
            ));
            message.push_str(&import.skipped.join("\r\n"));
        }
        if count == 0 {
            self.notice(title, &message);
        } else if self.confirm(title, &message, self.tr("Aufträge hinzufügen", "Add jobs")) {
            let first = self.data.jobs.len();
            let mut jobs = self.data.jobs.clone();
            for mut job in import.jobs {
                job.root_approval.clear();
                if !self.confirm_drive(&mut job) {
                    return;
                }
                jobs.push(job);
            }
            self.replace_jobs(jobs, Some(first));
        }
    }

    pub(super) unsafe fn export_cmd(&self) {
        let title = self.tr(
            "Auftragsliste als CMD exportieren",
            "Export job list as CMD",
        );
        let name = self.tr("brobocopy-Aufträge.cmd", "brobocopy-jobs.cmd");
        self.save_cmd_jobs(title, name, &self.data.jobs);
    }

    pub(super) unsafe fn export_selected_cmd(&self) {
        let Some(job) = self.job_index.and_then(|index| self.data.jobs.get(index)) else {
            return;
        };
        let job = Job {
            checked: true,
            ..job.clone()
        };
        let title = self.tr("Auftrag als CMD speichern", "Save job as CMD");
        let name = self.tr("brobocopy-Auftrag.cmd", "brobocopy-job.cmd");
        self.save_cmd_jobs(title, name, &[job]);
    }

    unsafe fn save_cmd_jobs(&self, title: &str, name: &str, jobs: &[Job]) {
        let Some((path, [preview])) = win::save_file(
            self.hwnd,
            title,
            self.tr("Windows-Befehlsskript (*.cmd)", "Windows command script (*.cmd)"),
            name,
            "cmd",
            [self.tr("Vor dem Ausführen eine Vorschau anzeigen", "Show a preview before running")],
        ) else {
            return;
        };
        let path = Path::new(&path);
        if self.check_extension(path, &["cmd"], title) {
            if let Err(error) = export::write_batch(path, jobs, self.lang, preview) {
                self.notice(title, &error);
            }
        }
    }

    pub(super) unsafe fn import_rcj(&mut self) {
        let title = self.tr("RCJ-Auftrag importieren", "Import RCJ job");
        let Some(path) = win::open_file(
            self.hwnd,
            title,
            self.tr(
                "Robocopy-Auftragsdatei (*.rcj)",
                "Robocopy job file (*.rcj)",
            ),
            "*.rcj",
        ) else {
            return;
        };
        let path = Path::new(&path);
        if !self.check_extension(path, &["rcj"], title) {
            return;
        }
        match rcj::read(path, self.lang) {
            Ok(job) => self.open_editor(Edit::New, job),
            Err(error) => self.notice(title, &error),
        }
    }

    pub(super) unsafe fn export_rcj(&self) {
        let Some(job) = self.job_index.and_then(|index| self.data.jobs.get(index)) else {
            return;
        };
        let title = self.tr("Auftrag als RCJ exportieren", "Export job as RCJ");
        let Some((path, [source, target])) = win::save_file(
            self.hwnd,
            title,
            self.tr(
                "Robocopy-Auftragsdatei (*.rcj)",
                "Robocopy job file (*.rcj)",
            ),
            "brobocopy.rcj",
            "rcj",
            [
                self.tr("Quelle mitspeichern", "Include source"),
                self.tr("Ziel mitspeichern", "Include destination"),
            ],
        ) else {
            return;
        };
        let path = Path::new(&path);
        if self.check_extension(path, &["rcj"], title) {
            if let Err(error) = rcj::write(path, job, source, target, self.lang) {
                self.notice(title, &error);
            }
        }
    }

    pub(super) unsafe fn check_extension(&self, path: &Path, extensions: &[&str], title: &str) -> bool {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        if extensions
            .iter()
            .any(|item| extension.eq_ignore_ascii_case(item))
        {
            return true;
        }
        let endings = extensions
            .iter()
            .map(|name| format!(".{name}"))
            .collect::<Vec<_>>()
            .join(", ");
        self.notice(
            title,
            &format!(
                "{} {endings}",
                self.tr("Erlaubte Dateiendungen", "Allowed file extensions")
            ),
        );
        false
    }
}
