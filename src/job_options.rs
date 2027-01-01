// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::model::Lang;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Filters,
    Comparison,
    Metadata,
    Transfer,
    Retry,
    Logging,
}

impl Group {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Filters => lang.text("Dateiauswahl", "File selection"),
            Self::Comparison => lang.text("Vergleich", "Comparison"),
            Self::Metadata => lang.text("Metadaten", "Metadata"),
            Self::Transfer => lang.text("Übertragung", "Transfer"),
            Self::Retry => lang.text("Wiederholungen", "Retries"),
            Self::Logging => lang.text("Protokoll", "Logging"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Toggle,
    Value(ValueFormat),
}

impl Kind {
    pub fn hint(self, lang: Lang) -> &'static str {
        match self {
            Self::Toggle => "",
            Self::Value(ValueFormat::Attributes(letters)) => letters,
            Self::Value(ValueFormat::Age) => {
                lang.text("Tage (0–1899) oder JJJJMMTT", "Days (0–1899) or YYYYMMDD")
            }
            Self::Value(ValueFormat::Hours) => lang.text("Uhrzeit (HHMM-HHMM)", "Time (HHMM-HHMM)"),
            Self::Value(ValueFormat::Milliseconds) => lang.text("Millisekunden", "Milliseconds"),
            Self::Value(ValueFormat::LogPath) => lang.text(
                "Vollständiger Pfad zur Protokolldatei",
                "Full log file path",
            ),
        }
    }

    fn normalized(self, input: &str) -> Option<String> {
        let input = input.trim();
        match self {
            Self::Toggle => input.is_empty().then(String::new),
            Self::Value(ValueFormat::Attributes(letters)) => {
                let input = input.to_ascii_uppercase();
                if input.is_empty() || !input.bytes().all(|ch| letters.as_bytes().contains(&ch)) {
                    return None;
                }
                Some(letters.chars().filter(|ch| input.contains(*ch)).collect())
            }
            Self::Value(ValueFormat::Age) => normalize_age(input),
            Self::Value(ValueFormat::Hours) => {
                let (from, to) = input.split_once('-')?;
                (from != to && valid_time(from) && valid_time(to)).then(|| input.to_owned())
            }
            Self::Value(ValueFormat::Milliseconds) => decimal(input)
                .and_then(|value| i32::try_from(value).ok())
                .map(|value| value.to_string()),
            Self::Value(ValueFormat::LogPath) => (crate::engine::is_folder_path(input)
                && !input.ends_with(['\\', '/', '.'])
                && Path::new(input).file_name().is_some())
            .then(|| input.to_owned()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueFormat {
    Attributes(&'static str),
    Age,
    Hours,
    Milliseconds,
    LogPath,
}

fn decimal(input: &str) -> Option<u32> {
    if input.is_empty() || !input.bytes().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    input.parse().ok()
}

fn normalize_age(input: &str) -> Option<String> {
    let value = decimal(input)?;
    if value < 1900 {
        return Some(value.to_string());
    }
    if input.len() != 8 {
        return None;
    }
    let year = value / 10000;
    let month = value / 100 % 100;
    let day = value % 100;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    };
    (year >= 1601 && (1..=days).contains(&day)).then(|| input.to_owned())
}

fn valid_time(input: &str) -> bool {
    input.len() == 4 && decimal(input).is_some_and(|time| time / 100 < 24 && time % 100 < 60)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Switch {
    ArchiveOnly,
    ArchiveReset,
    IncludeAttributes,
    ExcludeAttributes,
    MinAge,
    MaxAge,
    MinLastAccess,
    MaxLastAccess,
    ExcludeChanged,
    ExcludeNewer,
    ExcludeLonely,
    ExcludeExtra,
    IncludeSame,
    IncludeTweaked,
    AddAttributes,
    RemoveAttributes,
    CopyFlags,
    DirectoryCopyFlags,
    Create,
    Backup,
    BackupFallback,
    PacketGap,
    CopyLinks,
    Hours,
    PerFile,
    SaveRetries,
    WaitForShare,
    ReportExtras,
    ReportTimestamps,
    ReportFullPaths,
    ReportBytes,
    HideSizes,
    HideClasses,
    HideFiles,
    HideDirectories,
    HideProgress,
    ReportEta,
    Tee,
    HideHeader,
    HideSummary,
    Log,
    AppendLog,
    UnicodeLog,
    AppendUnicodeLog,
}

impl Switch {
    pub fn spec(self) -> &'static SwitchSpec {
        SWITCHES.iter().find(|spec| spec.key == self).unwrap()
    }
}

pub struct SwitchSpec {
    pub key: Switch,
    pub flag: &'static str,
    pub group: Group,
    pub kind: Kind,
    de: &'static str,
    en: &'static str,
    preview: bool,
}

impl SwitchSpec {
    const fn new(
        key: Switch,
        flag: &'static str,
        group: Group,
        kind: Kind,
        de: &'static str,
        en: &'static str,
    ) -> Self {
        Self {
            key,
            flag,
            group,
            kind,
            de,
            en,
            preview: true,
        }
    }

    const fn run_only(mut self) -> Self {
        self.preview = false;
        self
    }

    pub fn label(&self, lang: Lang) -> &'static str {
        lang.text(self.de, self.en)
    }

    fn value_error(&self, lang: Lang) -> String {
        if self.kind == Kind::Toggle {
            return format!(
                "{} {}",
                self.flag,
                lang.text("erwartet keinen Wert.", "takes no value.")
            );
        }
        format!(
            "{} {} {}",
            lang.text("Ungültiger Wert für", "Invalid value for"),
            self.flag,
            self.kind.hint(lang)
        )
    }
}

use Group::{Comparison, Filters, Logging, Metadata, Retry, Transfer};
use Kind::{Toggle, Value};
use Switch::*;
use ValueFormat::{Age, Attributes, LogPath, Milliseconds};

const ALL_ATTRIBUTES: &str = "RASHCNETO";
const ADD_ATTRIBUTES: &str = "RASHCNET";

#[rustfmt::skip]
pub const SWITCHES: &[SwitchSpec] = &[
    SwitchSpec::new(ArchiveOnly, "/A", Filters, Toggle,
        "Nur Dateien mit Archivattribut kopieren", "Copy only files with the archive attribute"),
    SwitchSpec::new(ArchiveReset, "/M", Filters, Toggle,
        "Dateien mit Archivattribut kopieren und Attribut zurücksetzen", "Copy files with the archive attribute and clear it"),
    SwitchSpec::new(IncludeAttributes, "/IA", Filters, Value(Attributes(ALL_ATTRIBUTES)),
        "Dateien nach Attributen auswählen", "Include files by attribute"),
    SwitchSpec::new(ExcludeAttributes, "/XA", Filters, Value(Attributes(ALL_ATTRIBUTES)),
        "Dateien nach Attributen ausschließen", "Exclude files by attribute"),
    SwitchSpec::new(MinAge, "/MINAGE", Filters, Value(Age),
        "Mindestalter seit letzter Änderung", "Minimum age since last modification"),
    SwitchSpec::new(MaxAge, "/MAXAGE", Filters, Value(Age),
        "Höchstalter seit letzter Änderung mit Datum oder Tagen", "Maximum age since last modification by date or days"),
    SwitchSpec::new(MinLastAccess, "/MINLAD", Filters, Value(Age),
        "Mindestalter seit letztem Zugriff", "Minimum age since last access"),
    SwitchSpec::new(MaxLastAccess, "/MAXLAD", Filters, Value(Age),
        "Höchstalter seit letztem Zugriff", "Maximum age since last access"),
    SwitchSpec::new(ExcludeChanged, "/XC", Comparison, Toggle,
        "Dateien mit gleichem Zeitstempel und anderer Größe überspringen", "Skip files with the same timestamp and a different size"),
    SwitchSpec::new(ExcludeNewer, "/XN", Comparison, Toggle,
        "Neuere Quelldateien überspringen", "Skip newer source files"),
    SwitchSpec::new(ExcludeLonely, "/XL", Comparison, Toggle,
        "Einträge ausschließen, die nur in der Quelle vorhanden sind", "Exclude items present only in the source"),
    SwitchSpec::new(ExcludeExtra, "/XX", Comparison, Toggle,
        "Einträge ausschließen, die nur im Ziel vorhanden sind", "Exclude items present only in the destination"),
    SwitchSpec::new(IncludeSame, "/IS", Comparison, Toggle,
        "Gleiche Dateien erneut kopieren", "Copy identical files again"),
    SwitchSpec::new(IncludeTweaked, "/IT", Comparison, Toggle,
        "Dateien mit abweichenden Attributen einbeziehen", "Include files with different attributes"),
    SwitchSpec::new(AddAttributes, "/A+", Metadata, Value(Attributes(ADD_ATTRIBUTES)),
        "Dateiattribute im Ziel setzen", "Set file attributes in the destination"),
    SwitchSpec::new(RemoveAttributes, "/A-", Metadata, Value(Attributes(ALL_ATTRIBUTES)),
        "Dateiattribute im Ziel entfernen", "Clear file attributes in the destination"),
    SwitchSpec::new(CopyFlags, "/COPY", Metadata, Value(Attributes("DATSOUX")),
        "Zu übertragende Dateieigenschaften", "File properties to copy"),
    SwitchSpec::new(DirectoryCopyFlags, "/DCOPY", Metadata, Value(Attributes("DATEX")),
        "Zu übertragende Ordnereigenschaften", "Folder properties to copy"),
    SwitchSpec::new(Create, "/CREATE", Transfer, Toggle,
        "Ordnerstruktur mit leeren Dateien erstellen", "Create the folder tree with empty files"),
    SwitchSpec::new(Backup, "/B", Transfer, Toggle,
        "Im Sicherungsmodus kopieren", "Copy in backup mode"),
    SwitchSpec::new(BackupFallback, "/ZB", Transfer, Toggle,
        "Fortsetzbar kopieren, bei Zugriffssperre im Sicherungsmodus", "Resume transfers and switch to backup mode if access is denied"),
    SwitchSpec::new(PacketGap, "/IPG", Transfer, Value(Milliseconds),
        "Abstand zwischen Datenpaketen", "Inter-packet gap").run_only(),
    SwitchSpec::new(CopyLinks, "/SL", Transfer, Toggle,
        "Symbolische Links als Links kopieren", "Copy symbolic links as links"),
    SwitchSpec::new(Hours, "/RH", Transfer, Value(ValueFormat::Hours),
        "Kopieren auf ein Zeitfenster begrenzen", "Limit copying to a time window").run_only(),
    SwitchSpec::new(PerFile, "/PF", Transfer, Toggle,
        "Zeitfenster für jede Datei prüfen", "Check the time window for each file").run_only(),
    SwitchSpec::new(SaveRetries, "/REG", Retry, Toggle,
        "Wiederholungen und Wartezeit als Vorgaben speichern", "Save retry count and wait time as defaults").run_only(),
    SwitchSpec::new(WaitForShare, "/TBD", Retry, Toggle,
        "Auf nicht verfügbare Netzwerkfreigabe warten", "Wait for an unavailable network share").run_only(),
    SwitchSpec::new(ReportExtras, "/X", Logging, Toggle,
        "Alle zusätzlichen Zieleinträge melden", "Report all extra destination items").run_only(),
    SwitchSpec::new(ReportTimestamps, "/TS", Logging, Toggle,
        "Zeitstempel der Quelldateien ausgeben", "Print source file timestamps").run_only(),
    SwitchSpec::new(ReportFullPaths, "/FP", Logging, Toggle,
        "Vollständige Dateipfade ausgeben", "Print full file paths").run_only(),
    SwitchSpec::new(ReportBytes, "/BYTES", Logging, Toggle,
        "Dateigrößen in Byte ausgeben", "Print file sizes in bytes").run_only(),
    SwitchSpec::new(HideSizes, "/NS", Logging, Toggle,
        "Dateigrößen ausblenden", "Omit file sizes").run_only(),
    SwitchSpec::new(HideClasses, "/NC", Logging, Toggle,
        "Dateiklassen ausblenden", "Omit file classes").run_only(),
    SwitchSpec::new(HideFiles, "/NFL", Logging, Toggle,
        "Dateinamen ausblenden", "Omit file names").run_only(),
    SwitchSpec::new(HideDirectories, "/NDL", Logging, Toggle,
        "Ordnernamen ausblenden", "Omit folder names").run_only(),
    SwitchSpec::new(HideProgress, "/NP", Logging, Toggle,
        "Fortschrittsanzeige ausblenden", "Omit the progress display").run_only(),
    SwitchSpec::new(ReportEta, "/ETA", Logging, Toggle,
        "Geschätzte verbleibende Zeit ausgeben", "Print the estimated time remaining").run_only(),
    SwitchSpec::new(Tee, "/TEE", Logging, Toggle,
        "Zusätzlich auf der Konsole ausgeben", "Also write to the console").run_only(),
    SwitchSpec::new(HideHeader, "/NJH", Logging, Toggle,
        "Kopf des Auftragsprotokolls ausblenden", "Omit the job log header").run_only(),
    SwitchSpec::new(HideSummary, "/NJS", Logging, Toggle,
        "Zusammenfassung des Auftrags ausblenden", "Omit the job summary").run_only(),
    SwitchSpec::new(Log, "/LOG", Logging, Value(LogPath),
        "Protokolldatei schreiben", "Write a log file").run_only(),
    SwitchSpec::new(AppendLog, "/LOG+", Logging, Value(LogPath),
        "Protokoll an Datei anhängen", "Append to a log file").run_only(),
    SwitchSpec::new(UnicodeLog, "/UNILOG", Logging, Value(LogPath),
        "Unicode-Protokolldatei schreiben", "Write a Unicode log file").run_only(),
    SwitchSpec::new(AppendUnicodeLog, "/UNILOG+", Logging, Value(LogPath),
        "Unicode-Protokoll an Datei anhängen", "Append to a Unicode log file").run_only(),
];

pub const EXTERNAL_LOGS: [Switch; 4] = [Log, AppendLog, UnicodeLog, AppendUnicodeLog];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Junctions {
    #[default]
    ExcludeAll,
    ExcludeDirectories,
    ExcludeFiles,
    Follow,
}

impl Junctions {
    pub const OPTIONS: [Self; 4] = [
        Self::ExcludeAll,
        Self::ExcludeDirectories,
        Self::ExcludeFiles,
        Self::Follow,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::ExcludeAll => lang.text("Alle ausschließen", "Exclude all"),
            Self::ExcludeDirectories => lang.text("Ordner ausschließen", "Exclude directories"),
            Self::ExcludeFiles => lang.text("Dateien ausschließen", "Exclude files"),
            Self::Follow => lang.text("Allen folgen", "Follow all"),
        }
    }

    pub fn argument(self) -> Option<&'static str> {
        match self {
            Self::ExcludeAll => Some("/XJ"),
            Self::ExcludeDirectories => Some("/XJD"),
            Self::ExcludeFiles => Some("/XJF"),
            Self::Follow => None,
        }
    }

    fn is_default(&self) -> bool {
        matches!(self, Self::ExcludeAll)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct JobOptions {
    #[serde(skip_serializing_if = "Junctions::is_default")]
    pub junctions: Junctions,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    switches: BTreeMap<Switch, String>,
}

impl JobOptions {
    pub fn is_default(&self) -> bool {
        self.junctions.is_default() && self.switches.is_empty()
    }

    pub fn has(&self, key: Switch) -> bool {
        self.switches.contains_key(&key)
    }

    pub fn value(&self, key: Switch) -> Option<&str> {
        self.switches.get(&key).map(String::as_str)
    }

    pub fn external_log(&self) -> Option<&str> {
        EXTERNAL_LOGS.into_iter().find_map(|key| self.value(key))
    }

    pub fn set(&mut self, key: Switch, value: Option<&str>, lang: Lang) -> Result<(), String> {
        if let Some(value) = value {
            let spec = key.spec();
            let value = spec
                .kind
                .normalized(value)
                .ok_or_else(|| spec.value_error(lang))?;
            self.switches.insert(key, value);
        } else {
            self.switches.remove(&key);
        }
        Ok(())
    }

    pub fn validate(&self, lang: Lang) -> Result<(), String> {
        for (key, value) in &self.switches {
            let spec = key.spec();
            if spec.kind.normalized(value).as_ref() != Some(value) {
                return Err(spec.value_error(lang));
            }
        }
        for (first, second, error) in [
            (
                ArchiveOnly,
                ArchiveReset,
                lang.text("Bitte /A oder /M wählen.", "Choose /A or /M."),
            ),
            (
                Backup,
                BackupFallback,
                lang.text("Bitte /B oder /ZB wählen.", "Choose /B or /ZB."),
            ),
        ] {
            if self.has(first) && self.has(second) {
                return Err(error.into());
            }
        }
        if self.has(PerFile) && !self.has(Hours) {
            return Err(lang
                .text(
                    "/PF benötigt ein Zeitfenster (/RH).",
                    "/PF requires a time window (/RH).",
                )
                .into());
        }
        if EXTERNAL_LOGS
            .into_iter()
            .filter(|&key| self.has(key))
            .count()
            > 1
        {
            return Err(lang
                .text(
                    "Bitte einen Schalter für die Protokolldatei wählen.",
                    "Choose one log-file switch.",
                )
                .into());
        }
        Ok(())
    }

    pub fn switch_arguments(&self, preview: bool) -> impl Iterator<Item = String> + '_ {
        SWITCHES.iter().filter_map(move |spec| {
            let value = self.value(spec.key)?;
            if preview && !spec.preview {
                return None;
            }
            Some(match spec.kind {
                Kind::Toggle if preview && spec.key == ArchiveReset => "/A".to_owned(),
                Kind::Toggle => spec.flag.to_owned(),
                Kind::Value(_) => format!("{}:{value}", spec.flag),
            })
        })
    }
}
