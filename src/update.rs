//! Versions, and the files of a release on GitHub.
//!
//! This uses the normal web pages, not GitHub's API: the API answers only 60 questions an hour for
//! one internet address, and many people can share an address.

use std::fmt;

/// Leads to the page of the latest release.
pub const LATEST: &str = "https://github.com/nonvegan/audio-switcher/releases/latest";
const RELEASES: &str = "https://github.com/nonvegan/audio-switcher/releases";
/// The program in a release. `release.yml` gives the files their names.
const PROGRAM: &str = "audio-switcher.exe";
const CHECKSUMS: &str = "SHA256SUMS";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// Reads `0.1.0`.
    pub fn read(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|part| part.parse().ok());
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    pub fn of_this_program() -> Version {
        Version::read(env!("CARGO_PKG_VERSION")).expect("Cargo.toml has a normal version")
    }

    /// Reads the version from the address that `LATEST` leads to.
    pub fn from_page(address: &str) -> Option<Version> {
        Version::read(address.strip_prefix(RELEASES)?.strip_prefix("/tag/v")?)
    }

    pub fn program(self) -> String {
        format!("{RELEASES}/download/v{self}/{PROGRAM}")
    }

    pub fn checksums(self) -> String {
        format!("{RELEASES}/download/v{self}/{CHECKSUMS}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The SHA-256 that the program must have, from a file with lines like `1f3a...  audio-switcher.exe`.
pub fn read_checksum(checksums: &[u8]) -> Option<[u8; 32]> {
    let lines = std::str::from_utf8(checksums).ok()?.lines();
    let mut words = lines.map(|line| line.split_whitespace());
    let hex = words.find_map(|mut line| {
        let hex = line.next()?;
        (line.next()?.trim_start_matches('*') == PROGRAM).then_some(hex)
    })?;
    if hex.len() != 64 || !hex.bytes().all(|letter| letter.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * index..2 * index + 2], 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        let read = |text| Version::read(text).unwrap();
        assert!(read("0.10.0") > read("0.9.9"));
        assert!(read("1.0.0") > read("0.99.99"));
        assert_eq!(read("0.1.0").to_string(), "0.1.0");
        for wrong in ["", "1", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "1.2.3-beta"] {
            assert_eq!(Version::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn finds_the_version_and_its_files() {
        let version = Version::from_page("https://github.com/nonvegan/audio-switcher/releases/tag/v0.2.0").unwrap();
        assert_eq!(version, Version(0, 2, 0));
        let program = "https://github.com/nonvegan/audio-switcher/releases/download/v0.2.0/audio-switcher.exe";
        assert_eq!(version.program(), program);
        // Without a release, GitHub leads to the list. Other places are not ours.
        assert_eq!(Version::from_page("https://github.com/nonvegan/audio-switcher/releases"), None);
        assert_eq!(Version::from_page("https://example.com/releases/tag/v0.2.0"), None);
    }

    #[test]
    fn reads_the_checksum_of_the_program() {
        let (right, other) = ("0a".repeat(32), "ff".repeat(32));
        let read = |text: String| read_checksum(text.as_bytes());
        assert_eq!(read(format!("{other}  LICENSES.txt\n{right}  audio-switcher.exe\n")), Some([10; 32]));
        assert_eq!(read(format!("{right} *audio-switcher.exe\r\n")), Some([10; 32]));
        assert_eq!(read(format!("{other}  LICENSES.txt\n")), None);
        assert_eq!(read("0a  audio-switcher.exe".to_string()), None);
        assert_eq!(read_checksum(b"\xff\xfe"), None);
    }
}
