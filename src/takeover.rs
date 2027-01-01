// Copyright (c) 2027 Bolle - https://github.com/Bolle1987

use std::io;

#[derive(Debug)]
pub struct Failed<E> {
    pub error: E,
    wanted: bool,
}

pub fn run<E: From<io::Error>>(
    has_settings: bool,
    ask: impl FnOnce() -> io::Result<bool>,
    apply: impl FnOnce(bool) -> Result<(), E>,
) -> Result<(), Failed<E>> {
    let answer = if has_settings { ask() } else { Ok(false) };
    let wanted = !matches!(answer, Ok(false));
    answer.map_err(E::from).and_then(apply).map_err(|error| Failed { error, wanted })
}

impl<E> Failed<E> {
    pub fn message(&self, program: &str, reason: &str, text: impl FnOnce(&'static str, &'static str) -> &'static str) -> String {
        let message = if self.wanted {
            text(
                "Übernahme fehlgeschlagen.\n{p} fragt beim nächsten Start noch einmal.",
                "Import failed.\n{p} asks again at the next start.",
            )
        } else {
            text(
                "Einrichtung nicht abgeschlossen.\n{p} versucht es beim nächsten Start noch einmal.",
                "Setup not completed.\n{p} tries again at the next start.",
            )
        };
        format!("{}\n\n{reason}", message.replace("{p}", program))
    }
}
