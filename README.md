<div align="center">

<img src="assets/logo.png" alt="A rust-coloured music note" width="96">

# Audio Switcher

Change the default Windows sound device from the tray, with a hotkey or from its window.

[Download](../../releases/latest) · [Updates](#updates) · [Build](#build) · [How it works](#how-it-works)

</div>

One file of about 0.6 MB, without .NET. Written in Rust, after
[Audio Switcher](https://github.com/xenolightning/AudioSwitcher_v1) 1.8.0.142 by Sean Chapman.

It uses the original's settings file, `%LOCALAPPDATA%\AudioSwitcher\AudioSwitcher.json`, and its "start with Windows"
entry. So your hotkeys and favourites are there at the first start, and you can go back at any time. Don't run both at
once: they want the same hotkeys, and each writes over the other's settings.

## Download

[audio-switcher.exe](../../releases/latest/download/audio-switcher.exe), for 64-bit Windows 10 and 11. There is nothing
to install: put it where you want to keep it and start it. It is not signed, so Windows may warn you the first time.
Every release is built from this source by [a GitHub workflow](.github/workflows/release.yml).

## Updates

At the start and once a day, the program asks GitHub for the latest release. If it is newer, a message next to the clock
offers it, and after your yes the program downloads it, replaces itself and starts again. Turn this off with "Tell me when
there's an update" on the Settings tab: then it only asks after a click on "Check for updates" on the About tab. GitHub
sees your internet address and the version of the program, as with any download, and nothing else.

A download is only accepted over HTTPS, from the releases of this repository, with the SHA-256 that GitHub gives for it.

## Build

    ./windows.sh      # makes dist/audio-switcher.exe, needs the MinGW-w64 compiler
    cargo test        # the parts that need no Windows

## How it works

A good order to read the code in:

| File | What it does |
| --- | --- |
| `src/device_id.rs`, `hotkey.rs`, `settings.rs` | The settings file and what is in it |
| `src/cycle.rs` | Which device is next in quick switch mode |
| `src/keys.rs` | Names of keys |
| `src/update.rs`, `src/win/update.rs` | Finds, downloads and installs a newer release |
| `src/win/audio.rs` | Reads the devices, sets the default one, hears about changes |
| `src/win/main_window.rs` | The window, and everything that happens after a click or a hotkey |
| `src/win/hotkey_window.rs` | The window that asks for a hotkey |
| `src/win/tray.rs`, `icons.rs`, `registry.rs`, `util.rs` | Tray icon, pictures, start with Windows, helpers |

Windows has no official way to change the default device. The original uses `IPolicyConfig`, an undocumented part of
Windows, and so does this one. A hotkey also still reaches the program in front: the hotkey is given back for a moment,
the keys are pressed again, and the hotkey is taken again. That is how the original does it.

## Different from the original

Fixed:

- Quick switch froze the program when no favourite was a usable playback device.
- One damaged hotkey in the settings deleted all of them. A failed edit deleted the hotkey.
- The Win key can be part of a hotkey. The original checked for it in a way that could never work.
- Dual switch mode also works in quick switch without favourites.
- Two devices with different icons of their own no longer show the same picture.
- Sharp on screens with scaling.

Changed:

- Updates come from the releases here, are checked, and only happen after a yes. The original's updater downloaded a
  program without encryption and started it without checking it.
- A second start shows the window that is already open.
- A hotkey that another program has is marked "already in use". A failed switch shows a message.
- Favourites that Windows doesn't know at the moment are kept, not deleted.

Left out:

- Bug reports from inside the program. Their server no longer answers (404 in December 2026).
- The import of a settings file next to the program, which very old versions used.

## License

Microsoft Public License, like the original: see [LICENSE](LICENSE). The original is Copyright © 2018 Forty One Ltd. The
pictures in `assets/` come from it. The note was blue and is now the colour of rust.

This project has no connection with Sean Chapman or Forty One Ltd. Please report problems with it here, not to them.
