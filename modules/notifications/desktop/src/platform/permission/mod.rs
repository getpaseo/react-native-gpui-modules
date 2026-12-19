//! Whether the user allows notifications. The system notification API posts
//! them but cannot say whether they are shown, so this asks the platform: macOS
//! has a per-app setting, and the other platforms have none to report, so they
//! are granted.

use super::Done;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{is_bundled, open_settings, request, status};

#[cfg(not(target_os = "macos"))]
pub fn status(done: Done<&'static str>) {
    done("granted");
}

#[cfg(not(target_os = "macos"))]
pub fn request(done: Done<&'static str>) {
    done("granted");
}

#[cfg(not(target_os = "macos"))]
pub fn open_settings() {}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn answer(ask: impl FnOnce(Done<&'static str>)) -> &'static str {
        let (sender, receiver) = mpsc::channel();
        ask(Box::new(move |status| sender.send(status).unwrap()));
        receiver.recv().unwrap()
    }

    #[test]
    fn a_process_with_no_setting_to_consult_is_granted() {
        assert_eq!(answer(status), "granted");
    }

    #[test]
    fn asking_for_permission_reports_the_answer() {
        assert_eq!(answer(request), "granted");
    }
}
