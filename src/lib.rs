// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
mod atomic_file;
pub mod cmd_import;
pub mod engine;
pub mod export;
pub mod job_options;
pub mod model;
pub mod monitor;
pub mod rcj;
mod portable_marker;
pub mod store;

use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;

pub fn instance_lock(name: &str) -> io::Result<Option<OwnedHandle>> {
    let name: Vec<u16> = format!(r"Local\brobocopy.{name}").encode_utf16().chain([0]).collect();
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if mutex.is_null() {
        return Err(io::Error::last_os_error());
    }
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let handle = unsafe { OwnedHandle::from_raw_handle(mutex) };
    Ok((!exists).then_some(handle))
}
