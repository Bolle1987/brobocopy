// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

use std::fs::File;
use std::io::{self, Write};
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
use std::path::{Component, Path, Prefix};
use windows_sys::Win32::Foundation::GENERIC_WRITE;
use windows_sys::Win32::Storage::FileSystem::{
    FileDispositionInfo, FileRenameInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO,
    FILE_RENAME_INFO,
};

pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_with(path, |file| file.write_all(bytes))
}

pub(crate) fn write_with(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    let target = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    for attempt in 0..128 {
        let temp = path.with_file_name(temp_name(attempt));
        if target.eq_ignore_ascii_case(temp.file_name().unwrap()) {
            continue;
        }
        let mut file = match File::options()
            .write(true)
            .access_mode(GENERIC_WRITE | DELETE)
            .share_mode(0)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || temp.is_dir() => continue,
            Err(e) => return Err(e),
        };
        let result = write(&mut file).and_then(|_| file.sync_all()).and_then(|_| replace(&file, &path));
        if result.is_err() {
            let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
            unsafe {
                SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfo,
                    std::ptr::addr_of!(info).cast(), std::mem::size_of_val(&info) as u32);
            }
        }
        return result;
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn temp_name(attempt: u32) -> String {
    format!("{}-{}-{attempt}.tmp", env!("CARGO_PKG_NAME"), std::process::id())
}

fn replace(file: &File, path: &Path) -> io::Result<()> {
    let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) || name.len() > 32767 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if name.len() >= 260 {
        if let Some(Component::Prefix(prefix)) = path.components().next() {
            match prefix.kind() {
                Prefix::Disk(_) => { name.splice(..0, r"\\?\".encode_utf16()); }
                Prefix::UNC(..) => { name.splice(..2, r"\\?\UNC\".encode_utf16()); }
                _ => {}
            }
        }
    }
    let size = std::mem::size_of::<FILE_RENAME_INFO>() + name.len() * 2;
    let mut buffer = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    unsafe {
        (*info).Anonymous.ReplaceIfExists = 1;
        (*info).FileNameLength = (name.len() * 2) as u32;
        std::ptr::copy_nonoverlapping(name.as_ptr(), std::ptr::addr_of_mut!((*info).FileName).cast(), name.len());
        if SetFileInformationByHandle(file.as_raw_handle(), FileRenameInfo, info.cast(), size as u32) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
