//! A bounded worker for resident SMART reads; no blocking D-Bus calls on the compositor.
use serde_json::Value;
use std::{
    collections::VecDeque,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_QUEUED: usize = 4096;
const POLL: Duration = Duration::from_millis(250);
type ResultValue = Result<Value, crate::smart_udisks::Error>;

#[derive(Default)]
pub(crate) struct Worker {
    queue: VecDeque<Value>,
    pending: Option<(Value, u64, Receiver<ResultValue>)>,
    next_poll: Option<Instant>,
}
impl Worker {
    pub(crate) fn enqueue(&mut self, disk: Value, now: Instant) {
        let Some(name) = disk["name"].as_str() else {
            return;
        };
        if self.queue.len() >= MAX_QUEUED
            || self.queue.iter().any(|d| d["name"] == name)
            || self
                .pending
                .as_ref()
                .is_some_and(|(d, _, _)| d["name"] == name)
        {
            return;
        }
        self.queue.push_back(disk);
        self.start(now);
    }
    fn start(&mut self, now: Instant) {
        if self.pending.is_some() {
            return;
        }
        let Some(disk) = self.queue.pop_front() else {
            self.next_poll = None;
            return;
        };
        let name = disk["name"].as_str().unwrap_or("").to_owned();
        let (tx, rx) = mpsc::sync_channel(1);
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(u64::MAX as u128) as u64;
        let result = std::thread::Builder::new()
            .name("axia-smart".into())
            .spawn(move || {
                let _ = tx.send(crate::smart_udisks::read(
                    &name,
                    wall,
                    Duration::from_secs(5),
                ));
            });
        if result.is_err() {
            self.start(now);
            return;
        }
        self.pending = Some((disk, wall, rx));
        self.next_poll = Some(now + POLL);
    }
    pub(crate) fn wait(&self, now: Instant) -> Option<f64> {
        self.next_poll
            .map(|at| at.saturating_duration_since(now).as_secs_f64() * 1000.)
    }
    pub(crate) fn take(&mut self, now: Instant) -> Option<(Value, u64, ResultValue)> {
        if !self.next_poll.is_some_and(|deadline| now >= deadline) {
            return None;
        }
        let result = self.pending.as_ref()?.2.try_recv();
        match result {
            Ok(result) => {
                let (disk, wall, _) = self.pending.take().unwrap();
                self.start(now);
                Some((disk, wall, result))
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                let (disk, wall, _) = self.pending.take().unwrap();
                self.start(now);
                Some((disk, wall, Err(crate::smart_udisks::Error::Unavailable)))
            }
            Err(mpsc::TryRecvError::Empty) => {
                self.next_poll = Some(now + POLL);
                None
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn inject_result(&mut self, disk: Value, result: ResultValue, now: Instant) {
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send(result).unwrap();
        self.pending = Some((disk, 0, rx));
        self.next_poll = Some(now);
    }
    pub(crate) fn clear(&mut self) {
        self.queue.clear();
        self.pending = None;
        self.next_poll = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pending_results_wake_once_deduplicate_and_stop_after_clear() {
        let now = Instant::now();
        let (tx, rx) = mpsc::sync_channel(1);
        let mut worker = Worker {
            pending: Some((json!({"name":"sda"}), 1, rx)),
            next_poll: Some(now + POLL),
            ..Default::default()
        };
        worker.enqueue(json!({"name":"sda"}), now);
        assert!(worker.queue.is_empty());
        assert_eq!(worker.wait(now), Some(250.));
        tx.send(Ok(json!({"health":"ok"}))).unwrap();
        assert!(worker.take(now).is_none());
        let (disk, _, result) = worker.take(now + POLL).unwrap();
        assert_eq!(disk["name"], "sda");
        assert_eq!(result.unwrap()["health"], "ok");
        assert_eq!(worker.wait(now + POLL), None);
        let (tx, rx) = mpsc::sync_channel(1);
        worker.pending = Some((json!({"name":"sda"}), 1, rx));
        worker.next_poll = Some(now + POLL);
        worker.clear();
        assert!(tx.send(Ok(json!({}))).is_err());
        assert_eq!(worker.wait(now), None);
    }
}
