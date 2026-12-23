//! The Linux side of `fatal` (L9): zenity, else kdialog, else xmessage, else stderr only.
//! Not compiled on Windows; the program list is `dialog_commands` in `mod.rs`.

use std::process::Command;

use super::dialog_commands;

pub fn show(title: &str, text: &str) {
    // Always on stderr too: a terminal run, or a journal, still has it.
    eprintln!("{title}: {text}");
    for (program, args) in dialog_commands(title, text) {
        // A missing program fails to start; try the next one.
        let mut cmd = Command::new(program);
        if matches!(crate::sys::audio::without_stream_name(&mut cmd).args(&args).status(), Ok(s) if s.success()) {
            return;
        }
    }
}

/// V118-S1 Not used on Linux (WebView2's troubles only): shown without a choice.
pub fn ask(title: &str, text: &str) -> bool {
    show(title, text);
    false
}
