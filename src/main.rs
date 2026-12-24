#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Audio Switcher only runs on Windows. Build it with ./windows.sh.");
    std::process::exit(1);
}
