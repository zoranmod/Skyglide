#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod config;
mod draw;
mod engine;
mod glass;
mod keys;
mod layout;
mod name_field;
mod net;
mod text;
mod ui;
mod update;
#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as platform;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as platform;

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn build_name() -> String {
    let name = concat!("SkyGlide ", env!("CARGO_PKG_VERSION"));
    match option_env!("SKYGLIDE_BUILD_LABEL") {
        Some(label) if !label.is_empty() => format!("{name} · {label}"),
        _ => name.into(),
    }
}

fn main() {
    // LaunchServices should run this as the signed app, even alongside an
    // existing instance. Never open the lock, devices file or network here.
    #[cfg(target_os = "macos")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--check-input")
    {
        mac::check_input();
        return;
    }
    if let Err(error) = run() {
        platform::error(&format!("SkyGlide could not start.\n{error}"))
    }
}
fn login_launch() -> bool {
    std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--login")
}
fn run() -> std::io::Result<()> {
    std::fs::create_dir_all(config::dir())?;
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(config::dir().join("running.lock"))?;
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--after-update")
    {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while lock.try_lock().is_err() {
            if std::time::Instant::now() >= until {
                return Err(std::io::Error::other("Quit SkyGlide and open it again."));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    } else if lock.try_lock().is_err() {
        if !login_launch() {
            platform::activate_existing();
        }
        return Ok(());
    }
    let cfg = config::Settings::load(&platform::name())?;
    platform::run(cfg)
}

#[cfg(test)]
mod render_tests;
