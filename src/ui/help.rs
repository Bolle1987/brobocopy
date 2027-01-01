// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::win::wide;
use brobocopy::model::Lang;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::{
    AssocQueryStringW, PathGetArgsW, ShellExecuteExW, ASSOCF, ASSOCF_IS_PROTOCOL, ASSOCF_NONE,
    ASSOCF_NOTRUNCATE, ASSOCSTR, ASSOCSTR_COMMAND, ASSOCSTR_EXECUTABLE, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
    SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_APP};

#[path = "help_common.rs"]
mod help_common;
use self::help_common::browser_arguments;

pub(super) const OPEN_FAILED: u32 = WM_APP + 45;
const MANUAL_FILE: &str = "brobocopy-manual.html";

const MANUAL_URL: &str = "https://boll.digital/brobocopy/manual/";

pub(super) const ANCHORS: &[&str] = &[
    "main-window",
    "preview",
    "history",
    "options",
    "monitoring",
    "editor-folders",
    "editor-filters",
    "editor-comparison",
    "editor-transfer",
    "editor-logging",
    "editor-switches",
];

pub(super) const EDITOR_ANCHORS: [&str; 6] = [
    "editor-folders",
    "editor-filters",
    "editor-comparison",
    "editor-transfer",
    "editor-logging",
    "editor-switches",
];

fn manual_path() -> Option<PathBuf> {
    let next_to_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(MANUAL_FILE)));
    #[cfg(debug_assertions)]
    let in_repo = Some(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("docs")
            .join("manual")
            .join(MANUAL_FILE),
    );
    #[cfg(not(debug_assertions))]
    let in_repo = None;
    next_to_exe.into_iter().chain(in_repo).find(|p| p.is_file())
}

pub(super) fn open_error(lang: Lang) -> String {
    let message = lang.text("Das Handbuch konnte nicht geöffnet werden.", "Could not open the manual.");
    let path = manual_path().map_or_else(|| MANUAL_URL.to_owned(), |path| path.display().to_string());
    format!("{message}\r\n\r\n{path}")
}

fn query(anchor: &str, lang: Lang) -> String {
    format!("?lang={}#{anchor}", lang.text("de", "en"))
}

fn file_url(path: &str, anchor: &str, lang: Lang) -> String {
    let language = lang.text("de", "en");
    format!("{}?lang={language}#{language}-{anchor}", help_common::file_url_path(path))
}

fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

fn association_value(flags: ASSOCF, kind: ASSOCSTR, association: &str) -> Option<String> {
    let association = wide(association);
    let verb = wide("open");
    let mut buffer = vec![0u16; 2048];
    let mut length = buffer.len() as u32;
    let status = unsafe {
        AssocQueryStringW(
            flags,
            kind,
            association.as_ptr(),
            verb.as_ptr(),
            buffer.as_mut_ptr(),
            &mut length,
        )
    };
    (status == 0)
        .then(|| from_wide(&buffer))
        .filter(|text| !text.is_empty())
        .filter(|text| kind != ASSOCSTR_EXECUTABLE || !text.rsplit(['\\', '/']).next().unwrap_or_default().eq_ignore_ascii_case("OpenWith.exe"))
}

pub(crate) fn has_https() -> bool {
    association_value(ASSOCF_IS_PROTOCOL | ASSOCF_NOTRUNCATE, ASSOCSTR_EXECUTABLE, "https").is_some()
}

fn browser() -> Option<(String, String)> {
    [("http", ASSOCF_IS_PROTOCOL), ("https", ASSOCF_IS_PROTOCOL), (".html", ASSOCF_NONE)]
        .into_iter()
        .find_map(|(association, flags)| {
            let flags = flags | ASSOCF_NOTRUNCATE;
            Some((
                association_value(flags, ASSOCSTR_EXECUTABLE, association)?,
                association_value(flags, ASSOCSTR_COMMAND, association)?,
            ))
        })
}

fn shell_execute(file: &str, parameters: Option<&str>) -> bool {
    let file = wide(file);
    let parameters = parameters.map(wide);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    info.lpFile = file.as_ptr();
    info.lpParameters = parameters.as_ref().map_or(std::ptr::null(), |p| p.as_ptr());
    info.nShow = SW_SHOWNORMAL;
    unsafe { ShellExecuteExW(&mut info) != 0 }
}

// A local file opened through the shell loses "?lang=" and "#anchor", so the browser gets the address itself.
pub(super) fn open(hwnd: HWND, anchor: &'static str, lang: Lang) {
    debug_assert!(ANCHORS.contains(&anchor));
    let path = manual_path();
    let owner = hwnd as usize;
    let notify = move || unsafe {
        PostMessageW(owner as HWND, OPEN_FAILED, 0, 0);
    };
    let worker = std::thread::Builder::new().spawn(move || {
        let initialized = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        let open_manual = || {
            let Some(path) = path else {
                let url = format!("{MANUAL_URL}{}", query(anchor, lang));
                if !has_https() || !shell_execute(&url, None) {
                    notify();
                }
                return;
            };
            let path = path.to_string_lossy();
            let url = file_url(&path, anchor, lang);
            let opened = browser().is_some_and(|(executable, command)| {
                let wide_command = wide(&command);
                let args = unsafe { PathGetArgsW(wide_command.as_ptr()) };
                let len = (0..).take_while(|&i| unsafe { *args.add(i) } != 0).count();
                let arguments = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(args, len) });
                shell_execute(&executable, Some(&browser_arguments(&arguments, &url)))
            });
            if !opened {
                notify();
            }
        };
        open_manual();
        if initialized >= 0 {
            unsafe { CoUninitialize() };
        }
    });
    if worker.is_err() {
        notify();
    }
}
