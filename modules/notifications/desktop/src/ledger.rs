use std::collections::VecDeque;

use crate::NotificationSpec;

/// The most notifications remembered. A notification nobody taps is never
/// reported back, so the oldest are dropped.
const CAPACITY: usize = 128;

/// The notifications this app has posted. The system reports an activation by
/// tag alone, so the rest of what was posted, such as its data, is kept here
/// to answer with.
#[derive(Default)]
pub struct Ledger {
    entries: VecDeque<NotificationSpec>,
}

impl Ledger {
    /// Remembers a notification, replacing the one with the same id.
    pub fn record(&mut self, notification: NotificationSpec) {
        self.entries.retain(|entry| entry.id != notification.id);
        if self.entries.len() == CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(notification);
    }

    /// Removes and returns the notification with this id.
    pub fn take(&mut self, id: &str) -> Option<NotificationSpec> {
        let at = self.entries.iter().position(|entry| entry.id == id)?;
        self.entries.remove(at)
    }

    /// Removes one notification, or all of them, and returns the ids removed.
    pub fn forget(&mut self, id: Option<&str>) -> Vec<String> {
        match id {
            Some(id) => self.take(id).map(|entry| entry.id).into_iter().collect(),
            None => self.entries.drain(..).map(|entry| entry.id).collect(),
        }
    }

    /// Oldest first.
    pub fn list(&self) -> Vec<NotificationSpec> {
        self.entries.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(id: &str, body: &str) -> NotificationSpec {
        NotificationSpec {
            id: id.to_string(),
            title: None,
            subtitle: None,
            body: Some(body.to_string()),
            silent: None,
            data: Some(format!("{{\"for\":\"{id}\"}}")),
            actions: None,
        }
    }

    fn ids(ledger: &Ledger) -> Vec<String> {
        ledger.list().into_iter().map(|entry| entry.id).collect()
    }

    #[test]
    fn a_recorded_notification_is_taken_back_whole_once() {
        let mut ledger = Ledger::default();
        ledger.record(notification("a", "first"));

        assert_eq!(ledger.take("a"), Some(notification("a", "first")));
        assert_eq!(ledger.take("a"), None);
    }

    #[test]
    fn recording_an_id_again_replaces_it_and_makes_it_the_newest() {
        let mut ledger = Ledger::default();
        ledger.record(notification("a", "old"));
        ledger.record(notification("b", "other"));
        ledger.record(notification("a", "new"));

        assert_eq!(ids(&ledger), ["b", "a"]);
        assert_eq!(ledger.take("a").unwrap().body.as_deref(), Some("new"));
    }

    #[test]
    fn forgetting_names_what_it_removed() {
        let mut ledger = Ledger::default();
        ledger.record(notification("a", ""));
        ledger.record(notification("b", ""));

        assert_eq!(ledger.forget(Some("a")), ["a"]);
        assert_eq!(ledger.forget(Some("missing")), Vec::<String>::new());
        assert_eq!(ledger.forget(None), ["b"]);
        assert!(ledger.list().is_empty());
    }

    #[test]
    fn the_oldest_is_dropped_past_capacity() {
        let mut ledger = Ledger::default();
        for n in 0..=CAPACITY {
            ledger.record(notification(&n.to_string(), ""));
        }

        assert_eq!(ledger.list().len(), CAPACITY);
        assert_eq!(ledger.take("0"), None);
        assert!(ledger.take(&CAPACITY.to_string()).is_some());
    }
}
