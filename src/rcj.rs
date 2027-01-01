// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::engine::{check_scope, job_arguments};
use crate::job_options::{Junctions, Kind, Switch, EXTERNAL_LOGS, SWITCHES};
use crate::model::{Folders, Job, Lang, Mode};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::str::FromStr;
use windows_sys::Win32::Globalization::{
    GetACP, MultiByteToWideChar, WideCharToMultiByte, CP_UTF8, MB_ERR_INVALID_CHARS,
    WC_NO_BEST_FIT_CHARS,
};

fn decode_ansi(bytes: &[u8], page: u32) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    let size = i32::try_from(bytes.len()).ok()?;
    let convert = |output, capacity| unsafe {
        MultiByteToWideChar(
            page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            size,
            output,
            capacity,
        )
    };
    let length = convert(null_mut(), 0);
    if length <= 0 {
        return None;
    }
    let mut output = vec![0u16; length as usize];
    if convert(output.as_mut_ptr(), length) != length {
        return None;
    }
    String::from_utf16(&output).ok()
}

pub(crate) fn decode_file_text(
    bytes: &[u8],
    prefer_utf8: bool,
    lang: Lang,
) -> Result<String, String> {
    let utf8 = |bytes: &[u8]| std::str::from_utf8(bytes).ok().map(str::to_owned);
    let text = if let Some(bytes) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        utf8(bytes)
    } else if matches!(bytes.get(..2), Some([0xff, 0xfe] | [0xfe, 0xff])) {
        let (pairs, remainder) = bytes[2..].as_chunks::<2>();
        if remainder.is_empty() {
            let decode = if bytes[0] == 0xfe {
                u16::from_be_bytes
            } else {
                u16::from_le_bytes
            };
            let units: Vec<_> = pairs.iter().copied().map(decode).collect();
            String::from_utf16(&units).ok()
        } else {
            None
        }
    } else if prefer_utf8 {
        utf8(bytes).or_else(|| decode_ansi(bytes, unsafe { GetACP() }))
    } else {
        decode_ansi(bytes, unsafe { GetACP() })
    };
    text.filter(|value| !value.contains('\0')).ok_or_else(|| {
        lang.text(
            "Die Zeichenkodierung der Datei konnte nicht gelesen werden.",
            "Could not read the file's character encoding.",
        )
        .into()
    })
}

fn encode_ansi(text: &str, lang: Lang) -> Result<Vec<u8>, String> {
    let page = unsafe { GetACP() };
    if page == CP_UTF8 {
        return Ok(text.as_bytes().to_vec());
    }
    let error = || {
        format!(
            "{} ({page})",
            lang.text(
                "Der Auftrag enthält Zeichen außerhalb der Windows-Codepage für RCJ-Dateien.",
                "The job contains characters outside the Windows code page for RCJ files.",
            )
        )
    };
    let units: Vec<_> = text.encode_utf16().collect();
    let size = i32::try_from(units.len()).map_err(|_| error())?;
    let mut used_default = 0;
    let mut convert = |output, capacity| unsafe {
        WideCharToMultiByte(
            page,
            WC_NO_BEST_FIT_CHARS,
            units.as_ptr(),
            size,
            output,
            capacity,
            null(),
            &mut used_default,
        )
    };
    let length = convert(null_mut(), 0);
    if length <= 0 {
        return Err(error());
    }
    let mut bytes = vec![0; length as usize];
    if convert(bytes.as_mut_ptr(), length) != length
        || used_default != 0
        || decode_ansi(&bytes, page).as_deref() != Some(text)
    {
        return Err(error());
    }
    Ok(bytes)
}

#[derive(Clone, Copy)]
enum FileList {
    Included,
    ExcludedFiles,
    ExcludedFolders,
}

fn flag(argument: &str) -> Option<(&str, Option<&str>)> {
    (argument.starts_with('/') && !argument.starts_with("//")).then(|| {
        argument
            .split_once(':')
            .map_or((argument, None), |(name, value)| (name, Some(value)))
    })
}

fn invalid(lang: Lang, argument: &str) -> String {
    format!(
        "{} {argument}",
        lang.text("Ungültiger Robocopy-Parameter", "Invalid Robocopy argument")
    )
}

fn number<T: FromStr>(raw: &str, value: Option<&str>, lang: Lang) -> Result<T, String> {
    value
        .filter(|value| !value.is_empty() && value.bytes().all(|digit| digit.is_ascii_digit()))
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| invalid(lang, raw))
}

pub(crate) fn parse_job_arguments(
    source: String,
    target: String,
    args: &[String],
    lang: Lang,
) -> Result<Job, String> {
    let mut job = Job {
        name: lang.text("Importierter Auftrag", "Imported job").into(),
        source,
        target,
        folders: Folders::Top,
        retries: 1_000_000,
        delay: 30,
        checked: false,
        ..Job::default()
    };
    let mut files = FileList::Included;
    let mut mirror = false;
    let mut purge = false;
    let mut move_files = false;
    let mut move_tree = false;
    let mut exclude_junction_files = false;
    let mut exclude_junction_folders = false;
    for raw in args {
        let Some((key, value)) = flag(raw) else {
            match files {
                FileList::Included => job.patterns.push(raw.clone()),
                FileList::ExcludedFiles => job.advanced.excluded_files.push(raw.clone()),
                FileList::ExcludedFolders => job.excluded_folders.push(raw.clone()),
            }
            continue;
        };
        files = FileList::Included;
        match (key.to_ascii_uppercase().as_str(), value) {
            ("/IF", None) => {}
            ("/XF", None) => files = FileList::ExcludedFiles,
            ("/XD", None) => files = FileList::ExcludedFolders,
            ("/S", None) if job.folders != Folders::All => job.folders = Folders::NonEmpty,
            ("/S", None) => {}
            ("/E", None) => job.folders = Folders::All,
            ("/MIR", None) => mirror = true,
            ("/PURGE", None) => purge = true,
            ("/MOV", None) => move_files = true,
            ("/MOVE", None) => move_tree = true,
            ("/XJ", None) => {
                exclude_junction_files = true;
                exclude_junction_folders = true;
            }
            ("/XJF", None) => exclude_junction_files = true,
            ("/XJD", None) => exclude_junction_folders = true,
            ("/R", _) => job.retries = number(raw, value, lang)?,
            ("/W", _) => job.delay = number(raw, value, lang)?,
            ("/LEV", _) => job.advanced.levels = Some(number(raw, value, lang)?),
            ("/MT", None) => job.advanced.threads = Some(8),
            ("/MT", _) => job.advanced.threads = Some(number(raw, value, lang)?),
            ("/MIN" | "/MAX", _) => {
                let bytes: u64 = number(raw, value, lang)?;
                let size = Some(bytes);
                if key.eq_ignore_ascii_case("/MIN") {
                    job.advanced.min_bytes = size;
                } else {
                    job.advanced.max_bytes = size;
                }
            }
            ("/XO", None) => job.advanced.skip_older = true,
            ("/FFT", None) => job.advanced.fat_times = true,
            ("/DST", None) => job.advanced.dst = true,
            ("/Z", None) => job.advanced.restartable = true,
            ("/J", None) => job.advanced.unbuffered = true,
            ("/COMPRESS", None) => job.advanced.compress = true,
            ("/V", None) => {
                job.advanced.detail_log = true;
                job.advanced.verbose_log = true;
            }
            ("/SEC", None) => job
                .advanced
                .extra
                .set(Switch::CopyFlags, Some("DATS"), lang)?,
            ("/COPYALL", None) => {
                job.advanced
                    .extra
                    .set(Switch::CopyFlags, Some("DATSOU"), lang)?;
            }
            _ => {
                let Some(spec) = SWITCHES
                    .iter()
                    .find(|spec| spec.flag.eq_ignore_ascii_case(key))
                else {
                    return Err(format!(
                        "{} {raw}",
                        lang.text(
                            "Dieser Robocopy-Parameter lässt sich nicht importieren.",
                            "This Robocopy argument cannot be imported.",
                        )
                    ));
                };
                let setting = match (spec.kind, value) {
                    (Kind::Toggle, None) => "",
                    (Kind::Value(_), Some(value)) => value,
                    _ => return Err(invalid(lang, raw)),
                };
                job.advanced.extra.set(spec.key, Some(setting), lang)?;
            }
        }
    }
    if (move_files || move_tree) && (mirror || purge) {
        return Err(lang
            .text(
                "Verschieben lässt sich beim Import nicht mit /MIR oder /PURGE kombinieren.",
                "Moving cannot be combined with /MIR or /PURGE when importing.",
            )
            .into());
    }
    job.mode = if mirror {
        job.folders = Folders::All;
        Mode::Mirror
    } else if purge {
        Mode::Purge
    } else if move_tree {
        Mode::MoveTree
    } else if move_files {
        Mode::MoveFiles
    } else {
        Mode::Copy
    };
    job.advanced.extra.junctions = match (exclude_junction_files, exclude_junction_folders) {
        (true, true) => Junctions::ExcludeAll,
        (true, false) => Junctions::ExcludeFiles,
        (false, true) => Junctions::ExcludeDirectories,
        (false, false) => Junctions::Follow,
    };
    if job.source.is_empty() || job.target.is_empty() {
        let mut complete = job.clone();
        if complete.source.is_empty() {
            complete.source = r"C:\Quelle".into();
        }
        if complete.target.is_empty() {
            complete.target = r"C:\Ziel".into();
        }
        complete.validate(lang)?;
    } else {
        job.validate(lang)?;
        check_scope(&job, Path::new(&job.source), Path::new(&job.target), lang)?;
    }
    Ok(job)
}

fn without_comment(line: &str) -> (&str, bool) {
    let mut quoted = false;
    let bytes = line.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'"' => quoted = !quoted,
            b':' if !quoted && bytes.get(index + 1) == Some(&b':') => {
                return (&line[..index], true);
            }
            _ => {}
        }
    }
    (line, false)
}

fn unquote(line: &str, lang: Lang) -> Result<String, String> {
    let value = line.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|body| body.strip_suffix('"'))
        .unwrap_or(value);
    if value.contains('"') {
        return Err(invalid(lang, line));
    }
    Ok(value.to_owned())
}

fn words(line: &str, lang: Lang) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (index, character) in line.char_indices() {
        if character == '"' {
            quoted = !quoted;
        } else if character.is_ascii_whitespace() && !quoted {
            if start < index {
                words.push(line[start..index].replace('"', ""));
            }
            start = index + 1;
        }
    }
    if quoted {
        return Err(invalid(lang, line));
    }
    if start < line.len() {
        words.push(line[start..].replace('"', ""));
    }
    Ok(words)
}

pub fn read(path: &Path, lang: Lang) -> Result<Job, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let text = decode_file_text(&bytes, false, lang)?;
    let mut source = None;
    let mut target = None;
    let mut args = Vec::new();
    let mut continued_comment = false;
    for line in text.lines() {
        if continued_comment
            && line.starts_with("                       ")
            && !line.trim_start().starts_with('/')
        {
            continue;
        }
        let (content, comment) = without_comment(line);
        let content = content.trim();
        continued_comment = comment && content.starts_with('/');
        if content.is_empty() {
            continue;
        }
        if let Some((key, value)) = flag(content) {
            let root = if key.eq_ignore_ascii_case("/SD") || key.eq_ignore_ascii_case("/NOSD") {
                Some((&mut source, key.eq_ignore_ascii_case("/NOSD")))
            } else if key.eq_ignore_ascii_case("/DD") || key.eq_ignore_ascii_case("/NODD") {
                Some((&mut target, key.eq_ignore_ascii_case("/NODD")))
            } else {
                None
            };
            if let Some((slot, missing)) = root {
                let path = match (missing, value) {
                    (true, None) => String::new(),
                    (false, Some(value)) if !value.trim().is_empty() => unquote(value, lang)?,
                    _ => return Err(invalid(lang, content)),
                };
                if slot.replace(path).is_some() {
                    return Err(invalid(lang, content));
                }
            } else if EXTERNAL_LOGS
                .iter()
                .any(|switch| switch.spec().flag.eq_ignore_ascii_case(key))
            {
                let Some(value) = value else {
                    return Err(invalid(lang, content));
                };
                args.push(format!("{key}:{}", unquote(value, lang)?));
            } else {
                args.extend(words(content, lang)?);
            }
        } else {
            let value = unquote(content, lang)?;
            if args.is_empty() && crate::engine::is_folder_path(&value) {
                if source.is_none() {
                    source = Some(value);
                    continue;
                }
                if target.is_none() {
                    target = Some(value);
                    continue;
                }
            }
            args.push(value);
        }
    }
    if source.is_none() && target.is_none() && args.is_empty() {
        return Err(lang
            .text(
                "Die RCJ-Datei enthält keinen Auftrag.",
                "The RCJ file contains no job.",
            )
            .into());
    }
    let mut job = parse_job_arguments(
        source.unwrap_or_default(),
        target.unwrap_or_default(),
        &args,
        lang,
    )?;
    if let Some(stem) = path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
    {
        job.name = stem.to_owned();
    }
    Ok(job)
}

fn rcj_value(value: &str) -> String {
    if value.trim() == value {
        value.to_owned()
    } else {
        format!("\"{value}\"")
    }
}

pub fn write(
    path: &Path,
    job: &Job,
    include_source: bool,
    include_target: bool,
    lang: Lang,
) -> Result<(), String> {
    let effective = job.for_undated_log(lang)?;
    let job = effective.as_ref();
    job.validate(lang)?;
    let source: PathBuf = Path::new(&job.source).components().collect();
    let target: PathBuf = Path::new(&job.target).components().collect();
    check_scope(job, &source, &target, lang)?;
    crate::engine::check_export(job, path, lang)?;
    let mut content = String::new();
    for (include, folder, prefix, omitted) in [
        (include_source, &source, "/SD", "/NOSD"),
        (include_target, &target, "/DD", "/NODD"),
    ] {
        if include {
            write!(
                content,
                "\t{prefix}:{}\r\n",
                rcj_value(&folder.to_string_lossy())
            )
            .unwrap();
        } else {
            write!(content, "\t{omitted}\r\n").unwrap();
        }
    }
    if !job.patterns.is_empty() {
        content.push_str("\t/IF\r\n");
        for pattern in &job.patterns {
            write!(content, "\t\t{}\r\n", rcj_value(pattern)).unwrap();
        }
    }
    for argument in job_arguments(job, &source, &target, false)
        .iter()
        .skip(2 + job.patterns.len())
    {
        let value = argument.to_string_lossy();
        if flag(&value).is_some() {
            write!(content, "\t{value}\r\n").unwrap();
        } else {
            write!(content, "\t\t{}\r\n", rcj_value(&value)).unwrap();
        }
    }
    let bytes = encode_ansi(&content, lang)?;
    crate::atomic_file::write(path, &bytes).map_err(|error| error.to_string())
}
