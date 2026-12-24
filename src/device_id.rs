//! The short id that the settings file uses for a sound device.

use std::fmt;

/// Windows calls a device `{0.0.0.00000000}.{f2c1e0a4-…}`. The settings keep only the last part,
/// in small letters and without the braces.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DeviceId(String);

impl DeviceId {
    /// Finds the first id in a text, if there is one.
    pub fn find(text: &str) -> Option<DeviceId> {
        const LENGTH: usize = 36;
        text.as_bytes().windows(LENGTH).find(|part| is_guid(part)).map(|part| {
            let id: String = part.iter().map(|&byte| char::from(byte.to_ascii_lowercase())).collect();
            DeviceId(id)
        })
    }

    /// The all-zero id, which the settings use for "no device".
    pub fn none() -> DeviceId {
        DeviceId("00000000-0000-0000-0000-000000000000".to_string())
    }

    pub fn is_none(&self) -> bool {
        *self == DeviceId::none()
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_guid(part: &[u8]) -> bool {
    part.iter().enumerate().all(|(position, byte)| match position {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_id_in_a_windows_device_name() {
        let id = DeviceId::find("{0.0.1.00000000}.{F2C1E0A4-1111-2222-3333-444455556666}").unwrap();
        assert_eq!(id.to_string(), "f2c1e0a4-1111-2222-3333-444455556666");
    }

    #[test]
    fn finds_nothing_in_other_text() {
        assert_eq!(DeviceId::find(""), None);
        assert_eq!(DeviceId::find("[]"), None);
        assert_eq!(DeviceId::find("f2c1e0a4-1111-2222-3333-44445555666"), None);
        assert_eq!(DeviceId::find("éééééééééééééééééééééééééééééééééééééééé"), None);
    }

    #[test]
    fn knows_the_empty_id() {
        assert!(DeviceId::find("00000000-0000-0000-0000-000000000000").unwrap().is_none());
    }
}
