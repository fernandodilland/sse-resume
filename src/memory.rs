use crate::{
    EventId, Store,
    store::{Entry, Limits, StoreError, sealed},
};
use std::{
    collections::{HashMap, VecDeque},
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tokio::{
    sync::watch,
    time::{Instant, timeout},
};

/// Keeps events in the memory of the process. Clones share them.
#[derive(Clone, Default)]
pub struct Memory(Arc<Mutex<Logs>>);

#[derive(Default)]
struct Logs {
    streams: HashMap<String, Log>,
    /// When to look for expired streams again.
    next_sweep: Option<Instant>,
}

struct Log {
    entries: VecDeque<(EventId, Entry)>,
    last: u64,
    expires: Instant,
    /// Wakes up the readers.
    changed: watch::Sender<()>,
}

impl Memory {
    /// Starts without streams.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn logs(&self) -> MutexGuard<'_, Logs> {
        // Nothing panics while holding the lock, so the data is consistent.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Logs {
    fn get(&self, stream: &str) -> Option<&Log> {
        self.streams
            .get(stream)
            .filter(|log| Instant::now() < log.expires)
    }

    /// Forgets expired streams, at most once every `retention`.
    fn sweep(&mut self, now: Instant, retention: Duration) {
        if self.next_sweep.is_none_or(|next| next <= now) {
            self.streams.retain(|_, log| now < log.expires);
            self.next_sweep = Some(later(now, retention));
        }
    }
}

/// Adds a time that may be too long to represent, which then becomes a century.
fn later(now: Instant, time: Duration) -> Instant {
    now.checked_add(time)
        .unwrap_or(now + Duration::from_secs(3_155_760_000))
}

impl Log {
    fn after(&self, first: EventId, count: usize) -> Vec<(EventId, Entry)> {
        let start = self.entries.partition_point(|(id, _)| *id < first);
        self.entries
            .iter()
            .skip(start)
            .take(count)
            .cloned()
            .collect()
    }
}

impl Store for Memory {}

// The trait is asynchronous for the sake of servers.
#[allow(clippy::unused_async_trait_impl)]
impl sealed::Store for Memory {
    type Reader = ();

    async fn append(&self, stream: &str, entry: Entry, limits: Limits) -> Result<(), StoreError> {
        let now = Instant::now();
        let mut logs = self.logs();
        logs.sweep(now, limits.retention);
        if logs.get(stream).is_none() {
            let changed = watch::Sender::new(());
            let log = Log {
                entries: VecDeque::new(),
                last: 0,
                expires: now,
                changed,
            };
            logs.streams.insert(stream.to_owned(), log);
        }
        if let Some(log) = logs.streams.get_mut(stream) {
            log.last += 1;
            log.expires = later(now, limits.retention);
            log.entries.push_back((
                EventId {
                    milliseconds: 0,
                    sequence: log.last,
                },
                entry,
            ));
            while log.entries.len() > limits.max_events {
                log.entries.pop_front();
            }
            log.changed.send_replace(());
        }
        Ok(())
    }

    async fn range(
        &self,
        stream: &str,
        from: EventId,
        count: usize,
    ) -> Result<Vec<(EventId, Entry)>, StoreError> {
        Ok(self
            .logs()
            .get(stream)
            .map(|log| log.after(from, count))
            .unwrap_or_default())
    }

    async fn wait(
        &self,
        (): &mut (),
        stream: &str,
        after: EventId,
        limit: Duration,
    ) -> Result<Option<Vec<(EventId, Entry)>>, StoreError> {
        let next = EventId {
            sequence: after.sequence.saturating_add(1),
            ..after
        };
        let mut changed = {
            let logs = self.logs();
            let Some(log) = logs.get(stream) else {
                return Ok(None);
            };
            let new = log.after(next, 100);
            if !new.is_empty() {
                return Ok(Some(new));
            }
            // Subscribed while holding the lock, so no change can be missed.
            log.changed.subscribe()
        };
        // An error means that the stream has expired, which the lookup notices.
        let _ = timeout(limit, changed.changed()).await;
        Ok(self.logs().get(stream).map(|log| log.after(next, 100)))
    }
}

impl fmt::Debug for Memory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Memory")
            .field("streams", &self.logs().streams.len())
            .finish()
    }
}
