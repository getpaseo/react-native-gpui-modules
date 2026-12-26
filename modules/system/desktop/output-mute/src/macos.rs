//! CoreAudio output-scope mute switch for macOS.
//!
//! Calls CoreAudio in-process on `kAudioDevicePropertyMute` in
//! `kAudioObjectPropertyScopeOutput` only — never spawns `osascript`, never
//! opens an audio unit, and never touches input scope or stream formats.
//! Avoiding child audio clients prevents `coreaudiod` Voice Isolation DSP
//! reconfiguration (`kAudioDevicePropertyNominalSampleRate` notifications)
//! during active microphone capture.

use std::ffi::c_void;

use crate::OutputDeviceState;

#[repr(C)]
struct AudioObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const SYSTEM_OBJECT: u32 = 1;
const UNKNOWN_OBJECT: u32 = 0;

const DEFAULT_OUTPUT_DEVICE: AudioObjectPropertyAddress = AudioObjectPropertyAddress {
    selector: fourcc(b"dOut"),
    scope: fourcc(b"glob"),
    element: 0,
};

const OUTPUT_MUTE: AudioObjectPropertyAddress = AudioObjectPropertyAddress {
    selector: fourcc(b"mute"),
    scope: fourcc(b"outp"),
    element: 0,
};

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectHasProperty(object: u32, address: *const AudioObjectPropertyAddress) -> u8;
    fn AudioObjectIsPropertySettable(
        object: u32,
        address: *const AudioObjectPropertyAddress,
        is_settable: *mut u8,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const AudioObjectPropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        data_size: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectSetPropertyData(
        object: u32,
        address: *const AudioObjectPropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        data_size: u32,
        data: *const c_void,
    ) -> i32;
}

fn has_settable_mute(device_id: u32) -> bool {
    if device_id == UNKNOWN_OBJECT {
        return false;
    }
    // SAFETY: `OUTPUT_MUTE` is a valid property address.
    if unsafe { AudioObjectHasProperty(device_id, &OUTPUT_MUTE) } == 0 {
        return false;
    }
    let mut settable: u8 = 0;
    // SAFETY: `settable` points to a valid `u8` (`Boolean`).
    let status = unsafe { AudioObjectIsPropertySettable(device_id, &OUTPUT_MUTE, &mut settable) };
    status == 0 && settable != 0
}

fn read_u32(object: u32, address: &AudioObjectPropertyAddress) -> Option<u32> {
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `value` is a `u32` and `size` matches its byte length.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            address,
            0,
            std::ptr::null(),
            &mut size,
            (&mut value as *mut u32).cast(),
        )
    };
    (status == 0 && size == std::mem::size_of::<u32>() as u32).then_some(value)
}

pub fn read_default_output() -> Option<OutputDeviceState> {
    let device_id =
        read_u32(SYSTEM_OBJECT, &DEFAULT_OUTPUT_DEVICE).filter(|&id| id != UNKNOWN_OBJECT)?;
    if !has_settable_mute(device_id) {
        return None;
    }
    let muted = read_u32(device_id, &OUTPUT_MUTE)?;
    Some(OutputDeviceState {
        device_id: device_id.to_string(),
        is_muted: muted != 0,
    })
}

pub fn set_mute(device_id: &str, muted: bool) -> bool {
    let Ok(id) = device_id.parse::<u32>() else {
        return false;
    };
    if !has_settable_mute(id) {
        return false;
    }
    let value: u32 = u32::from(muted);
    // SAFETY: `value` is a `u32` and the passed byte length matches it.
    let status = unsafe {
        AudioObjectSetPropertyData(
            id,
            &OUTPUT_MUTE,
            0,
            std::ptr::null(),
            std::mem::size_of::<u32>() as u32,
            (&value as *const u32).cast(),
        )
    };
    status == 0
}
