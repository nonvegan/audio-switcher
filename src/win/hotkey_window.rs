//! The small window that asks for a device and a hotkey.

use std::cell::{Cell, RefCell};

use audio_switcher::device_id::DeviceId;
use audio_switcher::hotkey::{ALT, CONTROL, HotKey, SHIFT, WIN};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{COLOR_BTNFACE, GetSysColorBrush, HBRUSH, HDC, HFONT, SetBkMode, SetTextColor, TRANSPARENT};
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, WC_BUTTONW, WC_COMBOBOXW, WC_EDITW, WC_STATICW};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, SetFocus, VIRTUAL_KEY, VK_CONTROL, VK_F4, VK_LWIN, VK_MENU, VK_PROCESSKEY, VK_RWIN,
    VK_SHIFT, VK_SNAPSHOT, VK_TAB,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::util::{control, high, instance, low, send, set_font};

const CLASS: PCWSTR = w!("AudioSwitcherRustHotKey");
const SAVE: u16 = IDOK.0 as u16; // The Enter key presses this one,
const CANCEL: u16 = IDCANCEL.0 as u16; // and Escape this one.
const DEVICES: u16 = 10;
const KEYS: u16 = 11;
const PROBLEM: u16 = 12;
const RED: COLORREF = COLORREF(0x0000_20C0);

pub struct Question<'a> {
    pub owner: HWND,
    pub font: HFONT,
    pub dpi: u32,
    pub title: &'a str,
    pub button: &'a str,
    /// The devices to choose from, with their names.
    pub devices: &'a [(DeviceId, String)],
    pub hotkey: HotKey,
    /// Says what is wrong with a hotkey, if anything.
    pub problem: &'a dyn Fn(&HotKey) -> Option<&'static str>,
}

struct State<'a> {
    question: &'a Question<'a>,
    hotkey: RefCell<HotKey>,
    device_list: HWND,
    keys: HWND,
    problem: HWND,
    accepted: Cell<bool>,
    open: Cell<bool>,
}

pub fn register_class() {
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
        lpszClassName: CLASS,
        ..Default::default()
    };
    unsafe { RegisterClassW(&class) };
}

/// Shows the window and waits. Gives nothing back when the user cancels.
pub fn ask(question: &Question) -> Result<Option<HotKey>> {
    let scale = |value: i32| value * question.dpi as i32 / 96;
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let ex_style = WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
    let mut size = RECT { left: 0, top: 0, right: scale(300), bottom: scale(124) };
    let mut owner = RECT::default();
    let window = unsafe {
        AdjustWindowRectExForDpi(&mut size, style, false, ex_style, question.dpi)?;
        GetWindowRect(question.owner, &mut owner)?;
        let (width, height) = (size.right - size.left, size.bottom - size.top);
        let x = (owner.left + owner.right - width) / 2;
        let y = (owner.top + owner.bottom - height) / 2;
        let title = HSTRING::from(question.title);
        CreateWindowExW(ex_style, CLASS, &title, style, x, y, width, height, Some(question.owner), None, Some(instance()), None)?
    };

    let make = |class, text, style, ex_style, id, (x, y, width, height): (i32, i32, i32, i32)| -> Result<HWND> {
        let child = control(window, class, text, style, ex_style, id)?;
        set_font(child, question.font);
        unsafe { MoveWindow(child, scale(x), scale(y), scale(width), scale(height), false)? };
        Ok(child)
    };
    let plain = WINDOW_EX_STYLE(0);
    let button_style = WS_TABSTOP.0 | BS_PUSHBUTTON as u32;
    make(WC_STATICW, "Device:", 0, plain, 0, (12, 15, 56, 17))?;
    let list_style = WS_TABSTOP.0 | WS_VSCROLL.0 | CBS_DROPDOWNLIST as u32;
    let device_list = make(WC_COMBOBOXW, "", list_style, plain, DEVICES, (72, 12, 216, 300))?;
    make(WC_STATICW, "Hot Key:", 0, plain, 0, (12, 44, 56, 17))?;
    let edit_style = WS_TABSTOP.0 | (ES_READONLY | ES_AUTOHSCROLL) as u32;
    let keys = make(WC_EDITW, "", edit_style, WS_EX_CLIENTEDGE, KEYS, (72, 41, 216, 23))?;
    let problem = make(WC_STATICW, "", 0, plain, PROBLEM, (72, 68, 216, 17))?;
    make(WC_BUTTONW, question.button, button_style | BS_DEFPUSHBUTTON as u32, plain, SAVE, (152, 90, 65, 25))?;
    make(WC_BUTTONW, "Cancel", button_style, plain, CANCEL, (223, 90, 65, 25))?;

    let hint = HSTRING::from("Press the keys here");
    send(keys, EM_SETCUEBANNER, 1, hint.as_ptr() as isize);
    for (index, (device, name)) in question.devices.iter().enumerate() {
        send(device_list, CB_ADDSTRING, 0, HSTRING::from(name.as_str()).as_ptr() as isize);
        if *device == question.hotkey.device {
            send(device_list, CB_SETCURSEL, index, 0);
        }
    }

    let state = State {
        question,
        hotkey: RefCell::new(question.hotkey.clone()),
        device_list,
        keys,
        problem,
        accepted: Cell::new(false),
        open: Cell::new(true),
    };
    if question.hotkey.key != 0 {
        state.show_keys();
    }
    let state_address = &state as *const State as usize;
    unsafe {
        SetWindowLongPtrW(window, GWLP_USERDATA, state_address as isize);
        let _ = SetWindowSubclass(keys, Some(keys_proc), 1, state_address);
        let _ = EnableWindow(question.owner, false);
        let _ = ShowWindow(window, SW_SHOW);
        let first = if send(device_list, CB_GETCURSEL, 0, 0).0 < 0 { device_list } else { keys };
        let _ = SetFocus(Some(first));

        let mut message = MSG::default();
        while state.open.get() {
            if !GetMessageW(&mut message, None, 0, 0).as_bool() {
                PostQuitMessage(message.wParam.0 as i32); // The whole program ends: pass that on.
                break;
            }
            if !IsDialogMessageW(window, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }

        // The owner first: Windows would otherwise put another program in front.
        let _ = EnableWindow(question.owner, true);
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        let _ = DestroyWindow(window);
    }
    Ok(state.accepted.get().then(|| state.hotkey.into_inner()))
}

impl State<'_> {
    fn show_keys(&self) {
        let label = HSTRING::from(self.hotkey.borrow().label());
        let _ = unsafe { SetWindowTextW(self.keys, &label) };
    }

    fn show_problem(&self, problem: Option<&str>) {
        let _ = unsafe { SetWindowTextW(self.problem, &HSTRING::from(problem.unwrap_or_default())) };
    }

    fn choose_device(&self) {
        let index = send(self.device_list, CB_GETCURSEL, 0, 0).0;
        if let Some((device, _)) = usize::try_from(index).ok().and_then(|index| self.question.devices.get(index)) {
            self.hotkey.borrow_mut().device = device.clone();
            self.show_problem(None);
        }
    }

    fn choose_keys(&self, key: u32) {
        let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
        let mut modifiers = 0;
        for (modifier, is_down) in [
            (ALT, down(VK_MENU)),
            (CONTROL, down(VK_CONTROL)),
            (SHIFT, down(VK_SHIFT)),
            (WIN, down(VK_LWIN) || down(VK_RWIN)),
        ] {
            if is_down {
                modifiers |= modifier;
            }
        }
        let hotkey = {
            let mut hotkey = self.hotkey.borrow_mut();
            hotkey.key = key;
            hotkey.modifiers = modifiers;
            hotkey.clone()
        };
        self.show_keys();
        self.show_problem((self.question.problem)(&hotkey));
    }

    fn save(&self) {
        let hotkey = self.hotkey.borrow().clone();
        let problem = if hotkey.device.is_none() {
            Some("Choose a device")
        } else if hotkey.key == 0 {
            Some("Press the keys for the hot key")
        } else {
            (self.question.problem)(&hotkey)
        };
        self.show_problem(problem);
        if problem.is_none() {
            self.accepted.set(true);
            self.open.set(false);
        }
    }
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // `ask` puts the address there, and takes it away before the state goes.
    let state = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref() };
    if let Some(state) = state {
        match message {
            WM_COMMAND => {
                match (low(wparam.0), high(wparam.0) as u32) {
                    (SAVE, _) => state.save(),
                    (CANCEL, _) => state.open.set(false),
                    (DEVICES, CBN_SELCHANGE) => state.choose_device(),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                state.open.set(false);
                return LRESULT(0);
            }
            WM_CTLCOLORSTATIC if lparam.0 == state.problem.0 as isize => unsafe {
                let canvas = HDC(wparam.0 as *mut _);
                SetTextColor(canvas, RED);
                SetBkMode(canvas, TRANSPARENT);
                return LRESULT(GetSysColorBrush(COLOR_BTNFACE).0 as isize);
            },
            _ => {}
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Sits in front of the text field and turns key presses into a hotkey.
extern "system" fn keys_proc(
    field: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    state: usize,
) -> LRESULT {
    let state = unsafe { &*(state as *const State) };
    let key = VIRTUAL_KEY(wparam.0 as u16);
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0.into()) } < 0;
    match message {
        // Tab on its own still moves to the next field.
        WM_GETDLGCODE if key != VK_TAB || down(VK_CONTROL) || down(VK_MENU) => LRESULT(DLGC_WANTALLKEYS as isize),
        WM_SYSKEYDOWN if key == VK_F4 && !down(VK_CONTROL) && !down(VK_SHIFT) => unsafe {
            DefSubclassProc(field, message, wparam, lparam)
        },
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !matches!(key, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_PROCESSKEY) {
                state.choose_keys(key.0.into());
            }
            LRESULT(0)
        }
        // Windows only tells about this key when it is let go.
        WM_KEYUP | WM_SYSKEYUP if key == VK_SNAPSHOT => {
            state.choose_keys(key.0.into());
            LRESULT(0)
        }
        WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => LRESULT(0),
        _ => unsafe { DefSubclassProc(field, message, wparam, lparam) },
    }
}
