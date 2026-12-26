//! System audio output mute and restore, independent of GPUI and React Native.

mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// Snapshot of the default output device's mute state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputDeviceState {
    /// Platform-specific stable identifier for the device so restore targets
    /// the exact same device even if the system default changes later.
    pub device_id: String,
    /// Whether the device was already muted when inspected.
    pub is_muted: bool,
}

/// Platform audio backend for inspecting and muting the default output device.
///
/// Missing devices, unsupported mute switches, and OS errors are reported as
/// `None` / `false` so callers treat them as graceful no-ops.
pub trait AudioOutputBackend: Send + Sync {
    fn read_default_output(&self) -> Option<OutputDeviceState>;
    fn set_mute(&self, device_id: &str, muted: bool) -> bool;
}

/// Default OS audio output backend (macOS CoreAudio, Windows WASAPI, Linux
/// `wpctl` with fallback to `pactl`).
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemAudioOutput;

impl AudioOutputBackend for SystemAudioOutput {
    fn read_default_output(&self) -> Option<OutputDeviceState> {
        #[cfg(target_os = "macos")]
        {
            macos::read_default_output()
        }
        #[cfg(windows)]
        {
            windows::read_default_output()
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            linux::read_default_output()
        }
        #[cfg(not(any(target_os = "macos", windows, all(unix, not(target_os = "macos")))))]
        {
            None
        }
    }

    fn set_mute(&self, device_id: &str, muted: bool) -> bool {
        #[cfg(target_os = "macos")]
        {
            macos::set_mute(device_id, muted)
        }
        #[cfg(windows)]
        {
            windows::set_mute(device_id, muted)
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            linux::set_mute(device_id, muted)
        }
        #[cfg(not(any(target_os = "macos", windows, all(unix, not(target_os = "macos")))))]
        {
            let _ = (device_id, muted);
            false
        }
    }
}

/// Ref-counted, device-tracking controller for temporarily muting system output.
///
/// Guarantees:
/// - Mutes only on the `0 -> 1` claim transition; overlapping claims never
///   re-mute if the user manually unmuted mid-session.
/// - Never unmutes a device that was already muted before the first claim.
/// - Remembers the exact device ID muted so `restore` targets that same device
///   even if the system default output changes mid-session.
/// - Restores automatically on `Drop` if this controller still owns the mute.
pub struct OutputMuteController<B: AudioOutputBackend = SystemAudioOutput> {
    backend: B,
    active_claims: usize,
    muted_device_id: Option<String>,
}

impl OutputMuteController<SystemAudioOutput> {
    pub fn system() -> Self {
        Self::new(SystemAudioOutput)
    }
}

impl<B: AudioOutputBackend> OutputMuteController<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            active_claims: 0,
            muted_device_id: None,
        }
    }

    pub fn mute(&mut self) {
        let was_active = self.active_claims > 0;
        self.active_claims = self.active_claims.saturating_add(1);
        if was_active {
            return;
        }

        let Some(device) = self.backend.read_default_output() else {
            return;
        };
        if device.is_muted {
            return;
        }
        if self.backend.set_mute(&device.device_id, true) {
            self.muted_device_id = Some(device.device_id);
        }
    }

    pub fn restore(&mut self) {
        if self.active_claims == 0 {
            return;
        }
        self.active_claims -= 1;
        if self.active_claims > 0 {
            return;
        }
        if let Some(device_id) = self.muted_device_id.take() {
            let _ = self.backend.set_mute(&device_id, false);
        }
    }

    pub fn restore_all(&mut self) {
        self.active_claims = 0;
        if let Some(device_id) = self.muted_device_id.take() {
            let _ = self.backend.set_mute(&device_id, false);
        }
    }

    pub fn is_active(&self) -> bool {
        self.active_claims > 0
    }

    pub fn owns_mute(&self) -> bool {
        self.muted_device_id.is_some()
    }

    pub fn muted_device_id(&self) -> Option<&str> {
        self.muted_device_id.as_deref()
    }
}

impl<B: AudioOutputBackend> Drop for OutputMuteController<B> {
    fn drop(&mut self) {
        self.restore_all();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use super::{linux, AudioOutputBackend, OutputDeviceState, OutputMuteController};

    #[derive(Default)]
    struct FakeState {
        default_device: Option<String>,
        devices: HashMap<String, bool>,
        fail_set_mute: bool,
        read_calls: usize,
        set_calls: Vec<(String, bool)>,
    }

    #[derive(Clone, Default)]
    struct FakeAudioOutput {
        state: Arc<Mutex<FakeState>>,
    }

    impl FakeAudioOutput {
        fn with_default(device_id: &str, is_muted: bool) -> Self {
            let fake = Self::default();
            {
                let mut state = fake.state.lock().unwrap();
                state.default_device = Some(device_id.to_string());
                state.devices.insert(device_id.to_string(), is_muted);
            }
            fake
        }

        fn without_device() -> Self {
            Self::default()
        }

        fn set_device(&self, device_id: &str, is_muted: bool) {
            let mut state = self.state.lock().unwrap();
            state.devices.insert(device_id.to_string(), is_muted);
        }

        fn switch_default(&self, device_id: &str, is_muted: bool) {
            let mut state = self.state.lock().unwrap();
            state.devices.insert(device_id.to_string(), is_muted);
            state.default_device = Some(device_id.to_string());
        }

        fn set_fail_set_mute(&self, fail: bool) {
            self.state.lock().unwrap().fail_set_mute = fail;
        }

        fn is_muted(&self, device_id: &str) -> bool {
            *self
                .state
                .lock()
                .unwrap()
                .devices
                .get(device_id)
                .expect("device exists")
        }

        fn read_calls(&self) -> usize {
            self.state.lock().unwrap().read_calls
        }

        fn set_calls(&self) -> Vec<(String, bool)> {
            self.state.lock().unwrap().set_calls.clone()
        }
    }

    impl AudioOutputBackend for FakeAudioOutput {
        fn read_default_output(&self) -> Option<OutputDeviceState> {
            let mut state = self.state.lock().unwrap();
            state.read_calls += 1;
            let device_id = state.default_device.clone()?;
            let is_muted = *state.devices.get(&device_id)?;
            Some(OutputDeviceState {
                device_id,
                is_muted,
            })
        }

        fn set_mute(&self, device_id: &str, muted: bool) -> bool {
            let mut state = self.state.lock().unwrap();
            state.set_calls.push((device_id.to_string(), muted));
            if state.fail_set_mute {
                return false;
            }
            if let Some(entry) = state.devices.get_mut(device_id) {
                *entry = muted;
                true
            } else {
                false
            }
        }
    }

    #[test]
    fn mutes_unmuted_default_device_and_restores_it() {
        let fake = FakeAudioOutput::with_default("dev-1", false);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        assert!(controller.is_active());
        assert!(controller.owns_mute());
        assert_eq!(controller.muted_device_id(), Some("dev-1"));
        assert!(fake.is_muted("dev-1"));

        controller.restore();
        assert!(!controller.is_active());
        assert!(!controller.owns_mute());
        assert_eq!(controller.muted_device_id(), None);
        assert!(!fake.is_muted("dev-1"));
        assert_eq!(
            fake.set_calls(),
            vec![("dev-1".to_string(), true), ("dev-1".to_string(), false)]
        );
    }

    #[test]
    fn never_unmutes_when_system_was_already_muted() {
        let fake = FakeAudioOutput::with_default("dev-1", true);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        assert!(controller.is_active());
        assert!(!controller.owns_mute());
        assert!(fake.is_muted("dev-1"));
        assert!(fake.set_calls().is_empty());

        controller.restore();
        assert!(!controller.is_active());
        assert!(fake.is_muted("dev-1"));
        assert!(fake.set_calls().is_empty());
    }

    #[test]
    fn double_restore_and_restore_without_mute_are_no_ops() {
        let fake = FakeAudioOutput::with_default("dev-1", false);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.restore();
        assert!(fake.set_calls().is_empty());

        controller.mute();
        controller.restore();
        controller.restore();
        assert_eq!(
            fake.set_calls(),
            vec![("dev-1".to_string(), true), ("dev-1".to_string(), false)]
        );
    }

    #[test]
    fn ref_counts_overlapping_claims_and_mutes_only_on_zero_to_one() {
        let fake = FakeAudioOutput::with_default("dev-1", false);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        controller.mute();
        assert_eq!(fake.read_calls(), 1);
        assert_eq!(fake.set_calls(), vec![("dev-1".to_string(), true)]);

        controller.restore();
        assert!(controller.is_active());
        assert!(fake.is_muted("dev-1"));
        assert_eq!(fake.set_calls(), vec![("dev-1".to_string(), true)]);

        controller.restore();
        assert!(!controller.is_active());
        assert!(!fake.is_muted("dev-1"));
        assert_eq!(
            fake.set_calls(),
            vec![("dev-1".to_string(), true), ("dev-1".to_string(), false)]
        );
    }

    #[test]
    fn never_remutes_if_user_manually_unmutes_mid_session() {
        let fake = FakeAudioOutput::with_default("dev-1", false);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        assert!(fake.is_muted("dev-1"));

        // User unmutes via OS controls while dictation is active.
        fake.set_device("dev-1", false);

        // A second overlapping claim must not re-mute.
        controller.mute();
        assert!(!fake.is_muted("dev-1"));
        assert_eq!(fake.set_calls(), vec![("dev-1".to_string(), true)]);

        controller.restore();
        assert!(!fake.is_muted("dev-1"));

        controller.restore();
        assert!(!fake.is_muted("dev-1"));
        assert_eq!(
            fake.set_calls(),
            vec![("dev-1".to_string(), true), ("dev-1".to_string(), false)]
        );
    }

    #[test]
    fn restores_exact_muted_device_after_default_output_switches() {
        let fake = FakeAudioOutput::with_default("speakers", false);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        assert!(fake.is_muted("speakers"));

        // User plugs in headphones and system default changes.
        fake.switch_default("headphones", false);

        controller.restore();
        assert!(!fake.is_muted("speakers"));
        assert!(!fake.is_muted("headphones"));
        assert_eq!(
            fake.set_calls(),
            vec![
                ("speakers".to_string(), true),
                ("speakers".to_string(), false),
            ]
        );
    }

    #[test]
    fn graceful_no_op_when_no_device_or_no_mute_switch() {
        let fake = FakeAudioOutput::without_device();
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        assert!(controller.is_active());
        assert!(!controller.owns_mute());
        assert!(fake.set_calls().is_empty());

        controller.restore();
        assert!(!controller.is_active());
        assert!(fake.set_calls().is_empty());
    }

    #[test]
    fn failed_mute_does_not_claim_ownership() {
        let fake = FakeAudioOutput::with_default("dev-1", false);
        fake.set_fail_set_mute(true);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        assert!(!controller.owns_mute());

        fake.set_fail_set_mute(false);
        controller.restore();
        assert_eq!(fake.set_calls(), vec![("dev-1".to_string(), true)]);
    }

    #[test]
    fn drop_restores_muted_device_even_with_multiple_claims() {
        let fake = FakeAudioOutput::with_default("dev-1", false);
        {
            let mut controller = OutputMuteController::new(fake.clone());
            controller.mute();
            controller.mute();
            assert!(fake.is_muted("dev-1"));
        }
        assert!(!fake.is_muted("dev-1"));
        assert_eq!(
            fake.set_calls(),
            vec![("dev-1".to_string(), true), ("dev-1".to_string(), false)]
        );
    }

    #[test]
    fn drop_is_no_op_when_already_muted_or_already_restored() {
        let already_muted = FakeAudioOutput::with_default("dev-1", true);
        {
            let mut controller = OutputMuteController::new(already_muted.clone());
            controller.mute();
        }
        assert!(already_muted.is_muted("dev-1"));
        assert!(already_muted.set_calls().is_empty());

        let restored = FakeAudioOutput::with_default("dev-2", false);
        {
            let mut controller = OutputMuteController::new(restored.clone());
            controller.mute();
            controller.restore();
        }
        assert_eq!(
            restored.set_calls(),
            vec![("dev-2".to_string(), true), ("dev-2".to_string(), false)]
        );
    }

    #[test]
    fn restore_all_clears_claims_and_allows_fresh_cycle() {
        let fake = FakeAudioOutput::with_default("dev-1", false);
        let mut controller = OutputMuteController::new(fake.clone());

        controller.mute();
        controller.mute();
        controller.restore_all();
        assert!(!controller.is_active());
        assert!(!fake.is_muted("dev-1"));

        // Extra restore after restore_all is a no-op.
        controller.restore();

        // A new mute starts a clean 0 -> 1 transition.
        controller.mute();
        assert!(fake.is_muted("dev-1"));
        controller.restore();
        assert!(!fake.is_muted("dev-1"));
        assert_eq!(
            fake.set_calls(),
            vec![
                ("dev-1".to_string(), true),
                ("dev-1".to_string(), false),
                ("dev-1".to_string(), true),
                ("dev-1".to_string(), false),
            ]
        );
    }

    #[test]
    fn parses_wpctl_volume_and_inspect_output() {
        assert_eq!(linux::parse_wpctl_volume("Volume: 0.45\n"), Some(false));
        assert_eq!(
            linux::parse_wpctl_volume("Volume: 0.45 [MUTED]\n"),
            Some(true)
        );
        assert_eq!(linux::parse_wpctl_volume(""), None);
        assert_eq!(linux::parse_wpctl_volume("error: not found"), None);

        assert_eq!(
            linux::parse_wpctl_inspect_id(
                "id 47, type PipeWire:Interface:Node\n  media.class = \"Audio/Sink\"\n"
            ),
            Some("47".to_string())
        );
        assert_eq!(linux::parse_wpctl_inspect_id("unexpected"), None);
    }

    #[test]
    fn parses_pactl_mute_output() {
        assert_eq!(linux::parse_pactl_mute("Mute: yes\n"), Some(true));
        assert_eq!(linux::parse_pactl_mute("Mute: no\n"), Some(false));
        assert_eq!(linux::parse_pactl_mute("Mute: YES\n"), Some(true));
        assert_eq!(linux::parse_pactl_mute("Failure: No such entity"), None);
    }
}
