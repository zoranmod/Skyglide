#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod config;
mod draw;
mod engine;
mod glass;
mod keys;
mod name_field;
mod net;
mod text;
mod ui;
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

fn main() {
    if let Err(error) = run() {
        platform::error(&format!("SkyGlide could not start.\n{error}"))
    }
}
fn run() -> std::io::Result<()> {
    std::fs::create_dir_all(config::dir())?;
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(config::dir().join("running.lock"))?;
    if lock.try_lock().is_err() {
        platform::activate_existing();
        return Ok(());
    }
    let cfg = config::Settings::load(&platform::name())?;
    platform::run(cfg)
}

#[cfg(test)]
mod render_tests;
