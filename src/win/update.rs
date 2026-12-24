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

use audio_switcher::update::{Release, Version};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, PCWSTR, w};

pub const PAGE: &str = "https://github.com/nonvegan/audio-switcher/releases/latest";
const LATEST: &str = "https://api.github.com/repos/nonvegan/audio-switcher/releases/latest";

/// The new program gets this word at its first start.
pub const JUST_UPDATED: &str = "--just-updated";

/// Far more than the program needs. Stops a download that never ends.
const MOST_BYTES: usize = 32 * 1024 * 1024;

type Problem = Box<dyn std::error::Error + Send + Sync>;

pub enum News {
    /// There is a newer release.
    Found(Release),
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
            Ok(release) if release.version > Version::of_this_program() => News::Found(release),
            Ok(_) => News::Nothing,
            Err(problem) => News::CheckFailed(problem.to_string()),
        });
    }

    pub fn install(&self, release: Release) {
        self.work(move || match download_and_install(&release) {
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

fn latest() -> Result<Release, Problem> {
    Release::read(&download(LATEST)?).ok_or_else(|| "GitHub shows no release that can be used.".into())
}

fn download_and_install(release: &Release) -> Result<(), Problem> {
    let bytes = download(&release.address)?;
    let mut sha256 = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, &bytes, &mut sha256) }.ok()?;
    if sha256 != release.sha256 {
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

/// Gets a file with HTTPS. Windows checks the certificate, and never follows a link to plain HTTP.
fn download(address: &str) -> Result<Vec<u8>, Problem> {
    let (host, path) = address.strip_prefix("https://").and_then(|rest| rest.split_once('/')).ok_or("Not HTTPS.")?;
    let path = format!("/{path}");
    let agent = concat!("audio-switcher/", env!("CARGO_PKG_VERSION"));
    let mut bytes = Vec::new();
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
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;

        let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut size,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(format!("{host} answered with error {status}.").into());
        }

        let mut part = vec![0; 64 * 1024];
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read)?;
            if read == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&part[..read as usize]);
            if bytes.len() > MOST_BYTES {
                return Err("The download is too large.".into());
            }
        }
    }
}
