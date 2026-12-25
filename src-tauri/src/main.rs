#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod activity;
#[cfg(windows)]
mod desktop;
mod model;
mod updater;
#[cfg(windows)]
fn main() {
    desktop::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("DSH Desktop requires Windows 10/11 with WebView2.");
}
