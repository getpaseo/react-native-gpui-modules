use crate::NotificationSpec;

#[cfg(target_os = "macos")]
mod script;
mod system;

pub mod permission;

pub use system::install;

pub type Done<T> = Box<dyn FnOnce(T) + Send>;

/// How a notification reaches the user. Every call returns at once; the result
/// arrives through the completion, which may run on any thread.
pub trait Platform: Send + Sync {
    fn show(&self, notification: NotificationSpec, done: Done<Result<(), String>>);
    fn remove_delivered(&self, id: Option<String>);
    fn delivered(&self, done: Done<Vec<NotificationSpec>>);
}

/// Delivery through the application's system notification API. A macOS binary
/// that is not an application bundle, such as a debug build, is refused by that
/// API, and posts through AppleScript instead.
pub fn create() -> Box<dyn Platform> {
    #[cfg(target_os = "macos")]
    if !permission::is_bundled() {
        return Box::new(script::Script);
    }
    Box::new(system::System)
}
