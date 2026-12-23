//! A plain message box for errors before any window exists (the release build has no
//! console): the Windows message box, or a helper program on Linux (L9). Blocks until it's closed.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod imp;

/// Shows `text` under `title`; returns once the user closed it.
pub fn show(title: &str, text: &str) {
    imp::show(title, text);
}

/// V118-S1 `text` with Retry and Cancel; true when the user picked Retry.
pub fn ask(title: &str, text: &str) -> bool {
    imp::ask(title, text)
}

/// L9 Helper programs to try in order, each with its argument list (no shell involved).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn dialog_commands(title: &str, text: &str) -> Vec<(&'static str, Vec<String>)> {
    // zenity reads its text as markup.
    let marked = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    vec![
        ("zenity", vec!["--error".into(), format!("--title={title}"), format!("--text={marked}")]),
        ("kdialog", vec!["--title".into(), title.into(), "--error".into(), text.into()]),
        ("xmessage", vec!["-center".into(), format!("{title}\n\n{text}")]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_and_args() {
        let c = dialog_commands("t", "a & <b>");
        let names: Vec<_> = c.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, ["zenity", "kdialog", "xmessage"]);
        assert_eq!(c[0].1, ["--error", "--title=t", "--text=a &amp; &lt;b&gt;"]);
        assert_eq!(c[1].1, ["--title", "t", "--error", "a & <b>"]);
        assert_eq!(c[2].1, ["-center", "t\n\na & <b>"]);
    }

    #[test]
    fn text_stays_one_argument() {
        let c = dialog_commands("t", "x; rm -rf / $(id)");
        assert!(c[1].1.contains(&"x; rm -rf / $(id)".to_string()));
    }
}
