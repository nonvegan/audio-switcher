//! The settings file: `%LOCALAPPDATA%\AudioSwitcher\AudioSwitcher.json`.
//!
//! It is the original program's own file, in the same format, so both programs can use it. Every
//! value is a text, also numbers and `True`/`False`. Entries that this program doesn't know stay as
//! they are.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde_json::Value;

use crate::device_id::DeviceId;

pub const CLOSE_TO_TRAY: &str = "CloseToTray";
pub const START_WITH_WINDOWS: &str = "AutoStartWithWindows";
pub const START_MINIMIZED: &str = "StartMinimized";
pub const DISABLE_HOTKEYS: &str = "DisableHotKeys";
pub const QUICK_SWITCH: &str = "EnableQuickSwitch";
pub const DUAL_SWITCH: &str = "DualSwitchMode";
pub const SHOW_DISABLED: &str = "ShowDisabledDevices";
pub const SHOW_UNKNOWN_IN_HOTKEYS: &str = "ShowUnknownDevicesInHotkeyList";
pub const SHOW_DISCONNECTED: &str = "ShowDisconnectedDevices";
pub const DEVICE_ICON_IN_TRAY: &str = "ShowDPDeviceIconInTray";

pub const TELL_ABOUT_UPDATES: &str = "UpdateNotificationsEnabled";

pub const HOTKEYS: &str = "HotKeys";
pub const FAVOURITES: &str = "FavouriteDevices";
pub const STARTUP_PLAYBACK: &str = "StartupPlaybackDeviceID";
pub const STARTUP_RECORDING: &str = "StartupRecordingDeviceID";
pub const WINDOW_WIDTH: &str = "WindowWidth";
pub const WINDOW_HEIGHT: &str = "WindowHeight";

pub struct Settings {
    file: PathBuf,
    values: BTreeMap<String, String>,
}

impl Settings {
    /// Reads the file. A missing one gives the default settings. A damaged one does too, and is kept
    /// under another name.
    pub fn open(file: &Path) -> io::Result<Settings> {
        let mut settings = Settings { file: file.to_path_buf(), values: BTreeMap::new() };
        match fs::read(file) {
            Ok(bytes) => match read_values(&bytes) {
                Some(values) => settings.values = values,
                None => fs::rename(file, file.with_extension("json.damaged"))?,
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        Ok(settings)
    }

    /// Text settings are empty when they are missing.
    pub fn text(&self, name: &str) -> &str {
        self.values.get(name).map_or("", String::as_str)
    }

    /// Switches are off when they are missing, except the one for updates.
    pub fn is_on(&self, name: &str) -> bool {
        match self.text(name).trim() {
            "" => name == TELL_ABOUT_UPDATES,
            value => value.eq_ignore_ascii_case("true"),
        }
    }

    pub fn number(&self, name: &str, default: i32) -> i32 {
        self.text(name).trim().parse().unwrap_or(default)
    }

    /// A device, unless none is chosen.
    pub fn device(&self, name: &str) -> Option<DeviceId> {
        DeviceId::find(self.text(name)).filter(|id| !id.is_none())
    }

    /// The favourite devices, in the order in which they were added.
    pub fn favourites(&self) -> Vec<DeviceId> {
        self.text(FAVOURITES).split(',').filter_map(DeviceId::find).collect()
    }

    pub fn set(&mut self, name: &str, value: impl ToString) -> io::Result<()> {
        let value = value.to_string();
        if self.values.get(name) == Some(&value) {
            return Ok(());
        }
        self.values.insert(name.to_string(), value);
        self.save()
    }

    pub fn set_on(&mut self, name: &str, on: bool) -> io::Result<()> {
        self.set(name, if on { "True" } else { "False" })
    }

    pub fn set_favourites(&mut self, favourites: &[DeviceId]) -> io::Result<()> {
        let list: Vec<String> = favourites.iter().map(|id| format!("[{id}]")).collect();
        self.set(FAVOURITES, if list.is_empty() { "[]".to_string() } else { list.join(",") })
    }

    /// Writes a new file next to the old one and then swaps them, so a crash can't leave half a file.
    fn save(&self) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let new_file = self.file.with_extension("json.new");
        fs::write(&new_file, serde_json::to_string_pretty(&self.values)?)?;
        fs::rename(&new_file, &self.file)
    }
}

fn read_values(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let values: BTreeMap<String, Value> = serde_json::from_slice(bytes).ok()?;
    let as_text = |value: Value| match value {
        Value::String(text) => text,
        other => other.to_string(),
    };
    Some(values.into_iter().map(|(name, value)| (name, as_text(value))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("audio-switcher-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            Folder(folder)
        }

        fn file(&self) -> PathBuf {
            self.0.join("AudioSwitcher.json")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The way the original writes it.
    const ORIGINAL: &str = "{\r\n   \"CloseToTray\" : \"True\",\r\n   \"HotKeys\" : \"[]\",\r\n   \
        \"FavouriteDevices\" : \"[f2c1e0a4-1111-2222-3333-444455556666],[a2c1e0a4-1111-2222-3333-444455556666]\",\r\n   \
        \"WindowWidth\" : \"312\",\r\n   \"PollForUpdates\" : \"60\",\r\n   \
        \"StartupPlaybackDeviceID\" : \"00000000-0000-0000-0000-000000000000\"\r\n}";

    #[test]
    fn reads_the_originals_file_and_keeps_what_it_does_not_know() {
        let folder = Folder::new("original");
        fs::write(folder.file(), ORIGINAL).unwrap();
        let mut settings = Settings::open(&folder.file()).unwrap();
        assert!(settings.is_on(CLOSE_TO_TRAY));
        assert!(!settings.is_on(START_MINIMIZED));
        assert_eq!(settings.number(WINDOW_WIDTH, 300), 312);
        assert_eq!(settings.number(WINDOW_HEIGHT, 400), 400);
        assert_eq!(settings.device(STARTUP_PLAYBACK), None);
        assert_eq!(settings.favourites().len(), 2);

        settings.set_on(START_MINIMIZED, true).unwrap();
        let again = Settings::open(&folder.file()).unwrap();
        assert!(again.is_on(START_MINIMIZED));
        assert_eq!(again.text("PollForUpdates"), "60");
        assert_eq!(again.favourites(), settings.favourites());
    }

    #[test]
    fn writes_favourites_like_the_original() {
        let folder = Folder::new("favourites");
        let mut settings = Settings::open(&folder.file()).unwrap();
        let ids = HOTKEY_IDS.map(|id| DeviceId::find(id).unwrap());
        settings.set_favourites(&ids).unwrap();
        assert_eq!(settings.text(FAVOURITES), format!("[{}],[{}]", HOTKEY_IDS[0], HOTKEY_IDS[1]));
        settings.set_favourites(&[]).unwrap();
        assert_eq!(settings.text(FAVOURITES), "[]");
    }

    const HOTKEY_IDS: [&str; 2] =
        ["f2c1e0a4-1111-2222-3333-444455556666", "a2c1e0a4-1111-2222-3333-444455556666"];

    #[test]
    fn keeps_a_damaged_file_under_another_name() {
        let folder = Folder::new("damaged");
        fs::write(folder.file(), "{ \"CloseToTray\" : ").unwrap();
        let settings = Settings::open(&folder.file()).unwrap();
        assert!(!settings.is_on(CLOSE_TO_TRAY));
        assert!(folder.0.join("AudioSwitcher.json.damaged").exists());
    }
}
