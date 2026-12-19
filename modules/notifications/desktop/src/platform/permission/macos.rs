use std::ptr::NonNull;
use std::sync::Mutex;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNNotificationSettings, UNUserNotificationCenter,
};

use super::Done;

/// `UNUserNotificationCenter` aborts the process when the binary is not an
/// application bundle, so nothing here may touch it otherwise.
pub fn is_bundled() -> bool {
    let bundle = NSBundle::mainBundle();
    bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
}

fn center() -> objc2::rc::Retained<UNUserNotificationCenter> {
    UNUserNotificationCenter::currentNotificationCenter()
}

fn status_name(status: UNAuthorizationStatus) -> &'static str {
    match status {
        UNAuthorizationStatus::NotDetermined => "notDetermined",
        UNAuthorizationStatus::Denied => "denied",
        _ => "granted",
    }
}

/// An unbundled binary posts through AppleScript, which is not asked.
pub fn status(done: Done<&'static str>) {
    if !is_bundled() {
        return done("granted");
    }
    let done = Mutex::new(Some(done));
    let block = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        if let Some(done) = done.lock().expect("completion").take() {
            done(status_name(status));
        }
    });
    center().getNotificationSettingsWithCompletionHandler(&block);
}

pub fn request(done: Done<&'static str>) {
    if !is_bundled() {
        return done("granted");
    }
    let done = Mutex::new(Some(done));
    let block = RcBlock::new(move |_granted: Bool, _error: *mut NSError| {
        if let Some(done) = done.lock().expect("completion").take() {
            status(done);
        }
    });
    center().requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &block,
    );
}

pub fn open_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.Notifications-Settings.extension")
        .spawn();
}
