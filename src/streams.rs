use crate::{
    Event, EventId, Memory, Store,
    store::{Entry, Limits, StoreError},
};
use futures_util::{Stream, stream};
use std::{collections::VecDeque, fmt, time::Duration};

/// How often to send a comment when there are no events. Proxies usually close
/// connections that have been idle for a minute.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// A collection of named streams. Clones share the same streams.
#[derive(Debug, Clone)]
pub struct Streams<S> {
    store: S,
    limits: Limits,
}

impl Streams<Memory> {
    /// Keeps the events in the memory of this process.
    #[must_use]
    pub fn in_memory() -> Self {
        Self::new(Memory::new())
    }
}

impl<S: Store> Streams<S> {
    /// Keeps the events in `store`.
    #[must_use]
    pub fn new(store: S) -> Self {
        let limits = Limits {
            retention: Duration::from_secs(3600),
            max_events: 10_000,
        };
        Self { store, limits }
    }

    /// How long to keep a stream after its last event. The default is one hour.
    #[must_use]
    pub fn retention(mut self, retention: Duration) -> Self {
        self.limits.retention = retention;
        self
    }

    /// How many events to keep per stream, at least one. The default is 10,000.
    ///
    /// Valkey may keep a few more, because it discards them in blocks.
    #[must_use]
    pub fn max_events(mut self, max_events: usize) -> Self {
        self.limits.max_events = max_events.max(1);
        self
    }

    /// Creates a stream without events.
    ///
    /// Do it before telling the client the name of the stream. Otherwise, a
    /// client that connects before the first event gets [`Error::NotFound`].
    ///
    /// Use a new name for every stream, and one that is hard to guess unless you
    /// check who may read it.
    ///
    /// # Errors
    ///
    /// Returns an error if the store fails.
    pub async fn create(&self, stream: &str) -> Result<(), Error> {
        self.add(stream, Entry::Start).await
    }

    /// Adds an event, creating the stream if it does not exist.
    ///
    /// # Errors
    ///
    /// Returns an error if the store fails.
    pub async fn append(&self, stream: &str, event: &Event) -> Result<(), Error> {
        self.add(stream, Entry::Event(event.clone())).await
    }

    /// Marks the end of a stream. Its events can still be replayed until they
    /// expire, but clients do not receive any that are added later.
    ///
    /// # Errors
    ///
    /// Returns an error if the store fails.
    pub async fn finish(&self, stream: &str) -> Result<(), Error> {
        self.add(stream, Entry::End).await
    }

    async fn add(&self, stream: &str, entry: Entry) -> Result<(), Error> {
        self.store
            .append(stream, entry, self.limits)
            .await
            .map_err(Error::Store)
    }

    /// Follows a stream from the first event that is kept or, if `after` is
    /// given, from the one that follows it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] if the stream does not exist or has expired,
    /// and [`Error::Gap`] if the event `after` is no longer kept.
    pub async fn follow(&self, stream: &str, after: Option<EventId>) -> Result<Follow<S>, Error> {
        let from = after.unwrap_or(EventId::START);
        let mut entries: VecDeque<_> = self
            .store
            .range(stream, from, 100)
            .await
            .map_err(Error::Store)?
            .into();
        if let Some(after) = after {
            if entries.pop_front().is_none_or(|(id, _)| id != after) {
                let first = self.store.range(stream, EventId::START, 1).await;
                let exists = !first.map_err(Error::Store)?.is_empty();
                return Err(if exists { Error::Gap } else { Error::NotFound });
            }
        } else if entries.is_empty() {
            return Err(Error::NotFound);
        }
        Ok(Follow {
            store: self.store.clone(),
            stream: stream.to_owned(),
            position: from,
            entries,
            reader: S::Reader::default(),
            done: false,
        })
    }
}

/// The events of a stream: first those already kept, then the new ones as they
/// arrive.
///
/// With the `axum-08` feature it is also a response.
pub struct Follow<S: Store> {
    store: S,
    stream: String,
    position: EventId,
    entries: VecDeque<(EventId, Entry)>,
    reader: S::Reader,
    done: bool,
}

/// What came out of a stream.
enum Step {
    Event(EventId, Event),
    /// Nothing for a while.
    Idle,
    End,
}

impl<S: Store> Follow<S> {
    /// The next event, or `None` after the last one. Waits if there is none yet.
    ///
    /// # Errors
    ///
    /// Returns an error if the store fails, or if the stream expires before it
    /// is finished. There are no more events after an error.
    pub async fn next(&mut self) -> Option<Result<(EventId, Event), Error>> {
        loop {
            match self.step(KEEP_ALIVE).await {
                Ok(Step::Event(id, event)) => return Some(Ok((id, event))),
                Ok(Step::Idle) => {}
                Ok(Step::End) => return None,
                Err(error) => return Some(Err(error)),
            }
        }
    }

    /// Whether the stream is finished and there is nothing left to send.
    ///
    /// Answer with the status 204 in that case, so that browsers do not connect
    /// again.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        let next = self
            .entries
            .iter()
            .find(|(_, entry)| *entry != Entry::Start);
        self.done || matches!(next, Some((_, Entry::End)))
    }

    /// The events as a [`Stream`].
    pub fn into_stream(self) -> impl Stream<Item = Result<(EventId, Event), Error>> + Send {
        stream::unfold(self, |mut follow| async move {
            Some((follow.next().await?, follow))
        })
    }

    /// The body of an SSE response, whose content type is `text/event-stream`.
    ///
    /// Sends a comment every 15 seconds without events, to keep the connection
    /// open.
    pub fn into_sse(self) -> impl Stream<Item = Result<String, Error>> + Send {
        stream::unfold(self, |mut follow| async move {
            let text = match follow.step(KEEP_ALIVE).await {
                Ok(Step::Event(id, event)) => Ok(event.encode(id)),
                Ok(Step::Idle) => Ok(":\n\n".to_owned()),
                Ok(Step::End) => return None,
                Err(error) => Err(error),
            };
            Some((text, follow))
        })
    }

    async fn step(&mut self, timeout: Duration) -> Result<Step, Error> {
        loop {
            if self.done {
                return Ok(Step::End);
            }
            if let Some((id, entry)) = self.entries.pop_front() {
                self.position = id;
                match entry {
                    Entry::Start => continue,
                    Entry::Event(event) => return Ok(Step::Event(id, event)),
                    Entry::End => {
                        self.done = true;
                        continue;
                    }
                }
            }
            let new = self
                .store
                .wait(&mut self.reader, &self.stream, self.position, timeout)
                .await;
            let error = match new {
                Ok(Some(entries)) if entries.is_empty() => return Ok(Step::Idle),
                Ok(Some(entries)) => {
                    self.entries = entries.into();
                    continue;
                }
                Ok(None) => Error::NotFound,
                Err(error) => Error::Store(error),
            };
            self.done = true;
            return Err(error);
        }
    }
}

impl<S: Store> fmt::Debug for Follow<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Follow")
            .field("stream", &self.stream)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

/// Why a stream cannot be written or followed.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The stream does not exist or has expired.
    NotFound,
    /// The event to continue from is no longer kept, so events may be missing.
    /// The client has to start over.
    Gap,
    /// The store failed.
    Store(StoreError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "the stream does not exist or has expired",
            Self::Gap => "the last event received is no longer available",
            Self::Store(_) => "the event store failed",
        })
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}
