//! Which device comes next when the tray icon switches through them.

use crate::device_id::DeviceId;

/// The devices to try, best first: the ones after the current device, then around to the start.
/// The current device itself is left out. The caller only passes devices that can be used.
pub fn next_devices(devices: &[DeviceId], current: Option<&DeviceId>) -> Vec<DeviceId> {
    let after_current = current
        .and_then(|current| devices.iter().position(|device| device == current))
        .map_or(0, |position| position + 1);
    let (before, after) = devices.split_at(after_current);
    after.iter().chain(before).filter(|device| Some(*device) != current).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(number: u8) -> DeviceId {
        DeviceId::find(&format!("{number:08}-0000-0000-0000-000000000000")).unwrap()
    }

    #[test]
    fn goes_around() {
        let all = [id(1), id(2), id(3)];
        assert_eq!(next_devices(&all, Some(&id(1))), [id(2), id(3)]);
        assert_eq!(next_devices(&all, Some(&id(3))), [id(1), id(2)]);
    }

    #[test]
    fn starts_at_the_first_when_the_current_one_is_not_in_the_list() {
        assert_eq!(next_devices(&[id(1), id(2)], Some(&id(9))), [id(1), id(2)]);
        assert_eq!(next_devices(&[id(1), id(2)], None), [id(1), id(2)]);
    }

    /// The original program hangs here.
    #[test]
    fn has_an_end_without_a_usable_device() {
        assert_eq!(next_devices(&[], Some(&id(1))), []);
        assert_eq!(next_devices(&[id(1)], Some(&id(1))), []);
    }
}
