//! Small helpers around Windows calls.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HFONT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowRect, HMENU, MB_ICONERROR, MB_OK, MessageBoxW, SW_SHOWNORMAL, SendMessageW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_SETFONT, WS_CHILD, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default()
}

pub fn show_error(owner: Option<HWND>, text: &str) {
    unsafe { MessageBoxW(owner, &HSTRING::from(text), w!("Audio Switcher"), MB_OK | MB_ICONERROR) };
}

/// Opens a web page, or a program with its arguments, the way a double-click would.
pub fn open(what: &str, arguments: &str) {
    let (what, arguments) = (HSTRING::from(what), HSTRING::from(arguments));
    unsafe { ShellExecuteW(None, w!("open"), &what, &arguments, None, SW_SHOWNORMAL) };
}

pub fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> LRESULT {
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }
}

pub fn set_font(window: HWND, font: HFONT) {
    send(window, WM_SETFONT, font.0 as usize, 1);
}

/// Makes a button, a list or another control. Its place and size come later, from the layout.
pub fn control(parent: HWND, class: PCWSTR, text: &str, style: u32, ex_style: WINDOW_EX_STYLE, id: u16) -> Result<HWND> {
    unsafe {
        CreateWindowExW(
            ex_style,
            class,
            &HSTRING::from(text),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(id as usize as *mut _)),
            Some(instance()),
            None,
        )
    }
}

/// Copies a text into one of the fixed-size fields that Windows structures have. Cuts it if needed.
pub fn copy_text(text: &str, field: &mut [u16]) {
    field.fill(0);
    let room = field.len() - 1;
    let mut used = 0;
    for letter in text.chars() {
        let mut units = [0; 2];
        let units = letter.encode_utf16(&mut units);
        if used + units.len() > room {
            break;
        }
        field[used..used + units.len()].copy_from_slice(units);
        used += units.len();
    }
}

/// The two halves of a message number, as Windows packs them.
pub fn low(value: usize) -> u16 {
    value as u16
}

pub fn high(value: usize) -> u16 {
    (value >> 16) as u16
}

/// Where a menu under a control belongs.
pub fn below(control: HWND) -> POINT {
    let mut place = RECT::default();
    let _ = unsafe { GetWindowRect(control, &mut place) };
    POINT { x: place.left, y: place.bottom }
}
