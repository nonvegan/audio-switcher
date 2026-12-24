//! What GitHub says about the latest release, and whether it is newer than this program.

use std::fmt;

use serde_json::Value;

/// The program in a release. `release.yml` gives it this name.
const PROGRAM: &str = "audio-switcher.exe";
/// Downloads from anywhere else are refused.
const DOWNLOADS: &str = "https://github.com/nonvegan/audio-switcher/releases/download/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// Reads `0.1.0` or `v0.1.0`.
    pub fn read(text: &str) -> Option<Version> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|part| part.parse().ok());
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    pub fn of_this_program() -> Version {
        Version::read(env!("CARGO_PKG_VERSION")).expect("Cargo.toml has a normal version")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub address: String,
    /// The SHA-256 that the download must have.
    pub sha256: [u8; 32],
}

impl Release {
    /// Reads GitHub's answer. Nothing means that it isn't a release we can use.
    pub fn read(answer: &[u8]) -> Option<Release> {
        let answer: Value = serde_json::from_slice(answer).ok()?;
        let version = Version::read(answer["tag_name"].as_str()?)?;
        let program = answer["assets"].as_array()?.iter().find(|file| file["name"] == PROGRAM)?;
        let address = program["browser_download_url"].as_str()?;
        let sha256 = read_hex(program["digest"].as_str()?.strip_prefix("sha256:")?)?;
        address.starts_with(DOWNLOADS).then(|| Release { version, address: address.to_string(), sha256 })
    }
}

fn read_hex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|letter| letter.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * index..2 * index + 2], 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, address: &str, digest: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"SHA256SUMS"}},
            {{"name":"audio-switcher.exe","browser_download_url":"{address}","digest":"{digest}"}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let read = |text| Version::read(text).unwrap();
        assert!(read("v0.10.0") > read("0.9.9"));
        assert!(read("1.0.0") > read("0.99.99"));
        assert_eq!(read("v0.1.0").to_string(), "0.1.0");
        for wrong in ["", "v1", "1.2", "1.2.3.4", "1.2.x", "v1.2.3-beta"] {
            assert_eq!(Version::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn reads_a_release() {
        let address = format!("{DOWNLOADS}v0.2.0/audio-switcher.exe");
        let release = Release::read(&answer("v0.2.0", &address, &format!("sha256:{}", "0a".repeat(32)))).unwrap();
        assert_eq!(release, Release { version: Version(0, 2, 0), address, sha256: [10; 32] });
    }

    #[test]
    fn refuses_a_release_that_cannot_be_trusted() {
        let (address, digest) = (format!("{DOWNLOADS}v0.2.0/audio-switcher.exe"), format!("sha256:{}", "0a".repeat(32)));
        assert_eq!(Release::read(&answer("v0.2.0", "https://example.com/audio-switcher.exe", &digest)), None);
        assert_eq!(Release::read(&answer("v0.2.0", &address, "")), None);
        assert_eq!(Release::read(&answer("v0.2.0", &address, "sha256:0a")), None);
        assert_eq!(Release::read(br#"{"message":"Not Found"}"#), None);
        assert_eq!(Release::read(b"<html>"), None);
    }
}
