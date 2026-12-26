rn_gpui_module::include_specs!();

mod badge;
mod idle;
mod jumplist;
mod login;
mod output_mute;
mod protection;
mod restart;

use rn_gpui_module::{ModuleError, ModuleThread, Value};

pub struct System {
    output_mute: output_mute::OutputMuteHandle,
}

pub fn failure(message: impl ToString) -> ModuleError {
    ModuleError::with_code("ERR_SYSTEM", message.to_string())
}

pub fn unsupported(feature: &str) -> ModuleError {
    ModuleError::with_code(
        "ERR_UNSUPPORTED",
        format!("{feature} is not supported on this platform"),
    )
}

impl NativeSystemSpec for System {
    const THREAD: ModuleThread = ModuleThread::Main;

    fn new(_events: NativeSystemEvents) -> Self {
        Self {
            output_mute: output_mute::OutputMuteHandle::system(),
        }
    }

    async fn get_launch_at_login(&self) -> Result<bool, ModuleError> {
        login::is_enabled()
    }

    async fn set_launch_at_login(
        &self,
        enabled: bool,
        args: Vec<String>,
    ) -> Result<(), ModuleError> {
        login::set(enabled, &args)
    }

    async fn restart(&self, args: Option<Vec<String>>) -> Result<(), ModuleError> {
        restart::restart(args)
    }

    async fn set_content_protected(&self, enabled: bool) -> Result<(), ModuleError> {
        protection::set(enabled)
    }

    async fn is_content_protected(&self) -> Result<bool, ModuleError> {
        Ok(protection::is_enabled())
    }

    async fn set_badge(&self, label: Option<String>) -> Result<(), ModuleError> {
        badge::set(label)
    }

    async fn get_badge(&self) -> Result<Option<String>, ModuleError> {
        badge::get()
    }

    async fn request_attention(&self, critical: bool) -> Result<(), ModuleError> {
        badge::request_attention(critical)
    }

    async fn cancel_attention(&self) -> Result<(), ModuleError> {
        badge::cancel_attention()
    }

    async fn set_jump_list(&self, tasks: Vec<Value>) -> Result<(), ModuleError> {
        jumplist::set(&tasks)
    }

    async fn get_idle_time(&self) -> Result<f64, ModuleError> {
        idle::seconds()
    }

    async fn mute_output(&self) -> Result<(), ModuleError> {
        self.output_mute.mute_system().await;
        Ok(())
    }

    async fn restore_output(&self) -> Result<(), ModuleError> {
        self.output_mute.restore().await;
        Ok(())
    }
}

pub fn rn_gpui_register() {
    rn_gpui_module::register(native_system_module::<System>());
}
