// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use crate::engine::{external_arguments, robocopy_path};
use crate::model::{Job, Lang, Mode};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use windows_sys::Win32::Foundation::{DuplicateHandle, DUPLICATE_SAME_ACCESS};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::WindowsAndMessaging::CharUpperBuffW;

fn monitor_lock(source: &OsStr, target: &OsStr, lang: Lang) -> Result<OwnedHandle, String> {
    let mut key = DefaultHasher::new();
    for path in [source, target] {
        let mut units: Vec<u16> = path.encode_wide().collect();
        unsafe { CharUpperBuffW(units.as_mut_ptr(), units.len() as u32) };
        units.hash(&mut key);
    }
    crate::instance_lock(&format!("monitor.{:016x}", key.finish()))
        .map_err(|error| error.to_string())?
        .ok_or_else(|| lang.text(
            "Für diese Quelle und dieses Ziel läuft bereits eine Überwachung.\r\nBitte zuerst das zugehörige Konsolenfenster schließen.",
            "Monitoring is already running for this source and destination.\r\nClose the existing console window first.",
        ).to_owned())
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "trigger", content = "amount", rename_all = "snake_case")]
pub enum Trigger {
    Both { changes: u32, minutes: u32 },
}

impl Trigger {
    pub fn thresholds(self) -> (u32, u32) {
        let Self::Both { changes, minutes } = self;
        (changes, minutes)
    }

    pub fn input_error(self, lang: Lang) -> Option<&'static str> {
        let (changes, minutes) = self.thresholds();
        if changes > i32::MAX as u32 || minutes > i32::MAX as u32 {
            Some(lang.text(
                "Die Zahl ist zu groß. Bitte eine kleinere Zahl eingeben.",
                "The number is too large. Enter a smaller number.",
            ))
        } else if changes == 0 || minutes == 0 {
            Some("Minimum 1")
        } else {
            None
        }
    }

    pub(crate) fn arguments(self) -> [String; 2] {
        let (changes, minutes) = self.thresholds();
        [format!("/MON:{changes}"), format!("/MOT:{minutes}")]
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct WatchJob {
    pub job: Job,
    #[serde(flatten)]
    pub trigger: Trigger,
}

impl WatchJob {
    pub fn validate(&self, lang: Lang) -> Result<(), String> {
        self.job.validate(lang)?;
        if self.job.mode != Mode::Copy || self.job.has_additional_effects() {
            return Err(lang.text(
                "Die Überwachung unterstützt nur Kopieraufträge ohne Änderungen an Zugriffsrechten, ohne /M und ohne /REG.",
                "Monitoring supports only copy jobs without permission changes, /M or /REG.",
            ).into());
        }
        if let Some(error) = self.trigger.input_error(lang) {
            return Err(error.into());
        }
        Ok(())
    }

    pub fn start(
        &self,
        lang: Lang,
        cancel: &std::sync::atomic::AtomicBool,
        status: &dyn Fn(&str),
    ) -> Result<Child, String> {
        const CREATE_NEW_CONSOLE: u32 = 0x00000010;
        self.validate(lang)?;
        let args = external_arguments(&self.job, lang, cancel, status)?;
        let executable = robocopy_path().map_err(|error| error.to_string())?;
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(lang
                .text("Überwachung abgebrochen.", "Monitoring canceled.")
                .into());
        }
        let lock = monitor_lock(&args[0], &args[1], lang)?;
        let mut child = Command::new(executable)
            .args(args)
            .args(self.trigger.arguments())
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map_err(|error| error.to_string())?;
        let mut child_lock = std::ptr::null_mut();
        let copied = unsafe {
            DuplicateHandle(
                GetCurrentProcess(), lock.as_raw_handle(), child.as_raw_handle(), &mut child_lock,
                0, 0, DUPLICATE_SAME_ACCESS,
            )
        };
        if copied == 0 {
            let error = std::io::Error::last_os_error();
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.to_string());
        }
        Ok(child)
    }
}
