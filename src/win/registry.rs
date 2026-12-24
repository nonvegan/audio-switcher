//! "Start when Windows starts".

use std::env;

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
use windows::core::{HSTRING, PCWSTR, Result, w};

const RUN: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run");
/// The original's entry. Sharing it means that only one of the two programs starts with Windows.
const NAME: PCWSTR = w!("AudioSwitcher");

pub fn start_with_windows(on: bool) -> Result<()> {
    if !on {
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) };
        return if result == ERROR_FILE_NOT_FOUND { Ok(()) } else { result.ok() };
    }
    let program = env::current_exe().map_err(|_| windows::core::Error::from_thread())?;
    let command = HSTRING::from(format!("\"{}\"", program.display()));
    let bytes = (command.len() + 1) * size_of::<u16>();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(command.as_ptr().cast()), bytes as u32) }.ok()
}
