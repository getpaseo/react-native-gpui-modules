//! WASAPI output endpoint mute switch for Windows.
//!
//! Activates only `IAudioEndpointVolume` on the render (`eRender`) endpoint and
//! never opens `IAudioClient` or touches capture endpoints or stream formats.

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

use crate::OutputDeviceState;

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Option<Self> {
        // SAFETY: Standard per-thread COM initialization.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Some(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            // Thread already initialized COM (e.g. STA UI thread); MMDeviceEnumerator
            // supports both STA and MTA, and we must not uninitialize a mode we did not enter.
            Some(Self {
                should_uninit: false,
            })
        } else {
            None
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Paired with a successful `CoInitializeEx` on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

struct CoTaskMemPwstr(PWSTR);

impl Drop for CoTaskMemPwstr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Pointer was allocated by COM (`IMMDevice::GetId`).
            unsafe { CoTaskMemFree(Some(self.0 .0.cast())) };
        }
    }
}

fn device_id_string(device: &IMMDevice) -> Option<String> {
    // SAFETY: `GetId` allocates a null-terminated UTF-16 string via COM task memory.
    let raw = unsafe { device.GetId() }.ok()?;
    let guard = CoTaskMemPwstr(raw);
    // SAFETY: `raw` is a valid null-terminated UTF-16 string until `guard` drops.
    let id = unsafe { guard.0.to_string() }.ok()?;
    (!id.is_empty()).then_some(id)
}

pub fn read_default_output() -> Option<OutputDeviceState> {
    let _com = ComGuard::init()?;
    // SAFETY: COM is initialized on this thread for the duration of `_com`.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let device_id = device_id_string(&device)?;
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let is_muted = volume.GetMute().ok()?.as_bool();
        Some(OutputDeviceState {
            device_id,
            is_muted,
        })
    }
}

pub fn set_mute(device_id: &str, muted: bool) -> bool {
    if device_id.is_empty() {
        return false;
    }
    let Some(_com) = ComGuard::init() else {
        return false;
    };
    let wide_id = HSTRING::from(device_id);
    // SAFETY: COM is initialized on this thread for the duration of `_com`.
    unsafe {
        let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let Ok(device) = enumerator.GetDevice(&wide_id) else {
            return false;
        };
        let Ok(volume) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
            return false;
        };
        volume.SetMute(muted, std::ptr::null()).is_ok()
    }
}
