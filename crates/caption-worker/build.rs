//! Names the exe in Explorer and the task manager, with the app's icon and version. On Windows it
//! also links the Visual C++ runtime in, as tauri-build does for the app: the worker then starts on
//! every PC and can say what is missing (V118-58).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        const ICON: &str = "../../app/icons/icon.ico";
        println!("cargo:rerun-if-changed={ICON}");
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon(ICON);
        res.set("ProductName", "cyex deck");
        res.set("FileDescription", "cyex deck captions");
        res.compile().expect("the exe's version resource");
        if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
            static_vcruntime();
        }
    }
}

/// From <https://github.com/ChrisDenton/static_vcruntime> (Apache-2.0 or MIT), as in tauri-build:
/// vcruntime from the static library, the C library from Windows itself. Only x64, all we ship.
#[cfg(windows)]
fn static_vcruntime() {
    // Rust names msvcrt.lib by itself; an empty object under that name stands in for it.
    #[rustfmt::skip]
    const EMPTY: [u8; 82] = [
        0x64, 0x86,
        1, 0, 94, 3, 96, 98, 60, 0, 0, 0, 1, 0, 0, 0, 0, 0, 132, 1, 46, 100, 114, 101, 99, 116, 118,
        101, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 60, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        10, 16, 0, 46, 100, 114, 101, 99, 116, 118, 101, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 4, 0, 0, 0,
    ];
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64") {
        return;
    }
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    std::fs::write(std::path::Path::new(&out).join("msvcrt.lib"), EMPTY).expect("the empty msvcrt.lib");
    println!("cargo:rustc-link-search=native={out}");
    for lib in ["libvcruntimed", "vcruntime", "vcruntimed", "libcmtd", "msvcrt", "msvcrtd", "libucrt", "libucrtd"] {
        println!("cargo:rustc-link-arg=/NODEFAULTLIB:{lib}.lib");
    }
    for lib in ["libcmt", "libvcruntime", "ucrt"] {
        println!("cargo:rustc-link-arg=/DEFAULTLIB:{lib}.lib");
    }
}
