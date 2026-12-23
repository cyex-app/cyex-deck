//! Names the exe in Explorer and the task manager, with the app's icon and version.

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
    }
}
