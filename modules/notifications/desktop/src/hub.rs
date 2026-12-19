use std::sync::{LazyLock, Mutex};

use crate::ledger::Ledger;
use crate::{EventSpec, NativeNotificationsEvents, NotificationSpec};

type Sink = Box<dyn Fn(EventSpec) + Send>;

/// Where notification events go, and what the app has posted. Events reach the
/// JavaScript module once it exists; a tap that arrives before then is kept, so
/// the app can ask what launched it.
#[derive(Default)]
struct Hub {
    sink: Option<Sink>,
    initial: Option<EventSpec>,
    ledger: Ledger,
}

impl Hub {
    fn emit(&mut self, event: EventSpec) {
        match &self.sink {
            Some(sink) => sink(event),
            None => {
                if self.initial.is_none() && matches!(event.r#type.as_str(), "press" | "action") {
                    self.initial = Some(event);
                }
            }
        }
    }

    /// Answers the system's report of a tap on `tag`, or on one of its actions,
    /// with the notification that was posted under it. After a restart the
    /// ledger is empty, and the answer carries the tag alone.
    fn respond(&mut self, tag: &str, action_id: Option<&str>) {
        let notification = self.ledger.take(tag).unwrap_or_else(|| NotificationSpec {
            id: tag.to_string(),
            title: None,
            subtitle: None,
            body: None,
            silent: None,
            data: None,
            actions: None,
        });
        let kind = if action_id.is_some() {
            "action"
        } else {
            "press"
        };
        self.emit(EventSpec {
            r#type: kind.to_string(),
            notification,
            action_id: action_id.map(String::from),
            input: None,
        });
    }

    /// The tags to take back from the system when one notification, or all of
    /// the ones this run posted, is removed. A named one is always included:
    /// it may have been posted by an earlier run.
    fn retract(&mut self, id: Option<&str>) -> Vec<String> {
        match id {
            Some(id) => {
                self.ledger.take(id);
                vec![id.to_string()]
            }
            None => self.ledger.forget(None),
        }
    }
}

static HUB: LazyLock<Mutex<Hub>> = LazyLock::new(Mutex::default);

fn with<T>(use_hub: impl FnOnce(&mut Hub) -> T) -> T {
    use_hub(&mut HUB.lock().expect("notification hub"))
}

pub fn attach(events: NativeNotificationsEvents) {
    with(|hub| hub.sink = Some(Box::new(move |event| events.on_event(event))));
}

pub fn emit(event: EventSpec) {
    with(|hub| hub.emit(event));
}

pub fn respond(tag: &str, action_id: Option<&str>) {
    with(|hub| hub.respond(tag, action_id));
}

pub fn take_initial() -> Option<EventSpec> {
    with(|hub| hub.initial.take())
}

pub fn record(notification: NotificationSpec) {
    with(|hub| hub.ledger.record(notification));
}

pub fn retract(id: Option<&str>) -> Vec<String> {
    with(|hub| hub.retract(id))
}

pub fn displayed() -> Vec<NotificationSpec> {
    with(|hub| hub.ledger.list())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn notification(id: &str, data: Option<&str>) -> NotificationSpec {
        NotificationSpec {
            id: id.to_string(),
            title: Some("Agent finished".to_string()),
            subtitle: None,
            body: None,
            silent: None,
            data: data.map(String::from),
            actions: None,
        }
    }

    fn hub_with_sink() -> (Hub, Arc<Mutex<Vec<EventSpec>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let hub = Hub {
            sink: Some(Box::new(move |event| sink.lock().unwrap().push(event))),
            ..Hub::default()
        };
        (hub, seen)
    }

    #[test]
    fn a_tap_carries_the_notification_and_data_it_was_posted_with() {
        let (mut hub, seen) = hub_with_sink();
        hub.ledger
            .record(notification("agent-7", Some("{\"agentId\":\"7\"}")));

        hub.respond("agent-7", None);

        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].r#type, "press");
        assert_eq!(events[0].action_id, None);
        assert_eq!(
            events[0].notification,
            notification("agent-7", Some("{\"agentId\":\"7\"}"))
        );
    }

    #[test]
    fn an_action_press_names_the_action() {
        let (mut hub, seen) = hub_with_sink();
        hub.ledger.record(notification("agent-7", None));

        hub.respond("agent-7", Some("approve"));

        let events = seen.lock().unwrap();
        assert_eq!(events[0].r#type, "action");
        assert_eq!(events[0].action_id.as_deref(), Some("approve"));
        assert_eq!(events[0].notification.id, "agent-7");
    }

    #[test]
    fn a_tap_on_a_notification_from_an_earlier_run_carries_its_tag() {
        let (mut hub, seen) = hub_with_sink();

        hub.respond("agent-9", None);

        let events = seen.lock().unwrap();
        assert_eq!(events[0].notification.id, "agent-9");
        assert_eq!(events[0].notification.data, None);
    }

    #[test]
    fn a_notification_is_answered_once() {
        let (mut hub, seen) = hub_with_sink();
        hub.ledger.record(notification("a", Some("{}")));

        hub.respond("a", None);
        hub.respond("a", None);

        let events = seen.lock().unwrap();
        assert_eq!(events[0].notification.data.as_deref(), Some("{}"));
        assert_eq!(events[1].notification.data, None);
    }

    #[test]
    fn retracting_one_names_it_even_from_an_earlier_run() {
        let mut hub = Hub::default();
        hub.ledger.record(notification("a", None));
        hub.ledger.record(notification("b", None));

        assert_eq!(hub.retract(Some("a")), ["a"]);
        assert_eq!(hub.retract(Some("from-before")), ["from-before"]);
        assert_eq!(hub.ledger.list(), [notification("b", None)]);
    }

    #[test]
    fn retracting_all_names_what_this_run_posted() {
        let mut hub = Hub::default();
        hub.ledger.record(notification("a", None));
        hub.ledger.record(notification("b", None));

        assert_eq!(hub.retract(None), ["a", "b"]);
        assert!(hub.ledger.list().is_empty());
    }

    #[test]
    fn the_tap_that_launched_the_app_is_kept_until_it_is_asked_for() {
        let mut hub = Hub::default();
        hub.ledger.record(notification("a", None));

        hub.emit(EventSpec {
            r#type: "delivered".to_string(),
            notification: notification("a", None),
            action_id: None,
            input: None,
        });
        assert!(hub.initial.is_none());

        hub.respond("a", None);
        hub.respond("b", None);

        let initial = hub.initial.take().expect("the first tap");
        assert_eq!(initial.notification.id, "a");
        assert!(hub.initial.is_none());
    }
}
