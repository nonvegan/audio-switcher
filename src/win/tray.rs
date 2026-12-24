//! The icon next to the clock.

use std::cell::Cell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFY_ICON_DATA_FLAGS, NOTIFY_ICON_INFOTIP_FLAGS,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};

use super::icons::Icon;
use super::util::copy_text;

pub struct Tray {
    window: HWND,
    message: u32,
    /// Kept here because Windows shows it for as long as the program runs.
    icon: Cell<Option<Icon>>,
}

impl Tray {
    /// `window` gets `message` for clicks on the icon.
    pub fn new(window: HWND, message: u32) -> Tray {
        Tray { window, message, icon: Cell::new(None) }
    }

    /// Shows the icon, or changes the one that is there.
    pub fn show(&self, icon: Icon, tip: &str) {
        let mut data = self.data(NIF_ICON | NIF_MESSAGE | NIF_TIP);
        data.hIcon = icon.handle();
        data.uCallbackMessage = self.message;
        copy_text(tip, &mut data.szTip);
        unsafe {
            if !Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() {
                let _ = Shell_NotifyIconW(NIM_ADD, &data);
            }
        }
        self.icon.set(Some(icon));
    }

    pub fn warn(&self, title: &str, text: &str) {
        self.say(title, text, NIIF_WARNING);
    }

    pub fn tell(&self, title: &str, text: &str) {
        self.say(title, text, NIIF_INFO);
    }

    fn say(&self, title: &str, text: &str, picture: NOTIFY_ICON_INFOTIP_FLAGS) {
        let mut data = self.data(NIF_INFO);
        data.dwInfoFlags = picture;
        copy_text(title, &mut data.szInfoTitle);
        copy_text(text, &mut data.szInfo);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    pub fn remove(&self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data(NOTIFY_ICON_DATA_FLAGS(0))) };
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: flags,
            ..Default::default()
        }
    }
}
