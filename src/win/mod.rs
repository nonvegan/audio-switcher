//! Everything that talks to Windows.

mod audio;
mod hotkey_window;
mod icons;
mod main_window;
mod registry;
mod tray;
mod util;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{
    ICC_BAR_CLASSES, ICC_LINK_CLASS, ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES, ICC_TAB_CLASSES,
    INITCOMMONCONTROLSEX, InitCommonControlsEx,
};
use windows::core::w;

pub fn run() {
    std::panic::set_hook(Box::new(|error| util::show_error(None, &format!("Audio Switcher has to close.\n\n{error}"))));

    // A second start only shows the window of the first. Windows drops the mutex when we exit.
    let _mutex = unsafe { CreateMutexW(None, false, w!("Local\\AudioSwitcherRust")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        main_window::show_running_one();
        return;
    }

    let controls = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES | ICC_LINK_CLASS | ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES | ICC_TAB_CLASSES,
    };
    let started = unsafe {
        let _ = InitCommonControlsEx(&controls);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()
    };
    if let Err(error) = started.and_then(|()| main_window::run()) {
        util::show_error(None, &format!("Audio Switcher could not start.\n\n{error}"));
    }
}
