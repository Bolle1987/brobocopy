// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::engine::robocopy_path;
use crate::export::{BATCH_END, BATCH_HEADER, BATCH_START};
use crate::model::{Job, Lang};
use crate::rcj::{decode_file_text, parse_job_arguments};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Import {
    pub jobs: Vec<Job>,
    pub skipped: Vec<String>,
}

impl Import {
    fn empty() -> Self {
        Self {
            jobs: Vec::new(),
            skipped: Vec::new(),
        }
    }

    fn skip(&mut self, line: usize, reason: &str, lang: Lang) {
        let label = lang.text("Zeile", "Line");
        self.skipped.push(format!("{label} {line}: {reason}"));
    }
}

struct Line {
    number: usize,
    text: String,
}

type Variables = HashMap<String, String>;

pub fn read(path: &Path, lang: Lang) -> Result<Import, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let script = decode_file_text(&bytes, true, lang)?;
    let lines = logical_lines(script.trim_end_matches('\u{1a}'));
    let variables = system_variables();
    if let Some(first) = lines.iter().position(|line| label(&line.text).is_some()) {
        if let Some((checked, header)) = generated_header(&lines[..first]) {
            let mut jobs = &lines[first..];
            if jobs.last().is_some_and(|line| line.text == BATCH_END) {
                jobs = &jobs[..jobs.len() - 1];
            }
            return Ok(generated(jobs, &checked, header, &variables, lang));
        }
    }
    let name = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(lang.text("Importierter Auftrag", "Imported job"));
    Ok(simple(&lines, variables, name, lang))
}

fn system_variables() -> Variables {
    let mut variables = HashMap::new();
    if let Ok(executable) = robocopy_path() {
        if let Some(windows) = executable.parent().and_then(Path::parent) {
            let windows = windows.to_string_lossy();
            variables.insert("SYSTEMROOT".into(), windows.into_owned());
            variables.insert("WINDIR".into(), variables["SYSTEMROOT"].clone());
        }
    }
    variables
}

fn logical_lines(script: &str) -> Vec<Line> {
    let mut result = Vec::new();
    let mut lines = script.lines().enumerate().peekable();
    while let Some((index, mut line)) = lines.next() {
        let mut text = String::new();
        while continues(line) && lines.peek().is_some() {
            text.push_str(&line[..line.len() - 1]);
            line = lines.next().unwrap().1;
        }
        text.push_str(line);
        result.push(Line {
            number: index + 1,
            text: text.trim_start().to_owned(),
        });
    }
    result
}

fn continues(line: &str) -> bool {
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(value) = chars.next() {
        if value == '"' {
            quoted = !quoted;
        } else if value == '^' && !quoted && chars.next().is_none() {
            return true;
        }
    }
    false
}

fn expand(line: &str, variables: &Variables) -> Option<String> {
    let mut result = String::with_capacity(line.len());
    let mut tail = line;
    while let Some((before, after)) = tail.split_once('%') {
        result.push_str(before);
        if let Some(rest) = after.strip_prefix('%') {
            result.push('%');
            tail = rest;
        } else {
            let (name, rest) = after.split_once('%')?;
            result.push_str(variables.get(&name.to_ascii_uppercase())?);
            tail = rest;
        }
    }
    result.push_str(tail);
    Some(result)
}

#[derive(Default)]
struct Tokens {
    values: Vec<String>,
    compound: bool,
    chain: bool,
    level: i32,
}

fn tokenize(line: &str) -> Option<Tokens> {
    let mut result = Tokens::default();
    let mut chars = line.chars();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    while let Some(value) = chars.next() {
        match value {
            '"' => {
                let slashes = word.chars().rev().take_while(|part| *part == '\\').count();
                if slashes % 2 != 0 {
                    return None;
                }
                quoted = !quoted;
                started = true;
            }
            '^' if !quoted => {
                word.push(chars.next()?);
                started = true;
            }
            value if !quoted && (value.is_ascii_whitespace() || "&|<>()".contains(value)) => {
                if started {
                    result.values.push(std::mem::take(&mut word));
                    started = false;
                }
                if !value.is_ascii_whitespace() {
                    result.compound = true;
                    result.chain |= "&|<>".contains(value);
                    result.level += i32::from(value == '(') - i32::from(value == ')');
                }
            }
            value => {
                word.push(value);
                started = true;
            }
        }
    }
    if started {
        result.values.push(word);
    }
    (!quoted).then_some(result)
}

fn robocopy(value: &str) -> bool {
    value
        .trim_matches('%')
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("robocopy") || name.eq_ignore_ascii_case("robocopy.exe")
        })
}

fn mentions_robocopy(line: &str) -> bool {
    line.split(|value: char| value.is_ascii_whitespace() || "\"&|<>()".contains(value))
        .any(robocopy)
}

fn read_command(tokens: &Tokens, lang: Lang) -> Result<Job, String> {
    let [command, source, target, switches @ ..] = tokens.values.as_slice() else {
        return Err(lang
            .text(
                "Robocopy benötigt einen Quell- und einen Zielordner.",
                "Robocopy requires a source and a destination folder.",
            )
            .into());
    };
    if tokens.compound || !robocopy(command) {
        return Err(dynamic(lang).into());
    }
    if switches
        .iter()
        .any(|value| value.eq_ignore_ascii_case("/L"))
    {
        return Err(lang
            .text(
                "Die Zeile enthält einen Robocopy-Probelauf (/L).",
                "The line contains a Robocopy dry run (/L).",
            )
            .into());
    }
    let job = parse_job_arguments(source.clone(), target.clone(), switches, lang)?;
    job.validate(lang)?;
    Ok(job)
}

fn dynamic(lang: Lang) -> &'static str {
    lang.text(
        "Der Robocopy-Befehl ist Teil eines dynamischen oder zusammengesetzten CMD-Ablaufs.",
        "The Robocopy command is part of a dynamic or compound CMD workflow.",
    )
}

fn simple(lines: &[Line], mut variables: Variables, name: &str, lang: Lang) -> Import {
    let mut result = Import::empty();
    let mut scopes = Vec::new();
    let mut delayed = None;
    let mut level = 0;
    let mut flow = false;
    let mut ordinal = 0;
    for line in lines {
        let text = line
            .text
            .strip_prefix('@')
            .unwrap_or(&line.text)
            .trim_start();
        let word = text
            .split_ascii_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if word == "rem" || text.starts_with(':') || text.is_empty() {
            continue;
        }
        let expanded = expand(text, &variables);
        let structure = tokenize(expanded.as_deref().unwrap_or(text));
        let candidate =
            mentions_robocopy(text) || expanded.as_deref().is_some_and(mentions_robocopy);
        let direct = structure
            .as_ref()
            .is_some_and(|tokens| tokens.values.first().is_some_and(|word| robocopy(word)));
        let echo = word == "echo" || word.starts_with("echo(");
        let data_only =
            (echo || word == "set") && !structure.as_ref().is_some_and(|tokens| tokens.chain);
        if direct || candidate && !data_only {
            ordinal += 1;
            if level > 0 || flow || !direct {
                result.skip(line.number, dynamic(lang), lang);
            } else if expanded.is_none()
                || delayed != Some(false)
                    && expanded.as_deref().is_some_and(|value| value.contains('!'))
            {
                result.skip(
                    line.number,
                    lang.text(
                        "Eine CMD-Variable im Robocopy-Befehl lässt sich nicht eindeutig auflösen.",
                        "A CMD variable in the Robocopy command cannot be resolved unambiguously.",
                    ),
                    lang,
                );
            } else if let Some(tokens) = &structure {
                match read_command(tokens, lang) {
                    Ok(mut job) => {
                        job.name = if ordinal == 1 {
                            name.to_owned()
                        } else {
                            format!("{name} ({ordinal})")
                        };
                        job.checked = false;
                        result.jobs.push(job);
                    }
                    Err(error) => result.skip(line.number, &error, lang),
                }
            }
        }
        if let Some(tokens) = structure {
            let flow_token = |token: &str| {
                ["goto", "exit", "call"]
                    .iter()
                    .any(|key| token.eq_ignore_ascii_case(key))
            };
            flow |= flow_token(&word)
                || (tokens.chain || matches!(word.as_str(), "if" | "for"))
                    && tokens.values.iter().any(|token| flow_token(token));
            if level > 0 || tokens.compound || matches!(word.as_str(), "if" | "for" | "call") {
                if tokens.values.iter().any(|token| {
                    token.eq_ignore_ascii_case("set")
                        || token.eq_ignore_ascii_case("setlocal")
                        || token.eq_ignore_ascii_case("endlocal")
                }) || word == "call"
                {
                    variables.clear();
                    scopes.clear();
                    delayed = None;
                }
            } else if word == "set" {
                if let Some(value) = expanded {
                    assign(&value, &mut variables, delayed);
                } else {
                    variables.clear();
                }
            } else if word == "setlocal" {
                scopes.push((variables.clone(), delayed));
                for setting in &tokens.values[1..] {
                    if setting.eq_ignore_ascii_case("DisableDelayedExpansion") {
                        delayed = Some(false);
                    } else if setting.eq_ignore_ascii_case("EnableDelayedExpansion") {
                        delayed = Some(true);
                    }
                }
            } else if word == "endlocal" {
                (variables, delayed) = scopes.pop().unwrap_or_default();
            }
            if !echo || tokens.chain {
                level = (level + tokens.level).max(0);
            }
        } else if matches!(word.as_str(), "if" | "for" | "call" | "goto") {
            flow = true;
        }
    }
    result
}

fn assign(line: &str, variables: &mut Variables, delayed: Option<bool>) {
    let assignment = line.get(3..).unwrap_or("").trim_start();
    let assignment = assignment
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(assignment);
    let Some((name, value)) = assignment.split_once('=') else {
        return;
    };
    let name = name.to_ascii_uppercase();
    if name.starts_with('/') {
        variables.clear();
    } else if value.is_empty() || delayed != Some(false) && value.contains('!') {
        variables.remove(&name);
    } else if !name.is_empty() {
        variables.insert(name, value.to_owned());
    }
}

fn label(text: &str) -> Option<usize> {
    text.strip_prefix(":brobocopy_job_")?.parse().ok()
}

fn cmd_text(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let mut value = String::new();
    while let Some(c) = chars.next() {
        value.push(match c {
            '^' => match chars.next()? {
                'r' => '\r',
                'n' => '\n',
                escaped => escaped,
            },
            '%' if chars.next()? == '%' => '%',
            '%' => return None,
            _ => c,
        });
    }
    Some(value)
}

struct JobHeader {
    name: String,
    note: String,
    log: Option<String>,
}

fn job_header(lines: &mut &[&str], note: &str) -> Option<JobHeader> {
    let (assignment, rest) = lines.split_first()?;
    let name = if let Some(text) = assignment.strip_prefix("set \"jobname=") {
        expand(text.strip_suffix('"')?, &Variables::new())?
    } else {
        cmd_text(assignment.strip_prefix("set jobname=")?)?
    };
    *lines = rest;
    let log = if let Some(path) = rest.first().and_then(|line| line.strip_prefix("rem log=")) {
        *lines = &rest[1..];
        Some(cmd_text(path)?)
    } else {
        None
    };
    Some(JobHeader { name, note: cmd_text(note)?, log })
}

fn take_note<'a>(lines: &mut &[&'a str]) -> &'a str {
    if let Some(note) = lines.first().and_then(|line| line.strip_prefix("rem ")) {
        *lines = &lines[1..];
        note
    } else {
        ""
    }
}

fn generated_header(head: &[Line]) -> Option<(HashSet<usize>, Option<JobHeader>)> {
    let lines: Vec<&str> = head.iter().map(|line| line.text.as_str())
        .filter(|text| !text.is_empty()).collect();
    let [BATCH_START, rest @ ..] = lines.as_slice() else {
        return None;
    };
    let mut body = rest;
    let note = take_note(&mut body);
    for expected in BATCH_HEADER.lines() {
        body = body.strip_prefix(&[expected])?;
    }
    let header = if body.first()?.starts_with("set \"preview=") {
        None
    } else {
        Some(job_header(&mut body, note)?)
    };
    let ["set \"preview=0\"" | "set \"preview=1\"", jobs @ .., "if defined brobocopy_cp chcp %brobocopy_cp% >nul", "exit /b %brobocopy_result%"] = body else {
        return None;
    };
    let (blocks, remainder) = jobs.as_chunks::<2>();
    if !remainder.is_empty() {
        return None;
    }
    let mut checked = HashSet::new();
    for [call, result] in blocks {
        let number = label(call.strip_prefix("call ")?)?;
        if *result != "if errorlevel 8 set \"brobocopy_result=8\"" || !checked.insert(number) {
            return None;
        }
    }
    Some((checked, header))
}

fn generated(lines: &[Line], checked: &HashSet<usize>, mut header: Option<JobHeader>, vars: &Variables, lang: Lang) -> Import {
    let mut result = Import::empty();
    let mut remaining = lines;
    let mut seen = HashSet::new();
    while let Some((head, tail)) = remaining.split_first() {
        let number = label(&head.text).unwrap();
        let split = tail
            .iter()
            .position(|line| label(&line.text).is_some())
            .unwrap_or(tail.len());
        remaining = &tail[split..];
        if !seen.insert(number) {
            result.skip(head.number, dynamic(lang), lang);
            continue;
        }
        match generated_job(&tail[..split], number, header.take(), vars, lang) {
            Ok(mut job) => {
                job.checked = checked.contains(&number);
                result.jobs.push(job);
            }
            Err(error) => result.skip(head.number, &error, lang),
        }
    }
    result
}

fn generated_job(
    block: &[Line],
    number: usize,
    header: Option<JobHeader>,
    vars: &Variables,
    lang: Lang,
) -> Result<Job, String> {
    let malformed = || dynamic(lang).to_owned();
    let lines: Vec<&str> = block
        .iter()
        .map(|line| line.text.as_str())
        .filter(|text| !text.is_empty())
        .collect();
    let [rest @ .., "exit /b %ERRORLEVEL%"] = lines.as_slice() else {
        return Err(malformed());
    };
    let mut body = rest;
    let header = match header {
        Some(header) => header,
        None => {
            let note = take_note(&mut body);
            job_header(&mut body, note).ok_or_else(malformed)?
        }
    };
    let (export_lang, body) = [Lang::De, Lang::En].into_iter().find_map(|lang| {
        let title = crate::export::job_title(&header.name, lang);
        let (prefix, rest) = body.split_at_checked(title.lines().count())?;
        title.lines().eq(prefix.iter().copied()).then_some((lang, rest))
    }).ok_or_else(malformed)?;
    let mut variables = vars.clone();
    variables.insert("BROBOCOPY_ID".into(), "{date}".into());
    let vars = &variables;
    let split = body.iter().position(|line| line.starts_with("if \"%preview%\"")).ok_or_else(malformed)?;
    let (preparation, commands) = body.split_at(split);
    let [skip, preview, "if errorlevel 8 exit /b 8", rest @ ..] = commands else {
        return Err(malformed());
    };
    if *skip != format!("if \"%preview%\"==\"0\" goto brobocopy_run_{number}") {
        return Err(malformed());
    }
    let preview = expand(preview, vars)
        .and_then(|line| tokenize(&line))
        .filter(|tokens| !tokens.compound && tokens.values.iter().any(|part| part == "/L"))
        .ok_or_else(malformed)?;
    let label = format!(":brobocopy_run_{number}");
    let split = rest.iter().position(|line| *line == label).ok_or_else(malformed)?;
    let (confirmation, run_lines) = rest.split_at(split);
    let [_, log_lines @ .., run] = run_lines else {
        return Err(malformed());
    };
    let tokens = expand(run, vars)
        .and_then(|line| tokenize(&line))
        .ok_or_else(malformed)?;
    let mut job = read_command(&tokens, lang)?;
    if crate::export::confirmation(&job, export_lang).lines().ne(confirmation.iter().copied()) {
        return Err(malformed());
    }
    let [program, from, to, ..] = preview.values.as_slice() else {
        return Err(malformed());
    };
    if !robocopy(program) || !same_path(from, &job.source) || !same_path(to, &job.target) {
        return Err(malformed());
    }
    job.name = header.name;
    job.note = header.note;
    if let Some(template) = header.log {
        let key = crate::job_options::EXTERNAL_LOGS
            .into_iter()
            .find(|key| job.advanced.extra.has(*key))
            .ok_or_else(malformed)?;
        let actual = job.advanced.extra.value(key).unwrap().to_owned();
        job.advanced.extra.set(key, Some(&template), lang)?;
        if job.for_log_date("{date}", lang)?.advanced.extra.value(key) != Some(actual.as_str()) {
            return Err(malformed());
        }
    }
    let id = crate::export::log_id(&job, export_lang, &label[1..])?;
    if id.lines().ne(log_lines.iter().copied()) {
        return Err(malformed());
    }
    let expected = crate::export::destination_drive_check(&job.target, export_lang);
    for create in [true, false] {
        job.create_target = create;
        let mut lines = expected.clone();
        crate::export::require_folders(&mut lines, &job, export_lang);
        if lines.lines().map(str::trim).eq(preparation.iter().copied()) {
            break;
        }
        if !create {
            return Err(malformed());
        }
    }
    job.validate(lang)?;
    Ok(job)
}

fn same_path(left: &str, right: &str) -> bool {
    let left: PathBuf = Path::new(left).components().collect();
    let right: PathBuf = Path::new(right).components().collect();
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}
