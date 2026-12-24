//! A hotkey, and how the settings file writes it down.

use crate::device_id::DeviceId;
use crate::keys;

pub const ALT: u32 = 1;
pub const CONTROL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotKey {
    /// The Windows key code, or 0 while none is chosen.
    pub key: u32,
    /// `ALT`, `CONTROL`, `SHIFT` and `WIN` added together.
    pub modifiers: u32,
    pub device: DeviceId,
}

impl HotKey {
    /// For example `Ctrl+Shift+F9`.
    pub fn label(&self) -> String {
        let mut label = String::new();
        for (modifier, name) in [(ALT, "Alt+"), (CONTROL, "Ctrl+"), (SHIFT, "Shift+"), (WIN, "Win+")] {
            if self.modifiers & modifier != 0 {
                label.push_str(name);
            }
        }
        label + &keys::name(self.key)
    }

    pub fn same_keys(&self, other: &HotKey) -> bool {
        self.key == other.key && self.modifiers == other.modifiers
    }

    /// Reads `[key,modifiers,device][key,modifiers,device]…`. Skips entries that make no sense.
    pub fn read_list(text: &str) -> Vec<HotKey> {
        text.split(']').filter_map(HotKey::read).collect()
    }

    fn read(entry: &str) -> Option<HotKey> {
        let mut parts = entry.trim_start_matches([',', '[', ' ']).split(',');
        Some(HotKey {
            key: parts.next()?.trim().parse().ok()?,
            modifiers: parts.next()?.trim().parse().ok()?,
            device: DeviceId::find(parts.next()?)?,
        })
    }

    pub fn write_list(hotkeys: &[HotKey]) -> String {
        hotkeys.iter().map(|h| format!("[{},{},{}]", h.key, h.modifiers, h.device)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAVED: &str = "[120,2,f2c1e0a4-1111-2222-3333-444455556666][65,13,a2c1e0a4-1111-2222-3333-444455556666]";

    #[test]
    fn reads_and_writes_the_same_text() {
        let hotkeys = HotKey::read_list(SAVED);
        assert_eq!(hotkeys.len(), 2);
        assert_eq!(hotkeys[0].label(), "Ctrl+F9");
        assert_eq!(hotkeys[1].label(), "Alt+Shift+Win+A");
        assert_eq!(HotKey::write_list(&hotkeys), SAVED);
    }

    #[test]
    fn empty_lists() {
        assert_eq!(HotKey::read_list(""), []);
        assert_eq!(HotKey::read_list("[]"), []);
    }

    /// The original program throws away every hotkey when one is damaged.
    #[test]
    fn one_damaged_entry_does_not_lose_the_others() {
        let hotkeys = HotKey::read_list(&format!("[x,2,nonsense][7]{SAVED}"));
        assert_eq!(hotkeys.len(), 2);
    }
}
