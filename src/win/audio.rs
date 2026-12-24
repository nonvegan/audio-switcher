//! The sound devices: reading them, choosing the default one, and hearing about changes.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use audio_switcher::device_id::DeviceId;
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName, PKEY_DeviceClass_IconPath, PKEY_DeviceInterface_FriendlyName,
};
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Media::Audio::{
    DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED, DEVICE_STATE_UNPLUGGED, DEVICE_STATEMASK_ALL,
    EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    MMDeviceEnumerator, eCapture, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR, Result, implement, interface};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Playback,
    Recording,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Active,
    Disabled,
    Unplugged,
    /// Its driver or USB plug is gone, but Windows remembers it.
    NotPresent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: DeviceId,
    pub kind: Kind,
    pub state: State,
    /// For example `Speakers`.
    pub name: String,
    /// For example `Realtek(R) Audio`.
    pub interface_name: String,
    /// For example `Speakers (Realtek(R) Audio)`.
    pub full_name: String,
    /// For example `%windir%\system32\mmres.dll,-3010`.
    pub icon: String,
    pub is_default: bool,
    pub is_default_communications: bool,
    /// The whole name that Windows itself uses.
    system_id: HSTRING,
}

pub struct Audio {
    devices: IMMDeviceEnumerator,
    listener: IMMNotificationClient,
}

/// True while a "something changed" message waits for the window, so that they don't pile up.
static CHANGE_WAITING: AtomicBool = AtomicBool::new(false);

impl Audio {
    /// From now on, `window` gets `message` when something about the devices changes.
    pub fn new(window: HWND, message: u32) -> Result<Audio> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let listener: IMMNotificationClient = Listener { window: window.0 as isize, message }.into();
            devices.RegisterEndpointNotificationCallback(&listener)?;
            Ok(Audio { devices, listener })
        }
    }

    /// Every device that Windows knows, also the ones that are not there now.
    pub fn devices(&self) -> Result<Vec<Device>> {
        CHANGE_WAITING.store(false, Ordering::SeqCst);
        let mut found = Vec::new();
        for (kind, flow) in [(Kind::Playback, eRender), (Kind::Recording, eCapture)] {
            let default = self.default_id(flow, eMultimedia);
            let communications = self.default_id(flow, eCommunications);
            unsafe {
                let list = self.devices.EnumAudioEndpoints(flow, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
                for index in 0..list.GetCount()? {
                    // A device can disappear while we look. Leave it out then.
                    let Some(mut device) = list.Item(index).ok().and_then(|device| read(&device, kind).ok()).flatten()
                    else {
                        continue;
                    };
                    device.is_default = default.as_ref() == Some(&device.system_id);
                    device.is_default_communications = communications.as_ref() == Some(&device.system_id);
                    found.push(device);
                }
            }
        }
        Ok(found)
    }

    fn default_id(&self, flow: EDataFlow, role: ERole) -> Option<HSTRING> {
        unsafe { self.devices.GetDefaultAudioEndpoint(flow, role).and_then(|device| system_id(&device)).ok() }
    }

    /// Makes it the device for all sound, except the sound of calls.
    pub fn set_default(&self, device: &Device) -> Result<()> {
        set_default_for(device, eConsole)?;
        set_default_for(device, eMultimedia)
    }

    /// Makes it the device for calls.
    pub fn set_default_communications(&self, device: &Device) -> Result<()> {
        set_default_for(device, eCommunications)
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        let _ = unsafe { self.devices.UnregisterEndpointNotificationCallback(&self.listener) };
    }
}

fn read(device: &IMMDevice, kind: Kind) -> Result<Option<Device>> {
    unsafe {
        let system_id = system_id(device)?;
        let Some(id) = DeviceId::find(&system_id.to_string()) else { return Ok(None) };
        let state = match device.GetState()? {
            DEVICE_STATE_ACTIVE => State::Active,
            DEVICE_STATE_DISABLED => State::Disabled,
            DEVICE_STATE_UNPLUGGED => State::Unplugged,
            _ => State::NotPresent,
        };
        let properties = device.OpenPropertyStore(STGM_READ)?;
        let interface_name = property(&properties, &PKEY_DeviceInterface_FriendlyName).unwrap_or("Unknown".into());
        Ok(Some(Device {
            id,
            kind,
            state,
            name: property(&properties, &PKEY_Device_DeviceDesc).unwrap_or(interface_name.clone()),
            interface_name,
            full_name: property(&properties, &PKEY_Device_FriendlyName).unwrap_or("Unknown".into()),
            icon: property(&properties, &PKEY_DeviceClass_IconPath).unwrap_or_default(),
            is_default: false,
            is_default_communications: false,
            system_id,
        }))
    }
}

fn system_id(device: &IMMDevice) -> Result<HSTRING> {
    unsafe { device.GetId().map(take_text) }
}

fn property(properties: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let mut value = properties.GetValue(key).ok()?;
        let text = PropVariantToStringAlloc(&value).map(take_text).ok();
        let _ = PropVariantClear(&mut value);
        text.map(|text| text.to_string()).filter(|text| !text.is_empty())
    }
}

/// Copies a text that Windows made for us, and gives its memory back.
fn take_text(text: PWSTR) -> HSTRING {
    unsafe {
        let copy = HSTRING::from_wide(text.as_wide());
        CoTaskMemFree(Some(text.0 as *const c_void));
        copy
    }
}

// Windows has no official way to choose the default device. This is the part of Windows that its own
// sound settings use, and the original program too. Only the order of the functions matters: Windows
// finds them by position.

const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn get_mix_format(&self) -> HRESULT;
    unsafe fn get_device_format(&self) -> HRESULT;
    unsafe fn reset_device_format(&self) -> HRESULT;
    unsafe fn set_device_format(&self) -> HRESULT;
    unsafe fn get_processing_period(&self) -> HRESULT;
    unsafe fn set_processing_period(&self) -> HRESULT;
    unsafe fn get_share_mode(&self) -> HRESULT;
    unsafe fn set_share_mode(&self) -> HRESULT;
    unsafe fn get_property_value(&self) -> HRESULT;
    unsafe fn set_property_value(&self) -> HRESULT;
    unsafe fn set_default_endpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
}

fn set_default_for(device: &Device, role: ERole) -> Result<()> {
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
        policy.set_default_endpoint(PCWSTR(device.system_id.as_ptr()), role).ok()
    }
}

/// Windows calls this from its own threads, so it only leaves a message for the window.
#[implement(IMMNotificationClient)]
struct Listener {
    window: isize,
    message: u32,
}

impl Listener {
    fn changed(&self) -> Result<()> {
        if !CHANGE_WAITING.swap(true, Ordering::SeqCst) {
            unsafe { PostMessageW(Some(HWND(self.window as *mut _)), self.message, WPARAM(0), LPARAM(0))? };
        }
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _device: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
        self.changed()
    }

    fn OnDeviceAdded(&self, _device: &PCWSTR) -> Result<()> {
        self.changed()
    }

    fn OnDeviceRemoved(&self, _device: &PCWSTR) -> Result<()> {
        self.changed()
    }

    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, _role: ERole, _device: &PCWSTR) -> Result<()> {
        self.changed()
    }

    fn OnPropertyValueChanged(&self, _device: &PCWSTR, _key: &PROPERTYKEY) -> Result<()> {
        self.changed()
    }
}
