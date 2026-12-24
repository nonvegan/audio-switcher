//! Looks for a newer release on GitHub and puts it in the place of this program.
//!
//! The internet is slow, so this happens on another thread. The window gets a message when there is
//! something to `take`.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use std::{env, fs, io, thread};

use audio_switcher::update::{LATEST, Version, read_checksum};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, PCWSTR, w};

/// The new program gets this word at its first start.
pub const JUST_UPDATED: &str = "--just-updated";

/// Far more than the program needs. Stops a download that never ends.
const MOST_BYTES: usize = 32 * 1024 * 1024;

type Problem = Box<dyn std::error::Error + Send + Sync>;

pub enum News {
    /// There is a newer release.
    Found(Version),
    /// This program is the latest.
    Nothing,
    CheckFailed(String),
    /// The new program is in place, and has to be started.
    Installed,
    InstallFailed(String),
}

pub struct Updates {
    window: HWND,
    message: u32,
    sender: Sender<News>,
    news: Receiver<News>,
}

impl Updates {
    /// `window` gets `message` when there is news.
    pub fn new(window: HWND, message: u32) -> Updates {
        let (sender, news) = channel();
        Updates { window, message, sender, news }
    }

    pub fn take(&self) -> Option<News> {
        self.news.try_recv().ok()
    }

    pub fn check(&self) {
        self.work(|| match latest() {
            Ok(version) if version > Version::of_this_program() => News::Found(version),
            Ok(_) => News::Nothing,
            Err(problem) => News::CheckFailed(problem.to_string()),
        });
    }

    pub fn install(&self, version: Version) {
        self.work(move || match download_and_install(version) {
            Ok(()) => News::Installed,
            Err(problem) => News::InstallFailed(problem.to_string()),
        });
    }

    fn work(&self, job: impl FnOnce() -> News + Send + 'static) {
        let (sender, window, message) = (self.sender.clone(), self.window.0 as usize, self.message);
        thread::spawn(move || {
            let _ = sender.send(job());
            let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0)) };
        });
    }
}

/// Starts the program again, after an update.
pub fn start_new_program() -> io::Result<()> {
    Command::new(env::current_exe()?).arg(JUST_UPDATED).spawn().map(drop)
}

/// Removes the program from before the update. It can take a moment until Windows lets go of it.
pub fn remove_old_program() {
    let Ok(program) = env::current_exe() else { return };
    thread::spawn(move || {
        for _ in 0..40 {
            match fs::remove_file(old_name(&program)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => thread::sleep(Duration::from_millis(250)),
                _ => return,
            }
        }
    });
}

fn old_name(program: &Path) -> PathBuf {
    program.with_extension("exe.old")
}

fn latest() -> Result<Version, Problem> {
    let page = Request::send(LATEST, false)?.leads_to()?;
    Version::from_page(&page).ok_or_else(|| "GitHub shows no release that can be used.".into())
}

fn download_and_install(version: Version) -> Result<(), Problem> {
    let checksums = Request::send(&version.checksums(), true)?.read()?;
    let right_sha256 = read_checksum(&checksums).ok_or("The release has no checksum.")?;
    let bytes = Request::send(&version.program(), true)?.read()?;
    let mut sha256 = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, &bytes, &mut sha256) }.ok()?;
    if sha256 != right_sha256 {
        return Err("The download is damaged.".into());
    }
    replace(&env::current_exe()?, &bytes)?;
    Ok(())
}

/// Windows doesn't let a running program be changed or deleted, but it can get another name.
fn replace(program: &Path, bytes: &[u8]) -> io::Result<()> {
    let (new, old) = (program.with_extension("exe.new"), old_name(program));
    let result = fs::write(&new, bytes).and_then(|()| fs::rename(program, &old)).and_then(|()| {
        fs::rename(&new, program).inspect_err(|_| {
            let _ = fs::rename(&old, program);
        })
    });
    if result.is_err() {
        let _ = fs::remove_file(&new);
    }
    result
}

/// One of the things that WinHTTP makes, closed when it is no longer used.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> windows::core::Result<Handle> {
        if handle.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Handle(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// A question to a web server. The fields are closed in this order, as Windows wants it.
struct Request {
    request: Handle,
    _server: Handle,
    _session: Handle,
}

impl Request {
    /// Only HTTPS. Windows checks the certificate, and never follows a link to plain HTTP.
    fn send(address: &str, follow_links: bool) -> Result<Request, Problem> {
        let (host, path) = address.strip_prefix("https://").and_then(|rest| rest.split_once('/')).ok_or("Not HTTPS.")?;
        let path = format!("/{path}");
        let agent = concat!("audio-switcher/", env!("CARGO_PKG_VERSION"));
        unsafe {
            let proxy = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
            let session = Handle::new(WinHttpOpen(&HSTRING::from(agent), proxy, PCWSTR::null(), PCWSTR::null(), 0))?;
            WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000)?;
            let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
            let request = Handle::new(WinHttpOpenRequest(
                server.0,
                w!("GET"),
                &HSTRING::from(path),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            if !follow_links {
                let off = WINHTTP_DISABLE_REDIRECTS.to_ne_bytes();
                WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off))?;
            }
            WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            Ok(Request { request, _server: server, _session: session })
        }
    }

    /// The address that the answer sends us to.
    fn leads_to(&self) -> Result<String, Problem> {
        let status = self.status()?;
        if status != 302 {
            return Err(format!("GitHub answered with code {status}.").into());
        }
        let mut address = [0u16; 1024];
        let mut size = size_of_val(&address) as u32;
        let place = Some(address.as_mut_ptr().cast());
        unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                place,
                &mut size,
                std::ptr::null_mut(),
            )?;
        }
        Ok(String::from_utf16_lossy(&address[..size as usize / 2]))
    }

    fn read(&self) -> Result<Vec<u8>, Problem> {
        let status = self.status()?;
        if status != 200 {
            return Err(format!("GitHub answered with code {status}.").into());
        }
        let (mut bytes, mut part) = (Vec::new(), vec![0; 64 * 1024]);
        loop {
            let mut read = 0;
            unsafe { WinHttpReadData(self.request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read)? };
            if read == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&part[..read as usize]);
            if bytes.len() > MOST_BYTES {
                return Err("The download is too large.".into());
            }
        }
    }

    fn status(&self) -> windows::core::Result<u32> {
        let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
        let place = Some(&mut status as *mut u32 as *mut _);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        unsafe {
            WinHttpQueryHeaders(self.request.0, what, PCWSTR::null(), place, &mut size, std::ptr::null_mut())?;
        }
        Ok(status)
    }
}
