// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::engine::{check_scope, job_arguments, robocopy_path};
use crate::job_options::{Switch, EXTERNAL_LOGS};
use crate::model::{Job, Lang};
use crate::monitor::{Trigger, WatchJob};
use std::fmt::Write;
use std::path::{Component, Path, PathBuf, Prefix};

fn arguments(job: &Job, lang: Lang, preview: bool) -> Result<Vec<String>, String> {
    job.validate(lang)?;
    let source: PathBuf = Path::new(&job.source).components().collect();
    let target: PathBuf = Path::new(&job.target).components().collect();
    check_scope(job, &source, &target, lang)?;
    let mut args = job_arguments(job, &source, &target, preview);
    if preview && job.advanced.extra.has(Switch::WaitForShare)
        && (network_path(&job.source) || network_path(&job.target))
    {
        for arg in &mut args {
            if arg == "/R:0" {
                *arg = format!("/R:{}", job.retries).into();
            } else if arg == "/W:0" {
                *arg = format!("/W:{}", job.delay).into();
            }
        }
        args.push("/TBD".into());
    }
    Ok(args.into_iter()
        .map(|argument| {
            let mut text = argument.to_string_lossy().into_owned();
            if text.ends_with('\\') {
                text.push('.');
            }
            text
        })
        .collect())
}

#[derive(Clone, Copy)]
enum CmdContext<'a> {
    Prompt,
    Batch(&'a Path),
}

pub fn command(job: &Job, lang: Lang) -> Result<String, String> {
    cmd_line(job, lang, false, CmdContext::Prompt, None)
}

fn cmd_quote(value: &str) -> String {
    format!("\"{}\"", value.replace('%', "%%"))
}

fn cmd_line(
    job: &Job,
    lang: Lang,
    preview: bool,
    context: CmdContext<'_>,
    trigger: Option<Trigger>,
) -> Result<String, String> {
    const LITERAL_PERCENT: &str = "%__BROBOCOPY_PERCENT__%";
    let prompt_quote = |value: &str| format!("\"{}\"", value.replace('%', LITERAL_PERCENT));
    let quote = |value: &str| match context {
        CmdContext::Prompt => prompt_quote(value),
        CmdContext::Batch(_) => cmd_quote(value),
    };
    let date = match context {
        CmdContext::Prompt => crate::engine::today(),
        CmdContext::Batch(_) => "{date}".to_owned(),
    };
    let prepared = job.for_log_date(&date, lang)?;
    let mut line = match context {
        CmdContext::Prompt => {
            let path = robocopy_path().map_err(|error| {
                format!(
                    "{} {error}",
                    lang.text(
                        "Robocopy-Pfad nicht verfügbar.",
                        "Robocopy path unavailable."
                    )
                )
            })?;
            prompt_quote(&path.to_string_lossy())
        }
        CmdContext::Batch(_) => String::from("\"%SystemRoot%\\System32\\robocopy.exe\""),
    };
    if let (false, CmdContext::Batch(path)) = (preview, context) {
        prepared.validate(lang)?;
        if prepared.advanced.extra.external_log()
            .and_then(|path| path.rsplit_once(['\\', '/']))
            .is_some_and(|(folders, _)| folders.contains("{date}"))
        {
            return Err(lang.text(
                "Für den CMD-Export bitte {date} nur im Dateinamen der Protokolldatei verwenden.",
                "For CMD export, use {date} only in the log file name.",
            ).into());
        }
        crate::engine::check_export(&prepared, path, lang)?;
    }
    for argument in arguments(&prepared, lang, preview)? {
        line.push(' ');
        let is_log = EXTERNAL_LOGS.iter().any(|key| {
            argument
                .strip_prefix(key.spec().flag)
                .is_some_and(|tail| tail.starts_with(':'))
        });
        if argument.starts_with('/') && !argument.starts_with("//") && !is_log {
            line.push_str(&argument);
        } else {
            let value = quote(&argument);
            if is_log && matches!(context, CmdContext::Batch(_)) {
                line.push_str(&value.replace("{date}", "%brobocopy_id%"));
            } else {
                line.push_str(&value);
            }
        }
    }
    for argument in trigger.into_iter().flat_map(Trigger::arguments) {
        line.push(' ');
        line.push_str(&argument);
    }
    if line.encode_utf16().count() > 8000 {
        return Err(lang
            .text(
                "Der Robocopy-Befehl ist zu lang für CMD.",
                "The Robocopy command is too long for CMD.",
            )
            .into());
    }
    if matches!(context, CmdContext::Prompt) && line.contains(LITERAL_PERCENT) {
        line = format!("set \"__BROBOCOPY_PERCENT__=%\"\r\n{line}");
    }
    Ok(line)
}

pub(crate) const BATCH_START: &str = "@echo off & color 2 & cls";
pub(crate) const BATCH_END: &str = "rem bRoboCopy Export https://github.com/Bolle1987";
pub(crate) const BATCH_HEADER: &str = "setlocal DisableDelayedExpansion\nset \"ERRORLEVEL=\"\nset \"brobocopy_result=0\"\nset \"brobocopy_cp=\"\nfor /f \"tokens=2 delims=:\" %%A in ('chcp') do for /f \"tokens=1 delims=. \" %%B in (\"%%A\") do set \"brobocopy_cp=%%B\"\nchcp 65001 >nul || exit /b 8\n";

fn cmd_text(value: &str) -> String {
    let mut text = String::new();
    for c in value.chars() {
        match c {
            '\r' => text.push_str("^r"),
            '\n' => text.push_str("^n"),
            '%' => text.push_str("%%"),
            '&' | '|' | '<' | '>' | '^' | '"' | '(' | ')' => {
                text.push('^');
                text.push(c);
            }
            _ => text.push(c),
        }
    }
    text
}

fn job_header(script: &mut String, job: &Job, single: bool, lang: Lang) -> Result<(), String> {
    let note = cmd_text(&job.note);
    let name = if job.name.contains('"') {
        format!("set jobname={}", cmd_text(&job.name))
    } else {
        format!("set {}", cmd_quote(&format!("jobname={}", job.name)))
    };
    if job.name.chars().any(char::is_control) || job.note.contains(['\0', '\u{1a}'])
        || name.len() > 8000 || note.len() > 8000
    {
        return Err(lang.text(
            "Für den CMD-Export bitte Länge und Zeichen von Auftragsname und Notiz prüfen.",
            "Check the length and characters of the job name and note for CMD export.",
        ).into());
    }
    if !note.is_empty() {
        writeln!(script, "rem {note}").unwrap();
    }
    if single {
        script.push('\n');
        script.push_str(BATCH_HEADER);
    }
    writeln!(script, "{name}").unwrap();
    if let Some(log) = job.advanced.extra.external_log()
        .filter(|value| value.contains("{job}") || value.contains("{date}"))
    {
        writeln!(script, "rem log={}", cmd_text(log)).unwrap();
    }
    Ok(())
}

pub(crate) fn job_title(name: &str, lang: Lang) -> String {
    let label = lang.text("Auftrag", "Job");
    if name.contains(['&', '|', '>', '<', '^', '(', ')', '"']) {
        format!("setlocal EnableDelayedExpansion\ntitle bRoboCopy - !jobname!\necho {label}: !jobname!\nendlocal\necho.\n")
    } else {
        format!("title bRoboCopy - %jobname%\necho {label}: %jobname%\necho.\n")
    }
}

pub(crate) fn log_id(job: &Job, lang: Lang, label: &str) -> Result<String, String> {
    let prepared = job.for_log_date("{date}", lang)?;
    let Some(log) = prepared.advanced.extra.external_log().filter(|path| path.contains("{date}")) else {
        return Ok(String::new());
    };
    let path = cmd_quote(log).replace("{date}", "%brobocopy_id%");
    Ok(format!("set \"RANDOM=\"\nset \"brobocopy_id=%RANDOM%-%RANDOM%\"\nif exist {path} goto {label}\n"))
}

fn network_path(value: &str) -> bool {
    matches!(Path::new(value).components().next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

pub(crate) fn destination_drive_check(target: &str, lang: Lang) -> String {
    let Some(Component::Prefix(prefix)) = Path::new(target).components().next() else {
        return String::new();
    };
    let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
        return String::new();
    };
    let drive = char::from(drive);
    let message = match lang {
        Lang::De => format!("Ziellaufwerk {drive}: ist nicht verfügbar. Auftrag übersprungen."),
        Lang::En => format!("Destination drive {drive}: is unavailable. Job skipped."),
    };
    format!("if not exist {drive}:\\. (\n  echo({message}\n  exit /b 8\n)\n")
}

pub(crate) fn require_folders(script: &mut String, job: &Job, lang: Lang) {
    for (path, required, missing) in [
        (
            &job.source,
            !network_path(&job.source),
            lang.text("Der Quellordner fehlt.", "The source folder is missing."),
        ),
        (
            &job.target,
            !job.create_target,
            lang.text(
                "Der Zielordner fehlt.",
                "The destination folder is missing.",
            ),
        ),
    ] {
        if required {
            let dir = format!("{}\\.", path.trim_end_matches(['\\', '/']));
            writeln!(
                script,
                "if not exist {} (\n  echo({missing}\n  exit /b 8\n)",
                cmd_quote(&dir)
            )
            .unwrap();
        }
    }
}

pub fn monitor_command(watch: &WatchJob, lang: Lang) -> Result<String, String> {
    watch.validate(lang)?;
    cmd_line(
        &watch.job,
        lang,
        false,
        CmdContext::Prompt,
        Some(watch.trigger),
    )
}

pub fn write_monitor(path: &Path, watch: &WatchJob, lang: Lang) -> Result<(), String> {
    watch.validate(lang)?;
    let command = cmd_line(
        &watch.job,
        lang,
        false,
        CmdContext::Batch(path),
        Some(watch.trigger),
    )?;
    let mut script = format!("{BATCH_START}\n");
    job_header(&mut script, &watch.job, true, lang)?;
    script.push_str(&job_title(&watch.job.name, lang));
    script.push_str("call :brobocopy_monitor\nset \"brobocopy_result=%ERRORLEVEL%\"\nif defined brobocopy_cp chcp %brobocopy_cp% >nul\nexit /b %brobocopy_result%\n\n:brobocopy_monitor\n");
    require_folders(&mut script, &watch.job, lang);
    script.push_str(&log_id(&watch.job, lang, "brobocopy_monitor")?);
    writeln!(script, "{command}\nexit /b %ERRORLEVEL%\n\n{BATCH_END}").unwrap();
    write_script(path, &script)
}

pub(crate) fn confirmation(job: &Job, lang: Lang) -> String {
    let yes = lang.text("j", "y");
    let question = if job.mode.moves_source() {
        lang.text(
            "Jetzt verschieben? Übertragene Dateien werden aus der Quelle entfernt.",
            "Move now? Transferred files will be removed from the source.",
        )
    } else {
        lang.text("Auftrag jetzt ausführen?", "Run this job now?")
    };
    format!(r#"set "answer="
set /p "answer={question} [{yes}/N]: "
setlocal EnableDelayedExpansion
if /i not "!answer!"=="{yes}" exit /b 0
endlocal
"#)
}

pub fn write_batch(path: &Path, jobs: &[Job], lang: Lang, preview: bool) -> Result<(), String> {
    let mut script = format!("{BATCH_START}\n");
    if let [job] = jobs {
        job_header(&mut script, job, true, lang)?;
    } else {
        script.push_str(BATCH_HEADER);
    }
    writeln!(script, "set \"preview={}\"", u8::from(preview)).unwrap();
    for (index, _) in jobs.iter().enumerate().filter(|(_, job)| job.checked) {
        writeln!(
            script,
            "call :brobocopy_job_{}\nif errorlevel 8 set \"brobocopy_result=8\"",
            index + 1
        )
        .unwrap();
    }
    script
        .push_str("if defined brobocopy_cp chcp %brobocopy_cp% >nul\nexit /b %brobocopy_result%\n");
    for (index, job) in jobs.iter().enumerate() {
        let run = cmd_line(job, lang, false, CmdContext::Batch(path), None)
            .map_err(|reason| format!("{}\n{reason}", job.name))?;
        writeln!(script, "\n:brobocopy_job_{}", index + 1).unwrap();
        if jobs.len() > 1 {
            job_header(&mut script, job, false, lang)?;
        }
        script.push_str(&job_title(&job.name, lang));
        script.push_str(&destination_drive_check(&job.target, lang));
        require_folders(&mut script, job, lang);
        writeln!(script, "if \"%preview%\"==\"0\" goto brobocopy_run_{}", index + 1).unwrap();
        let preview_run = cmd_line(job, lang, true, CmdContext::Batch(path), None)?;
        writeln!(script, "{preview_run}\nif errorlevel 8 exit /b 8").unwrap();
        script.push_str(&confirmation(job, lang));
        let label = format!("brobocopy_run_{}", index + 1);
        writeln!(script, ":{label}").unwrap();
        script.push_str(&log_id(job, lang, &label)?);
        writeln!(script, "{run}\nexit /b %ERRORLEVEL%").unwrap();
    }
    writeln!(script, "\n{BATCH_END}").unwrap();
    write_script(path, &script)
}

fn write_script(path: &Path, script: &str) -> Result<(), String> {
    crate::atomic_file::write(path, script.replace('\n', "\r\n").as_bytes())
        .map_err(|error| error.to_string())
}
