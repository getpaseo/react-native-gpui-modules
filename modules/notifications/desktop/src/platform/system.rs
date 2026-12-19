use std::cell::RefCell;

use gpui::{App, AsyncApp, SystemNotification, SystemNotificationAction};

use super::{Done, Platform};
use crate::{hub, NotificationSpec};

thread_local! {
    /// The application, on the main thread, which is the only place GPUI can be
    /// used from.
    static APP: RefCell<Option<AsyncApp>> = const { RefCell::new(None) };
}

/// Starts receiving taps on notifications, which has to happen at launch: the
/// system may hold the tap that started the app until a handler exists.
pub fn install(cx: &mut App) {
    APP.with(|app| *app.borrow_mut() = Some(cx.to_async()));
    cx.on_system_notification_response(|response, cx| {
        bring_to_front(cx);
        hub::respond(&response.tag, response.action_id.as_deref());
    });
}

fn bring_to_front(cx: &mut App) {
    cx.activate(true);
    for window in cx.windows() {
        window
            .update(cx, |_, window, _| window.activate_window())
            .ok();
    }
}

/// Runs `job` with the application on the main thread. Without an application
/// the job is dropped, which a caller waiting on it sees as the service stopping.
fn on_app(job: impl FnOnce(&mut App) + Send + 'static) {
    rn_gpui_module::spawn_main(Box::new(move || {
        Box::pin(async move {
            APP.with(|app| {
                if let Some(app) = app.borrow().as_ref() {
                    app.update(job);
                }
            });
        })
    }));
}

/// The system API has a title, a body and buttons. A subtitle becomes the first
/// line of the body; sound and text input have no equivalent and are not sent.
fn to_system(notification: &NotificationSpec) -> SystemNotification {
    let body: Vec<&str> = [
        notification.subtitle.as_deref(),
        notification.body.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|line| !line.is_empty())
    .collect();
    SystemNotification {
        tag: notification.id.clone().into(),
        title: notification.title.clone().unwrap_or_default().into(),
        body: body.join("\n").into(),
        actions: notification
            .actions
            .iter()
            .flatten()
            .map(|action| SystemNotificationAction {
                id: action.id.clone().into(),
                label: action.title.clone().into(),
            })
            .collect(),
    }
}

pub struct System;

impl Platform for System {
    fn show(&self, notification: NotificationSpec, done: Done<Result<(), String>>) {
        let system = to_system(&notification);
        hub::record(notification);
        on_app(move |cx| {
            cx.show_system_notification(system);
            done(Ok(()));
        });
    }

    fn remove_delivered(&self, id: Option<String>) {
        let tags = hub::retract(id.as_deref());
        on_app(move |cx| {
            for tag in tags {
                cx.dismiss_system_notification(&tag);
            }
        });
    }

    fn delivered(&self, done: Done<Vec<NotificationSpec>>) {
        done(hub::displayed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NotificationActionSpec;

    fn spec() -> NotificationSpec {
        NotificationSpec {
            id: "agent-7".to_string(),
            title: Some("Agent finished".to_string()),
            subtitle: None,
            body: Some("Tests pass".to_string()),
            silent: None,
            data: Some("{\"agentId\":\"7\"}".to_string()),
            actions: None,
        }
    }

    #[test]
    fn the_id_is_the_tag_the_system_reports_back() {
        let system = to_system(&spec());

        assert_eq!(system.tag, "agent-7");
        assert_eq!(system.title, "Agent finished");
        assert_eq!(system.body, "Tests pass");
        assert!(system.actions.is_empty());
    }

    #[test]
    fn a_subtitle_is_the_first_line_of_the_body() {
        let system = to_system(&NotificationSpec {
            subtitle: Some("Repo".to_string()),
            ..spec()
        });
        assert_eq!(system.body, "Repo\nTests pass");

        let system = to_system(&NotificationSpec {
            subtitle: Some("Repo".to_string()),
            body: None,
            ..spec()
        });
        assert_eq!(system.body, "Repo");
    }

    #[test]
    fn actions_become_buttons_and_input_actions_lose_their_field() {
        let system = to_system(&NotificationSpec {
            actions: Some(vec![
                NotificationActionSpec {
                    id: "approve".to_string(),
                    title: "Approve".to_string(),
                    input_placeholder: None,
                    input_button_title: None,
                },
                NotificationActionSpec {
                    id: "reply".to_string(),
                    title: "Reply".to_string(),
                    input_placeholder: Some("Type".to_string()),
                    input_button_title: Some("Send".to_string()),
                },
            ]),
            ..spec()
        });

        let buttons: Vec<(&str, &str)> = system
            .actions
            .iter()
            .map(|action| (action.id.as_ref(), action.label.as_ref()))
            .collect();
        assert_eq!(buttons, [("approve", "Approve"), ("reply", "Reply")]);
    }
}
