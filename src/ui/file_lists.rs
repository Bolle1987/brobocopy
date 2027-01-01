// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;

#[derive(Clone, Copy)]
pub(super) enum FileList {
    Patterns,
    Folders,
    ExcludedFiles,
}

use FileList::{ExcludedFiles, Folders, Patterns};

const LISTS: [FileList; 3] = [Patterns, Folders, ExcludedFiles];
pub(super) const FIRST: usize = 131;
pub(super) const END: usize = FIRST + LISTS.len() * 3;

impl FileList {
    pub(super) fn ids(self) -> [usize; 3] {
        let first = FIRST + self as usize * 3;
        [first, first + 1, first + 2]
    }
}

impl App {
    pub(super) unsafe fn create_file_lists(&mut self, button: u32) {
        for kind in LISTS {
            let [label, summary, edit] = kind.ids();
            let title = match kind {
                Patterns => self.tr("Dateimuster", "File patterns"),
                Folders => self.tr("Ordner ausschließen /XD", "Exclude folders /XD"),
                ExcludedFiles => self.tr("Dateien ausschließen /XF", "Exclude files /XF"),
            };
            for (id, class, text, style) in [
                (label, "Static", title, STATIC_LITERAL),
                (
                    summary,
                    "Static",
                    "",
                    STATIC_LITERAL | STATIC_NOTIFY | STATIC_ELLIPSIS,
                ),
                (edit, "Button", self.tr("Bearbeiten…", "Edit…"), button),
            ] {
                self.controls[id] = win::control(
                    self.hwnd,
                    (CONTROL_ID + id) as i32,
                    class,
                    text,
                    style,
                    false,
                );
            }
        }
    }

    pub(super) unsafe fn set_up_file_tips(&mut self) {
        let tooltip = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            null(),
            WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            self.editor_window,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        self.file_tip = tooltip;
        win::tooltip_theme(tooltip, self.theme.dark);
        for kind in LISTS {
            let mut empty = [0u16];
            let tool = self.file_tool(kind, empty.as_mut_ptr());
            SendMessageW(
                tooltip,
                TTM_ADDTOOLW,
                0,
                (&tool as *const TTTOOLINFOW) as isize,
            );
        }
        let mut copy = wide(self.tr("Befehl kopieren", "Copy command"));
        let tool = self.copy_tool(copy.as_mut_ptr());
        SendMessageW(
            tooltip,
            TTM_ADDTOOLW,
            0,
            (&tool as *const TTTOOLINFOW) as isize,
        );
        SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, 0, (520 * self.dialog_fonts.dpi / 96) as isize);
    }

    fn file_tool(&self, kind: FileList, text: *mut u16) -> TTTOOLINFOW {
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: self.controls[EDITOR_VIEWPORT],
            uId: self.controls[kind.ids()[1]] as usize,
            lpszText: text,
            ..Default::default()
        }
    }

    pub(super) unsafe fn layout_file_list(
        &self,
        layout: &mut Layout<'_>,
        kind: FileList,
        x: i32,
        y: i32,
        width: i32,
    ) -> i32 {
        let [label, summary, edit] = kind.ids();
        let field_x = x + self.label_width.get() + FIELD_GAP;
        let bottom = layout.grid_label(label, x, y);
        let line_top = y + (EDITOR_FIELD_HEIGHT - self.dialog_fonts.normal_line_height).max(0) / 2;
        layout.place(
            summary,
            field_x,
            line_top,
            (x + width - 116 - field_x).max(40),
            self.dialog_fonts.normal_line_height,
        );
        layout.place(edit, x + width - 108, y - 1, 108, 28);
        bottom.max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP + 2
    }

    pub(super) unsafe fn open_file_lists(&mut self, job: &Job) {
        for (kind, entries) in LISTS.into_iter().zip([
            &job.patterns,
            &job.excluded_folders,
            &job.advanced.excluded_files,
        ]) {
            self.file_lists[kind as usize].clone_from(entries);
            self.refresh_file_summary(kind);
        }
    }

    pub(super) fn file_entries(&self, kind: FileList) -> Vec<String> {
        self.file_lists[kind as usize].clone()
    }

    pub(super) fn file_list_empty(&self, id: usize) -> bool {
        LISTS
            .into_iter()
            .find(|kind| kind.ids()[1] == id)
            .is_some_and(|kind| self.file_lists[kind as usize].is_empty())
    }

    unsafe fn refresh_file_summary(&self, kind: FileList) {
        let entries = &self.file_lists[kind as usize];
        let count = entries.len();
        let amount = match (kind, count, self.lang) {
            (Patterns, 0, _) => self.tr("Alle Dateien", "All files").to_owned(),
            (_, 0, _) => self.tr("Keine", "None").to_owned(),
            (Patterns, count, Lang::De) => format!("{count} Muster"),
            (Patterns, 1, Lang::En) => "1 pattern".to_owned(),
            (Patterns, count, Lang::En) => format!("{count} patterns"),
            (Folders, count, Lang::De) => format!("{count} Ordner"),
            (Folders, 1, Lang::En) => "1 folder".to_owned(),
            (Folders, count, Lang::En) => format!("{count} folders"),
            (ExcludedFiles, 1, Lang::De) => "1 Datei".to_owned(),
            (ExcludedFiles, count, Lang::De) => format!("{count} Dateien"),
            (ExcludedFiles, 1, Lang::En) => "1 file".to_owned(),
            (ExcludedFiles, count, Lang::En) => format!("{count} files"),
        };
        let text = if count == 0 {
            amount
        } else {
            format!("{amount}  ·  {}", entries.join(", "))
        };
        self.set_changed(kind.ids()[1], &text);
        let mut tip = wide(&entries.join("\r\n"));
        let tool = self.file_tool(kind, tip.as_mut_ptr());
        SendMessageW(
            self.file_tip,
            TTM_UPDATETIPTEXTW,
            0,
            (&tool as *const TTTOOLINFOW) as isize,
        );
    }

    unsafe fn edit_file_list(&mut self, kind: FileList) {
        let tr = |de, en| self.tr(de, en);
        let spec = win::ListSpec {
            title: match kind {
                Patterns => tr("Dateimuster", "File patterns"),
                Folders => tr("Ordner ausschließen", "Exclude folders"),
                ExcludedFiles => tr("Dateien ausschließen", "Exclude files"),
            },
            pick: if matches!(kind, Folders) {
                tr("Ordner auswählen…", "Select folders…")
            } else {
                tr("Dateien auswählen…", "Select files…")
            },
            enter: tr("Name eingeben…", "Enter name…"),
            edit: tr("Bearbeiten…", "Edit…"),
            remove: tr("Entfernen", "Remove"),
            apply: tr("Übernehmen", "Apply"),
            cancel: tr("Abbrechen", "Cancel"),
            add: tr("Hinzufügen", "Add"),
            change: tr("Ändern", "Change"),
            enter_title: tr("Name eingeben", "Enter name"),
            edit_title: tr("Eintrag bearbeiten", "Edit entry"),
            field: match kind {
                Patterns => tr("Dateiname oder Muster", "File name or pattern"),
                Folders => tr("Ordnername oder Pfad", "Folder name or path"),
                ExcludedFiles => tr("Dateiname, Pfad oder Muster", "File name, path, or pattern"),
            },
            hint: match kind {
                Patterns => tr(
                    "Namen und Muster wie \"*.docx\" gelten für Dateien in jeder Tiefe.\r\nOhne Einträge kopiert der Auftrag alle Dateien.\r\nMehrfachauswahl mit Strg und Umschalt.",
                    "Names and patterns like \"*.docx\" apply to files at any depth.\r\nWithout entries, the job copies all files.\r\nSelect several with Ctrl and Shift.",
                ),
                Folders => tr(
                    "Ein Name wie \"node_modules\" gilt in jeder Tiefe, ein vollständiger Pfad nur für diesen Ordner.\r\nMehrfachauswahl mit Strg und Umschalt.",
                    "A name like \"node_modules\" applies at any depth, a full path only to that folder.\r\nSelect several with Ctrl and Shift.",
                ),
                ExcludedFiles => tr(
                    "Ein Name oder Muster wie \"*.tmp\" gilt in jeder Tiefe, ein vollständiger Pfad nur für diese Datei.\r\nMehrfachauswahl mit Strg und Umschalt.",
                    "A name or pattern like \"*.tmp\" applies at any depth, a full path only to that file.\r\nSelect several with Ctrl and Shift.",
                ),
            },
            folders: matches!(kind, Folders),
            names_only: matches!(kind, Patterns),
            start: win::text(self.controls[FROM_EDIT]).trim().to_owned(),
            dark: self.theme.dark,
        };
        if let Some(entries) =
            win::edit_list(self.editor_window, &spec, &self.file_lists[kind as usize])
        {
            self.file_lists[kind as usize] = entries;
            self.refresh_file_summary(kind);
        }
        SetFocus(self.controls[kind.ids()[2]]);
    }

    pub(super) unsafe fn file_list_command(&mut self, id: usize, notification: i32) -> bool {
        let Some(kind) = LISTS.into_iter().find(|kind| kind.ids()[2] == id) else {
            return false;
        };
        if notification == BN_CLICKED as i32 {
            self.edit_file_list(kind);
        }
        true
    }
}
