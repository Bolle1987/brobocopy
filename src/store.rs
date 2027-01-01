// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::atomic_file::write as write_atomically;
use crate::model::{Job, Lang, Preferences, Report};
use crate::monitor::WatchJob;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub jobs: Vec<Job>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_list: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lists: BTreeMap<String, Vec<Job>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitors: Vec<WatchJob>,
    pub history: Vec<Report>,
    #[serde(default, skip_serializing_if = "Preferences::is_default")]
    pub preferences: Preferences,
}

pub const HISTORY_ROWS: usize = 1000;

impl State {
    pub fn trim_history(&mut self) {
        if self.history.len() <= HISTORY_ROWS {
            return;
        }
        let mut counts = std::collections::HashMap::<String, usize>::new();
        let mut last_runs = std::collections::HashSet::new();
        self.history.reverse();
        self.history.retain(|report| {
            let count = counts.entry(report.job_id.clone()).or_default();
            *count += 1;
            let last_run = !report.dry_run && last_runs.insert(report.job_id.clone());
            *count <= HISTORY_ROWS || last_run || report.log.is_some()
        });
        self.history.reverse();
    }

    pub fn activate_list(&mut self, name: &str) -> bool {
        if self.active_list.as_deref() == Some(name) {
            return true;
        }
        let Some(jobs) = self.lists.remove(name) else {
            return false;
        };
        let previous = std::mem::replace(&mut self.jobs, jobs);
        if let Some(old) = self.active_list.replace(name.to_owned()) {
            self.lists.insert(old, previous);
        }
        true
    }
}

pub struct Store {
    pub dir: PathBuf,
    program: PathBuf,
    marker: Marker,
    _lock: File,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Marker {
    Portable,
    Moving,
    Fixed,
}

pub struct TakeOver {
    pub program: PathBuf,
    pub target: PathBuf,
}

impl TakeOver {
    pub fn pending() -> io::Result<Option<Self>> {
        let executable = std::env::current_exe()?;
        let program = executable.parent().ok_or(io::ErrorKind::NotFound)?.to_owned();
        let path = program.join("portable.dat");
        let bytes = read_optional(&path)
            .map_err(|error| io::Error::new(error.kind(), format!("{}\r\n{error}", path.display())))?;
        if marker(bytes.as_deref()) != Marker::Moving {
            return Ok(None);
        }
        Ok(Some(Self { program, target: fixed_dir()? }))
    }

    pub fn has_settings(&self) -> bool {
        let same = fs::canonicalize(&self.target)
            .is_ok_and(|target| fs::canonicalize(&self.program).is_ok_and(|program| program == target));
        !same && !matches!(fs::metadata(self.program.join("brobocopy.json")), Err(error) if error.kind() == io::ErrorKind::NotFound)
    }

    pub fn preferences(&self) -> Preferences {
        fs::read(self.program.join("brobocopy.json"))
            .and_then(|bytes| read_state(&bytes))
            .map(|state| state.preferences)
            .unwrap_or_default()
    }

    pub fn apply(&self, accept: bool, lang: Lang) -> io::Result<()> {
        if pending_path(&self.target).try_exists()? {
            Store::at(&self.program, Marker::Fixed)?.recover_switch(false)?;
        }
        if !accept {
            let _lock = lock_portable_marker(&self.program)?;
            return write_marker_locked(&self.program, Marker::Moving);
        }
        let source = Store::at(&self.program, Marker::Moving)?;
        let state = read_state(&fs::read(source.dir.join("brobocopy.json"))?)?;
        let path = self.target.join("brobocopy.json");
        let original = read_optional(&path)?;
        let backup = original
            .as_deref()
            .map(|bytes| keep_previous(&self.target, bytes))
            .transpose()?;
        let location = Location { dir: self.target.clone(), original: original.clone() };
        let result = source.switch_location(location, Some(&state), lang);
        if let (Err(_), Some(backup)) = (&result, backup) {
            if read_optional(&path).is_ok_and(|bytes| bytes == original) {
                let _ = fs::remove_file(backup);
            }
        }
        result.map(|_| ())
    }
}

pub struct Location {
    pub dir: PathBuf,
    original: Option<Vec<u8>>,
}

impl Location {
    pub fn has_settings(&self) -> bool {
        self.original.is_some()
    }
}

#[derive(Serialize, Deserialize)]
struct PendingSwitch {
    program: Vec<u16>,
    previous: Option<String>,
    incoming: String,
}

fn pending_path(dir: &Path) -> PathBuf {
    dir.join("brobocopy-migration").join("pending.json")
}

impl PendingSwitch {
    fn prepare(next: &Store, original: Option<&[u8]>, state: &State) -> io::Result<Self> {
        let pending = Self {
            program: next.program.as_os_str().encode_wide().collect(),
            previous: original
                .map(std::str::from_utf8)
                .transpose()
                .map_err(io::Error::other)?
                .map(str::to_owned),
            incoming: serde_json::to_string_pretty(state).map_err(io::Error::other)?,
        };
        let path = pending_path(&next.dir);
        fs::create_dir_all(path.parent().unwrap())?;
        write_atomically(
            &path,
            &serde_json::to_vec(&pending).map_err(io::Error::other)?,
        )?;
        Ok(pending)
    }

    fn rollback(&self, dir: &Path) -> io::Result<()> {
        let path = dir.join("brobocopy.json");
        let current = read_optional(&path)?;
        let previous = self.previous.as_deref().map(str::as_bytes);
        if current.as_deref() == previous {
            return Ok(());
        }
        if current.as_deref() == Some(self.incoming.as_bytes()) {
            return match previous {
                Some(bytes) => write_atomically(&path, bytes),
                None => fs::remove_file(path),
            };
        }
        if let Some(bytes) = previous {
            keep_previous(dir, bytes)?;
        }
        Ok(())
    }
}

fn keep_previous(dir: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let folder = dir.join("brobocopy-migration");
    fs::create_dir_all(&folder)?;
    let mut number = 1u64;
    loop {
        let backup = folder.join(format!("previous-{number}.json"));
        match File::create_new(&backup) {
            Ok(mut file) => {
                file.write_all(bytes)?;
                file.sync_all()?;
                return Ok(backup);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(e),
        }
    }
}

fn clear_pending(dir: &Path) -> io::Result<()> {
    fs::remove_file(pending_path(dir))?;
    let _ = fs::remove_dir(dir.join("brobocopy-migration"));
    Ok(())
}

impl Store {
    pub fn open() -> io::Result<(Self, State)> {
        let exe = std::env::current_exe()?;
        let parent = exe
            .parent()
            .ok_or_else(|| io::Error::other("Program folder"))?;
        let found = marker(read_optional(&parent.join("portable.dat"))?.as_deref());
        let (current, other) = match found {
            Marker::Portable => (Marker::Portable, Marker::Fixed),
            Marker::Moving | Marker::Fixed => (Marker::Fixed, Marker::Portable),
        };
        let store = Self::at(parent, current).map_err(name_denied(&data_dir(parent, current)?))?;
        if marker(read_optional(&parent.join("portable.dat"))?.as_deref()) != found {
            return Err(io::Error::other("Portable mode changed"));
        }
        store.recover_switch(true).map_err(name_denied(&store.dir))?;
        let other_dir = if store.is_portable() { fixed_dir().ok() } else { Some(parent.to_owned()) };
        if let Some(dir) = other_dir.filter(|dir| pending_path(dir).exists()) {
            Self::at(parent, other)
                .and_then(|store| store.recover_switch(false))
                .map_err(name_denied(&dir))?;
        }
        let path = store.dir.join("brobocopy.json");
        let state = match read_optional(&path).map_err(name_denied(&store.dir))? {
            Some(bytes) => read_state(&bytes).map_err(|error| {
                io::Error::new(io::ErrorKind::InvalidData, format!("{}\r\n{error}", path.display()))
            })?,
            None => State::default(),
        };
        Ok((store, state))
    }

    fn at(program: &Path, marker: Marker) -> io::Result<Self> {
        let dir = data_dir(program, marker)?;
        fs::create_dir_all(&dir)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(dir.join("brobocopy.lock"))?;
        Ok(Self {
            dir,
            program: program.to_owned(),
            marker,
            _lock: lock,
        })
    }

    fn recover_switch(&self, committed: bool) -> io::Result<()> {
        if let Some(bytes) = read_optional(&pending_path(&self.dir))? {
            let pending: PendingSwitch = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
            if self.program.as_os_str().encode_wide().eq(pending.program.iter().copied()) {
                if !committed {
                    pending.rollback(&self.dir)?;
                }
                clear_pending(&self.dir)?;
            } else if committed {
                return Err(io::ErrorKind::WouldBlock.into());
            }
        }
        Ok(())
    }

    pub fn save(&self, state: &State) -> io::Result<()> {
        Self::save_in(&self.dir, state)
    }

    pub fn save_in(dir: &Path, state: &State) -> io::Result<()> {
        write_atomically(
            &dir.join("brobocopy.json"),
            &serde_json::to_vec_pretty(state).map_err(io::Error::other)?,
        )
    }

    pub fn is_portable(&self) -> bool {
        self.marker != Marker::Fixed
    }

    pub fn log_path(&self, name: &str) -> Option<PathBuf> {
        let valid = name
            .strip_prefix("brobocopy-")
            .and_then(|value| value.strip_suffix(".log"))
            .is_some_and(|value| {
                !value.is_empty()
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || byte == b'-')
            });
        valid.then(|| self.dir.join("logs").join(name))
    }

    pub fn other_location(&self) -> io::Result<Location> {
        let dir = if self.is_portable() {
            fixed_dir()?
        } else {
            self.program.clone()
        };
        let original = read_optional(&dir.join("brobocopy.json"))?;
        if let Some(bytes) = &original {
            read_state(bytes)?;
        }
        Ok(Location { dir, original })
    }

    pub fn switch_location(
        &self,
        location: Location,
        current: Option<&State>,
        lang: Lang,
    ) -> io::Result<(Self, State)> {
        let target = if self.is_portable() { Marker::Fixed } else { Marker::Portable };
        let next = Self::at(&self.program, target)?;
        let path = next.dir.join("brobocopy.json");
        let changed = || {
            io::Error::other(lang.text(
                "Die Einstellungen am Ziel haben sich inzwischen geändert.",
                "The settings at the destination have changed.",
            ))
        };
        if next.dir != location.dir
            || pending_path(&next.dir).try_exists()?
            || pending_path(&self.dir).try_exists()?
            || read_optional(&path)? != location.original
        {
            return Err(changed());
        }
        let state = match current {
            Some(state) => state.clone(),
            None => read_state(
                location
                    .original
                    .as_deref()
                    .ok_or(io::ErrorKind::NotFound)?,
            )?,
        };
        let mut copied = Vec::new();
        let mut pending = None;
        let result = (|| {
            if current.is_some() {
                self.copy_logs(&next, &state, &mut copied)?;
                let switch = pending.insert(PendingSwitch::prepare(
                    &next,
                    location.original.as_deref(),
                    &state,
                )?);
                if read_optional(&path)?.as_deref() != location.original.as_deref() {
                    return Err(changed());
                }
                write_atomically(&path, switch.incoming.as_bytes())?;
            }
            let _lock = lock_portable_marker(&self.program)?;
            let expected = match &pending {
                Some(switch) => Some(switch.incoming.as_bytes()),
                None => location.original.as_deref(),
            };
            if read_optional(&path)?.as_deref() != expected {
                return Err(changed());
            }
            write_marker_locked(&self.program, self.marker)
        })();
        if let Err(error) = result {
            let rollback = pending.as_ref().map_or(Ok(()), |switch| {
                switch.rollback(&next.dir)?;
                clear_pending(&next.dir)
            });
            if let Err(rollback) = rollback {
                return Err(io::Error::other(format!(
                    "{error}\r\n{}\r\n{rollback}\r\n{}",
                    lang.text(
                        "Die Einstellungen am Ziel konnten nicht wiederhergestellt werden.\r\nKopierte Protokolle bleiben dort erhalten.",
                        "Could not restore the destination settings.\r\nCopied logs remain at the destination.",
                    ),
                    next.dir.display()
                )));
            }
            remove_copied_logs(&copied).map_err(|(log, cleanup)| {
                io::Error::other(format!(
                    "{error}\r\n{} {cleanup}\r\n{}",
                    lang.text(
                        "Ein kopiertes Protokoll konnte nicht entfernt werden.",
                        "Could not remove a copied log.",
                    ),
                    log.display()
                ))
            })?;
            return Err(error);
        }
        if pending.is_some() {
            let _ = clear_pending(&next.dir);
        }
        Ok((next, state))
    }

    fn copy_logs(&self, next: &Self, state: &State, copied: &mut Vec<PathBuf>) -> io::Result<()> {
        for name in state
            .history
            .iter()
            .filter_map(|entry| entry.log.as_deref())
        {
            let (Some(source), Some(target)) = (self.log_path(name), next.log_path(name)) else {
                continue;
            };
            let mut input = match File::open(source) {
                Ok(input) => input,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            fs::create_dir_all(target.parent().unwrap())?;
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
            {
                Ok(mut output) => {
                    copied.push(target);
                    io::copy(&mut input, &mut output)?;
                    output.sync_all()?;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    if !same_contents(input, File::open(target)?)? {
                        return Err(error);
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

fn remove_copied_logs(copied: &[PathBuf]) -> Result<(), (&Path, io::Error)> {
    let mut first = None;
    for log in copied {
        if let Err(error) = fs::remove_file(log) {
            if error.kind() != io::ErrorKind::NotFound && first.is_none() {
                first = Some((log.as_path(), error));
            }
        }
    }
    first.map_or(Ok(()), Err)
}

fn read_state(bytes: &[u8]) -> io::Result<State> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut state: State = serde_json::from_slice(bytes).map_err(io::Error::other)?;
    if !Preferences::LOG_DAYS.contains(&state.preferences.log_days) {
        state.preferences.log_days = Preferences::default().log_days;
    }
    Ok(state)
}

fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn same_contents(left: File, right: File) -> io::Result<bool> {
    if left.metadata()?.len() != right.metadata()?.len() {
        return Ok(false);
    }
    let mut left = io::BufReader::new(left);
    let mut right = io::BufReader::new(right);
    let mut a = [0; 8192];
    let mut b = [0; 8192];
    loop {
        let count = left.read(&mut a)?;
        right.read_exact(&mut b[..count])?;
        if a[..count] != b[..count] {
            return Ok(false);
        }
        if count == 0 {
            return Ok(true);
        }
    }
}

fn own_marker(line: &[u8]) -> bool {
    line.eq_ignore_ascii_case(b"brobocopy-fixed") || line.eq_ignore_ascii_case(b"brobocopy-moving")
}

fn marker(bytes: Option<&[u8]>) -> Marker {
    let Some(bytes) = bytes else { return Marker::Fixed };
    let mut own = crate::portable_marker::lines(bytes).filter(|line| own_marker(line)).peekable();
    if own.peek().is_none() {
        Marker::Portable
    } else if own.any(|line| line.eq_ignore_ascii_case(b"brobocopy-moving")) {
        Marker::Moving
    } else {
        Marker::Fixed
    }
}

fn lock_portable_marker(dir: &Path) -> io::Result<File> {
    crate::portable_marker::lock_file(&dir.join("portable.dat.lock"))
}

fn write_marker_locked(program: &Path, expected: Marker) -> io::Result<()> {
    let path = program.join("portable.dat");
    let original = read_optional(&path)?;
    if marker(original.as_deref()) != expected {
        return Err(io::Error::other("Portable mode changed"));
    }
    let updated = crate::portable_marker::replace(
        original.as_deref().unwrap_or_default(),
        own_marker,
        (expected != Marker::Fixed).then_some("brobocopy-fixed"),
    );
    write_atomically(&path, &updated)
}

fn data_dir(program: &Path, marker: Marker) -> io::Result<PathBuf> {
    match marker {
        Marker::Portable | Marker::Moving => Ok(program.to_owned()),
        Marker::Fixed => fixed_dir(),
    }
}

fn name_denied(dir: &Path) -> impl FnOnce(io::Error) -> io::Error {
    let path = dir.join("brobocopy.json");
    move |error| match error.kind() {
        io::ErrorKind::PermissionDenied => {
            io::Error::new(error.kind(), format!("{}\r\n{error}", path.display()))
        }
        _ => error,
    }
}

fn fixed_dir() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|path| PathBuf::from(path).join("brobocopy"))
        .ok_or_else(|| io::Error::other("Local AppData"))
}
