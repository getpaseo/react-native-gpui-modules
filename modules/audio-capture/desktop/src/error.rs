use rn_gpui_module::ModuleError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureErrorKind {
    PermissionDenied,
    NoInputDevice,
    Failed,
}

/// Why capture could not start or had to stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureError {
    pub kind: CaptureErrorKind,
    pub message: String,
}

impl CaptureError {
    pub fn new(kind: CaptureErrorKind, message: impl ToString) -> Self {
        Self {
            kind,
            message: message.to_string(),
        }
    }

    pub fn failed(message: impl ToString) -> Self {
        Self::new(CaptureErrorKind::Failed, message)
    }

    pub fn code(&self) -> &'static str {
        match self.kind {
            CaptureErrorKind::PermissionDenied => "E_AUDIO_CAPTURE_PERMISSION_DENIED",
            CaptureErrorKind::NoInputDevice => "E_AUDIO_CAPTURE_NO_INPUT_DEVICE",
            CaptureErrorKind::Failed => "E_AUDIO_CAPTURE_FAILED",
        }
    }
}

impl From<CaptureError> for ModuleError {
    fn from(error: CaptureError) -> Self {
        ModuleError::with_code(error.code(), error.message)
    }
}
