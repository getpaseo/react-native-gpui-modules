//! Whether the app may use the microphone.
//!
//! macOS asks the user once per app and remembers the answer. Linux and Windows
//! have no per-app prompt that the app can query, so they report `Granted` and
//! leave a refusal to the device when it is opened.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Permission {
    Granted,
    Denied,
    Undetermined,
}

impl Permission {
    pub fn as_str(self) -> &'static str {
        match self {
            Permission::Granted => "granted",
            Permission::Denied => "denied",
            Permission::Undetermined => "undetermined",
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use block2::RcBlock;
    use futures::channel::oneshot;
    use objc2::runtime::Bool;
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    use std::sync::Mutex;

    use super::Permission;

    pub fn current() -> Permission {
        // SAFETY: the audio media type is a constant the framework exports.
        let status = unsafe {
            let media_type = AVMediaTypeAudio.expect("AVMediaTypeAudio");
            AVCaptureDevice::authorizationStatusForMediaType(media_type)
        };
        match status {
            AVAuthorizationStatus::Authorized => Permission::Granted,
            AVAuthorizationStatus::NotDetermined => Permission::Undetermined,
            _ => Permission::Denied,
        }
    }

    pub async fn request() -> Permission {
        let current = current();
        if current != Permission::Undetermined {
            return current;
        }
        let (answer, answered) = oneshot::channel();
        let answer = Mutex::new(Some(answer));
        let block = RcBlock::new(move |granted: Bool| {
            if let Some(answer) = answer.lock().expect("answer").take() {
                let _ = answer.send(granted.as_bool());
            }
        });
        // SAFETY: the block is retained for the call and the handler may run on
        // any queue.
        unsafe {
            let media_type = AVMediaTypeAudio.expect("AVMediaTypeAudio");
            AVCaptureDevice::requestAccessForMediaType_completionHandler(media_type, &block);
        }
        match answered.await {
            Ok(true) => Permission::Granted,
            _ => Permission::Denied,
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::Permission;

    pub fn current() -> Permission {
        Permission::Granted
    }

    pub async fn request() -> Permission {
        Permission::Granted
    }
}

pub use platform::{current, request};
