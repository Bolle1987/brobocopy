// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use brobocopy::job_options::Group;
use brobocopy::model::{Advanced, MAX_BYTES};

pub(super) const MIN_UNIT: usize = 33;
pub(super) const MAX_UNIT: usize = 34;

pub(super) const ADVANCED_HINT: usize = 63;
const MIN_LABEL: usize = 67;
const MIN_EDIT: usize = 68;
const MAX_LABEL: usize = 69;
const MAX_EDIT: usize = 70;
const AGE_LABEL: usize = 71;
const AGE_EDIT: usize = 72;
const LEVEL_LABEL: usize = 73;
pub(super) const LEVEL_EDIT: usize = 74;
const LEVEL_HINT: usize = 75;
const OLDER: usize = 76;
const FAT_TIMES: usize = 78;
const DST: usize = 80;
const FILE_INFO_LABEL: usize = 82;
pub(super) const FILE_INFO: usize = 83;
const ACL_HINT: usize = 85;
const DIR_TIMES: usize = 86;
const RESTART: usize = 88;
const THREAD_LABEL: usize = 90;
pub(super) const THREAD_EDIT: usize = 91;
const THREAD_HINT: usize = 92;
const UNBUFFERED: usize = 93;
const COMPRESS: usize = 95;
const DETAIL_LOG: usize = 97;
const VERBOSE_LOG: usize = 99;

pub(super) const CHECKS: [(usize, &str, &str); 9] = [
    (
        OLDER,
        "Ältere Quelldateien überspringen",
        "Skip older source files",
    ),
    (
        FAT_TIMES,
        "Zeitstempel mit Zwei-Sekunden-Toleranz vergleichen",
        "Compare timestamps with a two-second tolerance",
    ),
    (
        DST,
        "Eine Stunde Sommerzeitabweichung ausgleichen",
        "Allow a one-hour daylight saving time difference",
    ),
    (
        DIR_TIMES,
        "Ordnerzeitstempel übernehmen",
        "Copy folder timestamps",
    ),
    (
        RESTART,
        "Unterbrochene Dateiübertragung fortsetzen",
        "Resume interrupted file transfers",
    ),
    (UNBUFFERED, "Ungepuffert kopieren", "Copy without buffering"),
    (
        COMPRESS,
        "Netzwerkkomprimierung anfordern",
        "Request network compression",
    ),
    (
        DETAIL_LOG,
        "Detailprotokoll je Lauf speichern",
        "Save a detailed log for each run",
    ),
    (
        VERBOSE_LOG,
        "Übersprungene Dateien aufnehmen",
        "Include skipped files",
    ),
];

const ACL_TEXT: (&str, &str) = ("Kann Zugriffsrechte im Ziel ändern.\r\nQuelle und Ziel müssen NTFS-Berechtigungen unterstützen.", "Can change access permissions at the destination.\r\nBoth locations must support NTFS permissions.");

const CAPTIONS: [(usize, &str, &str); 10] = [
    (ADVANCED_HINT, "", ""),
    (MIN_LABEL, "Mindestgröße /MIN", "Minimum size /MIN"),
    (MAX_LABEL, "Höchstgröße /MAX", "Maximum size /MAX"),
    (AGE_LABEL, "Höchstalter in Tagen /MAXAGE", "Maximum age in days /MAXAGE"),
    (LEVEL_LABEL, "Ordnerebenen begrenzen /LEV", "Limit folder levels /LEV"),
    (LEVEL_HINT, "Beim Kopieren mit Unterordnern.", "When copying with subfolders."),
    (FILE_INFO_LABEL, "Eigenschaften", "Properties"),
    (ACL_HINT, ACL_TEXT.0, ACL_TEXT.1),
    (THREAD_LABEL, "Parallele Kopiervorgänge /MT", "Parallel copies /MT"),
    (THREAD_HINT, "1 bis 128 oder leer für Standard.", "1 to 128 or blank for the default."),
];

impl App {
    pub(super) unsafe fn advanced_targets(&self) -> Vec<Target> {
        let mut targets = vec![
            self.labeled(1, MIN_LABEL, MIN_EDIT, &[MIN_UNIT], ""),
            self.labeled(1, MAX_LABEL, MAX_EDIT, &[MAX_UNIT], ""),
            self.labeled(1, AGE_LABEL, AGE_EDIT, &[], ""),
            self.labeled(1, LEVEL_LABEL, LEVEL_EDIT, &[LEVEL_HINT], ""),
            self.checked_row(2, OLDER, OLDER + 1),
            self.checked_row(2, FAT_TIMES, FAT_TIMES + 1),
            self.checked_row(2, DST, DST + 1),
            self.labeled(2, FILE_INFO_LABEL, FILE_INFO, &[], "/COPY"),
        ];
        targets.extend(self.choices(2, FILE_INFO_LABEL, FILE_INFO, &[]));
        targets.extend([
            self.checked_row(2, DIR_TIMES, DIR_TIMES + 1),
            self.checked_row(3, RESTART, RESTART + 1),
            self.labeled(3, THREAD_LABEL, THREAD_EDIT, &[THREAD_HINT], ""),
            self.checked_row(3, UNBUFFERED, UNBUFFERED + 1),
            self.checked_row(3, COMPRESS, COMPRESS + 1),
            self.checked_row(4, DETAIL_LOG, DETAIL_LOG + 1),
            self.checked_row(4, VERBOSE_LOG, VERBOSE_LOG + 1),
        ]);
        targets
    }

    pub(super) unsafe fn create_advanced(
        &mut self,
        edit: u32,
        check: u32,
        combo: u32,
    ) {
        for (id, de, en) in CAPTIONS {
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                "Static",
                self.tr(de, en),
                STATIC_LITERAL,
                false,
            );
        }
        for (id, de, en) in CHECKS {
            let flag = match id {
                OLDER => "/XO",
                FAT_TIMES => "/FFT",
                DST => "/DST",
                DIR_TIMES => "/DCOPY:DAT",
                RESTART => "/Z",
                UNBUFFERED => "/J",
                COMPRESS => "/COMPRESS",
                DETAIL_LOG => "/UNILOG",
                _ => "/V",
            };
            let text = format!("{} {flag}", self.tr(de, en));
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                "Button",
                "",
                check,
                false,
            );
            self.controls[id + 1] = win::control(
                self.hwnd,
                (CONTROL_ID + id + 1) as i32,
                "Static",
                &text,
                STATIC_LITERAL | STATIC_NOTIFY,
                false,
            );
        }
        for id in [MIN_EDIT, MAX_EDIT, AGE_EDIT, LEVEL_EDIT, THREAD_EDIT] {
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                "Edit",
                "",
                edit | ES_NUMBER as u32,
                true,
            );
            let hint = if id == THREAD_EDIT {
                self.tr("Standard", "Default")
            } else {
                self.tr("Keine Grenze", "No limit")
            };
            SendMessageW(
                self.controls[id],
                EM_SETCUEBANNER,
                0,
                wide(hint).as_ptr() as isize,
            );
        }
        for id in [MIN_UNIT, MAX_UNIT] {
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                "ComboBox",
                "",
                combo,
                false,
            );
            for unit in [self.tr("Byte", "Bytes"), "KiB", "MiB"] {
                SendMessageW(
                    self.controls[id],
                    CB_ADDSTRING,
                    0,
                    wide(unit).as_ptr() as isize,
                );
            }
        }
        self.controls[FILE_INFO] = win::control(
            self.hwnd,
            (CONTROL_ID + FILE_INFO) as i32,
            "ComboBox",
            "",
            combo,
            false,
        );
        for choice in [
            self.tr(
                "Daten, Attribute und Zeitstempel /COPY:DAT",
                "Data, attributes, and timestamps /COPY:DAT",
            ),
            self.tr(
                "Zusätzlich NTFS-Berechtigungen /COPY:DATS",
                "Also copy NTFS permissions /COPY:DATS",
            ),
        ] {
            SendMessageW(
                self.controls[FILE_INFO],
                CB_ADDSTRING,
                0,
                wide(choice).as_ptr() as isize,
            );
        }
    }

    pub(super) unsafe fn layout_filters(
        &self,
        layout: &mut Layout<'_>,
        x: i32,
        y: i32,
        width: i32,
    ) -> i32 {
        let mut y = y;
        for kind in [FileList::Patterns, FileList::Folders, FileList::ExcludedFiles] {
            y = self.layout_file_list(layout, kind, x, y, width);
        }
        let field_x = x + self.label_width.get() + FIELD_GAP;
        for (label, field, unit) in [
            (MIN_LABEL, MIN_EDIT, Some(MIN_UNIT)),
            (MAX_LABEL, MAX_EDIT, Some(MAX_UNIT)),
            (AGE_LABEL, AGE_EDIT, None),
            (LEVEL_LABEL, LEVEL_EDIT, None),
        ] {
            let bottom = layout.grid_label(label, x, y);
            layout.place(field, field_x, y, 150, EDITOR_FIELD_HEIGHT);
            if let Some(unit) = unit {
                layout.place(unit, field_x + 156, y, 80, 110);
            }
            let mut row_bottom = y + EDITOR_FIELD_HEIGHT;
            if field == LEVEL_EDIT {
                let hint_x = field_x + 162;
                let top = y + (EDITOR_FIELD_HEIGHT - self.dialog_fonts.normal_line_height).max(0) / 2;
                row_bottom =
                    row_bottom.max(layout.text_bottom(LEVEL_HINT, hint_x, top, x + width - hint_x));
            }
            y = bottom.max(row_bottom) + EDITOR_ROW_GAP + 2;
        }
        y
    }

    pub(super) unsafe fn layout_compare(
        &self,
        layout: &mut Layout<'_>,
        x: i32,
        y: i32,
        width: i32,
    ) -> i32 {
        let field_x = x + self.label_width.get() + FIELD_GAP;
        let field_width = width - self.label_width.get() - FIELD_GAP;
        let mut y = y;
        for id in [OLDER, FAT_TIMES, DST] {
            y = layout.check_row(id, id + 1, field_x, y, field_width);
        }
        y += 2;
        let bottom = layout.grid_label(FILE_INFO_LABEL, x, y);
        layout.place(FILE_INFO, field_x, y, field_width, 111);
        y = bottom.max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP;
        if matches!(self.editing, Some(Edit::Monitor(_)))
            || win::combo_selected(self.controls[FILE_INFO]) == 1
        {
            y = layout.text_bottom(ACL_HINT, field_x, y, field_width) + EDITOR_ROW_GAP;
        }
        layout.check_row(DIR_TIMES, DIR_TIMES + 1, field_x, y + 2, field_width)
    }

    pub(super) unsafe fn layout_transfer(
        &self,
        layout: &mut Layout<'_>,
        x: i32,
        y: i32,
        width: i32,
    ) -> i32 {
        let field_x = x + self.label_width.get() + FIELD_GAP;
        let field_width = width - self.label_width.get() - FIELD_GAP;
        let mut y = layout.check_row(RESTART, RESTART + 1, field_x, y, field_width) + 2;
        let bottom = layout.grid_label(THREAD_LABEL, x, y);
        layout.place(THREAD_EDIT, field_x, y, 84, EDITOR_FIELD_HEIGHT);
        let hint_x = field_x + 96;
        let top = y + (EDITOR_FIELD_HEIGHT - self.dialog_fonts.normal_line_height).max(0) / 2;
        let hint = layout.text_bottom(THREAD_HINT, hint_x, top, x + width - hint_x);
        y = bottom.max(hint).max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP + 2;
        for id in [UNBUFFERED, COMPRESS] {
            y = layout.check_row(id, id + 1, field_x, y, field_width);
        }
        y += 2;
        for (label, field) in [(RETRIES_LABEL, RETRIES_EDIT), (DELAY_LABEL, DELAY_EDIT)] {
            let bottom = layout.grid_label(label, x, y);
            layout.place(field, field_x, y, 84, EDITOR_FIELD_HEIGHT);
            y = bottom.max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP + 2;
        }
        y
    }

    pub(super) unsafe fn layout_logging(
        &self,
        layout: &mut Layout<'_>,
        x: i32,
        y: i32,
        width: i32,
    ) -> i32 {
        let field_x = x + self.label_width.get() + FIELD_GAP;
        let field_width = width - self.label_width.get() - FIELD_GAP;
        let mut y = y;
        for id in [DETAIL_LOG, VERBOSE_LOG] {
            y = layout.check_row(id, id + 1, field_x, y, field_width);
        }
        self.layout_switch_fields(layout, field_x, field_width, y, Group::Logging)
    }

    pub(super) unsafe fn set_advanced(&self, options: &Advanced) {
        fn as_text(value: Option<impl ToString>) -> String {
            value.map(|value| value.to_string()).unwrap_or_default()
        }
        for (id, value) in [
            (AGE_EDIT, as_text(options.max_age_days)),
            (LEVEL_EDIT, as_text(options.levels)),
            (THREAD_EDIT, as_text(options.threads)),
        ] {
            win::set_text(self.controls[id], &value);
        }
        for (field, unit, bytes) in [
            (MIN_EDIT, MIN_UNIT, options.min_bytes),
            (MAX_EDIT, MAX_UNIT, options.max_bytes),
        ] {
            let index = match bytes {
                None => 2,
                Some(bytes) if bytes % (1024 * 1024) == 0 => 2,
                Some(bytes) if bytes % 1024 == 0 => 1,
                _ => 0,
            };
            win::combo_choose(self.controls[unit], index);
            win::set_text(
                self.controls[field],
                &as_text(bytes.map(|n| n / [1, 1024, 1048576][index])),
            );
        }
        let monitoring = matches!(self.editing, Some(Edit::Monitor(_)));
        EnableWindow(self.controls[FILE_INFO], i32::from(!monitoring));
        win::set_text(
            self.controls[ACL_HINT],
            if monitoring {
                self.tr("Die Überwachung ändert keine NTFS-Berechtigungen.\r\nDie Überwachung verwendet /COPY:DAT.", "Monitoring does not change NTFS permissions.\r\nMonitoring uses /COPY:DAT.")
            } else {
                self.tr(ACL_TEXT.0, ACL_TEXT.1)
            },
        );
        for (id, on) in [
            (OLDER, options.skip_older),
            (FAT_TIMES, options.fat_times),
            (DST, options.dst),
            (DIR_TIMES, options.directory_times),
            (RESTART, options.restartable),
            (UNBUFFERED, options.unbuffered),
            (COMPRESS, options.compress),
            (DETAIL_LOG, options.detail_log),
            (VERBOSE_LOG, options.verbose_log),
        ] {
            win::checkbox(self.controls[id], on);
        }
        win::combo_choose(self.controls[FILE_INFO], usize::from(options.file_security));
        self.refresh_advanced();
    }

    pub(super) unsafe fn refresh_advanced(&self) {
        let mode = self.editor_mode();
        let subfolders = self.editor_folders() != Folders::Top;
        EnableWindow(
            self.controls[LEVEL_EDIT],
            (mode != Mode::Mirror && subfolders) as i32,
        );
        EnableWindow(
            self.controls[VERBOSE_LOG],
            win::checked(self.controls[DETAIL_LOG]) as i32,
        );
        if matches!(self.editing, Some(Edit::Monitor(_))) {
            self.refresh_monitor_hint();
            return;
        }
        let effect = match mode {
            Mode::Copy => self.tr(
                "Zusätzliche Dateien im Ziel bleiben stehen.",
                "Extra files at the destination stay.",
            ),
            Mode::Mirror | Mode::Purge => self.tr(
                "Löscht zusätzliche Dateien im Ziel.",
                "Deletes extra files at the destination.",
            ),
            Mode::MoveFiles => self.tr(
                "Entfernt kopierte Dateien aus der Quelle.",
                "Removes copied files from the source.",
            ),
            Mode::MoveTree => self.tr(
                "Entfernt kopierte Dateien und Ordner aus der Quelle.",
                "Removes copied files and folders from the source.",
            ),
        };
        let hint = match Self::mode_flag(mode) {
            Some(flag) => format!("{flag} · {effect}"),
            None => effect.to_owned(),
        };
        self.set_changed(ADVANCED_HINT, &hint);
    }

    pub(super) unsafe fn advanced_click(&self, id: usize) -> bool {
        if let Some(button) = CHECKS
            .iter()
            .map(|entry| entry.0)
            .find(|&button| button + 1 == id)
        {
            if IsWindowEnabled(self.controls[button]) != 0 {
                win::checkbox(self.controls[button], !win::checked(self.controls[button]));
                SetFocus(self.controls[button]);
            }
            self.refresh_advanced();
            true
        } else if id == DETAIL_LOG {
            self.refresh_advanced();
            true
        } else {
            false
        }
    }

    pub(super) unsafe fn advanced_options(&self) -> Result<Advanced, (usize, &'static str)> {
        let get = |id: usize| win::text(self.controls[id]).trim().to_owned();
        let checked = |id| win::checked(self.controls[id]);
        let number = |id, min, max, error| {
            let value = get(id);
            if value.is_empty() || IsWindowEnabled(self.controls[id]) == 0 {
                Ok(None)
            } else {
                value
                    .parse::<u64>()
                    .ok()
                    .filter(|value| (min..=max).contains(value))
                    .map(Some)
                    .ok_or((id, error))
            }
        };
        let size = |field, unit, minimum, de, en| {
            let error = self.tr(de, en);
            let scale = [1, 1024, 1048576][win::combo_selected(self.controls[unit]).min(2)];
            number(field, minimum, MAX_BYTES / scale, error).map(|n| n.map(|n| n * scale))
        };
        let min_bytes = size(
            MIN_EDIT,
            MIN_UNIT,
            0,
            "Bitte eine gültige Mindestgröße eingeben.",
            "Enter a valid minimum size.",
        )?;
        let max_bytes = size(
            MAX_EDIT,
            MAX_UNIT,
            1,
            "Bitte eine positive Höchstgröße eingeben.",
            "Enter a positive maximum size.",
        )?;
        if matches!((min_bytes, max_bytes), (Some(min), Some(max)) if min > max) {
            return Err((
                MAX_EDIT,
                self.tr(
                    "Die Höchstgröße darf die Mindestgröße nicht unterschreiten.",
                    "The maximum size must be at least as large as the minimum.",
                ),
            ));
        }
        Ok(Advanced {
            excluded_files: self.file_entries(FileList::ExcludedFiles),
            min_bytes,
            max_bytes,
            max_age_days: number(
                AGE_EDIT,
                1,
                1899,
                self.tr(
                    "Bitte ein Höchstalter von 1 bis 1899 Tagen eingeben.",
                    "Enter a maximum age from 1 to 1899 days.",
                ),
            )?
            .map(|value| value as u16),
            levels: number(
                LEVEL_EDIT,
                1,
                i32::MAX as u64,
                self.tr(
                    "Bitte eine gültige Anzahl von Ordnerebenen eingeben.",
                    "Enter a valid number of folder levels.",
                ),
            )?
            .map(|value| value as u32),
            skip_older: checked(OLDER),
            fat_times: checked(FAT_TIMES),
            dst: checked(DST),
            file_security: win::combo_selected(self.controls[FILE_INFO]) == 1,
            directory_times: checked(DIR_TIMES),
            restartable: checked(RESTART),
            threads: number(
                THREAD_EDIT,
                1,
                128,
                self.tr(
                    "Für parallele Kopiervorgänge bitte eine Zahl von 1 bis 128 eingeben.",
                    "Enter a number from 1 to 128 for parallel copies.",
                ),
            )?
            .map(|value| value as u16),
            unbuffered: checked(UNBUFFERED),
            compress: checked(COMPRESS),
            detail_log: checked(DETAIL_LOG),
            verbose_log: checked(DETAIL_LOG) && checked(VERBOSE_LOG),
            extra: JobOptions::default(),
        })
    }

    pub(super) fn advanced_muted(&self, id: usize) -> bool {
        matches!(id, LEVEL_HINT | THREAD_HINT | ACL_HINT)
            || (id == VERBOSE_LOG + 1
                && unsafe { IsWindowEnabled(self.controls[VERBOSE_LOG]) } == 0)
    }
}
