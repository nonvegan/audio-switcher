//! The main window with its five tabs, and what happens when something is clicked or pressed.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::{env, io};

use audio_switcher::cycle::next_devices;
use audio_switcher::device_id::DeviceId;
use audio_switcher::hotkey::{ALT, CONTROL, HotKey, SHIFT, WIN};
use audio_switcher::settings::{self, Settings};
use audio_switcher::update::{Release, Version};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, CreateFontIndirectW, DeleteObject, GetSysColorBrush, HBRUSH, HDC, HFONT, InvalidateRect, RDW_ALLCHILDREN,
    RDW_ERASE, RDW_INVALIDATE, RedrawWindow, SetBkMode, TRANSPARENT,
};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, GetKeyState, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, RegisterHotKey, SendInput,
    UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::Shell::NIN_BALLOONUSERCLICK;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use super::audio::{Audio, Device, Kind, State};
use super::hotkey_window::{self, Question};
use super::icons::{self, Corner, Icon, Picture};
use super::registry;
use super::tray::Tray;
use super::update::{self, News, Updates};
use super::util::{below, control, high, instance, low, open, send, set_font, show_error};

const CLASS: PCWSTR = w!("AudioSwitcherRust");
const PAGE_CLASS: PCWSTR = w!("AudioSwitcherRustPage");

// Messages that the window sends to itself.
const TRAY_CLICKED: u32 = WM_APP + 1;
const DEVICES_CHANGED: u32 = WM_APP + 2;
const COME_FORWARD: u32 = WM_APP + 3;
const UPDATE_NEWS: u32 = WM_APP + 4;

const DEVICES_TIMER: usize = 1;
const TRAY_TIMER: usize = 2;
const UPDATE_TIMER: usize = 3;

const ONE_DAY: u32 = 24 * 60 * 60 * 1000;
/// Width and height of the window. Wide enough for the names of all tabs.
const SMALLEST: (i32, i32) = (345, 400);

/// Not a real address: a click on this link looks for a newer version.
const CHECK_NOW: &str = "check-now";

// Numbers of the controls. 1 and 2 are left out: Windows uses them for the Enter and Escape keys.
const TABS: u16 = 10;
const CLEAR_HOTKEYS: u16 = 20;
const DELETE_HOTKEY: u16 = 21;
const EDIT_HOTKEY: u16 = 22;
const ADD_HOTKEY: u16 = 23;
const HOTKEY_LIST: u16 = 24;
const SOUND_PANEL: u16 = 30; // and 31 for recording
const SET_AS: u16 = 32; // and 33
const DEVICE_LIST: u16 = 34; // and 35
const FIRST_SWITCH: u16 = 100;

/// Makes a text control show an icon. The `windows` crate keeps it in a module that we don't need otherwise.
const SS_ICON: u32 = 3;

/// The number that a hotkey gets while we find out whether another program uses it already.
const TRY_HOTKEY: i32 = 0;

/// The checkboxes on the Settings tab: the setting, the text next to it, and the longer explanation.
const SWITCHES: [(&str, &str, &str); 11] = [
    (settings::CLOSE_TO_TRAY, "Close to Tray", "Closes Audio Switcher main window to the system tray"),
    (settings::START_WITH_WINDOWS, "Start when Windows starts", "Starts Audio Switcher when Windows starts"),
    (settings::START_MINIMIZED, "Start minimized", "Hides the main window when started"),
    (settings::DISABLE_HOTKEYS, "Disable hot keys", "Globally disables hotkeys, good if you don't use this feature."),
    (
        settings::QUICK_SWITCH,
        "Enable quick switch mode",
        "Left click on the tray icon will cycle through favourite playback devices",
    ),
    (
        settings::DUAL_SWITCH,
        "Enable dual switch mode",
        "Whenever a hotkey or the tray changes the default device, also change the default communications device",
    ),
    (settings::SHOW_DISABLED, "Show disabled devices", ""),
    (settings::SHOW_UNKNOWN_IN_HOTKEYS, "Show unknown devices in hotkey list", ""),
    (settings::SHOW_DISCONNECTED, "Show disconnected devices", ""),
    (settings::DEVICE_ICON_IN_TRAY, "Show default playback device icon in tray", ""),
    (settings::TELL_ABOUT_UPDATES, "Tell me when there's an update", "Asks GitHub at the start and once a day"),
];

const ABOUT: &str = "\
Switches the sound device from the tray, with a hotkey or from this window.\n\n\
<a href=\"https://github.com/nonvegan/audio-switcher\">Source</a>  \u{b7}  \
<a href=\"https://github.com/nonvegan/audio-switcher/issues\">Report a problem</a>\n\
<a href=\"check-now\">Check for updates</a>\n\n\
Based on <a href=\"https://github.com/xenolightning/AudioSwitcher_v1\">Audio Switcher 1.8</a> \
by Sean Chapman, copyright \u{a9} 2018 Forty One Ltd.\n\n\
Open source under the \
<a href=\"https://github.com/nonvegan/audio-switcher/blob/main/LICENSE\">Microsoft Public License</a>.";

/// The original's surprise: up, up, down, down, left, right, left, right, B, A.
const SECRET_KEYS: [usize; 10] = [38, 38, 40, 40, 37, 39, 37, 39, 66, 65];
const SECRET_VIDEOS: [&str; 5] = ["QJO3ROT-A4E", "fWNaR-rxAic", "X2WH8mHJnhM", "dQw4w9WgXcQ", "2Z4m4lnjxkY"];

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Windows can call back into `App` while one of its functions still runs. So nothing here may stay
/// borrowed during a call to Windows: take a copy, let go, then call.
struct App {
    window: HWND,
    tabs: HWND,
    pages: Vec<HWND>,
    /// Playback and recording.
    device_pages: [DevicePage; 2],
    switches: Vec<HWND>,
    hotkey_list: HWND,
    hotkey_buttons: [HWND; 4],
    /// Icon, name, version, and the text with links.
    about: [HWND; 4],
    tips: HWND,
    font: Cell<HFONT>,
    title_font: Cell<HFONT>,
    tray: Tray,
    audio: Audio,
    updates: Updates,
    /// The newer release, once we know about one.
    newer: RefCell<Option<Release>>,
    /// The user is waiting for the answer, so "nothing new" and problems are shown too.
    asked_for_updates: Cell<bool>,
    installing: Cell<bool>,
    told_about_newer: Cell<bool>,
    settings: RefCell<Settings>,
    devices: RefCell<Vec<Device>>,
    hotkeys: RefCell<Vec<HotKey>>,
    /// The hotkeys that Windows gave us, by their place in `hotkeys`.
    active_hotkeys: RefCell<Vec<usize>>,
    /// The hotkeys in the list, by their place in `hotkeys`.
    listed_hotkeys: RefCell<Vec<usize>>,
    asking_for_hotkey: Cell<bool>,
    /// A double-click ends with one more "button up", which is not a click of its own.
    skip_tray_click: Cell<bool>,
    secret_keys_pressed: Cell<usize>,
    told_about_settings: Cell<bool>,
    taskbar_restarted: u32,
}

struct DevicePage {
    kind: Kind,
    list: HWND,
    sound_panel: HWND,
    set_as: HWND,
    listed: RefCell<Vec<DeviceId>>,
}

/// Asks the program that already runs to show its window.
pub fn show_running_one() {
    unsafe {
        if let Ok(window) = FindWindowW(CLASS, None) {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(window), COME_FORWARD, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn run(just_updated: bool) -> Result<()> {
    let settings = open_settings()?;
    let app = Rc::new(App::new(settings)?);
    APP.set(Some(app.clone()));
    app.start(just_updated);

    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if message.message == WM_KEYDOWN && app.key_pressed(message.wParam.0) {
                continue;
            }
            if !IsDialogMessageW(app.window, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    APP.set(None);
    Ok(())
}

fn open_settings() -> Result<Settings> {
    let folder = env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    let file = folder.join("AudioSwitcher").join("AudioSwitcher.json");
    Settings::open(&file).map_err(|error| {
        let text = format!("Can't read the settings in {}: {error}", file.display());
        windows::core::Error::new(windows::Win32::Foundation::E_FAIL, text)
    })
}

impl App {
    fn new(settings: Settings) -> Result<App> {
        register_classes()?;
        hotkey_window::register_class();
        let plain = WINDOW_EX_STYLE(0);
        let edge = WS_EX_CLIENTEDGE;
        let tab_stop = WS_TABSTOP.0;
        let window = unsafe {
            CreateWindowExW(
                WS_EX_CONTROLPARENT,
                CLASS,
                w!("Audio Switcher"),
                (WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX) | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                None,
                None,
                Some(instance()),
                None,
            )?
        };

        let tabs = control(window, WC_TABCONTROLW, "", tab_stop | WS_CLIPSIBLINGS.0, plain, TABS)?;
        let mut pages = Vec::new();
        for (index, name) in ["Playback", "Recording", "Settings", "Hotkeys", "About"].into_iter().enumerate() {
            let mut name = HSTRING::from(name).to_vec();
            name.push(0);
            let item = TCITEMW { mask: TCIF_TEXT, pszText: PWSTR(name.as_mut_ptr()), ..Default::default() };
            send(tabs, TCM_INSERTITEMW, index, &item as *const _ as isize);
            pages.push(control(window, PAGE_CLASS, "", WS_CLIPCHILDREN.0, WS_EX_CONTROLPARENT, 0)?);
        }

        let button = |page, text, style: i32, id| control(page, WC_BUTTONW, text, tab_stop | style as u32, plain, id);
        let device_page = |number: usize, kind| -> Result<DevicePage> {
            let (page, number) = (pages[number], number as u16);
            let style = tab_stop | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_AUTOARRANGE;
            Ok(DevicePage {
                kind,
                list: control(page, WC_LISTVIEWW, "", style, edge, DEVICE_LIST + number)?,
                sound_panel: button(page, "Sound settings", BS_ICON, SOUND_PANEL + number)?,
                set_as: button(page, "Set As...", BS_SPLITBUTTON, SET_AS + number)?,
                listed: RefCell::default(),
            })
        };
        let device_pages = [device_page(0, Kind::Playback)?, device_page(1, Kind::Recording)?];

        let mut switches = Vec::new();
        for (index, (_, text, _)) in SWITCHES.iter().enumerate() {
            switches.push(button(pages[2], *text, BS_AUTOCHECKBOX, FIRST_SWITCH + index as u16)?);
        }

        let page = pages[3];
        let style = tab_stop | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER;
        let hotkey_list = control(page, WC_LISTVIEWW, "", style, edge, HOTKEY_LIST)?;
        let hotkey_buttons = [
            button(page, "Clear All", BS_PUSHBUTTON, CLEAR_HOTKEYS)?,
            button(page, "Delete", BS_ICON, DELETE_HOTKEY)?,
            button(page, "Edit", BS_ICON, EDIT_HOTKEY)?,
            button(page, "Add", BS_ICON, ADD_HOTKEY)?,
        ];

        let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
        let about = [
            control(pages[4], WC_STATICW, "", SS_ICON, plain, 0)?,
            control(pages[4], WC_STATICW, "Audio Switcher", 0, plain, 0)?,
            control(pages[4], WC_STATICW, &version, 0, plain, 0)?,
            control(pages[4], WC_LINK, ABOUT, tab_stop, plain, 0)?,
        ];

        let tips = unsafe {
            let style = WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX);
            CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, None, style, 0, 0, 0, 0, Some(window), None, None, None)?
        };

        let hotkeys = HotKey::read_list(settings.text(settings::HOTKEYS));
        Ok(App {
            window,
            tabs,
            pages,
            device_pages,
            switches,
            hotkey_list,
            hotkey_buttons,
            about,
            tips,
            font: Cell::default(),
            title_font: Cell::default(),
            tray: Tray::new(window, TRAY_CLICKED),
            audio: Audio::new(window, DEVICES_CHANGED)?,
            updates: Updates::new(window, UPDATE_NEWS),
            newer: RefCell::default(),
            asked_for_updates: Cell::new(false),
            installing: Cell::new(false),
            told_about_newer: Cell::new(false),
            settings: RefCell::new(settings),
            devices: RefCell::default(),
            hotkeys: RefCell::new(hotkeys),
            active_hotkeys: RefCell::default(),
            listed_hotkeys: RefCell::default(),
            asking_for_hotkey: Cell::new(false),
            skip_tray_click: Cell::new(false),
            secret_keys_pressed: Cell::new(0),
            told_about_settings: Cell::new(false),
            taskbar_restarted: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        })
    }

    /// Everything that happens once, after the window exists and before it shows.
    fn start(&self, just_updated: bool) {
        self.prepare_controls();
        for (index, (name, _, _)) in SWITCHES.iter().enumerate() {
            send(self.switches[index], BM_SETCHECK, self.is_on(name) as usize, 0);
        }
        self.apply_start_with_windows();

        self.read_devices();
        // An update is not a new start for the user: the device that they chose stays.
        let chosen = [settings::STARTUP_PLAYBACK, settings::STARTUP_RECORDING];
        for name in chosen.into_iter().filter(|_| !just_updated) {
            let device = self.settings.borrow().device(name).and_then(|id| self.device(&id));
            if let Some(device) = device.filter(|device| device.state == State::Active) {
                self.switch_or_warn(&device);
            }
        }
        self.read_devices();

        self.place_window();
        self.use_dpi();
        self.activate_hotkeys();
        self.show_page();
        if !self.is_on(settings::START_MINIMIZED) {
            let _ = unsafe { ShowWindow(self.window, SW_SHOW) };
        }
        self.look_for_updates();
    }

    // ---- Settings ----

    fn is_on(&self, name: &str) -> bool {
        self.settings.borrow().is_on(name)
    }

    fn change_settings(&self, change: impl FnOnce(&mut Settings) -> io::Result<()>) {
        let result = change(&mut self.settings.borrow_mut());
        if let Err(error) = result
            && !self.told_about_settings.replace(true)
        {
            show_error(Some(self.window), &format!("The settings can't be saved: {error}"));
        }
    }

    fn switch_clicked(&self, index: usize) {
        let Some(&(name, _, _)) = SWITCHES.get(index) else { return };
        let on = send(self.switches[index], BM_GETCHECK, 0, 0).0 == BST_CHECKED.0 as isize;
        self.change_settings(|settings| settings.set_on(name, on));
        match name {
            settings::START_WITH_WINDOWS => self.apply_start_with_windows(),
            settings::DISABLE_HOTKEYS => self.activate_hotkeys(),
            settings::SHOW_UNKNOWN_IN_HOTKEYS => self.fill_hotkey_list(),
            settings::SHOW_DISABLED | settings::SHOW_DISCONNECTED => self.fill_device_lists(),
            settings::DEVICE_ICON_IN_TRAY => self.refresh_tray(),
            settings::TELL_ABOUT_UPDATES => self.look_for_updates(),
            _ => {}
        }
    }

    /// Also done at every start, because the program may have moved to another folder.
    fn apply_start_with_windows(&self) {
        let name = settings::START_WITH_WINDOWS;
        let on = self.is_on(name);
        if let Err(error) = registry::start_with_windows(on)
            && on
        {
            self.change_settings(|settings| settings.set_on(name, false));
            let index = SWITCHES.iter().position(|switch| switch.0 == name).unwrap_or_default();
            send(self.switches[index], BM_SETCHECK, 0, 0);
            show_error(Some(self.window), &format!("Windows did not accept the automatic start.\n\n{error}"));
        }
    }

    // ---- Devices ----

    fn read_devices(&self) {
        match self.audio.devices() {
            Ok(devices) => *self.devices.borrow_mut() = devices,
            Err(error) => self.warn("Audio Switcher", &format!("Can't read the sound devices: {error}")),
        }
    }

    /// Reads the devices again, and shows them if something is different.
    fn update_devices(&self) {
        let before = self.devices.borrow().clone();
        self.read_devices();
        if before != *self.devices.borrow() {
            self.fill_device_lists();
            self.fill_hotkey_list();
        }
    }

    fn device(&self, id: &DeviceId) -> Option<Device> {
        self.devices.borrow().iter().find(|device| device.id == *id).cloned()
    }

    /// The devices of a kind that the settings allow us to show.
    fn visible_devices(&self, kind: Kind) -> Vec<Device> {
        let disabled = self.is_on(settings::SHOW_DISABLED);
        let disconnected = self.is_on(settings::SHOW_DISCONNECTED);
        let visible = |device: &&Device| {
            device.kind == kind
                && match device.state {
                    State::Active => true,
                    State::Disabled => disabled,
                    State::Unplugged => disconnected,
                    State::NotPresent => false,
                }
        };
        self.devices.borrow().iter().filter(visible).cloned().collect()
    }

    /// The favourites that Windows still knows, in the order in which they were chosen.
    fn favourites(&self) -> Vec<Device> {
        self.settings.borrow().favourites().iter().filter_map(|id| self.device(id)).collect()
    }

    fn switch_to(&self, device: &Device) -> Result<()> {
        self.audio.set_default(device)?;
        if self.is_on(settings::DUAL_SWITCH) {
            self.audio.set_default_communications(device)?;
        }
        Ok(())
    }

    fn switch_or_warn(&self, device: &Device) {
        let result = self.switch_to(device);
        self.warn_if_failed(device, result);
    }

    fn warn_if_failed(&self, device: &Device, result: Result<()>) {
        if let Err(error) = result {
            self.warn(&format!("Can't switch to {}", device.full_name), &error.message());
        }
    }

    /// Quick switch: the next favourite, or the next of all playback devices if there are no favourites.
    fn switch_to_next(&self) {
        let mut devices = self.favourites();
        if devices.is_empty() {
            devices = self.devices.borrow().clone();
            devices.sort_by_key(|device| device.name.to_lowercase());
        }
        devices.retain(|device| device.kind == Kind::Playback && device.state == State::Active);

        let ids: Vec<DeviceId> = devices.iter().map(|device| device.id.clone()).collect();
        let current = self.default_playback().map(|device| device.id);
        for id in next_devices(&ids, current.as_ref()) {
            if let Some(device) = self.device(&id)
                && self.switch_to(&device).is_ok()
            {
                self.update_devices();
                return;
            }
        }
    }

    fn default_playback(&self) -> Option<Device> {
        self.devices.borrow().iter().find(|device| device.kind == Kind::Playback && device.is_default).cloned()
    }

    fn fill_device_lists(&self) {
        for page in &self.device_pages {
            self.fill_device_list(page);
        }
        self.refresh_tray();
    }

    fn fill_device_list(&self, page: &DevicePage) {
        let selected = self.selected_device(page).map(|device| device.id);
        let devices = self.visible_devices(page.kind);
        let favourites = self.settings.borrow().favourites();
        *page.listed.borrow_mut() = devices.iter().map(|device| device.id.clone()).collect();

        let size = self.scale(32);
        let pictures = unsafe { ImageList_Create(size, size, ILC_COLOR32 | ILC_MASK, devices.len() as i32, 1) };
        send(page.list, WM_SETREDRAW, 0, 0);
        send(page.list, LVM_DELETEALLITEMS, 0, 0);
        let old = send(page.list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, pictures.0);
        let _ = unsafe { ImageList_Destroy(Some(HIMAGELIST(old.0))) };

        for (index, device) in devices.iter().enumerate() {
            let is_favourite = favourites.contains(&device.id);
            let picture = match device_icon(device, is_favourite, size, self.scale(12)) {
                Some(icon) => unsafe { ImageList_ReplaceIcon(pictures, -1, icon.handle()) },
                None => I_IMAGENONE,
            };
            let mut lines = [1, 2];
            let item = LVITEMW {
                mask: LVIF_TEXT | LVIF_IMAGE | LVIF_COLUMNS,
                iItem: index as i32,
                iImage: picture,
                cColumns: lines.len() as u32,
                puColumns: lines.as_mut_ptr(),
                ..Default::default()
            };
            insert_row(page.list, item, &[&device.name, &device.interface_name, status(device)]);
            if selected.as_ref() == Some(&device.id) {
                select_row(page.list, index);
            }
        }
        send(page.list, WM_SETREDRAW, 1, 0);
        let _ = unsafe { InvalidateRect(Some(page.list), None, true) };
        self.device_selected(page);
    }

    fn selected_device(&self, page: &DevicePage) -> Option<Device> {
        let row = selected_row(page.list)?;
        let id = page.listed.borrow().get(row).cloned()?;
        self.device(&id)
    }

    fn device_selected(&self, page: &DevicePage) {
        let usable = self.selected_device(page).is_some_and(|device| device.state != State::Unplugged);
        let _ = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(page.set_as, usable) };
    }

    fn show_device_menu(&self, page: &DevicePage, place: POINT) {
        const DEFAULT: usize = 1;
        const COMMUNICATIONS: usize = 2;
        const STARTUP: usize = 3;
        const FAVOURITE: usize = 4;
        const HOTKEY: usize = 5;
        let Some(device) = self.selected_device(page) else { return };
        let startup_setting = match page.kind {
            Kind::Playback => settings::STARTUP_PLAYBACK,
            Kind::Recording => settings::STARTUP_RECORDING,
        };
        let is_startup = self.settings.borrow().device(startup_setting).as_ref() == Some(&device.id);
        let mut favourites = self.settings.borrow().favourites();
        let is_favourite = favourites.contains(&device.id);
        let active = device.state == State::Active;

        let Ok(menu) = Menu::new() else { return };
        menu.add(DEFAULT, "Default Device", device.is_default, active);
        menu.add(COMMUNICATIONS, "Default Communications Device", device.is_default_communications, active);
        menu.add(STARTUP, "Startup Device", is_startup, true);
        menu.add_line();
        menu.add(FAVOURITE, "Favourite Device", is_favourite, device.state != State::Unplugged);
        menu.add(HOTKEY, "Set Hot Key", false, true);
        match menu.choose(self.window, place) {
            DEFAULT => self.make_default(&device),
            COMMUNICATIONS => {
                self.warn_if_failed(&device, self.audio.set_default_communications(&device));
                self.update_devices();
            }
            STARTUP => {
                let choice = if is_startup { DeviceId::none() } else { device.id };
                self.change_settings(|settings| settings.set(startup_setting, choice));
            }
            FAVOURITE => {
                if is_favourite {
                    favourites.retain(|id| *id != device.id);
                } else {
                    favourites.push(device.id);
                }
                self.change_settings(|settings| settings.set_favourites(&favourites));
                self.fill_device_lists();
            }
            HOTKEY => {
                let existing = self.hotkeys.borrow().iter().position(|hotkey| hotkey.device == device.id);
                self.ask_for_hotkey(existing, Some(device.id));
            }
            _ => {}
        }
    }

    /// From the window only the chosen role changes, also in dual switch mode, as in the original.
    fn make_default(&self, device: &Device) {
        if device.state == State::Active {
            self.warn_if_failed(device, self.audio.set_default(device));
            self.update_devices();
        }
    }

    // ---- Hotkeys ----

    /// Asks Windows for every hotkey, or gives them all back if hotkeys are turned off.
    fn activate_hotkeys(&self) {
        for index in self.active_hotkeys.take() {
            let _ = unsafe { UnregisterHotKey(Some(self.window), hotkey_number(index)) };
        }
        if !self.is_on(settings::DISABLE_HOTKEYS) {
            let hotkeys = self.hotkeys.borrow().clone();
            let active = hotkeys.iter().enumerate().filter(|(index, hotkey)| self.register(hotkey_number(*index), hotkey));
            let active: Vec<usize> = active.map(|(index, _)| index).collect();
            *self.active_hotkeys.borrow_mut() = active;
        }
        self.fill_hotkey_list();
    }

    fn register(&self, number: i32, hotkey: &HotKey) -> bool {
        let modifiers = HOT_KEY_MODIFIERS(hotkey.modifiers);
        hotkey.key != 0 && unsafe { RegisterHotKey(Some(self.window), number, modifiers, hotkey.key) }.is_ok()
    }

    fn hotkey_pressed(&self, number: i32) {
        let Ok(index) = usize::try_from(number - hotkey_number(0)) else { return };
        let Some(hotkey) = self.hotkeys.borrow().get(index).cloned() else { return };
        if !self.asking_for_hotkey.get()
            && let Some(device) = self.device(&hotkey.device)
            && device.state == State::Active
            && !device.is_default
        {
            self.switch_or_warn(&device);
            self.update_devices();
        }

        // The program in front gets the keys too, as if there were no hotkey. While our own window
        // asks for a hotkey, that is how it sees the ones that are taken.
        let _ = unsafe { UnregisterHotKey(Some(self.window), number) };
        press_keys(&hotkey);
        if !self.register(number, &hotkey) {
            self.active_hotkeys.borrow_mut().retain(|active| *active != index);
            self.fill_hotkey_list();
        }
    }

    fn fill_hotkey_list(&self) {
        let selected = self.selected_hotkey();
        let show_unknown = self.is_on(settings::SHOW_UNKNOWN_IN_HOTKEYS);
        let turned_off = self.is_on(settings::DISABLE_HOTKEYS);
        let hotkeys = self.hotkeys.borrow().clone();
        let active = self.active_hotkeys.borrow().clone();
        self.listed_hotkeys.borrow_mut().clear();
        send(self.hotkey_list, LVM_DELETEALLITEMS, 0, 0);
        for (index, hotkey) in hotkeys.iter().enumerate() {
            let device = self.device(&hotkey.device);
            if device.is_none() && !show_unknown {
                continue;
            }
            let name = device.map_or("Unknown Device".to_string(), |device| device.full_name);
            let mut keys = hotkey.label();
            if !turned_off && !active.contains(&index) {
                keys.push_str(" (already in use)");
            }
            let row = self.listed_hotkeys.borrow().len();
            self.listed_hotkeys.borrow_mut().push(index);
            let item = LVITEMW { mask: LVIF_TEXT, iItem: row as i32, ..Default::default() };
            insert_row(self.hotkey_list, item, &[&name, &keys]);
            if selected == Some(index) {
                select_row(self.hotkey_list, row);
            }
        }
    }

    fn selected_hotkey(&self) -> Option<usize> {
        let row = selected_row(self.hotkey_list)?;
        self.listed_hotkeys.borrow().get(row).copied()
    }

    fn save_hotkeys(&self, hotkeys: Vec<HotKey>) {
        let text = HotKey::write_list(&hotkeys);
        *self.hotkeys.borrow_mut() = hotkeys;
        self.change_settings(|settings| settings.set(settings::HOTKEYS, text));
        self.activate_hotkeys();
    }

    /// Opens the hotkey window: for the hotkey at a place in the list, or for a new one.
    fn ask_for_hotkey(&self, existing: Option<usize>, device: Option<DeviceId>) {
        let old = existing.and_then(|index| self.hotkeys.borrow().get(index).cloned());
        let new = HotKey { key: 0, modifiers: 0, device: device.unwrap_or(DeviceId::none()) };
        let devices: Vec<(DeviceId, String)> = [Kind::Playback, Kind::Recording]
            .into_iter()
            .flat_map(|kind| self.visible_devices(kind))
            .map(|device| (device.id, device.full_name))
            .collect();
        let problem = |hotkey: &HotKey| {
            if old.as_ref().is_some_and(|old| old.same_keys(hotkey)) {
                return None;
            }
            if self.hotkeys.borrow().iter().any(|other| other.same_keys(hotkey)) {
                return Some("Duplicate Hot Key Detected");
            }
            let free = self.register(TRY_HOTKEY, hotkey);
            let _ = unsafe { UnregisterHotKey(Some(self.window), TRY_HOTKEY) };
            (!free).then_some("Hot Key is already registered")
        };
        let question = Question {
            owner: self.window,
            font: self.font.get(),
            dpi: unsafe { GetDpiForWindow(self.window) },
            title: if old.is_some() { "Edit Hot Key" } else { "Add Hot Key" },
            button: if old.is_some() { "Save" } else { "Add" },
            devices: &devices,
            hotkey: old.clone().unwrap_or(new),
            problem: &problem,
        };
        self.asking_for_hotkey.set(true);
        let answer = hotkey_window::ask(&question);
        self.asking_for_hotkey.set(false);

        match answer {
            Ok(Some(hotkey)) => {
                let mut hotkeys = self.hotkeys.borrow().clone();
                match existing.and_then(|index| hotkeys.get_mut(index)) {
                    Some(place) => *place = hotkey,
                    None => hotkeys.push(hotkey),
                }
                self.save_hotkeys(hotkeys);
            }
            Ok(None) => {}
            Err(error) => show_error(Some(self.window), &format!("Can't open the hotkey window.\n\n{error}")),
        }
    }

    fn delete_hotkey(&self) {
        if let Some(index) = self.selected_hotkey()
            && self.confirm(w!("Do you want to delete this hotkey?"))
        {
            let mut hotkeys = self.hotkeys.borrow().clone();
            hotkeys.remove(index);
            self.save_hotkeys(hotkeys);
        }
    }

    fn confirm(&self, question: PCWSTR) -> bool {
        unsafe { MessageBoxW(Some(self.window), question, w!("Audio Switcher"), MB_OKCANCEL) == IDOK }
    }

    // ---- The icon next to the clock ----

    fn refresh_tray(&self) {
        let device = self.default_playback();
        let tip = device.as_ref().map_or("Audio Switcher", |device| &device.full_name);
        let size = self.scale(16);
        let device_icon = device
            .as_ref()
            .filter(|_| self.is_on(settings::DEVICE_ICON_IN_TRAY))
            .and_then(|device| Icon::device(&device.icon, size));
        if let Some(icon) = device_icon.or_else(|| Icon::app(size).ok()) {
            self.tray.show(icon, tip);
        }
    }

    fn warn(&self, title: &str, text: &str) {
        self.told_about_newer.set(false); // A click on this message is not about the update.
        self.tray.warn(title, text);
    }

    fn tray_clicked(&self, mouse: u32) {
        match mouse {
            // It may become a double-click, so wait before doing something.
            WM_LBUTTONUP if !self.skip_tray_click.replace(false) => unsafe {
                SetTimer(Some(self.window), TRAY_TIMER, GetDoubleClickTime(), None);
            },
            WM_LBUTTONDBLCLK => {
                self.skip_tray_click.set(true);
                let _ = unsafe { KillTimer(Some(self.window), TRAY_TIMER) };
                self.come_forward();
            }
            WM_RBUTTONUP => self.show_tray_menu(),
            NIN_BALLOONUSERCLICK if self.told_about_newer.get() => self.offer_update(),
            _ => {}
        }
    }

    fn show_tray_menu(&self) {
        const OPEN: usize = 1;
        const EXIT: usize = 2;
        const UPDATE: usize = 3;
        const FIRST_DEVICE: usize = 10;
        let favourites: Vec<DeviceId> = self.favourites().into_iter().map(|device| device.id).collect();
        let mut devices = Vec::new();
        let Ok(menu) = Menu::new() else { return };
        for kind in [Kind::Playback, Kind::Recording] {
            let mut listed = self.visible_devices(kind);
            listed.retain(|device| favourites.is_empty() || favourites.contains(&device.id));
            for device in &listed {
                menu.add(FIRST_DEVICE + devices.len(), &device.full_name, device.is_default, device.state == State::Active);
                devices.push(device.clone());
            }
            if !listed.is_empty() {
                menu.add_line();
            }
        }
        let newer = self.newer.borrow().as_ref().map(|release| release.version);
        if let Some(version) = newer {
            menu.add(UPDATE, &format!("Update to {version}..."), false, !self.installing.get());
        }
        menu.add(OPEN, "Open Preferences", false, true);
        menu.add(EXIT, "Exit", false, true);

        let mut mouse = POINT::default();
        let _ = unsafe { GetCursorPos(&mut mouse) };
        match menu.choose(self.window, mouse) {
            0 => {}
            OPEN => self.come_forward(),
            EXIT => self.exit(),
            UPDATE => self.offer_update(),
            choice => {
                if let Some(device) = choice.checked_sub(FIRST_DEVICE).and_then(|index| devices.get(index)) {
                    self.switch_or_warn(device);
                    self.update_devices();
                }
            }
        }
    }

    // ---- Updates ----

    /// Now, and again tomorrow. Without the setting, the program never asks by itself.
    fn look_for_updates(&self) {
        if !self.is_on(settings::TELL_ABOUT_UPDATES) {
            let _ = unsafe { KillTimer(Some(self.window), UPDATE_TIMER) };
            return;
        }
        self.updates.check();
        unsafe { SetTimer(Some(self.window), UPDATE_TIMER, ONE_DAY, None) };
    }

    fn update_news(&self, news: News) {
        match news {
            News::Found(release) => {
                let version = release.version;
                *self.newer.borrow_mut() = Some(release);
                if self.asked_for_updates.replace(false) {
                    self.offer_update();
                } else {
                    self.tray.tell("Audio Switcher Update", &format!("Click here to update to {version}"));
                    self.told_about_newer.set(true);
                }
            }
            News::Nothing if self.asked_for_updates.replace(false) => {
                self.ask(&format!("Version {} is the latest.", Version::of_this_program()), MB_OK | MB_ICONINFORMATION);
            }
            News::CheckFailed(problem) if self.asked_for_updates.replace(false) => {
                show_error(Some(self.window), &format!("Can't look for updates.\n\n{problem}"));
            }
            News::Nothing | News::CheckFailed(_) => {}
            News::Installed => match update::start_new_program() {
                Ok(()) => self.exit(),
                Err(error) => show_error(Some(self.window), &format!("Please start Audio Switcher again.\n\n{error}")),
            },
            News::InstallFailed(problem) => {
                self.installing.set(false);
                let text = format!("The update failed.\n\n{problem}\n\nOpen the download page instead?");
                if self.ask(&text, MB_YESNO | MB_ICONWARNING) == IDYES {
                    open(update::PAGE, "");
                }
            }
        }
    }

    fn offer_update(&self) {
        let release = self.newer.borrow().clone();
        let Some(release) = release.filter(|_| !self.installing.get()) else { return };
        // Set now, because the question can be opened a second time from the tray.
        self.installing.set(true);
        let (new, this) = (release.version, Version::of_this_program());
        let text = format!("Version {new} is available. You have {this}.\n\nDownload it and restart Audio Switcher?");
        if self.ask(&text, MB_YESNO | MB_ICONQUESTION) == IDYES {
            self.updates.install(release);
        } else {
            self.installing.set(false);
        }
    }

    fn ask(&self, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
        let text = HSTRING::from(text);
        unsafe { MessageBoxW(Some(self.window), &text, w!("Audio Switcher"), style | MB_SETFOREGROUND) }
    }

    // ---- The window ----

    fn scale(&self, value: i32) -> i32 {
        value * unsafe { GetDpiForWindow(self.window) } as i32 / 96
    }

    fn come_forward(&self) {
        unsafe {
            let show = if IsIconic(self.window).as_bool() { SW_RESTORE } else { SW_SHOW };
            let _ = ShowWindow(self.window, show);
            let _ = SetForegroundWindow(self.window);
        }
    }

    fn exit(&self) {
        self.save_window_size();
        let _ = unsafe { DestroyWindow(self.window) };
    }

    /// Gives the window its saved size, in the middle of the screen.
    fn place_window(&self) {
        let (width, height) = {
            let settings = self.settings.borrow();
            let (width, height) = (settings.number(settings::WINDOW_WIDTH, 0), settings.number(settings::WINDOW_HEIGHT, 0));
            (width.max(SMALLEST.0), height.max(SMALLEST.1))
        };
        let mut screen = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut screen as *mut _ as *mut _), Default::default());
        }
        let (screen_width, screen_height) = (screen.right - screen.left, screen.bottom - screen.top);
        let width = self.scale(width.min(4000)).min(screen_width);
        let height = self.scale(height.min(4000)).min(screen_height);
        let (x, y) = (screen.left + (screen_width - width) / 2, screen.top + (screen_height - height) / 2);
        let _ = unsafe { MoveWindow(self.window, x, y, width, height, false) };
    }

    fn save_window_size(&self) {
        let mut place = RECT::default();
        if unsafe { IsIconic(self.window).as_bool() || GetWindowRect(self.window, &mut place).is_err() } {
            return; // A minimized window has no useful size.
        }
        let dpi = unsafe { GetDpiForWindow(self.window) } as i32;
        let unscaled = |value: i32| (value * 96 + dpi / 2) / dpi;
        self.change_settings(|settings| {
            settings.set(settings::WINDOW_WIDTH, unscaled(place.right - place.left))?;
            settings.set(settings::WINDOW_HEIGHT, unscaled(place.bottom - place.top))
        });
    }

    /// The parts of the controls that never change.
    fn prepare_controls(&self) {
        for page in &self.device_pages {
            let _ = unsafe { SetWindowTheme(page.list, w!("Explorer"), None) };
            send(page.list, LVM_SETVIEW, LV_VIEW_TILE as usize, 0);
            for column in 0..3 {
                add_column(page.list, column, "");
            }
            self.add_tip(page.sound_panel, "Open Sounds in Control Panel");
        }
        let _ = unsafe { SetWindowTheme(self.hotkey_list, w!("Explorer"), None) };
        send(self.hotkey_list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, LVS_EX_FULLROWSELECT as isize);
        add_column(self.hotkey_list, 0, "Device");
        add_column(self.hotkey_list, 1, "Hot Key");

        let tips = ["Clear all hotkeys", "Delete the selected hotkey", "Edit the selected hotkey", "Add a hotkey"];
        for (button, tip) in self.hotkey_buttons.into_iter().zip(tips) {
            self.add_tip(button, tip);
        }
        for (switch, (_, _, tip)) in self.switches.iter().zip(SWITCHES) {
            self.add_tip(*switch, tip);
        }
    }

    fn add_tip(&self, control: HWND, tip: &str) {
        if tip.is_empty() {
            return;
        }
        let mut text = HSTRING::from(tip).to_vec();
        text.push(0);
        let info = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: self.window,
            uId: control.0 as usize,
            lpszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        send(self.tips, TTM_ADDTOOLW, 0, &info as *const _ as isize);
    }

    /// Fonts and pictures in the right size for the screen that the window is on.
    fn use_dpi(&self) {
        let mut metrics = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        let (font, title_font) = unsafe {
            let address = &mut metrics as *mut _ as *mut _;
            let dpi = GetDpiForWindow(self.window);
            let _ = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, metrics.cbSize, Some(address), 0, dpi);
            let font = CreateFontIndirectW(&metrics.lfMessageFont);
            metrics.lfMessageFont.lfHeight = -self.scale(20);
            (font, CreateFontIndirectW(&metrics.lfMessageFont))
        };
        let mut controls = vec![self.tabs, self.hotkey_list];
        controls.extend(self.device_pages.iter().flat_map(|page| [page.list, page.sound_panel, page.set_as]));
        controls.extend(self.switches.iter().chain(&self.hotkey_buttons).chain(&self.about[2..]));
        for control in controls {
            set_font(control, font);
        }
        set_font(self.about[1], title_font);
        for old in [self.font.replace(font), self.title_font.replace(title_font)] {
            let _ = unsafe { DeleteObject(old.into()) };
        }

        let small = self.scale(16);
        for page in &self.device_pages {
            let icon = Icon::from_file("%windir%\\system32\\mmsys.cpl", 0, small);
            set_button_icon(page.sound_panel, icon.or_else(|| Icon::app(small).ok()));
            let tiles = LVTILEVIEWINFO {
                cbSize: size_of::<LVTILEVIEWINFO>() as u32,
                dwMask: LVTVIM_TILESIZE | LVTVIM_COLUMNS,
                dwFlags: LVTVIF_FIXEDSIZE,
                sizeTile: windows::Win32::Foundation::SIZE { cx: self.scale(230), cy: self.scale(52) },
                cLines: 2,
                ..Default::default()
            };
            send(page.list, LVM_SETTILEVIEWINFO, 0, &tiles as *const _ as isize);
        }
        for (button, picture) in self.hotkey_buttons[1..].iter().zip([icons::DELETE, icons::EDIT, icons::ADD]) {
            set_button_icon(*button, Icon::png(picture, small).ok());
        }
        if let Ok(icon) = Icon::app(self.scale(48)) {
            let old = send(self.about[0], STM_SETICON, icon.handle().0 as usize, 0);
            std::mem::forget(icon); // The control uses it until it gets another one.
            let _ = unsafe { DestroyIcon(HICON(old.0 as *mut _)) };
        }
        self.layout();
        self.fill_device_lists();
    }

    /// Puts everything in its place. The numbers are the original's, for a normal screen.
    fn layout(&self) {
        let mut area = RECT::default();
        if unsafe { GetClientRect(self.window, &mut area) }.is_err() {
            return;
        }
        let s = |value| self.scale(value);
        place(self.tabs, s(2), s(2), area.right - s(4), area.bottom - s(4));
        let mut inside = RECT { left: s(2), top: s(2), right: area.right - s(2), bottom: area.bottom - s(2) };
        send(self.tabs, TCM_ADJUSTRECT, 0, &mut inside as *mut _ as isize);
        let (width, height) = (inside.right - inside.left, inside.bottom - inside.top);
        for page in &self.pages {
            let (x, y) = (inside.left, inside.top);
            let _ = unsafe { SetWindowPos(*page, Some(HWND_TOP), x, y, width, height, SWP_NOACTIVATE) };
        }

        let (row, button) = (height - s(31), s(25));
        for page in &self.device_pages {
            place(page.list, s(4), s(6), width - s(9), height - s(43));
            place(page.sound_panel, s(4), row, button, button);
            place(page.set_as, width - s(95), row, s(90), button);
        }
        for (index, switch) in self.switches.iter().enumerate() {
            place(*switch, s(14), s(14 + 23 * index as i32), width - s(18), s(19));
        }
        place(self.hotkey_list, s(4), s(6), width - s(9), height - s(43));
        let [clear, delete, edit, add] = self.hotkey_buttons;
        place(clear, s(4), row, s(66), button);
        place(delete, width - s(88), row, button, button);
        place(edit, width - s(59), row, button, button);
        place(add, width - s(30), row, button, button);
        let [icon, name, version, text] = self.about;
        place(icon, s(12), s(14), s(48), s(48));
        place(name, s(72), s(14), width - s(80), s(28));
        place(version, s(73), s(43), width - s(80), s(17));
        place(text, s(12), s(78), width - s(24), height - s(82));

        // The scroll bar needs its room even when it isn't there yet.
        let columns = width - s(9) - s(4) - s(18);
        send(self.hotkey_list, LVM_SETCOLUMNWIDTH, 0, (columns * 13 / 23) as isize);
        send(self.hotkey_list, LVM_SETCOLUMNWIDTH, 1, (columns * 10 / 23) as isize);

        // Moved controls otherwise keep old bits of picture.
        let _ = unsafe { RedrawWindow(Some(self.window), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN) };
    }

    fn show_page(&self) {
        let chosen = send(self.tabs, TCM_GETCURSEL, 0, 0).0;
        for (index, page) in self.pages.iter().enumerate() {
            let show = if index as isize == chosen { SW_SHOW } else { SW_HIDE };
            let _ = unsafe { ShowWindow(*page, show) };
        }
    }

    /// Keys that work everywhere in the window. True means: nobody else should see this key.
    fn key_pressed(&self, key: usize) -> bool {
        let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
        if key == VK_TAB.0 as usize && down(VK_CONTROL) {
            let count = self.pages.len();
            let step = if down(VK_SHIFT) { count - 1 } else { 1 };
            let next = (send(self.tabs, TCM_GETCURSEL, 0, 0).0 as usize + step) % count;
            send(self.tabs, TCM_SETCURSEL, next, 0);
            self.show_page();
            return true;
        }

        let position = self.secret_keys_pressed.get();
        let position = if key == SECRET_KEYS[position] { position + 1 } else { 0 };
        self.secret_keys_pressed.set(position % SECRET_KEYS.len());
        if position == SECRET_KEYS.len() {
            let tick = unsafe { GetMessageTime() } as usize;
            open(&format!("https://www.youtube.com/watch?v={}", SECRET_VIDEOS[tick % SECRET_VIDEOS.len()]), "");
        }
        false
    }

    fn command(&self, control: u16, what: u32) {
        match control {
            _ if what != BN_CLICKED => {}
            CLEAR_HOTKEYS => {
                if self.confirm(w!("Do you want to clear all hotkeys?")) {
                    self.save_hotkeys(Vec::new());
                }
            }
            DELETE_HOTKEY => self.delete_hotkey(),
            EDIT_HOTKEY => {
                if let Some(index) = self.selected_hotkey() {
                    self.ask_for_hotkey(Some(index), None);
                }
            }
            ADD_HOTKEY => self.ask_for_hotkey(None, None),
            _ if control >= FIRST_SWITCH => self.switch_clicked((control - FIRST_SWITCH) as usize),
            _ => {
                for (number, page) in self.device_pages.iter().enumerate() {
                    if control == SET_AS + number as u16 {
                        self.show_device_menu(page, below(page.set_as));
                    } else if control == SOUND_PANEL + number as u16 {
                        open("control.exe", &format!("mmsys.cpl,,{number}"));
                    }
                }
            }
        }
    }

    fn notified(&self, header: &NMHDR, lparam: LPARAM) {
        if header.hwndFrom == self.tabs && header.code == TCN_SELCHANGE {
            self.show_page();
        }
        if header.hwndFrom == self.about[3] && matches!(header.code, NM_CLICK | NM_RETURN) {
            let link = unsafe { &*(lparam.0 as *const NMLINK) };
            let end = link.item.szUrl.iter().position(|unit| *unit == 0).unwrap_or(link.item.szUrl.len());
            match String::from_utf16_lossy(&link.item.szUrl[..end]).as_str() {
                CHECK_NOW if self.newer.borrow().is_some() => self.offer_update(),
                CHECK_NOW => {
                    self.asked_for_updates.set(true);
                    self.updates.check();
                }
                address => open(address, ""),
            }
        }
        for page in &self.device_pages {
            if header.hwndFrom == page.set_as && header.code == BCN_DROPDOWN {
                self.show_device_menu(page, below(page.set_as));
            }
            if header.hwndFrom == page.list {
                match header.code {
                    LVN_ITEMCHANGED => self.device_selected(page),
                    NM_DBLCLK => {
                        if let Some(device) = self.selected_device(page) {
                            self.make_default(&device);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The right mouse button, or the menu key, on a device.
    fn context_menu(&self, control: HWND, place: LPARAM) {
        for page in self.device_pages.iter().filter(|page| page.list == control) {
            let from_keyboard = place.0 as i32 == -1;
            let mouse = POINT { x: low(place.0 as usize) as i16 as i32, y: high(place.0 as usize) as i16 as i32 };
            self.show_device_menu(page, if from_keyboard { below(page.set_as) } else { mouse });
        }
    }

    /// Nothing means: let Windows do what it usually does.
    fn message(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND => self.command(low(wparam.0), high(wparam.0) as u32),
            WM_NOTIFY => {
                let header = unsafe { &*(lparam.0 as *const NMHDR) };
                self.notified(header, lparam);
            }
            WM_CONTEXTMENU => self.context_menu(HWND(wparam.0 as *mut _), lparam),
            WM_SIZE => self.layout(),
            WM_EXITSIZEMOVE => self.save_window_size(),
            WM_GETMINMAXINFO => {
                let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize = POINT { x: self.scale(SMALLEST.0), y: self.scale(SMALLEST.1) };
            }
            WM_DPICHANGED => {
                let area = unsafe { &*(lparam.0 as *const RECT) };
                place(self.window, area.left, area.top, area.right - area.left, area.bottom - area.top);
                self.use_dpi();
            }
            WM_HOTKEY => self.hotkey_pressed(wparam.0 as i32),
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(self.window), wparam.0) };
                match wparam.0 {
                    DEVICES_TIMER => self.update_devices(),
                    UPDATE_TIMER => self.look_for_updates(),
                    TRAY_TIMER if self.is_on(settings::QUICK_SWITCH) => self.switch_to_next(),
                    TRAY_TIMER => self.show_tray_menu(),
                    _ => {}
                }
            }
            // One change often brings several messages. A short wait takes them together.
            DEVICES_CHANGED => {
                unsafe { SetTimer(Some(self.window), DEVICES_TIMER, 50, None) };
            }
            TRAY_CLICKED => self.tray_clicked(lparam.0 as u32),
            COME_FORWARD => self.come_forward(),
            UPDATE_NEWS => {
                while let Some(news) = self.updates.take() {
                    self.update_news(news);
                }
            }
            WM_CLOSE => {
                if self.is_on(settings::CLOSE_TO_TRAY) {
                    self.save_window_size();
                    let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
                } else {
                    self.exit();
                }
            }
            WM_DESTROY => {
                self.tray.remove();
                unsafe { PostQuitMessage(0) };
            }
            // Explorer started again, and has forgotten our icon.
            _ if message == self.taskbar_restarted => self.refresh_tray(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

fn register_classes() -> Result<()> {
    let white = HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut _);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let icon = Icon::app(unsafe { GetSystemMetrics(SM_CXICON) })?;
    let window = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance(),
        hIcon: icon.handle(),
        hCursor: cursor,
        hbrBackground: white,
        lpszClassName: CLASS,
        ..Default::default()
    };
    std::mem::forget(icon); // The window uses it until the program ends.
    let page = WNDCLASSW {
        lpfnWndProc: Some(page_proc),
        hInstance: instance(),
        hCursor: cursor,
        hbrBackground: white,
        lpszClassName: PAGE_CLASS,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&window);
        RegisterClassW(&page);
    }
    Ok(())
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let app = APP.with_borrow(|app| app.clone());
    app.and_then(|app| app.message(message, wparam, lparam))
        .unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

/// A page only paints its background. What its controls say goes on to the main window.
extern "system" fn page_proc(page: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_COMMAND | WM_NOTIFY | WM_CONTEXTMENU => match GetParent(page) {
                Ok(window) => SendMessageW(window, message, Some(wparam), Some(lparam)),
                Err(_) => LRESULT(0),
            },
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                SetBkMode(HDC(wparam.0 as *mut _), TRANSPARENT);
                LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
            }
            _ => DefWindowProcW(page, message, wparam, lparam),
        }
    }
}

fn place(window: HWND, x: i32, y: i32, width: i32, height: i32) {
    let _ = unsafe { MoveWindow(window, x, y, width, height, true) };
}

fn hotkey_number(index: usize) -> i32 {
    index as i32 + 1
}

fn status(device: &Device) -> &'static str {
    match device.state {
        _ if device.is_default => "Default Device",
        _ if device.is_default_communications => "Default Communications Device",
        State::Active => "Ready",
        State::Disabled => "Disabled",
        State::Unplugged | State::NotPresent => "Not Plugged In",
    }
}

/// The device's own icon with the marks for favourite and default.
fn device_icon(device: &Device, favourite: bool, size: i32, mark_size: i32) -> Option<Icon> {
    let mut picture = Picture::from_icon(&Icon::device(&device.icon, size)?, size).ok()?;
    if device.state != State::Active {
        picture.fade();
    }
    let mut mark = |png, corner| {
        if let Ok(mark) = Icon::png(png, mark_size).and_then(|icon| Picture::from_icon(&icon, mark_size)) {
            picture.mark(&mark, corner);
        }
    };
    if favourite && device.state != State::Unplugged {
        mark(icons::FAVOURITE, Corner::TopRight);
    }
    if device.is_default {
        mark(icons::DEFAULT, Corner::BottomRight);
    } else if device.is_default_communications {
        mark(icons::COMMUNICATIONS, Corner::BottomRight);
    }
    picture.to_icon().ok()
}

fn set_button_icon(button: HWND, icon: Option<Icon>) {
    let Some(icon) = icon else { return };
    let old = send(button, BM_SETIMAGE, IMAGE_ICON.0 as usize, icon.handle().0 as isize);
    std::mem::forget(icon); // The button keeps it, until it gets another one.
    let _ = unsafe { DestroyIcon(HICON(old.0 as *mut _)) };
}

// ---- Lists ----

fn add_column(list: HWND, index: usize, title: &str) {
    let mut title = HSTRING::from(title).to_vec();
    title.push(0);
    let column = LVCOLUMNW { mask: LVCF_TEXT, pszText: PWSTR(title.as_mut_ptr()), ..Default::default() };
    send(list, LVM_INSERTCOLUMNW, index, &column as *const _ as isize);
}

/// Adds a row. `item` says where, and the texts are for its columns.
fn insert_row(list: HWND, item: LVITEMW, texts: &[&str]) {
    for (column, text) in texts.iter().enumerate() {
        let mut text = HSTRING::from(*text).to_vec();
        text.push(0);
        let text = PWSTR(text.as_mut_ptr());
        if column == 0 {
            let item = LVITEMW { pszText: text, ..item };
            send(list, LVM_INSERTITEMW, 0, &item as *const _ as isize);
        } else {
            let cell = LVITEMW { iSubItem: column as i32, pszText: text, ..Default::default() };
            send(list, LVM_SETITEMTEXTW, item.iItem as usize, &cell as *const _ as isize);
        }
    }
}

fn select_row(list: HWND, row: usize) {
    let state = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
    let item = LVITEMW { state, stateMask: state, ..Default::default() };
    send(list, LVM_SETITEMSTATE, row, &item as *const _ as isize);
}

fn selected_row(list: HWND) -> Option<usize> {
    usize::try_from(send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize).0).ok()
}

// ---- Menus ----

struct Menu(HMENU);

impl Menu {
    fn new() -> Result<Menu> {
        unsafe { CreatePopupMenu() }.map(Menu)
    }

    fn add(&self, number: usize, text: &str, checked: bool, enabled: bool) {
        let checked = if checked { MF_CHECKED } else { MF_UNCHECKED };
        let enabled = if enabled { MF_ENABLED } else { MF_GRAYED };
        let text = HSTRING::from(text.replace('&', "&&"));
        let _ = unsafe { AppendMenuW(self.0, MF_STRING | checked | enabled, number, &text) };
    }

    fn add_line(&self) {
        let _ = unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, None) };
    }

    /// Shows the menu and waits for a choice. 0 is no choice.
    fn choose(&self, owner: HWND, place: POINT) -> usize {
        unsafe {
            // Without this, a menu from the tray stays open after a click somewhere else.
            let _ = SetForegroundWindow(owner);
            let choice = TrackPopupMenu(self.0, TPM_RETURNCMD | TPM_RIGHTBUTTON, place.x, place.y, None, owner, None);
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            choice.0 as usize
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

// ---- Keys ----

/// Presses the keys of a hotkey. Its Ctrl, Alt and so on are usually still held down: those are left
/// alone, only the missing ones are added.
fn press_keys(hotkey: &HotKey) {
    let is_down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0.into()) } < 0;
    let mut keys = Vec::new();
    for (modifier, key, held) in [
        (ALT, VK_MENU, is_down(VK_MENU)),
        (CONTROL, VK_CONTROL, is_down(VK_CONTROL)),
        (SHIFT, VK_SHIFT, is_down(VK_SHIFT)),
        (WIN, VK_LWIN, is_down(VK_LWIN) || is_down(VK_RWIN)),
    ] {
        if hotkey.modifiers & modifier != 0 && !held {
            keys.push(key);
        }
    }
    keys.push(VIRTUAL_KEY(hotkey.key as u16));

    let down = keys.iter().map(|key| key_input(*key, false));
    let up = keys.iter().rev().map(|key| key_input(*key, true));
    let inputs: Vec<INPUT> = down.chain(up).collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

fn key_input(key: VIRTUAL_KEY, up: bool) -> INPUT {
    // The keys that keyboards have twice; Windows wants to know that it is not the one on the number pad.
    let extended = matches!(key.0, 33..=40 | 44..=46 | 91 | 92 | 111 | 144 | 166..=183);
    let mut flags = Default::default();
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let scan = unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) } as u16;
    let press = KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, ..Default::default() };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: press } }
}
