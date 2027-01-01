// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

const BOM: &[u8] = b"\xef\xbb\xbf";

pub fn lock_file(path: &Path) -> io::Result<File> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match try_lock_file(path) {
            Err(error) if lock_busy(&error) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

pub fn lock_busy(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(2 | 32 | 33))
}

pub fn try_lock_file(path: &Path) -> io::Result<File> {
    const GENERIC_READ: u32 = 0x80000000;
    const GENERIC_WRITE: u32 = 0x40000000;
    const DELETE: u32 = 0x10000;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x04000000;
    match OpenOptions::new()
        .read(true)
        .write(true)
        .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
        .share_mode(0)
        .create_new(true)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)
    {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            OpenOptions::new().read(true).share_mode(0).open(path)
        }
        result => result,
    }
}

fn content(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

pub fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.strip_prefix(BOM).unwrap_or(bytes).split_inclusive(|&b| b == b'\n').map(content)
}

pub fn replace(bytes: &[u8], is_own: impl Fn(&[u8]) -> bool, line: Option<&str>) -> Vec<u8> {
    let body = bytes.strip_prefix(BOM).unwrap_or(bytes);
    let prefix = bytes.len() - body.len();
    let mut result = bytes[..prefix].to_vec();
    for raw in body.split_inclusive(|&b| b == b'\n') {
        if !is_own(content(raw)) {
            result.extend_from_slice(raw);
        }
    }
    if let Some(line) = line {
        let newline: &[u8] = if body.contains(&b'\n') && !body.windows(2).any(|p| p == b"\r\n") {
            b"\n"
        } else {
            b"\r\n"
        };
        if result.len() > prefix && !result.ends_with(b"\n") {
            result.extend_from_slice(newline);
        }
        result.extend_from_slice(line.as_bytes());
        result.extend_from_slice(newline);
    }
    result
}
