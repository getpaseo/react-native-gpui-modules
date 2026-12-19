rn_gpui_module::include_specs!();

mod device;
mod error;
mod permission;
mod pipeline;
mod session;
mod wire;

use futures::lock::Mutex;
use rn_gpui_module::ModuleError;

use device::DefaultInput;
use error::{CaptureError, CaptureErrorKind};
use permission::Permission;
use session::{Event, Session};

pub struct AudioCapture {
    events: NativeAudioCaptureEvents,
    session: Mutex<Option<Session>>,
}

impl AudioCapture {
    /// Delivers the capture thread's events to JavaScript.
    fn emitter(&self) -> impl FnMut(Event) + Send + 'static {
        let events = self.events.clone();
        move |event| match event {
            Event::Frame(frame) => {
                events.on_microphone_data(MicrophoneDataEvent {
                    data: wire::encode_pcm16(&frame.pcm),
                });
                events.on_input_volume_level_data(InputVolumeLevelEvent {
                    data: f64::from(frame.level),
                });
            }
            Event::Failed(error) => {
                events.on_capture_error(CaptureErrorEvent {
                    code: error.code().to_string(),
                    message: error.message,
                });
            }
        }
    }
}

fn require_granted() -> Result<(), CaptureError> {
    match permission::current() {
        Permission::Granted => Ok(()),
        Permission::Denied => Err(CaptureError::new(
            CaptureErrorKind::PermissionDenied,
            "microphone access is denied; allow it in the system settings",
        )),
        Permission::Undetermined => Err(CaptureError::new(
            CaptureErrorKind::PermissionDenied,
            "microphone access has not been requested",
        )),
    }
}

impl NativeAudioCaptureSpec for AudioCapture {
    fn new(events: NativeAudioCaptureEvents) -> Self {
        Self {
            events,
            session: Mutex::new(None),
        }
    }

    async fn get_permission(&self) -> Result<String, ModuleError> {
        Ok(permission::current().as_str().to_string())
    }

    async fn request_permission(&self) -> Result<String, ModuleError> {
        Ok(permission::request().await.as_str().to_string())
    }

    async fn start(&self) -> Result<(), ModuleError> {
        let mut session = self.session.lock().await;
        if session
            .as_ref()
            .is_some_and(|running| !running.is_finished())
        {
            return Ok(());
        }
        // A session that ended on its own still owns its thread.
        drop(session.take());
        require_granted()?;
        *session = Some(Session::start(DefaultInput, self.emitter()).await?);
        Ok(())
    }

    async fn stop(&self) -> Result<(), ModuleError> {
        if let Some(session) = self.session.lock().await.take() {
            session.stop();
        }
        Ok(())
    }
}

pub fn rn_gpui_register() {
    rn_gpui_module::register(native_audio_capture_module::<AudioCapture>());
}
