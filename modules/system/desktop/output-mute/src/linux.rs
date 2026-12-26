//! Linux output mute via PipeWire (`wpctl`) with fallback to PulseAudio (`pactl`).

#[cfg(all(unix, not(target_os = "macos")))]
use std::process::Command;

#[cfg(all(unix, not(target_os = "macos")))]
use crate::OutputDeviceState;

#[cfg(all(unix, not(target_os = "macos")))]
const WPCTL_PREFIX: &str = "wpctl:";
#[cfg(all(unix, not(target_os = "macos")))]
const PACTL_PREFIX: &str = "pactl:";
#[cfg(all(unix, not(target_os = "macos")))]
const WPCTL_DEFAULT_SINK: &str = "@DEFAULT_AUDIO_SINK@";
#[cfg(all(unix, not(target_os = "macos")))]
const PACTL_DEFAULT_SINK: &str = "@DEFAULT_SINK@";

/// Parses `wpctl get-volume` stdout (e.g. `Volume: 0.45` or `Volume: 0.45 [MUTED]`).
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
pub(crate) fn parse_wpctl_volume(output: &str) -> Option<bool> {
    let trimmed = output.trim();
    if !trimmed.starts_with("Volume:") {
        return None;
    }
    Some(trimmed.contains("[MUTED]"))
}

/// Parses the leading PipeWire node ID from `wpctl inspect` stdout
/// (e.g. `id 47, type PipeWire:Interface:Node`).
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
pub(crate) fn parse_wpctl_inspect_id(output: &str) -> Option<String> {
    let first_line = output.lines().next()?.trim();
    let rest = first_line.strip_prefix("id ")?;
    let id = rest.split(|ch: char| !ch.is_ascii_digit()).next()?;
    (!id.is_empty()).then(|| id.to_string())
}

/// Parses `LC_ALL=C pactl get-sink-mute` stdout (`Mute: yes` / `Mute: no`).
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
pub(crate) fn parse_pactl_mute(output: &str) -> Option<bool> {
    for line in output.lines() {
        let lower = line.trim().to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("mute:") {
            match value.trim() {
                "yes" => return Some(true),
                "no" => return Some(false),
                _ => return None,
            }
        }
    }
    None
}

#[cfg(all(unix, not(target_os = "macos")))]
fn run_stdout(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn run_status(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_wpctl() -> Option<OutputDeviceState> {
    let volume = run_stdout("wpctl", &["get-volume", WPCTL_DEFAULT_SINK])?;
    let is_muted = parse_wpctl_volume(&volume)?;
    let target = run_stdout("wpctl", &["inspect", WPCTL_DEFAULT_SINK])
        .and_then(|info| parse_wpctl_inspect_id(&info))
        .unwrap_or_else(|| WPCTL_DEFAULT_SINK.to_string());
    Some(OutputDeviceState {
        device_id: format!("{WPCTL_PREFIX}{target}"),
        is_muted,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_pactl() -> Option<OutputDeviceState> {
    let mute = run_stdout("pactl", &["get-sink-mute", PACTL_DEFAULT_SINK])?;
    let is_muted = parse_pactl_mute(&mute)?;
    let target = run_stdout("pactl", &["get-default-sink"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| PACTL_DEFAULT_SINK.to_string());
    Some(OutputDeviceState {
        device_id: format!("{PACTL_PREFIX}{target}"),
        is_muted,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn read_default_output() -> Option<OutputDeviceState> {
    read_wpctl().or_else(read_pactl)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn set_mute(device_id: &str, muted: bool) -> bool {
    let value = if muted { "1" } else { "0" };
    if let Some(target) = device_id.strip_prefix(WPCTL_PREFIX) {
        return run_status("wpctl", &["set-mute", target, value]);
    }
    if let Some(target) = device_id.strip_prefix(PACTL_PREFIX) {
        return run_status("pactl", &["set-sink-mute", target, value]);
    }
    false
}
