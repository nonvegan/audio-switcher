//! Everything that talks to Windows.

mod audio;
mod hotkey_window;
mod icons;
mod main_window;
mod registry;
mod tray;
mod update;
mod util;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{
    ICC_BAR_CLASSES, ICC_LINK_CLASS, ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES, ICC_TAB_CLASSES,
    INITCOMMONCONTROLSEX, InitCommonControlsEx,
};
use windows::core::w;

pub fn run() {
    std::panic::set_hook(Box::new(|error| util::show_error(None, &format!("Audio Switcher has to close.\n\n{error}"))));

    // After an update, the old program may need a moment to end.
    let just_updated = std::env::args().any(|word| word == update::JUST_UPDATED);
    let mut tries = if just_updated { 100 } else { 1 };
    let mut only_one = take_mutex();
    while only_one.is_none() && tries > 1 {
        tries -= 1;
        std::thread::sleep(std::time::Duration::from_millis(100));
        only_one = take_mutex();
    }
    // A second start only shows the window of the first.
    if only_one.is_none() {
        main_window::show_running_one();
        return;
    }

    if just_updated {
        update::remove_old_program();
    }

    let controls = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES | ICC_LINK_CLASS | ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES | ICC_TAB_CLASSES,
    };
    let started = unsafe {
        let _ = InitCommonControlsEx(&controls);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()
    };
    if let Err(error) = started.and_then(|()| main_window::run(just_updated)) {
        util::show_error(None, &format!("Audio Switcher could not start.\n\n{error}"));
    }
}

/// Nothing if the program runs already. Windows drops the mutex when the program ends.
fn take_mutex() -> Option<HANDLE> {
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\AudioSwitcherRust")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return None;
        }
        Some(mutex)
    }
}
