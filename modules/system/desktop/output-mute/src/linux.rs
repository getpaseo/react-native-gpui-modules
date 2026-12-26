//! Linux output mute via PipeWire (`wpctl`) with fallback to PulseAudio (`pactl`).

#[cfg(all(unix, not(target_os = "macos")))]
use std::process::Command;

#[cfg(any(all(unix, not(target_os = "macos")), test))]
use crate::OutputDeviceState;

#[cfg(any(all(unix, not(target_os = "macos")), test))]
const WPCTL_PREFIX: &str = "wpctl:";
#[cfg(any(all(unix, not(target_os = "macos")), test))]
const PACTL_PREFIX: &str = "pactl:";
#[cfg(any(all(unix, not(target_os = "macos")), test))]
const WPCTL_DEFAULT_SINK: &str = "@DEFAULT_AUDIO_SINK@";

#[cfg(any(all(unix, not(target_os = "macos")), test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WpctlNode {
    pub id: String,
    pub name: String,
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
trait CommandRunner {
    fn run_stdout(&self, program: &str, args: &[&str]) -> Option<String>;
    fn run_status(&self, program: &str, args: &[&str]) -> bool;
}

#[cfg(all(unix, not(target_os = "macos")))]
struct SystemCommandRunner;

#[cfg(all(unix, not(target_os = "macos")))]
impl CommandRunner for SystemCommandRunner {
    fn run_stdout(&self, program: &str, args: &[&str]) -> Option<String> {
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

    fn run_status(&self, program: &str, args: &[&str]) -> bool {
        Command::new(program)
            .env("LC_ALL", "C")
            .args(args)
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }
}

/// Parses `wpctl get-volume` stdout (e.g. `Volume: 0.45` or `Volume: 0.45 [MUTED]`).
#[cfg(any(all(unix, not(target_os = "macos")), test))]
pub(crate) fn parse_wpctl_volume(output: &str) -> Option<bool> {
    let trimmed = output.trim();
    if !trimmed.starts_with("Volume:") {
        return None;
    }
    Some(trimmed.contains("[MUTED]"))
}

/// Parses the leading PipeWire node ID and `node.name` from `wpctl inspect` stdout.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
pub(crate) fn parse_wpctl_inspect(output: &str) -> Option<WpctlNode> {
    let first_line = output.lines().next()?.trim();
    let rest = first_line.strip_prefix("id ")?;
    let id = rest.split(|ch: char| !ch.is_ascii_digit()).next()?;
    if id.is_empty() {
        return None;
    }
    let name = output.lines().find_map(|line| {
        let trimmed = line.trim().trim_start_matches('*').trim();
        let after_key = trimmed.strip_prefix("node.name")?;
        let value = after_key.trim_start().strip_prefix('=')?.trim();
        let unquoted = value
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(value);
        (!unquoted.is_empty()).then(|| unquoted.to_string())
    })?;
    Some(WpctlNode {
        id: id.to_string(),
        name,
    })
}

/// Parses `LC_ALL=C pactl get-sink-mute` stdout (`Mute: yes` / `Mute: no`).
#[cfg(any(all(unix, not(target_os = "macos")), test))]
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

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn read_wpctl(runner: &impl CommandRunner) -> Option<OutputDeviceState> {
    let info = runner.run_stdout("wpctl", &["inspect", WPCTL_DEFAULT_SINK])?;
    let node = parse_wpctl_inspect(&info)?;
    let volume = runner.run_stdout("wpctl", &["get-volume", &node.id])?;
    let is_muted = parse_wpctl_volume(&volume)?;
    Some(OutputDeviceState {
        device_id: format!("{WPCTL_PREFIX}{}:{}", node.id, node.name),
        is_muted,
    })
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn read_pactl(runner: &impl CommandRunner) -> Option<OutputDeviceState> {
    let sink = runner
        .run_stdout("pactl", &["get-default-sink"])?
        .trim()
        .to_string();
    if sink.is_empty() {
        return None;
    }
    let mute = runner.run_stdout("pactl", &["get-sink-mute", &sink])?;
    let is_muted = parse_pactl_mute(&mute)?;
    Some(OutputDeviceState {
        device_id: format!("{PACTL_PREFIX}{sink}"),
        is_muted,
    })
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn read_default_output_with(runner: &impl CommandRunner) -> Option<OutputDeviceState> {
    read_wpctl(runner).or_else(|| read_pactl(runner))
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn set_mute_with(runner: &impl CommandRunner, device_id: &str, muted: bool) -> bool {
    if let Some(target) = device_id.strip_prefix(WPCTL_PREFIX) {
        let Some((id, expected_name)) = target.split_once(':') else {
            return false;
        };
        if id.is_empty() || expected_name.is_empty() {
            return false;
        }
        if muted {
            return runner.run_status("wpctl", &["set-mute", id, "1"]);
        }
        let Some(info) = runner.run_stdout("wpctl", &["inspect", id]) else {
            return false;
        };
        let Some(node) = parse_wpctl_inspect(&info) else {
            return false;
        };
        if node.id != id || node.name != expected_name {
            return false;
        }
        return runner.run_status("wpctl", &["set-mute", id, "0"]);
    }
    if let Some(target) = device_id.strip_prefix(PACTL_PREFIX) {
        if target.is_empty() {
            return false;
        }
        let value = if muted { "1" } else { "0" };
        return runner.run_status("pactl", &["set-sink-mute", target, value]);
    }
    false
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn read_default_output() -> Option<OutputDeviceState> {
    read_default_output_with(&SystemCommandRunner)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn set_mute(device_id: &str, muted: bool) -> bool {
    set_mute_with(&SystemCommandRunner, device_id, muted)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use super::*;

    struct FakeRunner {
        stdout_responses: Mutex<VecDeque<Option<String>>>,
        status_responses: Mutex<VecDeque<bool>>,
        calls: Mutex<Vec<(String, Vec<String>)>>,
    }

    impl FakeRunner {
        fn new(stdout_responses: Vec<Option<&str>>, status_responses: Vec<bool>) -> Self {
            Self {
                stdout_responses: Mutex::new(
                    stdout_responses
                        .into_iter()
                        .map(|s| s.map(str::to_string))
                        .collect(),
                ),
                status_responses: Mutex::new(status_responses.into_iter().collect()),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl CommandRunner for FakeRunner {
        fn run_stdout(&self, program: &str, args: &[&str]) -> Option<String> {
            self.calls.lock().unwrap().push((
                program.to_string(),
                args.iter().map(|s| (*s).to_string()).collect(),
            ));
            self.stdout_responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(None)
        }

        fn run_status(&self, program: &str, args: &[&str]) -> bool {
            self.calls.lock().unwrap().push((
                program.to_string(),
                args.iter().map(|s| (*s).to_string()).collect(),
            ));
            self.status_responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(false)
        }
    }

    #[test]
    fn parses_wpctl_inspect_id_and_node_name_with_colons() {
        let info = "\
id 47, type PipeWire:Interface:Node
    alsa.card = \"0\"
  * node.name = \"alsa_output.pci-0000:00:1f.3.analog-stereo\"
    media.class = \"Audio/Sink\"
";
        assert_eq!(
            parse_wpctl_inspect(info),
            Some(WpctlNode {
                id: "47".to_string(),
                name: "alsa_output.pci-0000:00:1f.3.analog-stereo".to_string(),
            })
        );
        assert_eq!(
            parse_wpctl_inspect(
                "id 47, type PipeWire:Interface:Node\n    media.class = \"Audio/Sink\"\n"
            ),
            None
        );
        assert_eq!(
            parse_wpctl_inspect("id 47, type PipeWire:Interface:Node\n    node.name = \"\"\n"),
            None
        );
        assert_eq!(
            parse_wpctl_inspect("unexpected\n    node.name = \"sink-1\"\n"),
            None
        );
    }

    #[test]
    fn wpctl_read_resolves_concrete_id_and_node_name_before_get_volume() {
        let inspect = "\
id 47, type PipeWire:Interface:Node
    node.name = \"alsa_output.pci-0000:00:1f.3.analog-stereo\"
";
        let runner = FakeRunner::new(vec![Some(inspect), Some("Volume: 0.45\n")], vec![]);
        let state = read_default_output_with(&runner);
        assert_eq!(
            state,
            Some(OutputDeviceState {
                device_id: "wpctl:47:alsa_output.pci-0000:00:1f.3.analog-stereo".to_string(),
                is_muted: false,
            })
        );
        assert_eq!(
            runner.calls(),
            vec![
                (
                    "wpctl".to_string(),
                    vec!["inspect".to_string(), "@DEFAULT_AUDIO_SINK@".to_string()],
                ),
                (
                    "wpctl".to_string(),
                    vec!["get-volume".to_string(), "47".to_string()],
                ),
            ]
        );
    }

    #[test]
    fn wpctl_restore_verifies_node_name_and_preserves_colons() {
        let device_id = "wpctl:47:alsa_output.pci-0000:00:1f.3.analog-stereo";

        // Mute calls set-mute directly without extra inspect.
        let mute_runner = FakeRunner::new(vec![], vec![true]);
        assert!(set_mute_with(&mute_runner, device_id, true));
        assert_eq!(
            mute_runner.calls(),
            vec![(
                "wpctl".to_string(),
                vec!["set-mute".to_string(), "47".to_string(), "1".to_string()],
            )]
        );

        // Matching node.name on restore calls set-mute 0.
        let match_info = "\
id 47, type PipeWire:Interface:Node
    node.name = \"alsa_output.pci-0000:00:1f.3.analog-stereo\"
";
        let ok_runner = FakeRunner::new(vec![Some(match_info)], vec![true]);
        assert!(set_mute_with(&ok_runner, device_id, false));
        assert_eq!(
            ok_runner.calls(),
            vec![
                (
                    "wpctl".to_string(),
                    vec!["inspect".to_string(), "47".to_string()],
                ),
                (
                    "wpctl".to_string(),
                    vec!["set-mute".to_string(), "47".to_string(), "0".to_string()],
                ),
            ]
        );

        // Recycled ID (different node.name) skips unmute and returns false.
        let mismatch_info = "\
id 47, type PipeWire:Interface:Node
    node.name = \"bluez_output.AA:BB:CC:DD:EE:FF.a2dp-sink\"
";
        let mismatch_runner = FakeRunner::new(vec![Some(mismatch_info)], vec![true]);
        assert!(!set_mute_with(&mismatch_runner, device_id, false));
        assert_eq!(
            mismatch_runner.calls(),
            vec![(
                "wpctl".to_string(),
                vec!["inspect".to_string(), "47".to_string()],
            )]
        );

        // Disappeared node or missing node.name skips unmute and returns false.
        let gone_runner = FakeRunner::new(vec![None], vec![true]);
        assert!(!set_mute_with(&gone_runner, device_id, false));
        let no_name_runner = FakeRunner::new(
            vec![Some("id 47, type PipeWire:Interface:Node\n")],
            vec![true],
        );
        assert!(!set_mute_with(&no_name_runner, device_id, false));
    }

    #[test]
    fn wpctl_read_returns_none_or_falls_back_when_inspect_incomplete() {
        // wpctl inspect missing node.name must NOT call get-volume or store alias;
        // falls through to pactl.
        let runner = FakeRunner::new(
            vec![
                Some("id 47, type PipeWire:Interface:Node\n"),
                Some("alsa_output.pci-0000:00:1f.3.analog-stereo\n"),
                Some("Mute: no\n"),
            ],
            vec![],
        );
        let state = read_default_output_with(&runner);
        assert_eq!(
            state,
            Some(OutputDeviceState {
                device_id: "pactl:alsa_output.pci-0000:00:1f.3.analog-stereo".to_string(),
                is_muted: false,
            })
        );
        assert_eq!(
            runner.calls(),
            vec![
                (
                    "wpctl".to_string(),
                    vec!["inspect".to_string(), "@DEFAULT_AUDIO_SINK@".to_string()],
                ),
                ("pactl".to_string(), vec!["get-default-sink".to_string()]),
                (
                    "pactl".to_string(),
                    vec![
                        "get-sink-mute".to_string(),
                        "alsa_output.pci-0000:00:1f.3.analog-stereo".to_string(),
                    ],
                ),
            ]
        );

        // Empty pactl default sink returns None and never queries @DEFAULT_SINK@.
        let empty_runner = FakeRunner::new(vec![None, Some("   \n")], vec![]);
        assert_eq!(read_default_output_with(&empty_runner), None);
        assert_eq!(
            empty_runner.calls(),
            vec![
                (
                    "wpctl".to_string(),
                    vec!["inspect".to_string(), "@DEFAULT_AUDIO_SINK@".to_string()],
                ),
                ("pactl".to_string(), vec!["get-default-sink".to_string()]),
            ]
        );
    }

    #[test]
    fn pactl_set_mute_targets_concrete_sink() {
        let runner = FakeRunner::new(vec![], vec![true]);
        assert!(set_mute_with(&runner, "pactl:my_sink:1", false));
        assert_eq!(
            runner.calls(),
            vec![(
                "pactl".to_string(),
                vec![
                    "set-sink-mute".to_string(),
                    "my_sink:1".to_string(),
                    "0".to_string(),
                ],
            )]
        );
    }
}
