//! L12 The Linux browser pick, as pure functions: `.desktop` files, `/proc` command lines and
//! which running browser to follow. Wayland has no way to ask which window was used last and
//! X11 would need a new dependency, so the newest running browser process stands in for it.

use std::path::{Path, PathBuf};

use super::args::{family, profile_args};
use super::{Launch, is_browser, stem};

/// A browser from a `.desktop` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    #[cfg_attr(not(test), allow(dead_code))] // Read by tests only; kept for logs and a future picker.
    pub name: String,
    /// The Exec line split into words, field codes gone: the program and its fixed flags.
    pub exec: Vec<String>,
    /// The program's name as a process list shows it (see `normalize`).
    pub stem: String,
}

/// The `[Desktop Entry]` of a browser: `Categories` has `WebBrowser`, or it handles https.
/// None for anything else, hidden entries and files that don't parse.
pub fn parse_desktop(text: &str) -> Option<Entry> {
    let (mut name, mut exec, mut browser, mut skip) = (None, None, false, false);
    let mut in_entry = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_entry) else {
            continue;
        };
        match key.trim() {
            "Name" => name = Some(value.trim().to_owned()),
            "Exec" => exec = Some(split_exec(value)),
            "Type" if value.trim() != "Application" => skip = true,
            "Hidden" if value.trim() == "true" => skip = true,
            "Categories" => browser |= value.split(';').any(|c| c == "WebBrowser"),
            "MimeType" => browser |= value.split(';').any(|m| m == "x-scheme-handler/https"),
            _ => {}
        }
    }
    let exec = exec.filter(|e| !e.is_empty())?;
    (browser && !skip).then(|| Entry {
        name: name.unwrap_or_default(),
        stem: exec_stem(&exec),
        exec,
    })
}

/// An Exec value as words (the desktop entry spec): double quotes group, a backslash escapes
/// `"`, `` ` ``, `$` and `\` inside them; `%f %F %u %U %i %c %k` and the other field codes are
/// dropped (a word that is only one goes), `%%` is `%`; Flatpak's `@@` markers go too.
pub fn split_exec(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut has = false;
    let mut quoted = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            '\\' if quoted && matches!(chars.peek(), Some('"' | '`' | '$' | '\\')) => {
                cur.extend(chars.next());
                has = true;
            }
            '%' => {
                if chars.next() == Some('%') {
                    cur.push('%');
                    has = true;
                }
            }
            c if c.is_whitespace() && !quoted => {
                if has || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                has = false;
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has || !cur.is_empty() {
        words.push(cur);
    }
    words.retain(|w| !matches!(w.as_str(), "@@" | "@@u" | "@@U"));
    words
}

/// What a process list calls the program an Exec starts: past `env NAME=value`, a Flatpak's
/// `--command=` or else its app id's last part, otherwise the file name.
pub fn exec_stem(exec: &[String]) -> String {
    let mut words = exec
        .iter()
        .skip_while(|w| w.as_str() == "env" || (w.contains('=') && !w.starts_with(['/', '-'])));
    let Some(first) = words.next() else {
        return String::new();
    };
    let base = |p: &str| p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
    if base(first) != "flatpak" {
        return normalize(&base(first));
    }
    let rest: Vec<&String> = words.collect();
    let named = rest.iter().find_map(|w| w.strip_prefix("--command="));
    let id = rest.iter().skip(1).find(|w| !w.starts_with('-')).and_then(|w| w.rsplit('.').next());
    normalize(&named.or(id).map(base).unwrap_or_default())
}

/// Linux packages name the browsers on the list differently: `google-chrome-stable`,
/// `brave-browser`, `microsoft-edge`, `firefox-esr`, `vivaldi-bin`.
pub fn normalize(name: &str) -> String {
    let mut n = stem(name);
    while let Some(short) = ["-bin", "-stable", "-beta", "-dev", "-nightly", "-unstable", "-esr", "-browser"]
        .iter()
        .find_map(|s| n.strip_suffix(s))
    {
        n = short.to_owned();
    }
    match n.as_str() {
        "google-chrome" => "chrome".into(),
        "microsoft-edge" => "msedge".into(),
        "mullvad" => "mullvadbrowser".into(),
        "tor" => "torbrowser".into(),
        _ => n,
    }
}

/// One process from /proc.
#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: u32,
    /// The program's name (the exe link's file name, else `comm`).
    pub exe: String,
    pub argv: Vec<String>,
    /// Field 22 of `stat`: clock ticks since boot.
    pub start: u64,
}

/// `/proc/<pid>/cmdline` as words (NUL-separated, a NUL ends each).
pub fn parse_cmdline(raw: &[u8]) -> Vec<String> {
    let mut words: Vec<String> = raw.split(|&b| b == 0).map(|w| String::from_utf8_lossy(w).into_owned()).collect();
    while words.last().is_some_and(String::is_empty) {
        words.pop();
    }
    words
}

/// Browsers start helpers with the same exe (`--type=renderer`, `-contentproc`): not windows.
fn is_main(argv: &[String]) -> bool {
    !argv.iter().any(|a| a.starts_with("--type=") || a == "-contentproc")
}

/// The browser process started last, helpers aside. `installed`: normalised stems. V118-107 One
/// that ended but wasn't collected yet has no command line: not a browser in use.
pub fn newest_browser<'a>(procs: &'a [Proc], installed: &[String]) -> Option<&'a Proc> {
    procs
        .iter()
        .filter(|p| !p.argv.is_empty() && is_main(&p.argv) && is_browser(&normalize(&p.exe), installed))
        .max_by_key(|p| p.start)
}

/// What to start for the running browser `p`: its own exe if that is a file on this system
/// (not a Flatpak's `/app/…`, nor a snap's `/snap/…`: started past `/snap/bin` it opens another,
/// empty profile, V118-107); else the installed entry of that name with its fixed flags
/// (`flatpak run … org.mozilla.firefox`); else the bare name, found on PATH. The profile
/// flags from its command line come last.
pub fn launch_for(p: &Proc, exe_link: Option<&Path>, installed: &[Entry], exists: impl Fn(&Path) -> bool) -> Launch {
    let name = normalize(&p.exe);
    let profile = profile_args(family(&name), &p.argv);
    let own = exe_link.filter(|l| !l.starts_with("/app") && !l.starts_with("/snap") && exists(l)).map(Path::to_path_buf);
    // A snap's program may be called otherwise than its entry (Chromium's is `chrome`).
    let snap = exe_link.and_then(|l| l.strip_prefix("/snap").ok()?.iter().next()).map(|n| normalize(&n.to_string_lossy()));
    let (exe, mut args) = match own {
        Some(path) => (path, Vec::new()),
        None => match installed.iter().find(|e| e.stem == name || Some(&e.stem) == snap.as_ref()) {
            Some(e) => (PathBuf::from(&e.exec[0]), e.exec[1..].to_vec()),
            None => (PathBuf::from(&p.exe), Vec::new()),
        },
    };
    args.extend(profile);
    Launch { exe, args }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    const FIREFOX: &str = "[Desktop Entry]\nVersion=1.0\nName=Firefox Web Browser\nName[de]=Firefox\nExec=/usr/lib/firefox/firefox %u\nType=Application\nCategories=GNOME;GTK;Network;WebBrowser;\nMimeType=text/html;x-scheme-handler/https;\n[Desktop Action new-window]\nName=New\nExec=firefox --new-window %u\n";

    #[test]
    fn a_firefox_entry() {
        let e = parse_desktop(FIREFOX).unwrap();
        assert_eq!(e.name, "Firefox Web Browser");
        assert_eq!(e.exec, s(&["/usr/lib/firefox/firefox"]));
        assert_eq!(e.stem, "firefox");
    }

    #[test]
    fn a_flatpak_entry() {
        let t = "[Desktop Entry]\nName=Firefox\nExec=/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=firefox --file-forwarding org.mozilla.firefox @@u %u @@\nType=Application\nMimeType=x-scheme-handler/https;\n";
        let e = parse_desktop(t).unwrap();
        assert_eq!(
            e.exec,
            s(&[
                "/usr/bin/flatpak",
                "run",
                "--branch=stable",
                "--arch=x86_64",
                "--command=firefox",
                "--file-forwarding",
                "org.mozilla.firefox"
            ])
        );
        assert_eq!(e.stem, "firefox");
    }

    #[test]
    fn not_browsers() {
        assert!(parse_desktop("[Desktop Entry]\nName=Vim\nExec=vim %F\nCategories=Utility;TextEditor;\n").is_none());
        assert!(parse_desktop("[Desktop Entry]\nName=X\nExec=x\nCategories=WebBrowser;\nHidden=true\n").is_none());
        assert!(parse_desktop("[Desktop Entry]\nName=X\nCategories=WebBrowser;\n").is_none());
        assert!(parse_desktop("[Desktop Entry]\nName=L\nType=Link\nExec=x\nCategories=WebBrowser;\n").is_none());
        assert!(parse_desktop("").is_none());
    }

    #[test]
    fn exec_codes_and_quotes() {
        assert_eq!(
            split_exec(r#""/opt/My Browser/b" --new-window %U"#),
            s(&["/opt/My Browser/b", "--new-window"])
        );
        assert_eq!(split_exec("b --url=%u --icon %i %c %k 100%%"), s(&["b", "--url=", "--icon", "100%"]));
        assert_eq!(split_exec(r#"b "a \"q\" \\ \$x""#), s(&["b", r#"a "q" \ $x"#]));
        assert_eq!(split_exec(r#"b "" c"#), s(&["b", "", "c"]));
        assert_eq!(split_exec("  "), Vec::<String>::new());
    }

    #[test]
    fn stems_past_wrappers() {
        assert_eq!(exec_stem(&s(&["env", "MOZ_ENABLE_WAYLAND=1", "firefox"])), "firefox");
        assert_eq!(exec_stem(&s(&["/usr/bin/google-chrome-stable"])), "chrome");
        assert_eq!(exec_stem(&s(&["/usr/bin/brave-browser-stable"])), "brave");
        assert_eq!(exec_stem(&s(&["chromium-browser"])), "chromium");
        assert_eq!(exec_stem(&s(&["flatpak", "run", "org.mozilla.firefox"])), "firefox");
        assert_eq!(exec_stem(&[]), "");
    }

    #[test]
    fn linux_names_become_the_list_ones() {
        for (from, to) in [
            ("google-chrome-stable", "chrome"),
            ("google-chrome-beta", "chrome"),
            ("microsoft-edge-stable", "msedge"),
            ("brave-browser", "brave"),
            ("vivaldi-bin", "vivaldi"),
            ("firefox-esr", "firefox"),
            ("firefox", "firefox"),
            ("zen-bin", "zen"),
            ("mullvad-browser", "mullvadbrowser"),
            ("Chromium", "chromium"),
        ] {
            assert_eq!(normalize(from), to);
        }
    }

    #[test]
    fn cmdlines_split_on_nuls() {
        assert_eq!(
            parse_cmdline(b"/usr/bin/firefox\0-P\0Work Twitch\0"),
            s(&["/usr/bin/firefox", "-P", "Work Twitch"])
        );
        assert_eq!(parse_cmdline(b"x\0\0y\0"), s(&["x", "", "y"]));
        assert!(parse_cmdline(b"").is_empty());
    }

    fn p(pid: u32, exe: &str, argv: &[&str], start: u64) -> Proc {
        Proc {
            pid,
            exe: exe.into(),
            argv: s(argv),
            start,
        }
    }

    #[test]
    fn the_newest_main_process_wins() {
        let list = [
            p(1, "firefox", &["/usr/lib/firefox/firefox"], 100),
            p(2, "firefox", &["/usr/lib/firefox/firefox", "-contentproc", "x"], 900),
            p(3, "chromium", &["/usr/lib/chromium/chromium"], 500),
            p(4, "chromium", &["/usr/lib/chromium/chromium", "--type=renderer"], 800),
            p(5, "bash", &["bash"], 950),
            p(6, "chromedriver", &["chromedriver"], 990),
        ];
        assert_eq!(newest_browser(&list, &[]).map(|x| x.pid), Some(3));
        assert!(newest_browser(&list[4..], &[]).is_none());
        assert!(newest_browser(&[], &[]).is_none());
    }

    #[test]
    fn v118_107_an_ended_browser_isnt_the_one_in_use() {
        let list = [p(1, "chrome", &["/opt/google/chrome/chrome"], 5), p(9, "firefox", &[], 999)];
        assert_eq!(newest_browser(&list, &[]).map(|x| x.pid), Some(1));
    }

    #[test]
    fn v118_107_a_snap_starts_through_its_own_entry() {
        let entry = parse_desktop(
            "[Desktop Entry]\nName=Firefox\nExec=env BAMF_DESKTOP_FILE_HINT=/var/lib/snapd/desktop/applications/firefox_firefox.desktop /snap/bin/firefox %u\nCategories=WebBrowser;\n",
        )
        .unwrap();
        let exe = "/snap/firefox/5091/usr/lib/firefox/firefox";
        let l = launch_for(&p(1, "firefox", &[exe, "-P", "x"], 1), Some(Path::new(exe)), &[entry], |_| true);
        assert_eq!(l.exe, PathBuf::from("env"));
        assert_eq!(l.args[1..], s(&["/snap/bin/firefox", "-P", "x"]));

        let entry = parse_desktop("[Desktop Entry]\nName=Chromium\nExec=/snap/bin/chromium %U\nCategories=WebBrowser;\n").unwrap();
        let exe = "/snap/chromium/3012/usr/lib/chromium-browser/chrome";
        let l = launch_for(&p(1, "chrome", &[exe], 1), Some(Path::new(exe)), &[entry], |_| true);
        assert_eq!(l.exe, PathBuf::from("/snap/bin/chromium"));
    }

    #[test]
    fn installed_names_count() {
        let list = [p(1, "foxfork-bin", &["foxfork-bin"], 1)];
        assert!(newest_browser(&list, &[]).is_none());
        assert_eq!(newest_browser(&list, &["foxfork".into()]).map(|x| x.pid), Some(1));
    }

    #[test]
    fn launches_carry_the_profile() {
        let ff = p(1, "firefox", &["/usr/lib/firefox/firefox", "-P", "Alt Twitch", "-no-remote"], 1);
        let l = launch_for(&ff, Some(Path::new("/usr/lib/firefox/firefox")), &[], |_| true);
        assert_eq!(l.exe, PathBuf::from("/usr/lib/firefox/firefox"));
        assert_eq!(l.args, s(&["-P", "Alt Twitch", "-no-remote"]));

        let ch = p(
            2,
            "chromium",
            &["/usr/lib/chromium/chromium", "--user-data-dir=/home/a/c", "--profile-directory=Profile 1"],
            1,
        );
        let l = launch_for(&ch, None, &[], |_| true);
        assert_eq!(l.exe, PathBuf::from("chromium"));
        assert_eq!(l.args, s(&["--user-data-dir=/home/a/c"]));

        let brave = p(3, "brave", &["/opt/brave.com/brave/brave"], 1);
        let l = launch_for(&brave, Some(Path::new("/opt/brave.com/brave/brave")), &[], |_| true);
        assert!(l.args.is_empty());
    }

    #[test]
    fn a_flatpak_starts_through_flatpak() {
        let entry = parse_desktop(
            "[Desktop Entry]\nName=Firefox\nExec=flatpak run --command=firefox org.mozilla.firefox @@u %u @@\nCategories=WebBrowser;\n",
        )
        .unwrap();
        let ff = p(1, "firefox", &["/app/lib/firefox/firefox", "-P", "x"], 1);
        let l = launch_for(&ff, Some(Path::new("/app/lib/firefox/firefox")), &[entry], |_| true);
        assert_eq!(l.exe, PathBuf::from("flatpak"));
        assert_eq!(l.args, s(&["run", "--command=firefox", "org.mozilla.firefox", "-P", "x"]));
    }
}
