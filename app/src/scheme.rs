//! L3 Where the page finds a custom scheme (`cyexhls`, `cyexpic`). WebView2 on Windows serves
//! them as `http://<scheme>.localhost/`; WebKitGTK on Linux as `<scheme>://localhost/`. Every
//! scheme address in Rust goes through here; the page has `ui/src/lib/scheme.ts`.

/// The scheme's root, ending in `/`. `windows` picks the form (tests pass both).
pub fn base_for(name: &str, windows: bool) -> String {
    if windows {
        format!("http://{name}.localhost/")
    } else {
        format!("{name}://localhost/")
    }
}

/// This system's root of the scheme `name`.
pub fn scheme_base(name: &str) -> String {
    base_for(name, cfg!(windows))
}

/// The address of `path` (no leading slash) under the scheme `name`.
pub fn scheme_url(name: &str, path: &str) -> String {
    format!("{}{path}", scheme_base(name))
}

/// Both forms' origins without the trailing slash, for the CSP check in tests.
#[cfg(test)]
pub fn origins(name: &str) -> [String; 2] {
    [base_for(name, true), base_for(name, false)].map(|b| b.trim_end_matches('/').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l3_each_system_has_its_form() {
        assert_eq!(base_for("cyexhls", true), "http://cyexhls.localhost/");
        assert_eq!(base_for("cyexhls", false), "cyexhls://localhost/");
        let here = if cfg!(windows) { "http://cyexpic.localhost/a.png" } else { "cyexpic://localhost/a.png" };
        assert_eq!(scheme_url("cyexpic", "a.png"), here);
    }

    /// The page's policy has to allow both forms of both schemes.
    #[test]
    fn l3_the_policy_allows_both_forms() {
        let conf = include_str!("../tauri.conf.json");
        let part = |directive: &str| -> Vec<String> {
            let rest = conf.split(directive).nth(1).unwrap();
            rest.split(';').next().unwrap().split_whitespace().map(str::to_owned).collect()
        };
        for o in origins("cyexhls") {
            assert!(part("img-src").contains(&o), "img-src {o}");
            assert!(part("connect-src").contains(&o), "connect-src {o}");
        }
        for o in origins("cyexpic") {
            assert!(part("img-src").contains(&o), "img-src {o}");
        }
    }
}
