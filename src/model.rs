// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::job_options::{JobOptions, Junctions, Switch};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub fn system() -> Self {
        if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 7 {
            Self::De
        } else {
            Self::En
        }
    }

    pub fn text<'a>(self, de: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::De => de,
            Self::En => en,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Windows,
    German,
    English,
}

impl Language {
    pub const OPTIONS: [Self; 3] = [Self::Windows, Self::German, Self::English];

    pub fn resolve(self) -> Lang {
        match self {
            Self::Windows => Lang::system(),
            Self::German => Lang::De,
            Self::English => Lang::En,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    Windows,
    Light,
    Dark,
}

impl Appearance {
    pub const OPTIONS: [Self; 3] = [Self::Windows, Self::Light, Self::Dark];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub language: Language,
    pub appearance: Appearance,
    pub auto_start: bool,
    pub auto_minimized: bool,
    pub close_after_run: bool,
    pub close_only_automatic: bool,
    pub console_minimized: bool,
    pub console_background: u8,
    pub console_text: u8,
    pub minimize_to_tray: bool,
    pub log_days: u16,
    pub menu_bar: bool,
    pub update_auto: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::default(),
            appearance: Appearance::default(),
            auto_start: false,
            auto_minimized: false,
            close_after_run: false,
            close_only_automatic: false,
            console_minimized: false,
            console_background: 0,
            console_text: 7,
            minimize_to_tray: false,
            log_days: 30,
            menu_bar: false,
            update_auto: false,
        }
    }
}

impl Preferences {
    pub const LOG_DAYS: [u16; 4] = [0, 7, 30, 90];

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Copy,
    Mirror,
    Purge,
    MoveFiles,
    MoveTree,
}

impl Mode {
    pub fn removes_extras(self) -> bool {
        matches!(self, Self::Mirror | Self::Purge)
    }

    pub fn moves_source(self) -> bool {
        matches!(self, Self::MoveFiles | Self::MoveTree)
    }

    pub fn move_warning(self, lang: Lang) -> Option<&'static str> {
        match self {
            Self::MoveFiles => Some(lang.text(
                "Verschobene Dateien werden aus der Quelle entfernt.",
                "Moved files are removed from the source.",
            )),
            Self::MoveTree => Some(lang.text(
                "Verschieben entfernt übertragene Dateien und leere Ordner aus der Quelle.",
                "Moving removes transferred files and empty folders from the source.",
            )),
            _ => None,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Copy => lang.text("Kopieren", "Copy"),
            Self::Mirror => lang.text("Spiegeln", "Mirror"),
            Self::Purge => lang.text("Ziel bereinigen", "Purge destination"),
            Self::MoveFiles => lang.text("Dateien verschieben", "Move files"),
            Self::MoveTree => lang.text("Dateien und Ordner verschieben", "Move files and folders"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Folders {
    Top,
    NonEmpty,
    #[default]
    All,
}

impl Folders {
    pub const OPTIONS: [Self; 3] = [Self::Top, Self::NonEmpty, Self::All];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Top => lang.text("Nur oberster Ordner", "Top folder only"),
            Self::NonEmpty => lang.text("Nur nicht leere Ordner", "Non-empty folders only"),
            Self::All => lang.text("Einschließlich leerer Ordner", "Including empty folders"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub root_approval: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub name: String,
    pub source: String,
    pub target: String,
    pub mode: Mode,
    pub folders: Folders,
    pub patterns: Vec<String>,
    pub excluded_folders: Vec<String>,
    pub create_target: bool,
    pub retries: u32,
    pub delay: u32,
    pub checked: bool,
    #[serde(default, skip_serializing_if = "Advanced::is_default")]
    pub advanced: Advanced,
}

pub const MAX_BYTES: u64 = i64::MAX as u64;
const MIB: u64 = 1024 * 1024;

macro_rules! stored_size {
    ($module:ident, $mib:ident, $bytes:ident) => {
        mod $module {
            use super::MIB;
            use serde::{Deserialize, Deserializer, Serialize, Serializer};

            #[derive(Default, Serialize, Deserialize)]
            struct Limits {
                #[serde(default, skip_serializing_if = "Option::is_none")]
                $mib: Option<u64>,
                #[serde(default, skip_serializing_if = "Option::is_none")]
                $bytes: Option<u64>,
            }

            pub fn serialize<S: Serializer>(
                value: &Option<u64>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                let mut limits = Limits::default();
                if let Some(bytes) = *value {
                    if bytes % MIB == 0 {
                        limits.$mib = Some(bytes / MIB);
                    } else {
                        limits.$bytes = Some(bytes);
                    }
                }
                limits.serialize(serializer)
            }

            pub fn deserialize<'de, D: Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<u64>, D::Error> {
                let limits = Limits::deserialize(deserializer)?;
                if let Some(mib) = limits.$mib {
                    let bytes = mib.checked_mul(MIB).ok_or_else(|| {
                        <D::Error as serde::de::Error>::custom("File size overflow")
                    })?;
                    if limits.$bytes.is_some_and(|exact| exact != bytes) {
                        return Err(serde::de::Error::custom("Conflicting file sizes"));
                    }
                    Ok(Some(bytes))
                } else {
                    Ok(limits.$bytes)
                }
            }
        }
    };
}

stored_size!(minimum_size, min_mib, min_bytes);
stored_size!(maximum_size, max_mib, max_bytes);

fn new_id() -> String {
    use std::hash::{BuildHasher, RandomState};
    let random = RandomState::new();
    format!("{:016x}{:016x}", random.hash_one(0u8), random.hash_one(1u8))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Advanced {
    pub excluded_files: Vec<String>,
    #[serde(flatten, with = "minimum_size")]
    pub min_bytes: Option<u64>,
    #[serde(flatten, with = "maximum_size")]
    pub max_bytes: Option<u64>,
    pub max_age_days: Option<u16>,
    pub levels: Option<u32>,
    pub skip_older: bool,
    pub fat_times: bool,
    pub dst: bool,
    pub file_security: bool,
    pub directory_times: bool,
    pub restartable: bool,
    pub threads: Option<u16>,
    pub unbuffered: bool,
    pub compress: bool,
    pub detail_log: bool,
    pub verbose_log: bool,
    #[serde(skip_serializing_if = "JobOptions::is_default")]
    pub extra: JobOptions,
}

impl Advanced {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Job {
    fn default() -> Self {
        Self {
            id: new_id(),
            root_approval: String::new(),
            note: String::new(),
            name: String::new(),
            source: String::new(),
            target: String::new(),
            mode: Mode::Copy,
            folders: Folders::All,
            patterns: Vec::new(),
            excluded_folders: Vec::new(),
            create_target: true,
            retries: 2,
            delay: 3,
            checked: true,
            advanced: Advanced::default(),
        }
    }
}

fn undated(template: &str) -> String {
    let path = template.replace('/', "\\");
    let (folders, file) = path.rsplit_once('\\').unwrap_or(("", &path));
    let mut parts: Vec<String> = folders
        .split('\\')
        .take_while(|folder| !folder.contains("{date}"))
        .map(str::to_owned)
        .collect();
    let mut name = file.replace("({date})", "{date}").replace("[{date}]", "{date}");
    let mut date_first = false;
    while let Some((before, after)) = name.split_once("{date}") {
        let before = if after.is_empty() || after.starts_with([' ', '-', '_', '.', ')', ']']) {
            before.trim_end_matches([' ', '-', '_', '.'])
        } else {
            before
        };
        date_first |= before.is_empty();
        let after = if before.is_empty() || before.ends_with(['(', '[']) {
            after.trim_start_matches([' ', '-', '_'])
        } else {
            after
        };
        name = format!("{before}{after}");
    }
    if name.is_empty() {
        name.push_str("{job}");
    } else if let Some(rest) = name.strip_prefix('.').filter(|_| date_first) {
        name = if rest.contains('.') || rest.contains("{job}") {
            rest.to_owned()
        } else {
            format!("{{job}}{name}")
        };
    }
    parts.push(name);
    parts.join("\\")
}

impl Job {
    pub(crate) fn for_log_date(
        &self,
        date: &str,
        lang: Lang,
    ) -> Result<std::borrow::Cow<'_, Self>, String> {
        let Some((key, template)) = crate::job_options::EXTERNAL_LOGS
            .into_iter()
            .find_map(|key| self.advanced.extra.value(key).map(|value| (key, value)))
        else {
            return Ok(std::borrow::Cow::Borrowed(self));
        };
        if !template.contains("{job}") && !template.contains("{date}") {
            return Ok(std::borrow::Cow::Borrowed(self));
        }
        let name: String = self
            .name
            .chars()
            .map(|ch| {
                if ch.is_control() || r#"\/:*?"<>|{}"#.contains(ch) {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
        let name = name.trim_matches([' ', '.']);
        let name = if name.is_empty() { "_" } else { name };
        let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(*prefix).is_some_and(|tail| {
                ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"].contains(&tail)
            })
        });
        let name = if reserved {
            format!("_{name}")
        } else {
            name.to_owned()
        };
        let path = template.replace("{date}", date).replace("{job}", &name);
        let mut job = self.clone();
        job.advanced.extra.set(key, Some(&path), lang)?;
        Ok(std::borrow::Cow::Owned(job))
    }

    pub(crate) fn for_undated_log(&self, lang: Lang) -> Result<std::borrow::Cow<'_, Self>, String> {
        let dated = crate::job_options::EXTERNAL_LOGS.into_iter().find_map(|key| {
            self.advanced
                .extra
                .value(key)
                .filter(|template| template.contains("{date}"))
                .map(|template| (key, undated(template)))
        });
        let Some((key, template)) = dated else {
            return self.for_log_date("", lang);
        };
        let mut job = self.clone();
        job.advanced.extra.set(key, Some(&template), lang)?;
        Ok(std::borrow::Cow::Owned(job.for_log_date("", lang)?.into_owned()))
    }

    pub fn duplicate(&self) -> Self {
        Self {
            id: new_id(),
            root_approval: String::new(),
            ..self.clone()
        }
    }

    pub fn has_additional_effects(&self) -> bool {
        self.mode.removes_extras()
            || self.mode.moves_source()
            || self.changes_permissions()
            || self.advanced.extra.has(Switch::ArchiveReset)
            || self.advanced.extra.has(Switch::SaveRetries)
    }

    pub fn changes_permissions(&self) -> bool {
        self.advanced
            .extra
            .value(Switch::CopyFlags)
            .map_or(self.advanced.file_security, |flags| {
                flags.contains(['S', 'O', 'U'])
            })
    }

    pub fn validate(&self, lang: Lang) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(lang
                .text("Bitte einen Auftragsnamen eingeben.", "Enter a job name.")
                .into());
        }
        if !crate::engine::is_folder_path(&self.source)
            || !crate::engine::is_folder_path(&self.target)
        {
            return Err(lang.text("Bitte vollständige Quell- und Zielpfade eingeben, etwa C:\\Daten oder \\\\Server\\Freigabe.", "Enter full source and destination paths, such as C:\\Data or \\\\Server\\Share.").into());
        }
        if self.patterns.iter().any(|token| !valid_pattern(token))
            || self.advanced.excluded_files.iter().any(|token| {
                !valid_pattern(token)
                    && !(crate::engine::is_folder_path(token)
                        && Path::new(token).file_name().is_some())
            })
            || self
                .excluded_folders
                .iter()
                .any(|token| !valid_pattern(token) && !crate::engine::is_folder_path(token))
        {
            return Err(lang.text("Bei Dateimustern bitte Namen oder Muster eingeben.\r\nAusschlüsse erlauben auch vollständige Pfade.", "Enter names or wildcards for file patterns.\r\nExclusions also accept full paths.").into());
        }
        if self.retries > i32::MAX as u32 || self.delay > i32::MAX as u32 {
            return Err(lang
                .text(
                    "Wiederholungen und Wartezeit müssen zwischen 0 und 2147483647 liegen.",
                    "Retries and wait time must be between 0 and 2147483647.",
                )
                .into());
        }
        let options = &self.advanced;
        if options.min_bytes.is_some_and(|value| value > MAX_BYTES)
            || options
                .max_bytes
                .is_some_and(|value| !(1..=MAX_BYTES).contains(&value))
            || matches!((options.min_bytes, options.max_bytes), (Some(min), Some(max)) if min > max)
        {
            return Err(lang.text("Bitte die Dateigrößen prüfen.\r\nDie Höchstgröße muss positiv sein und darf die Mindestgröße nicht unterschreiten.", "Check the file sizes.\r\nThe maximum must be positive and at least as large as the minimum.").into());
        }
        if options
            .max_age_days
            .is_some_and(|value| !(1..=1899).contains(&value))
        {
            return Err(lang
                .text(
                    "Das Höchstalter muss zwischen 1 und 1899 Tagen liegen.",
                    "The maximum age must be between 1 and 1899 days.",
                )
                .into());
        }
        if let Some(levels) = options.levels {
            if levels == 0 || levels > i32::MAX as u32 {
                return Err(lang
                    .text(
                        "Bitte eine gültige Anzahl von Ordnerebenen eingeben.",
                        "Enter a valid number of folder levels.",
                    )
                    .into());
            }
            if self.mode == Mode::Mirror || self.folders == Folders::Top {
                return Err(lang
                    .text(
                        "Die Ordnertiefe lässt sich beim Kopieren mit Unterordnern begrenzen.",
                        "Folder depth can be limited when copying with subfolders.",
                    )
                    .into());
            }
        }
        if options
            .threads
            .is_some_and(|value| !(1..=128).contains(&value))
        {
            return Err(lang
                .text(
                    "Für parallele Kopiervorgänge bitte eine Zahl von 1 bis 128 eingeben.",
                    "Enter a number from 1 to 128 for parallel copies.",
                )
                .into());
        }
        let extra = &options.extra;
        if options.threads.is_some() && extra.has(Switch::PacketGap) {
            return Err(lang.text(
                "Der Paketabstand /IPG ist mit parallelen Kopiervorgängen /MT nicht kombinierbar.",
                "The packet gap /IPG cannot be combined with parallel copies /MT.",
            ).into());
        }
        extra.validate(lang)?;
        if self.mode.moves_source()
            && (extra.has(Switch::Create)
                || extra
                    .value(Switch::CopyFlags)
                    .is_some_and(|flags| !flags.contains('D')))
        {
            return Err(lang.text(
                "Verschieben erfordert Dateidaten in /COPY und lässt sich nicht mit /CREATE kombinieren.",
                "Moving requires file data in /COPY and cannot be combined with /CREATE.",
            ).into());
        }
        if self.mode.moves_source()
            && extra
                .value(Switch::CopyFlags)
                .is_some_and(|flags| flags.contains('X'))
            && !extra.has(Switch::Backup)
            && !extra.has(Switch::BackupFallback)
        {
            return Err(lang.text(
                "Beim Verschieben würde /COPY:X zusätzliche NTFS-Datenströme mit dem Original löschen.\r\nBitte X aus /COPY entfernen.",
                "When moving, /COPY:X would delete alternate NTFS data streams with the original file.\r\nRemove X from /COPY.",
            ).into());
        }
        if options.restartable && (extra.has(Switch::Backup) || extra.has(Switch::BackupFallback)) {
            return Err(lang
                .text(
                    "Bitte nur einen Übertragungsmodus aus /Z, /B und /ZB wählen.",
                    "Choose one transfer mode from /Z, /B, and /ZB.",
                )
                .into());
        }
        if self.has_additional_effects() && (extra.has(Switch::Hours) || extra.has(Switch::WaitForShare))
        {
            return Err(lang.text(
                "Dieser Auftrag muss sofort starten.\r\nBitte /RH und /TBD entfernen.",
                "This job must start immediately.\r\nRemove /RH and /TBD.",
            ).into());
        }
        if self.has_additional_effects() && extra.junctions != Junctions::ExcludeAll {
            return Err(lang.text(
                "Für diesen Auftrag bitte alle Abzweigungspunkte ausschließen (/XJ).",
                "Exclude all junction points for this job (/XJ).",
            ).into());
        }
        Ok(())
    }
}

pub fn valid_pattern(token: &str) -> bool {
    !token.trim().is_empty()
        && token != "."
        && token != ".."
        && !token
            .chars()
            .any(|c| c.is_control() || "\\/:\"<>|".contains(c))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Completed,
    Skipped,
    Failed,
    Aborted,
}

impl Outcome {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Completed => lang.text("Abgeschlossen", "Completed"),
            Self::Skipped => lang.text("Übersprungen", "Skipped"),
            Self::Failed => lang.text("Fehlgeschlagen", "Failed"),
            Self::Aborted => lang.text("Abgebrochen", "Canceled"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub job_id: String,
    pub source: String,
    pub target: String,
    pub time: String,
    pub name: String,
    pub outcome: Outcome,
    pub detail: String,
    pub seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    pub copied: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub counts_unknown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced: Option<u64>,
    pub deleted: u64,
    pub failed: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
}
