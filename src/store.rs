use crate::{Event, EventId};
use std::time::Duration;

/// Where events are kept: [`Memory`](crate::Memory) or `Valkey`.
///
/// This trait cannot be implemented outside of this crate.
pub trait Store: sealed::Store {}

/// How long to keep events.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub(crate) retention: Duration,
    pub(crate) max_events: usize,
}

/// What a stream consists of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// The stream exists, but may not have any events yet.
    Start,
    Event(Event),
    /// There will be no more events.
    End,
}

pub(crate) type StoreError = Box<dyn std::error::Error + Send + Sync>;

pub(crate) mod sealed {
    use super::{Entry, EventId, Limits, StoreError};
    use std::time::Duration;

    pub trait Store: Clone + Send + Sync + 'static {
        /// What a reader keeps between calls to `wait`.
        type Reader: Default + Send + 'static;

        /// Adds an entry, creates the stream if needed and renews its expiry.
        fn append(
            &self,
            stream: &str,
            entry: Entry,
            limits: Limits,
        ) -> impl Future<Output = Result<(), StoreError>> + Send;

        /// The first entries whose position is `from` or later. Empty if the
        /// stream does not exist.
        fn range(
            &self,
            stream: &str,
            from: EventId,
            count: usize,
        ) -> impl Future<Output = Result<Vec<(EventId, Entry)>, StoreError>> + Send;

        /// Waits for entries after `after`, for no longer than `timeout`.
        /// Returns `None` if the stream no longer exists.
        fn wait(
            &self,
            reader: &mut Self::Reader,
            stream: &str,
            after: EventId,
            timeout: Duration,
        ) -> impl Future<Output = Result<Option<Vec<(EventId, Entry)>>, StoreError>> + Send;
    }
}
