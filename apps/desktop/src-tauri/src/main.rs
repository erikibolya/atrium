#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The native Linux updater checks the signed candidate's embedded build
    // identity and dynamic libraries without starting GTK or a second instance.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    if std::env::args_os().skip(1).eq(["--version"]) {
        let info = atrium_desktop_lib::version::version_view();
        println!("{}", serde_json::to_string(&info).expect("desktop version"));
        return;
    }
    atrium_desktop_lib::run();
}
