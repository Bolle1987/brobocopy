// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::job_options::{Group, Switch, SWITCHES};
use crate::model::{Folders, Job, Lang, Mode, Outcome, Report};
use std::cmp::Reverse;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv6Addr, ToSocketAddrs};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, STATUS_CONTROL_C_EXIT, SYSTEMTIME, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Globalization::{
    lstrlenW, CompareStringOrdinal, MultiByteToWideChar, CP_OEMCP, CSTR_EQUAL,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetUnicastIpAddressTable, MIB_UNICASTIPADDRESS_ROW,
};
use windows_sys::Win32::NetworkManagement::NetManagement::NetApiBufferFree;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileInformationByHandle, NetShareGetInfo, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, SHARE_INFO_2,
};
use windows_sys::Win32::System::SystemInformation::{
    ComputerNameDnsFullyQualified, ComputerNameDnsHostname, ComputerNameNetBIOS,
    GetComputerNameExW, GetLocalTime, GetSystemDirectoryW,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, TerminateProcess, WaitForSingleObject, CREATE_NEW_CONSOLE,
    CREATE_NO_WINDOW, INFINITE, PROCESS_INFORMATION, STARTF_USEFILLATTRIBUTE, STARTF_USESHOWWINDOW,
    STARTUPINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWMINNOACTIVE, SW_SHOWNORMAL};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Copy,
    Replace,
    Attributes,
    Delete,
    CreateDir,
    DeleteDir,
    RemoveSourceFile,
    RemoveSourceDir,
}

impl Action {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Copy => lang.text("Kopieren", "Copy"),
            Self::Replace => lang.text("Ersetzen", "Replace"),
            Self::Attributes => lang.text("Attribute angleichen", "Update attributes"),
            Self::Delete => lang.text("Löschen", "Delete"),
            Self::CreateDir => lang.text("Ordner anlegen", "Create folder"),
            Self::DeleteDir => lang.text("Ordner löschen", "Delete folder"),
            Self::RemoveSourceFile => lang.text("Quelldatei entfernen", "Remove source file"),
            Self::RemoveSourceDir => lang.text("Quellordner entfernen", "Remove source folder"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    attributes: u32,
    size: u64,
    modified: u64,
    link: bool,
}

impl From<fs::Metadata> for Stamp {
    fn from(meta: fs::Metadata) -> Self {
        Self {
            attributes: meta.file_attributes(),
            size: meta.file_size(),
            modified: meta.last_write_time(),
            link: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub action: Action,
    pub path: PathBuf,
}

struct Roots {
    shares: LocalShares,
    source: PathBuf,
    target: PathBuf,
    missing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    creates_target: bool,
    pub changes: Vec<Change>,
}

impl Plan {
    pub fn creates_target(&self) -> bool {
        self.creates_target
    }

    pub fn count(&self, action: Action) -> usize {
        self.changes
            .iter()
            .filter(|change| change.action == action)
            .count()
    }
}

pub struct Preview {
    pub job: Job,
    pub plan: Result<Plan, String>,
}

pub fn is_folder_path(value: &str) -> bool {
    if value.chars().any(|c| c.is_control() || "\"<>|".contains(c)) {
        return false;
    }
    let path = Path::new(value);
    let prefix_ok = matches!(path.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::UNC(..) | Prefix::VerbatimDisk(_) | Prefix::VerbatimUNC(..)));
    path.is_absolute()
        && prefix_ok
        && path.components().all(|component| match component {
            Component::Normal(part) => {
                let text = part.to_string_lossy();
                !text.ends_with([' ', '.'])
                    && !text
                        .chars()
                        .any(|c| c.is_control() || ":*?\"<>|".contains(c))
            }
            Component::ParentDir => false,
            _ => true,
        })
}

fn equal(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len()
        && unsafe {
            CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1)
                == CSTR_EQUAL
        }
}

fn relative(path: &Path, root: &Path) -> Option<PathBuf> {
    let sep = b'\\' as u16;
    let path: Vec<u16> = path.as_os_str().encode_wide().collect();
    let root: Vec<u16> = root.as_os_str().encode_wide().collect();
    let len = root.iter().rposition(|part| *part != sep)? + 1;
    if !equal(path.get(..len)?, &root[..len]) {
        return None;
    }
    match path.get(len) {
        None => Some(PathBuf::new()),
        Some(&part) if part == sep => Some(PathBuf::from(OsString::from_wide(&path[len + 1..]))),
        _ => None,
    }
}

fn file_id(path: &Path) -> Option<(u32, u32, u32)> {
    let file = fs::File::options()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .ok()?;
    let info = file_info(&file).ok()?;
    (info.nFileIndexHigh != 0 || info.nFileIndexLow != 0)
        .then_some((info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
}

fn local_addresses() -> Vec<IpAddr> {
    let mut table = std::ptr::null_mut();
    if unsafe { GetUnicastIpAddressTable(AF_UNSPEC, &mut table) } != 0 || table.is_null() {
        return Vec::new();
    }
    let rows = unsafe {
        let first = (&raw const (*table).Table).cast::<MIB_UNICASTIPADDRESS_ROW>();
        std::slice::from_raw_parts(first, (*table).NumEntries as usize)
    };
    let addresses = rows.iter().filter_map(|row| unsafe {
        match row.Address.si_family {
            AF_INET => Some(IpAddr::from(row.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes())),
            AF_INET6 => Some(IpAddr::from(row.Address.Ipv6.sin6_addr.u.Byte)),
            _ => None,
        }
    }).collect();
    unsafe { FreeMibTable(table.cast()) };
    addresses
}

fn local_server(server: &OsStr) -> bool {
    if server.eq_ignore_ascii_case(OsStr::new("localhost")) {
        return true;
    }
    let wide: Vec<_> = server.encode_wide().collect();
    if [ComputerNameNetBIOS, ComputerNameDnsHostname, ComputerNameDnsFullyQualified]
        .into_iter()
        .any(|kind| {
            let mut name = [0; 256];
            let mut len = name.len() as u32;
            (unsafe { GetComputerNameExW(kind, name.as_mut_ptr(), &mut len) } != 0)
                && equal(&wide, &name[..len as usize])
        })
    {
        return true;
    }
    let Some(name) = server.to_str() else { return false };
    let name = name.to_ascii_lowercase();
    let addresses = local_addresses();
    let local = |ip: IpAddr| ip.is_loopback() || addresses.contains(&ip);
    if let Some(literal) = name.strip_suffix(".ipv6-literal.net") {
        let address = literal.split_once('s').map_or(literal, |(ip, _)| ip);
        return address.replace('-', ":").parse::<Ipv6Addr>().is_ok_and(|ip| local(ip.to_canonical()));
    }
    (name.as_str(), 0).to_socket_addrs()
        .is_ok_and(|mut results| results.any(|addr| local(addr.ip().to_canonical())))
}

#[derive(Default)]
struct LocalShares {
    servers: RefCell<HashMap<OsString, bool>>,
}

impl LocalShares {
    fn alias_pair(&self, left: &Path, right: &Path) -> bool {
        fn prefix(path: &Path) -> Option<Prefix<'_>> {
            match path.components().next() {
                Some(Component::Prefix(p)) => Some(p.kind()),
                _ => None,
            }
        }
        let server = match (prefix(left), prefix(right)) {
            (Some(Prefix::Disk(_)), Some(Prefix::UNC(server, _)))
            | (Some(Prefix::UNC(server, _)), Some(Prefix::Disk(_))) => server,
            _ => return false,
        };
        *self.servers.borrow_mut().entry(server.to_owned()).or_insert_with(|| local_server(server))
    }

    fn within(&self, path: &Path, root: &Path) -> bool {
        if relative(path, root).is_some() {
            return true;
        }
        if !self.alias_pair(path, root) {
            return false;
        }
        let local_path = shared_path(path);
        let local_root = shared_path(root);
        let path = local_path.as_deref().unwrap_or(path);
        let root = local_root.as_deref().unwrap_or(root);
        if relative(path, root).is_some() {
            return true;
        }
        file_id(root).is_some_and(|id| path.ancestors().any(|part| file_id(part) == Some(id)))
    }

    fn same_file(&self, left: &Path, right: &Path) -> bool {
        let same_name = |a: &Path, b: &Path| relative(a, b).is_some_and(|suffix| suffix.as_os_str().is_empty());
        if same_name(left, right) {
            return true;
        }
        if !self.alias_pair(left, right) {
            return false;
        }
        if shared_path(left).is_some_and(|path| same_name(&path, right))
            || shared_path(right).is_some_and(|path| same_name(&path, left))
            || file_id(left).is_some_and(|id| file_id(right) == Some(id))
        {
            return true;
        }
        let (Some(a), Some(b)) = (left.file_name(), right.file_name()) else {
            return false;
        };
        equal(&a.encode_wide().collect::<Vec<_>>(), &b.encode_wide().collect::<Vec<_>>())
            && left.parent().and_then(file_id).is_some_and(|id| right.parent().and_then(file_id) == Some(id))
    }
}

fn shared_path(path: &Path) -> Option<PathBuf> {
    let Component::Prefix(prefix) = path.components().next()? else { return None };
    let Prefix::UNC(_, share) = prefix.kind() else { return None };
    let share: Vec<_> = share.encode_wide().chain([0]).collect();
    let mut buffer = std::ptr::null_mut();
    if unsafe { NetShareGetInfo(null(), share.as_ptr(), 2, &mut buffer) } != 0 || buffer.is_null() {
        return None;
    }
    let local = unsafe {
        let ptr = (*buffer.cast::<SHARE_INFO_2>()).shi2_path;
        let value = (!ptr.is_null()).then(|| {
            OsString::from_wide(std::slice::from_raw_parts(ptr, lstrlenW(ptr) as usize))
        });
        NetApiBufferFree(buffer.cast());
        value?
    };
    let mut local = PathBuf::from(local);
    local.extend(path.components().skip(2));
    Some(local)
}

fn ordinary(path: PathBuf) -> PathBuf {
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    let unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
    let disk: Vec<u16> = r"\\?\".encode_utf16().collect();
    if let Some(tail) = units.strip_prefix(unc.as_slice()) {
        let mut plain = vec![b'\\' as u16, b'\\' as u16];
        plain.extend(tail);
        PathBuf::from(OsString::from_wide(&plain))
    } else if let Some(tail) = units.strip_prefix(disk.as_slice()) {
        PathBuf::from(OsString::from_wide(tail))
    } else {
        path
    }
}

fn io_text(error: &io::Error, lang: Lang) -> String {
    let text = |de: &str, en: &str| lang.text(de, en).to_owned();
    match error.raw_os_error() {
        Some(2 | 3) => {
            return text(
                "Laufwerk oder Ordner nicht gefunden.",
                "Drive or folder not found.",
            )
        }
        Some(5) => return text("Zugriff verweigert.", "Access denied."),
        Some(15) => return text("Laufwerk nicht gefunden.", "Drive not found."),
        Some(21) => return text("Laufwerk nicht bereit.", "Drive not ready."),
        Some(32) => {
            return text(
                "Die Datei wird von einem anderen Programm verwendet.",
                "The file is in use by another program.",
            )
        }
        Some(53 | 67) => return text("Netzwerkpfad nicht gefunden.", "Network path not found."),
        Some(112) => return text("Nicht genug Speicherplatz.", "Not enough disk space."),
        Some(_) => {
            let message = error.to_string();
            return match message.rfind(" (os error ") {
                Some(end) => message[..end].trim_end().to_owned(),
                None => message,
            };
        }
        None => {}
    }
    match error.kind() {
        io::ErrorKind::NotFound => text(
            "Laufwerk oder Ordner nicht gefunden.",
            "Drive or folder not found.",
        ),
        io::ErrorKind::NotADirectory => {
            text("Der Pfad ist kein Ordner.", "The path is not a folder.")
        }
        io::ErrorKind::PermissionDenied => text("Zugriff verweigert.", "Access denied."),
        io::ErrorKind::Interrupted => text("Abgebrochen.", "Canceled."),
        _ => error.to_string(),
    }
}

fn folder(path: &Path) -> io::Result<(PathBuf, bool)> {
    match fs::symlink_metadata(path) {
        Err(error) if matches!(error.raw_os_error(), Some(53 | 67)) => Err(error),
        Ok(meta) => {
            if !fs::metadata(path)?.is_dir() || !(meta.is_dir() || meta.is_symlink()) {
                return Err(io::Error::new(io::ErrorKind::NotADirectory, "Not a folder"));
            }
            Ok((ordinary(fs::canonicalize(path)?), false))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let mut ancestor = path;
            let mut suffix = Vec::new();
            loop {
                let name = ancestor.file_name().ok_or(error.kind())?;
                suffix.push(name);
                ancestor = ancestor.parent().ok_or(error.kind())?;
                match fs::symlink_metadata(ancestor) {
                    Ok(_) if fs::metadata(ancestor)?.is_dir() => {
                        let mut canonical = ordinary(fs::canonicalize(ancestor)?);
                        canonical.extend(suffix.into_iter().rev());
                        return Ok((canonical, true));
                    }
                    Ok(_) => return Err(io::Error::from(io::ErrorKind::NotADirectory)),
                    Err(error) if matches!(error.raw_os_error(), Some(53 | 67)) => {
                        return Err(error)
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Err(error) => Err(error),
    }
}

fn job_folder(
    path: &Path,
    job: &Job,
    lang: Lang,
    cancel: &AtomicBool,
    status: &dyn Fn(&str),
) -> io::Result<(PathBuf, bool)> {
    let mut remaining = job.retries;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match folder(path) {
            Err(error)
                if remaining > 0
                    && job.advanced.extra.has(Switch::WaitForShare)
                    && matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
                    && matches!(error.raw_os_error(), Some(53 | 67)) =>
            {
                remaining -= 1;
                status(&format!(
                    "{} {}",
                    lang.text("Warte auf Freigabe:", "Waiting for share:"),
                    path.display()
                ));
                let wait = Duration::from_secs(u64::from(job.delay));
                let start = Instant::now();
                while start.elapsed() < wait {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    thread::sleep(
                        wait.saturating_sub(start.elapsed())
                            .min(Duration::from_millis(100)),
                    );
                }
            }
            result => {
                if remaining != job.retries && result.is_ok() {
                    status(lang.text(
                        "Freigabe verfügbar. Auftrag wird fortgesetzt.",
                        "Share available. Continuing job.",
                    ));
                }
                return result;
            }
        }
    }
}

fn resolve(
    job: &Job,
    lang: Lang,
    cancel: &AtomicBool,
    status: &dyn Fn(&str),
) -> Result<Roots, String> {
    job.validate(lang)?;
    if job.mode == Mode::MoveTree {
        let source: PathBuf = Path::new(&job.source).components().collect();
        if fs::symlink_metadata(&source)
            .is_ok_and(|metadata| metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
        {
            return Err(lang.text(
                "Zum Verschieben von Ordnern bitte einen Quellordner ohne Verzeichnisverknüpfung wählen.",
                "Choose a source folder without a directory link when moving folders.",
            ).into());
        }
    }
    let (source, source_missing) = job_folder(Path::new(&job.source), job, lang, cancel, status)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::Interrupted {
                return lang.text("Abgebrochen.", "Canceled.").to_owned();
            }
            format!(
                "{} {}",
                lang.text("Quelle nicht verfügbar.", "Source unavailable."),
                io_text(&error, lang)
            )
        })?;
    if source_missing {
        return Err(lang
            .text("Der Quellordner fehlt.", "The source folder is missing.")
            .into());
    }
    let (target, missing) =
        job_folder(Path::new(&job.target), job, lang, cancel, status).map_err(|error| {
            if error.kind() == io::ErrorKind::Interrupted {
                return lang.text("Abgebrochen.", "Canceled.").to_owned();
            }
            format!(
                "{} {}",
                lang.text("Ziel nicht verfügbar.", "Destination unavailable."),
                io_text(&error, lang)
            )
        })?;
    let shares = LocalShares::default();
    check_paths(job, &source, &target, lang, PathCheck::Resolved(&shares))?;
    if missing && !job.create_target {
        return Err(lang
            .text(
                "Der Zielordner fehlt und das Anlegen ist ausgeschaltet.",
                "The destination folder is missing and folder creation is disabled.",
            )
            .into());
    }
    Ok(Roots {
        shares,
        source,
        target,
        missing,
    })
}

fn export_location(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    Ok(ordinary(fs::canonicalize(parent)?).join(name))
}

fn export_file_path(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(resolved) => Ok(ordinary(resolved)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => export_location(path),
        Err(error) => Err(error),
    }
}

pub(crate) fn check_export(job: &Job, output: &Path, lang: Lang) -> Result<(), String> {
    let resolve_folder = |value: &str| {
        let path: PathBuf = Path::new(value).components().collect();
        match folder(&path) {
            Ok((resolved, _)) => Ok(resolved),
            Err(error) if error.kind() == io::ErrorKind::NotFound
                || matches!(error.raw_os_error(), Some(15 | 21 | 53 | 64 | 67 | 1231)) => Ok(ordinary(path)),
            Err(error) => Err(io_text(&error, lang)),
        }
    };
    let source = resolve_folder(&job.source)?;
    let target = resolve_folder(&job.target)?;
    let shares = LocalShares::default();
    check_paths(job, &source, &target, lang, PathCheck::Resolved(&shares))?;
    if job.mode.removes_extras() {
        let selected = ordinary(std::path::absolute(output).map_err(|error| io_text(&error, lang))?);
        let requested = ordinary(Path::new(&job.target).components().collect());
        if shares.within(&selected, &requested)
            || shares.within(&selected, &target)
            || shares.within(&export_location(output).map_err(|error| io_text(&error, lang))?, &target)
        {
            return Err(lang.text(
                "Beim Spiegeln oder Bereinigen bitte die Exportdatei außerhalb des Ziels speichern. Sonst kann der Auftrag sie löschen.",
                "When mirroring or purging, save the export file outside the destination. Otherwise, the job may delete it.",
            ).into());
        }
    }
    if let Some(log) = job.advanced.extra.external_log() {
        let roots = Roots { shares, source, target, missing: false };
        let (log, file) = log_target(Path::new(log), &roots, lang).map_err(|error| io_text(&error, lang))?;
        let output = export_file_path(output).map_err(|error| io_text(&error, lang))?;
        let log = if file.is_some() {
            ordinary(fs::canonicalize(log).map_err(|error| io_text(&error, lang))?)
        } else {
            log
        };
        if roots.shares.same_file(&log, &output) {
            return Err(lang.text(
                "Bitte für die Exportdatei und die Protokolldatei unterschiedliche Pfade wählen.",
                "Select different paths for the exported file and the log file.",
            ).into());
        }
    }
    Ok(())
}

pub fn root_confirmation(job: &Job, lang: Lang) -> Result<String, String> {
    let source = ordinary(Path::new(&job.source).components().collect());
    let target = ordinary(Path::new(&job.target).components().collect());
    check_paths(job, &source, &target, lang, PathCheck::Save(&LocalShares::default()))
}

enum PathCheck<'a> {
    Draft,
    Save(&'a LocalShares),
    Resolved(&'a LocalShares),
}

fn check_destination(
    target: &Path,
    lang: Lang,
    contains: impl Fn(&Path, &Path) -> bool,
) -> Result<(), String> {
    if target.parent().is_none() && !matches!(target.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
    {
        return Err(lang.text(
            "Zum Spiegeln oder Bereinigen bitte einen Unterordner der Freigabe wählen.",
            "Choose a subfolder of the share for mirroring or purging.",
        ).into());
    }
    let executable = robocopy_path().map_err(|error| io_text(&error, lang))?;
    let windows = executable.parent().and_then(Path::parent).ok_or_else(|| {
        lang.text("Windows-Ordner nicht gefunden.", "Windows folder not found.").to_owned()
    })?;
    if contains(target, windows) || contains(windows, target) {
        return Err(lang.text(
            "Die Wurzel des Windows-Laufwerks und der Windows-Ordner samt Unterordnern dürfen nicht gespiegelt oder bereinigt werden.",
            "You cannot mirror or purge the root of the Windows drive, the Windows folder or its subfolders.",
        ).into());
    }
    Ok(())
}

pub(crate) fn check_scope(
    job: &Job,
    source: &Path,
    target: &Path,
    lang: Lang,
) -> Result<(), String> {
    check_paths(job, source, target, lang, PathCheck::Draft).map(|_| ())
}

fn check_paths(
    job: &Job,
    source: &Path,
    target: &Path,
    lang: Lang,
    check: PathCheck<'_>,
) -> Result<String, String> {
    let contains = |path: &Path, root: &Path| match check {
        PathCheck::Draft => relative(path, root).is_some(),
        PathCheck::Save(shares) | PathCheck::Resolved(shares) => shares.within(path, root),
    };
    let mut approval = String::new();
    if contains(source, target) || contains(target, source) {
        return Err(lang
            .text(
                "Quelle und Ziel dürfen weder gleich noch ineinander verschachtelt sein.",
                "Source and destination must be separate folders and cannot contain each other.",
            )
            .into());
    }
    if job.mode.removes_extras() {
        check_destination(target, lang, contains)?;
        if target.parent().is_none() {
            let mode = if job.mode == Mode::Mirror { "mirror" } else { "purge" };
            approval = format!("{mode}|{}|{}", job.source, job.target);
            let requested = ordinary(Path::new(&job.target).components().collect());
            if !matches!(check, PathCheck::Save(_))
                && (job.root_approval != approval || requested != target)
            {
                return Err(lang.text(
                    "Bitte den Laufwerksbuchstaben direkt als Ziel angeben und das gesamte Laufwerk beim Speichern bestätigen.",
                    "Specify the drive root directly and confirm the entire drive when saving the job.",
                ).into());
            }
        }
    }
    if job.mode == Mode::MoveTree && source.parent().is_none() {
        return Err(lang.text(
            "Zum Verschieben von Ordnern bitte eine Quelle unterhalb des Laufwerks oder der Freigabe wählen.",
            "Choose a source below the drive or share root when moving folders.",
        ).into());
    }
    if job.mode == Mode::Mirror && job.folders != Folders::All {
        return Err(lang
            .text(
                "Spiegeln schließt alle Unterordner ein.",
                "Mirroring includes all subfolders.",
            )
            .into());
    }
    if let Some(log) = job.advanced.extra.external_log() {
        let path: PathBuf = Path::new(log).components().collect();
        let path = ordinary(path);
        if contains(&path, source) || contains(&path, target) {
            return Err(log_overlap(lang).into());
        }
    }
    Ok(approval)
}

pub(crate) fn robocopy_path() -> io::Result<PathBuf> {
    let mut path = [0u16; 32768];
    let count = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    if count == 0 || count >= path.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(PathBuf::from(OsString::from_wide(&path[..count])).join("robocopy.exe"))
}

struct Scratch(PathBuf);

impl Scratch {
    fn open(roots: &Roots) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let now = local_time();
        let path = [
            Some(std::env::temp_dir()),
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(Path::to_owned)),
        ]
        .into_iter()
        .flatten()
        .find_map(|candidate| {
            let parent = ordinary(candidate.canonicalize().ok()?);
            if roots.shares.within(&parent, &roots.source)
                || roots.shares.within(&parent, &roots.target)
            {
                return None;
            }
            let path = parent.join(format!(
                "brobocopy-{:04}{:02}{:02}-{:02}{:02}{:02}-{}-{}-{}",
                now.wYear,
                now.wMonth,
                now.wDay,
                now.wHour,
                now.wMinute,
                now.wSecond,
                std::process::id(),
                now.wMilliseconds,
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).ok().map(|()| path)
        })
        .ok_or_else(|| {
            io::Error::other("No writable scratch folder outside source and destination")
        })?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("brobocopy-run.log"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[derive(Default)]
struct RunLog {
    directory_denied: bool,
    summary: Option<([u64; 6], [u64; 6])>,
    detail: String,
}

impl RunLog {
    fn read(path: &Path, failed: bool, retries: u32, lang: Lang) -> Self {
        read_log(path, failed, retries).unwrap_or_else(|error| Self {
            detail: match error.kind() {
                io::ErrorKind::UnexpectedEof => lang
                    .text("Die Datei ist unvollständig.", "The file is incomplete.")
                    .to_owned(),
                io::ErrorKind::InvalidData => lang
                    .text("Ungültiges Protokollformat.", "Invalid log format.")
                    .to_owned(),
                _ => io_text(&error, lang),
            },
            ..Self::default()
        })
    }

    fn completed_detail(&self, outcome: &str, lang: Lang) -> String {
        if self.detail.is_empty() {
            return outcome.to_owned();
        }
        format!(
            "{outcome} {} {}",
            lang.text("Das Protokoll konnte nicht gelesen werden.", "Could not read the log."),
            self.detail
        )
    }
}

enum ChildResult {
    Preview(Scratch),
    Exited(i32, RunLog),
    Canceled,
}

enum Invocation<'a> {
    Preview(Option<Console>),
    Run(&'a Path, Option<Console>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Console {
    pub minimized: bool,
    pub background: u8,
    pub text: u8,
}

fn robocopy_command_line(executable: &Path, args: &[OsString]) -> io::Result<Vec<u16>> {
    let mut line = Vec::new();
    for arg in std::iter::once(executable.as_os_str()).chain(args.iter().map(OsString::as_os_str)) {
        if !line.is_empty() {
            line.push(b' ' as u16);
        }
        let quoted = arg.is_empty() || arg.encode_wide().any(|c| matches!(c, 9 | 32));
        if quoted {
            line.push(b'"' as u16);
        }
        let start = line.len();
        line.extend(arg.encode_wide());
        if line[start..].iter().any(|&c| c == 0 || c == b'"' as u16) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if quoted {
            let slashes = line[start..]
                .iter()
                .rev()
                .take_while(|&&c| c == b'\\' as u16)
                .count();
            line.resize(line.len() + slashes, b'\\' as u16);
            line.push(b'"' as u16);
        }
    }
    line.push(0);
    Ok(line)
}

fn start_robocopy(
    args: &[OsString],
    title: &str,
    console: Option<Console>,
) -> io::Result<OwnedHandle> {
    let executable = robocopy_path()?;
    let mut line = robocopy_command_line(&executable, args)?;
    let path: Vec<_> = executable.as_os_str().encode_wide().chain([0]).collect();
    let mut title: Vec<_> = title.encode_utf16().chain([0]).collect();
    let mut startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let flags = if let Some(colors) = console {
        startup.lpTitle = title.as_mut_ptr();
        startup.dwFlags = STARTF_USESHOWWINDOW | STARTF_USEFILLATTRIBUTE;
        startup.wShowWindow = if colors.minimized {
            SW_SHOWMINNOACTIVE
        } else {
            SW_SHOWNORMAL
        } as u16;
        startup.dwFillAttribute =
            u32::from(colors.background & 15) << 4 | u32::from(colors.text & 15);
        CREATE_NEW_CONSOLE
    } else {
        CREATE_NO_WINDOW
    };
    let mut info = PROCESS_INFORMATION::default();
    unsafe {
        if CreateProcessW(
            path.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            flags,
            null(),
            null(),
            &startup,
            &mut info,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        CloseHandle(info.hThread);
        Ok(OwnedHandle::from_raw_handle(info.hProcess))
    }
}

fn wait_for_robocopy(process: OwnedHandle, cancel: &AtomicBool) -> io::Result<Option<i32>> {
    let handle = process.as_raw_handle();
    loop {
        match unsafe { WaitForSingleObject(handle, 35) } {
            WAIT_OBJECT_0 => break,
            WAIT_TIMEOUT if !cancel.load(Ordering::Relaxed) => continue,
            WAIT_TIMEOUT => {
                if unsafe { TerminateProcess(handle, 1) } == 0 {
                    let error = io::Error::last_os_error();
                    if unsafe { WaitForSingleObject(handle, 0) } != WAIT_OBJECT_0 {
                        return Err(error);
                    }
                }
                if unsafe { WaitForSingleObject(handle, INFINITE) } != WAIT_OBJECT_0 {
                    return Err(io::Error::last_os_error());
                }
                return Ok(None);
            }
            _ => return Err(io::Error::last_os_error()),
        }
    }
    let mut code = 0;
    if unsafe { GetExitCodeProcess(handle, &mut code) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if code as i32 == STATUS_CONTROL_C_EXIT {
        cancel.store(true, Ordering::Relaxed);
        return Ok(None);
    }
    Ok(Some(code as i32))
}

fn retain_log(log: &Path, dir: &Path, roots: &Roots) -> io::Result<String> {
    let (dir, _) = folder(dir)?;
    if roots.shares.within(&dir, &roots.source) || roots.shares.within(&dir, &roots.target) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Log folder overlaps the job",
        ));
    }
    fs::create_dir_all(&dir)?;
    let stem = log
        .parent()
        .and_then(Path::file_name)
        .and_then(|part| part.to_str())
        .ok_or(io::ErrorKind::InvalidData)?;
    let name = format!("{stem}.log");
    crate::atomic_file::write_with(&dir.join(&name), |output| {
        io::copy(&mut fs::File::open(log)?, output).map(|_| ())
    })?;
    Ok(name)
}

pub(crate) fn job_arguments(
    job: &Job,
    source: &Path,
    target: &Path,
    preview: bool,
) -> Vec<OsString> {
    let mut args = vec![source.as_os_str().to_owned(), target.as_os_str().to_owned()];
    args.extend(job.patterns.iter().map(OsString::from));
    let options = &job.advanced;
    args.extend(options.extra.junctions.argument().map(OsString::from));
    match (job.mode, job.folders) {
        (Mode::Mirror, _) => args.push("/MIR".into()),
        (_, Folders::All) => args.push("/E".into()),
        (_, Folders::NonEmpty) => args.push("/S".into()),
        _ => {}
    }
    match job.mode {
        Mode::Purge => args.push("/PURGE".into()),
        Mode::MoveFiles => args.push("/MOV".into()),
        Mode::MoveTree => args.push("/MOVE".into()),
        _ => {}
    }
    if preview {
        args.push("/L".into());
    }
    args.push(format!("/R:{}", if preview { 0 } else { job.retries }).into());
    args.push(format!("/W:{}", if preview { 0 } else { job.delay }).into());
    for (key, value) in [
        ("/MIN", options.min_bytes),
        ("/MAX", options.max_bytes),
        (
            "/MAXAGE",
            options
                .max_age_days
                .filter(|_| !options.extra.has(Switch::MaxAge))
                .map(u64::from),
        ),
        ("/LEV", options.levels.map(u64::from)),
        ("/MT", options.threads.filter(|_| !preview).map(u64::from)),
    ] {
        if let Some(value) = value {
            args.push(format!("{key}:{value}").into());
        }
    }
    for (flag, enabled) in [
        ("/XO", options.skip_older),
        ("/FFT", options.fat_times),
        ("/DST", options.dst),
        (
            "/COPY:DATS",
            options.file_security && !options.extra.has(Switch::CopyFlags),
        ),
        (
            "/DCOPY:DAT",
            options.directory_times && !options.extra.has(Switch::DirectoryCopyFlags),
        ),
        ("/Z", options.restartable && !preview),
        ("/J", options.unbuffered && !preview),
        ("/COMPRESS", options.compress && !preview),
        ("/V", options.detail_log && options.verbose_log && !preview),
    ] {
        if enabled {
            args.push(flag.into());
        }
    }
    args.extend(options.extra.switch_arguments(preview).map(OsString::from));
    if !job.excluded_folders.is_empty() {
        args.push("/XD".into());
        args.extend(job.excluded_folders.iter().map(OsString::from));
    }
    if !options.excluded_files.is_empty() {
        args.push("/XF".into());
        args.extend(options.excluded_files.iter().map(OsString::from));
    }
    args
}

pub fn custom_switches(job: &Job) -> Vec<String> {
    let standard = Job::default();
    let base = [
        "/E".to_owned(),
        "/S".to_owned(),
        "/MIR".to_owned(),
        "/PURGE".to_owned(),
        "/MOV".to_owned(),
        "/MOVE".to_owned(),
        format!("/R:{}", standard.retries),
        format!("/W:{}", standard.delay),
    ];
    let skip = standard.advanced.extra.junctions.argument();
    let mut switches: Vec<String> = Vec::new();
    for argument in job_arguments(job, Path::new(""), Path::new(""), false)
        .into_iter()
        .skip(2 + job.patterns.len())
    {
        let text = argument.to_string_lossy().into_owned();
        if base.contains(&text) || skip == Some(text.as_str()) {
            continue;
        }
        match switches.last_mut() {
            Some(last) if !text.starts_with('/') => {
                last.push(' ');
                last.push_str(&text);
            }
            _ => switches.push(text),
        }
    }
    switches
}

pub(crate) fn external_arguments(
    job: &Job,
    lang: Lang,
    cancel: &AtomicBool,
    status: &dyn Fn(&str),
) -> Result<Vec<OsString>, String> {
    let effective = job.for_log_date(&today(), lang)?;
    let job = effective.as_ref();
    let roots = resolve(job, lang, cancel, status)?;
    if let Some(path) = job.advanced.extra.external_log() {
        log_target(Path::new(path), &roots, lang).map_err(|error| {
            format!(
                "{} {}",
                lang.text("Protokolldatei prüfen.", "Check the log file."),
                io_text(&error, lang)
            )
        })?;
    }
    Ok(job_arguments(job, &roots.source, &roots.target, false))
}

fn file_info(file: &fs::File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

fn log_overlap(lang: Lang) -> &'static str {
    lang.text(
        "Für die Protokolldatei bitte einen Pfad außerhalb von Quelle und Ziel wählen.",
        "Select a log file path outside the source and destination.",
    )
}

fn log_target(
    path: &Path,
    roots: &Roots,
    lang: Lang,
) -> io::Result<(PathBuf, Option<fs::File>)> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let (parent, _) = folder(parent)?;
    let resolved = parent.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    if roots.shares.within(&resolved, &roots.source) || roots.shares.within(&resolved, &roots.target)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            log_overlap(lang),
        ));
    }
    match fs::symlink_metadata(&resolved) {
        Ok(metadata)
            if !metadata.is_file()
                || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 =>
        {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                lang.text(
                    "Bitte eine normale Datei als Protokolldatei wählen.",
                    "Select a regular file for the log.",
                ),
            ))
        }
        Ok(_) => {
            let file = fs::OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&resolved)?;
            let info = file_info(&file)?;
            if info.nNumberOfLinks != 1 || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    lang.text(
                        "Bitte eine Protokolldatei ohne weitere Hardlinks wählen.",
                        "Choose a log file without additional hard links.",
                    ),
                ));
            }
            Ok((resolved, Some(file)))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok((resolved, None)),
        Err(error) => Err(error),
    }
}

fn capture_external_log(source: &Path, offset: u64, destination: &Path) -> io::Result<()> {
    let mut input = fs::File::open(source)?;
    let length = input.metadata()?.len();
    let mut signature = [0; 2];
    let unicode = input.read(&mut signature)? == 2 && signature == [0xff, 0xfe];
    let start = if offset <= length { offset } else { 0 };
    input.seek(SeekFrom::Start(start.max(if unicode { 2 } else { 0 })))?;
    let mut output = fs::File::create(destination)?;
    output.write_all(&[0xff, 0xfe])?;
    if unicode {
        io::copy(&mut input, &mut output)?;
    } else {
        let mut input = BufReader::new(input);
        let mut output = BufWriter::new(output);
        let mut bytes = Vec::new();
        let mut utf16 = Vec::new();
        while input.read_until(b'\n', &mut bytes)? != 0 {
            let length = i32::try_from(bytes.len()).map_err(io::Error::other)?;
            utf16.resize(bytes.len(), 0u16);
            let written = unsafe {
                MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), length, utf16.as_mut_ptr(), length)
            };
            if written == 0 {
                return Err(io::Error::last_os_error());
            }
            for unit in &utf16[..written as usize] {
                output.write_all(&unit.to_le_bytes())?;
            }
            bytes.clear();
        }
        output.flush()?;
    }
    Ok(())
}

fn invoke(
    job: &Job,
    roots: &Roots,
    invocation: Invocation<'_>,
    lang: Lang,
    cancel: &AtomicBool,
) -> io::Result<(ChildResult, Option<io::Result<String>>)> {
    if cancel.load(Ordering::Relaxed) {
        return Ok((ChildResult::Canceled, None));
    }
    let (run_log_dir, console) = match invocation {
        Invocation::Run(dir, console) => (Some(dir), console),
        Invocation::Preview(console) => (None, console),
    };
    let preview = run_log_dir.is_none();
    let detail = run_log_dir.filter(|_| job.advanced.detail_log);
    let scratch = Scratch::open(roots)?;
    let log = scratch.0.join("brobocopy-run.log");
    let extra = &job.advanced.extra;
    let checked_log = if preview {
        None
    } else {
        extra
            .external_log()
            .map(|path| log_target(Path::new(path), roots, lang))
            .transpose()?
    };
    let custom_log = checked_log.as_ref().map(|(path, _)| path);
    let log_offset = if extra.has(Switch::AppendLog) || extra.has(Switch::AppendUnicodeLog) {
        custom_log
            .and_then(|path| fs::metadata(path).ok())
            .map_or(0, |info| info.len())
    } else {
        0
    };
    let save_external = || match custom_log {
        Some(path) => capture_external_log(path, log_offset, &log),
        None => Ok(()),
    };
    let save_detail =
        || detail.map(|dir| save_external().and_then(|()| retain_log(&log, dir, roots)));
    let custom_format = !preview
        && SWITCHES
            .iter()
            .any(|option| option.group == Group::Logging && extra.has(option.key));
    let mut args = job_arguments(job, &roots.source, &roots.target, preview);
    if console.is_some() && (preview || !extra.has(Switch::Tee)) {
        args.push("/TEE".into());
    }
    if custom_log.is_none() {
        let mut option = OsString::from("/UNILOG:");
        option.push(&log);
        args.push(option);
    }
    if !custom_format {
        args.push("/FP".into());
        if preview || console.is_none() {
            args.push("/NP".into());
        }
    }
    if preview || (detail.is_none() && !custom_format && console.is_none()) {
        args.extend(["/NC", "/NS", "/NJH"].map(OsString::from));
        if preview {
            args.push("/NJS".into());
        } else {
            args.extend(["/NFL", "/NDL"].map(OsString::from));
        }
    }
    let process = start_robocopy(&args, &job.name, console)?;
    let Some(code) = wait_for_robocopy(process, cancel)? else {
        let saved = if log.is_file() || custom_log.is_some_and(|path| path.is_file()) {
            save_detail()
        } else {
            None
        };
        return Ok((ChildResult::Canceled, saved));
    };
    let failed = !(0..8).contains(&code);
    if preview && !failed {
        return Ok((ChildResult::Preview(scratch), None));
    }
    let save_dir = if failed { run_log_dir } else { detail };
    if let Err(error) = save_external() {
        let parsed = RunLog {
            detail: if !failed && save_dir.is_some() {
                String::new()
            } else {
                io_text(&error, lang)
            },
            ..RunLog::default()
        };
        return Ok((ChildResult::Exited(code, parsed), save_dir.map(|_| Err(error))));
    }
    let parsed = RunLog::read(&log, failed, job.retries, lang);
    let save_dir = if parsed.directory_denied { run_log_dir } else { save_dir };
    let saved = save_dir.map(|dir| retain_log(&log, dir, roots));
    Ok((ChildResult::Exited(code, parsed), saved))
}

fn log_lines(log: &Path) -> io::Result<impl Iterator<Item = io::Result<String>>> {
    let mut file = BufReader::new(fs::File::open(log)?);
    let mut bom = [0; 2];
    file.read_exact(&mut bom)?;
    if bom != [0xff, 0xfe] {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid Unicode log"));
    }
    let mut bytes = file.bytes();
    let mut units = Vec::new();
    Ok(std::iter::from_fn(move || {
        units.clear();
        loop {
            let low = match bytes.next() {
                Some(Ok(byte)) => byte,
                Some(Err(error)) => return Some(Err(error)),
                None if units.is_empty() => return None,
                None => break,
            };
            let high = match bytes.next() {
                Some(Ok(byte)) => byte,
                Some(Err(error)) => return Some(Err(error)),
                None => return Some(Err(io::ErrorKind::UnexpectedEof.into())),
            };
            match u16::from_le_bytes([low, high]) {
                10 => break,
                unit => units.push(unit),
            }
        }
        if units.last() == Some(&13) {
            units.pop();
        }
        Some(
            String::from_utf16(&units)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        )
    }))
}

fn summary_row(line: &str) -> Option<[u64; 6]> {
    let mut values = line.split_once(':')?.1.split_whitespace();
    let mut row = [0; 6];
    for number in &mut row {
        *number = values.next()?.parse().ok()?;
    }
    values.next().is_none().then_some(row)
}

fn denied_directory(line: &str) -> Option<&str> {
    if !line.ends_with('\\') || !line.contains(" 5 (0x00000005) ") {
        return None;
    }
    let timestamp = line.as_bytes().get(..20)?;
    for (&byte, &pattern) in timestamp.iter().zip(b"0000/00/00 00:00:00 ") {
        if byte != pattern && !(pattern == b'0' && byte.is_ascii_digit()) {
            return None;
        }
    }
    let (label, directory) = line[20..].split_once(" 5 (0x00000005) ")?;
    (!label.contains([':', '\\', '/'])).then_some(directory)
}

fn read_log(log: &Path, failed: bool, retries: u32) -> io::Result<RunLog> {
    let mut result = RunLog::default();
    let mut folders = None;
    let mut denied = String::new();
    let mut attempts = 0u64;
    let mut found_error = false;
    let mut read_reason = false;
    for line in log_lines(log)? {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if result.summary.is_none() {
            if let Some(row) = summary_row(line) {
                if let Some(first) = folders {
                    result.summary = Some((first, row));
                } else {
                    folders = Some(row);
                }
            }
        }
        if !failed && !result.directory_denied {
            if let Some(directory) = denied_directory(line) {
                if denied != directory {
                    denied = directory.to_owned();
                    attempts = 0;
                }
                attempts += 1;
                result.directory_denied = attempts > u64::from(retries);
            }
        }
        if (failed || result.directory_denied) && (!found_error || read_reason) {
            let error = line.contains("(0x") || line.contains("(0X");
            if read_reason {
                if !error && !line.starts_with("---") {
                    result.detail.push(' ');
                    result.detail.push_str(line);
                }
                read_reason = false;
            } else if error {
                result.detail = line.to_owned();
                found_error = true;
                read_reason = true;
            } else if result.detail.is_empty()
                && !line.chars().all(|ch| ch == '-' || ch == '=')
                && !line.contains("ROBOCOPY")
            {
                result.detail = line.to_owned();
            }
        }
    }
    Ok(result)
}

#[derive(Clone, Copy)]
enum LinkAction {
    Reject,
    Follow,
    Copy,
}

fn stamp(path: &Path, links: LinkAction, lang: Lang) -> io::Result<Option<Stamp>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => {
            Ok(Some(meta.into()))
        }
        Ok(meta) if !matches!(links, LinkAction::Reject) && meta.is_symlink() => {
            let mut stamp = if matches!(links, LinkAction::Follow) {
                Stamp::from(fs::metadata(path)?)
            } else {
                Stamp::from(meta)
            };
            stamp.link = true;
            Ok(Some(stamp))
        }
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{} {}",
                lang.text(
                    "Die Vorschau kann die Wirkung auf diese Verknüpfung nicht sicher bestimmen:",
                    "The preview cannot establish how this link would be affected:"
                ),
                path.display()
            ),
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn tweaked(job: &Job, source: &Stamp, target: &Stamp) -> bool {
    let extra = &job.advanced.extra;
    let tolerance = if job.advanced.fat_times {
        20_000_000
    } else {
        0
    };
    extra.has(Switch::IncludeTweaked)
        && !extra.has(Switch::IncludeSame)
        && !source.link
        && !target.link
        && source.size == target.size
        && source.modified.abs_diff(target.modified) <= tolerance
        && source.attributes != target.attributes
}

fn classify(
    roots: &Roots,
    job: &Job,
    log: &Path,
    cancel: &AtomicBool,
    lang: Lang,
) -> io::Result<Vec<Change>> {
    let mut changes = Vec::new();
    let mut visited_source_dirs = HashSet::new();
    for line in log_lines(log)? {
        check_canceled(cancel)?;
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let line = line.trim_start_matches([' ', '\t']);
        let path = Path::new(line);
        let directory = line.ends_with('\\');
        if let Some(relative) = relative(path, &roots.source) {
            if directory && job.mode == Mode::MoveTree {
                visited_source_dirs.insert(relative.clone());
            }
            if relative.as_os_str().is_empty() {
                continue;
            }
            let target = stamp(
                &roots.target.join(&relative),
                if job.advanced.extra.has(Switch::CopyLinks) {
                    LinkAction::Copy
                } else {
                    LinkAction::Reject
                },
                lang,
            )?;
            if directory && target.is_some() {
                continue;
            }
            let action = if directory {
                Action::CreateDir
            } else if target.is_some() {
                Action::Replace
            } else {
                Action::Copy
            };
            let source = stamp(
                &roots.source.join(&relative),
                if job.advanced.extra.has(Switch::CopyLinks) {
                    LinkAction::Copy
                } else if !job.has_additional_effects() {
                    LinkAction::Follow
                } else {
                    LinkAction::Reject
                },
                lang,
            )?;
            if source.is_none() {
                return Err(io::Error::new(io::ErrorKind::NotFound, "Source changed"));
            }
            let action = match (&source, &target) {
                (Some(source), Some(target))
                    if action == Action::Replace && tweaked(job, source, target) =>
                {
                    Action::Attributes
                }
                _ => action,
            };
            changes.push(Change {
                action,
                path: relative,
            });
        } else if let Some(relative) = relative(path, &roots.target) {
            if !job.mode.removes_extras() || relative.as_os_str().is_empty() {
                continue;
            }
            changes.push(Change {
                action: if directory {
                    Action::DeleteDir
                } else {
                    Action::Delete
                },
                path: relative,
            });
        } else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unrecognized Robocopy output",
            ));
        }
    }
    if job.mode.moves_source() {
        let mut source_changes =
            plan_source_removals(roots, &changes, visited_source_dirs, cancel, lang)?;
        changes.append(&mut source_changes);
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path).then(a.action.cmp(&b.action)));
    check_canceled(cancel)?;
    changes.dedup();
    if job.folders == Folders::NonEmpty {
        let needed: HashSet<PathBuf> = changes
            .iter()
            .filter(|change| {
                matches!(
                    change.action,
                    Action::Copy | Action::Replace | Action::Attributes
                )
            })
            .flat_map(|change| change.path.ancestors().skip(1).map(Path::to_owned))
            .collect();
        changes
            .retain(|change| change.action != Action::CreateDir || needed.contains(&change.path));
    }
    Ok(changes)
}

fn plan_source_removals(
    roots: &Roots,
    transfers: &[Change],
    dirs: HashSet<PathBuf>,
    cancel: &AtomicBool,
    lang: Lang,
) -> io::Result<Vec<Change>> {
    let mut removals: Vec<_> = transfers
        .iter()
        .filter(|change| {
            matches!(
                change.action,
                Action::Copy | Action::Replace | Action::Attributes
            )
        })
        .map(|change| Change {
            action: Action::RemoveSourceFile,
            path: change.path.clone(),
        })
        .collect();
    if dirs.is_empty() {
        return Ok(removals);
    }
    let mut removed: HashSet<_> = removals.iter().map(|change| change.path.clone()).collect();
    let mut dirs: Vec<_> = dirs.into_iter().collect();
    dirs.sort_by_key(|path| Reverse(path.components().count()));
    for dir in dirs {
        check_canceled(cancel)?;
        let path = if dir.as_os_str().is_empty() {
            roots.source.clone()
        } else {
            roots.source.join(&dir)
        };
        stamp(&path, LinkAction::Reject, lang)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Source folder changed"))?;
        let mut empty_after_move = true;
        for entry in fs::read_dir(&path)? {
            check_canceled(cancel)?;
            if !removed.contains(&dir.join(entry?.file_name())) {
                empty_after_move = false;
                break;
            }
        }
        if empty_after_move {
            removed.insert(dir.clone());
            removals.push(Change {
                action: Action::RemoveSourceDir,
                path: dir,
            });
        }
    }
    Ok(removals)
}

fn check_canceled(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

pub fn plan_with_status(
    job: &Job,
    lang: Lang,
    cancel: &AtomicBool,
    console: Option<Console>,
    status: &dyn Fn(&str),
) -> Result<Plan, String> {
    let effective = job.for_log_date(&today(), lang)?;
    let job = effective.as_ref();
    let roots = resolve(job, lang, cancel, status)?;
    let (result, _) = invoke(job, &roots, Invocation::Preview(console), lang, cancel).map_err(|error| {
        format!(
            "{} {}",
            lang.text("Vorschau fehlgeschlagen.", "Preview failed."),
            io_text(&error, lang)
        )
    })?;
    let scratch = match result {
        ChildResult::Canceled => {
            return Err(lang
                .text("Vorschau abgebrochen.", "Preview canceled.")
                .into())
        }
        ChildResult::Preview(scratch) => scratch,
        ChildResult::Exited(code, log) => return Err(format!(
            "{} {code}. {}",
            lang.text("Vorschau fehlgeschlagen. Robocopy-Code", "Preview failed. Robocopy code"),
            log.detail
        )),
    };
    status(lang.text("Vorschau wird ausgewertet …", "Reading preview …"));
    if cancel.load(Ordering::Relaxed) {
        return Err(lang
            .text("Vorschau abgebrochen.", "Preview canceled.")
            .to_owned());
    }
    let log = scratch.0.join("brobocopy-run.log");
    let changes = classify(&roots, job, &log, cancel, lang).map_err(|error| {
        if error.kind() == io::ErrorKind::Interrupted {
            return lang
                .text("Vorschau abgebrochen.", "Preview canceled.")
                .to_owned();
        }
        format!(
            "{} {}",
            lang.text(
                "Die Robocopy-Vorschau konnte nicht vollständig ausgewertet werden.",
                "The Robocopy preview could not be fully read."
            ),
            io_text(&error, lang)
        )
    })?;
    Ok(Plan {
        creates_target: roots.missing,
        changes,
    })
}

fn local_time() -> SYSTEMTIME {
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut now) };
    now
}

pub(crate) fn today() -> String {
    let now = local_time();
    format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
}

pub fn report(job: &Job, outcome: Outcome, detail: String, seconds: u64) -> Report {
    let now = local_time();
    Report {
        job_id: job.id.clone(),
        source: job.source.clone(),
        target: job.target.clone(),
        time: format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        ),
        name: job.name.clone(),
        outcome,
        detail,
        seconds,
        log: None,
        code: None,
        copied: 0,
        counts_unknown: false,
        replaced: None,
        deleted: 0,
        failed: 0,
        dry_run: false,
    }
}

impl Plan {
    fn fill(&self, report: &mut Report) {
        report.copied = self.count(Action::Copy) as u64;
        report.replaced =
            Some((self.count(Action::Replace) + self.count(Action::Attributes)) as u64);
        report.deleted = (self.count(Action::Delete) + self.count(Action::DeleteDir)) as u64;
    }
}

pub fn preview_report(job: &Job, plan: &Result<Plan, String>, seconds: u64) -> Report {
    let mut report = match plan {
        Ok(plan) => {
            let mut report = report(job, Outcome::Completed, String::new(), seconds);
            plan.fill(&mut report);
            report
        }
        Err(error) => report(job, Outcome::Skipped, error.clone(), seconds),
    };
    report.dry_run = true;
    report
}

pub fn execute_with_status(
    job: &Job,
    lang: Lang,
    cancel: &AtomicBool,
    data: &Path,
    console: Option<Console>,
    status: &dyn Fn(&str),
) -> Report {
    let started = Instant::now();
    let finish = |kind, detail| report(job, kind, detail, started.elapsed().as_secs());
    let canceled = || {
        finish(
            Outcome::Aborted,
            lang.text("Durch den Nutzer beendet.", "Canceled by the user.")
                .into(),
        )
    };
    if cancel.load(Ordering::Relaxed) {
        return canceled();
    }
    let effective = match job.for_log_date(&today(), lang) {
        Ok(effective) => effective,
        Err(error) => return finish(Outcome::Skipped, error),
    };
    let job = effective.as_ref();
    let roots = match resolve(job, lang, cancel, status) {
        Ok(roots) => roots,
        Err(_) if cancel.load(Ordering::Relaxed) => return canceled(),
        Err(error) => return finish(Outcome::Skipped, error),
    };
    status(lang.text("Robocopy wird ausgeführt …", "Robocopy is running …"));
    let log_dir = data.join("logs");
    let (result, saved) = match invoke(
        job,
        &roots,
        Invocation::Run(log_dir.as_path(), console),
        lang,
        cancel,
    ) {
        Ok(result) => result,
        Err(error) => {
            return finish(
                Outcome::Failed,
                format!(
                    "{} {}",
                    lang.text(
                        "Robocopy konnte nicht ausgeführt werden.",
                        "Robocopy could not be run."
                    ),
                    io_text(&error, lang)
                ),
            )
        }
    };
    let summary = match &result {
        ChildResult::Exited(_, log)
            if !log.directory_denied && !job.advanced.extra.has(Switch::HideSummary) => log.summary,
        _ => None,
    };
    let mut report = match result {
        ChildResult::Preview(_) => unreachable!(),
        ChildResult::Canceled => canceled(),
        ChildResult::Exited(code, log) if (0..8).contains(&code) && !log.directory_denied => {
            let text = if code == 0 && !job.mode.moves_source() && !job.mode.removes_extras() {
                lang.text("Keine Dateiänderungen.", "No file changes.")
            } else if code & 4 != 0 {
                lang.text(
                    "Robocopy meldet Abweichungen.",
                    "Robocopy reported mismatches.",
                )
            } else {
                lang.text("Auftrag ausgeführt.", "Job finished.")
            };
            let mut report = finish(Outcome::Completed, log.completed_detail(text, lang));
            report.code = Some(code);
            report
        }
        ChildResult::Exited(code, log) => {
            let mut report = finish(Outcome::Failed, log.detail);
            report.code = Some(code);
            report
        }
    };
    if let Some((folders, files)) = summary {
        report.copied = files[1];
        report.failed = files[4] + folders[4];
    } else {
        report.counts_unknown = true;
    }
    match saved {
        Some(Ok(name)) => report.log = Some(name),
        Some(Err(error)) => report.detail.push_str(&format!(
            " {} {}",
            lang.text(
                "Detailprotokoll konnte nicht gespeichert werden.",
                "Could not save the detailed log."
            ),
            io_text(&error, lang)
        )),
        None => {}
    }
    report
}
