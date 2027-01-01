// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
#![windows_subsystem = "windows"]

mod release_check;
mod release_ui;
mod release_note;
mod takeover;
mod ui;
mod win;

fn main() {
    let unattended = std::env::args_os()
        .skip(1)
        .any(|argument| argument.eq_ignore_ascii_case(std::ffi::OsStr::new("/run")));
    std::process::exit(ui::open(unattended));
}
