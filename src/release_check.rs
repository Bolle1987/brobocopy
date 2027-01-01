// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

mod key;
mod openpgp;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS,
    WINHTTP_FLAG_REFRESH, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER,
    WinHttpReadData, WINHTTP_QUERY_STATUS_CODE,
    WinHttpSetStatusCallback, WINHTTP_ASYNC_RESULT, WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
    WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE, WINHTTP_CALLBACK_STATUS_READ_COMPLETE,
    WINHTTP_CALLBACK_STATUS_REQUEST_ERROR, WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE,
    WINHTTP_FLAG_ASYNC, WINHTTP_OPTION_CONTEXT_VALUE,
};

const OWNER: &str = "Bolle1987";
const TIMEOUT_MS: i32 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckError {
    Connection(u32),
    Response(u32),
    Signature,
    OtherKey([u8; 20], bool),
    Invalid,
}

pub type Outcome = Result<Option<String>, CheckError>;

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if part.is_empty() || (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn offer(program: &str, current: &str, data: &[u8]) -> Outcome {
    let prefix = format!("manifest={program}-update;\n{program}=");
    let version = std::str::from_utf8(data).ok()
        .and_then(|text| text.strip_prefix(&prefix))
        .and_then(|value| value.strip_suffix(";\n"))
        .ok_or(CheckError::Invalid)?;
    let new = numbers(version).ok_or(CheckError::Invalid)?;
    let installed = numbers(current).ok_or(CheckError::Invalid)?;
    Ok((new > installed).then(|| version.to_owned()))
}

fn decode_key(armor: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{CryptStringToBinaryA, CRYPT_STRING_BASE64, CRYPT_STRING_STRICT};
    let mut lines = std::str::from_utf8(armor).ok()?.trim().lines();
    if lines.next()? != "-----BEGIN PGP PUBLIC KEY BLOCK-----" || lines.next_back()? != "-----END PGP PUBLIC KEY BLOCK-----" {
        return None;
    }
    lines.find(|line| line.is_empty())?;
    let mut encoded = Vec::new();
    while let Some(line) = lines.next() {
        if line.starts_with('=') {
            if line.len() != 5 || lines.next().is_some() {
                return None;
            }
            break;
        }
        if !line.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')) {
            return None;
        }
        encoded.extend_from_slice(line.as_bytes());
    }
    if encoded.is_empty() {
        return None;
    }
    let mut buffer = vec![0; encoded.len()];
    let mut length = buffer.len() as u32;
    if unsafe { CryptStringToBinaryA(encoded.as_ptr(), length, CRYPT_STRING_BASE64 | CRYPT_STRING_STRICT,
        buffer.as_mut_ptr(), &mut length, null_mut(), null_mut()) } == 0 {
        return None;
    }
    buffer.truncate(length as usize);
    Some(buffer)
}

fn trusted_key(secure: u32) -> openpgp::PublicKey<'static> {
    let _ = secure;
    key::RELEASE_KEY
}

pub fn fingerprint(key: &[u8; 20]) -> String {
    key.chunks_exact(2).map(|p| format!("{:02X}{:02X}", p[0], p[1])).collect::<Vec<_>>().join(" ")
}

fn verify(program: &str, current: &str, file: &[u8], trusted: openpgp::PublicKey<'_>,
          diagnostic_key: impl FnOnce() -> Option<Vec<u8>>) -> Outcome {
    let end = file.iter().enumerate().filter(|(_, byte)| **byte == b'\n').nth(1)
        .map(|(index, _)| index + 1).ok_or(CheckError::Invalid)?;
    let (data, signature) = file.split_at(end);
    match openpgp::verify(data, signature, &[trusted]) {
        Ok(()) => return offer(program, current, data),
        Err(reason) if reason == openpgp::reason_issuer() => {}
        Err(_) => return Err(CheckError::Signature),
    }
    let bytes = diagnostic_key().ok_or(CheckError::Signature)?;
    let other = openpgp::primary_key(&bytes).ok_or(CheckError::Signature)?;
    if other.fingerprint == trusted.fingerprint || openpgp::verify(data, signature, &[other]).is_err() {
        return Err(CheckError::Signature);
    }
    let newer = offer(program, current, data)?.is_some();
    Err(CheckError::OtherKey(other.fingerprint, newer))
}

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Handle, CheckError> {
        if raw.is_null() { Err(connection_error()) } else { Ok(Handle(raw)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn connection_error() -> CheckError {
    CheckError::Connection(unsafe { GetLastError() })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn server() -> (&'static str, u16, u32) {
    ("raw.githubusercontent.com", 443, WINHTTP_FLAG_SECURE)
}

pub fn check(repository: &str, current: &str, cancel: &AtomicBool) -> Outcome {
    check_server(repository, env!("CARGO_PKG_NAME"), current, cancel, server())
}

fn check_server(repository: &str, program: &str, current: &str, cancel: &AtomicBool, (host, port, secure): (&str, u16, u32)) -> Outcome {
    static ACTIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ACTIVE.lock().unwrap();
    if cancel.load(Ordering::Acquire) {
        return Err(CheckError::Connection(995));
    }
    let agent = wide(&format!("{program}/{current}"));
    let host = wide(host);
    let path = format!("/{OWNER}/{repository}/main/VERSION");
    let session;
    let connection;
    unsafe {
        session = Handle::new(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), WINHTTP_FLAG_ASYNC))?;
        if WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS) == 0 {
            return Err(connection_error());
        }
        connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
    }
    let data = fetch(&connection, secure, &path, 256 + openpgp::SIG_MAX_LENGTH, cancel)?;
    verify(program, current, &data, trusted_key(secure), || {
        let path = format!("/{OWNER}/{repository}/main/signing-key.asc");
        decode_key(&fetch(&connection, secure, &path, 65536, cancel).ok()?)
    })
}

struct Transfer {
    completed: Sender<Result<u32, CheckError>>,
    data: Vec<u8>,
}

unsafe extern "system" fn completed(_: *mut c_void, context: usize, status: u32, info: *mut c_void, length: u32) {
    let transfer = context as *mut Transfer;
    if transfer.is_null() {
        return;
    }
    unsafe {
        if status == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
            drop(Box::from_raw(transfer));
            return;
        }
        let result = if status == WINHTTP_CALLBACK_STATUS_REQUEST_ERROR {
            Err(CheckError::Connection((*(info as *const WINHTTP_ASYNC_RESULT)).dwError))
        } else {
            Ok(length)
        };
        let _ = (*transfer).completed.send(result);
    }
}

fn wait(cancel: &AtomicBool, mut receive: impl FnMut(Duration) -> Result<Result<u32, CheckError>, RecvTimeoutError>) -> Result<u32, CheckError> {
    while !cancel.load(Ordering::Acquire) {
        match receive(Duration::from_millis(40)) {
            Ok(_) if cancel.load(Ordering::Acquire) => break,
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Err(CheckError::Connection(995))
}

fn fetch(connection: &Handle, secure: u32, path: &str, limit: usize, cancel: &AtomicBool) -> Result<Vec<u8>, CheckError> {
    if cancel.load(Ordering::Acquire) {
        return Err(CheckError::Connection(995));
    }
    let verb = wide("GET");
    let path = wide(path);
    unsafe {
        let request = Handle::new(WinHttpOpenRequest(
            connection.0, verb.as_ptr(), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_REFRESH | secure,
        ))?;
        let disabled = WINHTTP_DISABLE_REDIRECTS;
        let flags = WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE | WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE
            | WINHTTP_CALLBACK_STATUS_READ_COMPLETE | WINHTTP_CALLBACK_STATUS_REQUEST_ERROR | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING;
        let (sender, events) = channel();
        let next_event = || wait(cancel, |timeout| events.recv_timeout(timeout));
        let mut transfer = Box::new(Transfer { completed: sender, data: vec![0; limit + 1] });
        let context = std::ptr::from_mut(&mut *transfer) as usize;
        if WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, (&disabled as *const u32).cast(), 4) == 0
            || WinHttpSetOption(request.0, WINHTTP_OPTION_CONTEXT_VALUE, (&context as *const usize).cast(), size_of::<usize>() as u32) == 0
            || WinHttpSetStatusCallback(request.0, Some(completed), flags, 0).is_some_and(|old| old as usize == usize::MAX)
        {
            return Err(connection_error());
        }
        let transfer = Box::into_raw(transfer);
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, transfer as usize) == 0 {
            return Err(connection_error());
        }
        next_event()?;
        if WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err(connection_error());
        }
        next_event()?;
        let (mut status, mut size) = (0u32, 4u32);
        let query = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        if WinHttpQueryHeaders(request.0, query, null(), (&mut status as *mut u32).cast(), &mut size, null_mut()) == 0 {
            return Err(connection_error());
        }
        if status != 200 {
            return Err(CheckError::Response(status));
        }
        let mut used = 0;
        while !cancel.load(Ordering::Acquire) {
            let data = &mut (*transfer).data;
            let rest = &mut data[used..];
            if WinHttpReadData(request.0, rest.as_mut_ptr().cast(), rest.len() as u32, null_mut()) == 0 {
                return Err(connection_error());
            }
            let read = next_event()?;
            if read == 0 {
                let mut data = std::mem::take(&mut (*transfer).data);
                data.truncate(used);
                return Ok(data);
            }
            used += read as usize;
            if used > limit {
                return Err(CheckError::Invalid);
            }
        }
        Err(CheckError::Connection(995))
    }
}
