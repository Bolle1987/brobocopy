// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

use crate::release_check;
pub use crate::release_check::{CheckError, Outcome};
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const HOST: &str = "github.com";
const OWNER: &str = "Bolle1987";
const FINGERPRINTS_URL: &str = "https://boll.digital/signatures/";
const PERIOD_S: i64 = 24 * 3600;

pub struct Texts {
    pub check: &'static str,
    pub automatic: &'static str,
    pub searching: &'static str,
    pub cancel: &'static str,
    pub offer_title: &'static str,
    offer: &'static str,
    click: &'static str,
    pub open: &'static str,
    pub later: &'static str,
    pub latest_title: &'static str,
    latest: &'static str,
    pub close: &'static str,
    failed_title: &'static str,
    fingerprint_link: &'static str,
    pub other_key_title: &'static str,
    pub other_key_note: &'static str,
    other_key: &'static str,
    offline: &'static str,
    unexpected: &'static str,
    invalid: &'static str,
    signature: &'static str,
    pub retry: &'static str,
}

static GERMAN: Texts = Texts {
    check: "Nach Updates suchen",
    automatic: "Automatisch nach Updates suchen",
    searching: "Suche nach einer neuen Version…",
    cancel: "Abbrechen",
    offer_title: "Neue Version verfügbar",
    offer: "{name} {new} ist verfügbar (installiert ist {current}).",
    click: "Klicken öffnet die Download-Seite.",
    open: "Download-Seite öffnen",
    later: "Später",
    latest_title: "Kein Update verfügbar",
    latest: "{name} {current} ist die neueste Version.",
    close: "Schließen",
    failed_title: "Suche nach Updates fehlgeschlagen",
    fingerprint_link: "Fingerabdruck manuell prüfen",
    other_key_note: "Die Versionsdatei meldet ein Update. Vor der Installation den Fingerabdruck prüfen.",
    other_key_title: "Anderer Signaturschlüssel",
    other_key: concat!(
        "Die Signatur ist gültig, aber der Schlüssel ist unbekannt. Das kann ein Schlüsselwechsel oder eine Manipulation sein.\n\n",
        "Auf GitHub gefunden\n{found}",
    ),
    offline: "Keine Verbindung zu raw.githubusercontent.com (WinHTTP-Fehler {code}).",
    unexpected: "Unerwartete Antwort von raw.githubusercontent.com (Status {code}).",
    invalid: "Die Versionsdatei ist ungültig.",
    signature: "Die Signatur der Versionsdatei konnte nicht bestätigt werden.",
    retry: "Erneut versuchen",
};

static ENGLISH: Texts = Texts {
    check: "Check for updates",
    automatic: "Check for updates automatically",
    searching: "Checking for a new version…",
    cancel: "Cancel",
    offer_title: "New version available",
    offer: "{name} {new} is available; {current} is installed.",
    click: "Click to open the download page.",
    open: "Open download page",
    later: "Later",
    latest_title: "No updates available",
    latest: "{name} {current} is the latest version.",
    close: "Close",
    failed_title: "Update check failed",
    fingerprint_link: "Check fingerprint manually",
    other_key_note: "The version file reports an update. Check the fingerprint before installing it.",
    other_key_title: "Different signing key",
    other_key: concat!(
        "The signature is valid, but the key is unknown. The publisher may have changed the key, or someone may have tampered with the files.\n\n",
        "Found on GitHub\n{found}",
    ),
    offline: "No connection to raw.githubusercontent.com (WinHTTP error {code}).",
    unexpected: "Unexpected response from raw.githubusercontent.com (status {code}).",
    invalid: "The version file is invalid.",
    signature: "The signature of the version file could not be verified.",
    retry: "Try again",
};

pub fn texts(german: bool) -> &'static Texts {
    if german { &GERMAN } else { &ENGLISH }
}

#[derive(Clone, Copy)]
pub struct Program {
    pub name: &'static str,
    pub repository: &'static str,
    pub version: &'static str,
}

impl Program {
    pub fn releases_url(&self) -> String {
        format!("https://{HOST}/{OWNER}/{}/releases", self.repository)
    }
}

impl Texts {
    pub fn offer(&self, program: Program, new: &str) -> String {
        self.offer.replace("{name}", program.name).replace("{new}", short(new)).replace("{current}", short(program.version))
    }

    pub fn note(&self, program: Program, new: &str) -> String {
        format!("{} {}", self.offer(program, new), self.click)
    }

    pub fn latest(&self, program: Program) -> String {
        self.latest.replace("{name}", program.name).replace("{current}", short(program.version))
    }

    pub fn fingerprint_link(&self, error: CheckError) -> Option<(&'static str, &'static str)> {
        matches!(error, CheckError::OtherKey(..)).then_some((self.fingerprint_link, FINGERPRINTS_URL))
    }

    pub fn failure(&self, error: CheckError) -> (&'static str, String) {
        let message = match error {
            CheckError::Connection(code) => self.offline.replace("{code}", &code.to_string()),
            CheckError::Response(code) => self.unexpected.replace("{code}", &code.to_string()),
            CheckError::Signature => self.signature.to_owned(),
            CheckError::Invalid => self.invalid.to_owned(),
            CheckError::OtherKey(other, _) => {
                let found = release_check::fingerprint(&other);
                return (self.other_key_title, self.other_key.replace("{found}", &found));
            }
        };
        (self.failed_title, message)
    }
}

pub struct Check {
    result: Arc<Mutex<Option<Outcome>>>,
    cancel: Arc<AtomicBool>,
}

impl Check {
    pub fn start(program: Program, notify: impl FnOnce() + Send + 'static) -> Check {
        let check = Check { result: Arc::default(), cancel: Arc::default() };
        let result = check.result.clone();
        let cancel = check.cancel.clone();
        std::thread::spawn(move || {
            let outcome = release_check::check(program.repository, program.version, &cancel);
            if !cancel.load(Ordering::Acquire) {
                *result.lock().unwrap() = Some(outcome);
                notify();
            }
        });
        check
    }

    pub fn is_finished(&self) -> bool {
        self.result.lock().unwrap().is_some()
    }

    pub fn take(&self) -> Option<Outcome> {
        self.result.lock().unwrap().take()
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn is_due(last: i64, now: i64) -> bool {
    now < last || now.saturating_sub(last) >= PERIOD_S
}

fn short(version: &str) -> &str {
    match version.strip_suffix(".0") {
        Some(rest) if rest.contains('.') => rest,
        _ => version,
    }
}

const STAMP: &str = concat!(env!("CARGO_PKG_NAME"), "-update.dat");

fn read_stamp(file: &mut File) -> io::Result<i64> {
    if file.metadata()?.len() != 8 {
        return Ok(0);
    }
    let mut bytes = [0; 8];
    file.read_exact(&mut bytes)?;
    Ok(i64::from_le_bytes(bytes))
}

fn record(directory: &Path, time: i64, accept: impl FnOnce(i64) -> bool) -> io::Result<bool> {
    std::fs::create_dir_all(directory)?;
    let mut file = File::options().create(true).truncate(false).read(true).write(true).share_mode(0).open(directory.join(STAMP))?;
    let last = read_stamp(&mut file)?;
    if !accept(last) {
        return Ok(false);
    }
    file.rewind()?;
    file.write_all(&time.to_le_bytes())?;
    file.set_len(8)?;
    file.sync_all()?;
    Ok(true)
}

pub fn reserve(directory: &Path, time: i64) -> bool {
    record(directory, time, |last| last == 0 || is_due(last, time)).unwrap_or(false)
}

pub fn remember(directory: &Path, time: i64) {
    let _ = record(directory, time, |_| true);
}

pub fn last_check(directory: &Path) -> i64 {
    File::open(directory.join(STAMP)).and_then(|mut file| read_stamp(&mut file)).unwrap_or(0)
}

pub fn carry_check(source: &Path, target: &Path) {
    let time = last_check(source);
    if time > 0 {
        let _ = record(target, time, |last| time > last);
    }
}
