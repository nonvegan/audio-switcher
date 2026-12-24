//! Names for key codes, the same ones that the original program shows.

pub fn name(key: u32) -> String {
    let name = match key {
        0 => "None",
        3 => "Cancel",
        8 => "Back",
        9 => "Tab",
        12 => "Clear",
        13 => "Return",
        19 => "Pause",
        20 => "Capital",
        27 => "Escape",
        32 => "Space",
        33 => "PageUp",
        34 => "Next",
        35 => "End",
        36 => "Home",
        37 => "Left",
        38 => "Up",
        39 => "Right",
        40 => "Down",
        41 => "Select",
        42 => "Print",
        43 => "Execute",
        44 => "PrintScreen",
        45 => "Insert",
        46 => "Delete",
        47 => "Help",
        91 => "LWin",
        92 => "RWin",
        93 => "Apps",
        95 => "Sleep",
        106 => "Multiply",
        107 => "Add",
        108 => "Separator",
        109 => "Subtract",
        110 => "Decimal",
        111 => "Divide",
        144 => "NumLock",
        145 => "Scroll",
        166 => "BrowserBack",
        167 => "BrowserForward",
        168 => "BrowserRefresh",
        169 => "BrowserStop",
        170 => "BrowserSearch",
        171 => "BrowserFavorites",
        172 => "BrowserHome",
        173 => "VolumeMute",
        174 => "VolumeDown",
        175 => "VolumeUp",
        176 => "MediaNextTrack",
        177 => "MediaPreviousTrack",
        178 => "MediaStop",
        179 => "MediaPlayPause",
        180 => "LaunchMail",
        181 => "SelectMedia",
        182 => "LaunchApplication1",
        183 => "LaunchApplication2",
        186 => "Oem1",
        187 => "Oemplus",
        188 => "Oemcomma",
        189 => "OemMinus",
        190 => "OemPeriod",
        191 => "OemQuestion",
        192 => "Oemtilde",
        219 => "OemOpenBrackets",
        220 => "Oem5",
        221 => "Oem6",
        222 => "Oem7",
        223 => "Oem8",
        226 => "OemBackslash",
        246 => "Attn",
        247 => "Crsel",
        248 => "Exsel",
        249 => "EraseEof",
        250 => "Play",
        251 => "Zoom",
        253 => "Pa1",
        254 => "OemClear",
        48..=57 => return format!("D{}", key - 48),
        65..=90 => return char::from_u32(key).into_iter().collect(),
        96..=105 => return format!("NumPad{}", key - 96),
        112..=135 => return format!("F{}", key - 111),
        // The original shows the bare number too.
        _ => return key.to_string(),
    };
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn names() {
        assert_eq!(name(b'A'.into()), "A");
        assert_eq!(name(b'7'.into()), "D7");
        assert_eq!(name(112), "F1");
        assert_eq!(name(135), "F24");
        assert_eq!(name(105), "NumPad9");
        assert_eq!(name(7), "7");
    }
}
