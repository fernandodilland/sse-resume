use crate::{
    Event, EventId, Store,
    store::{Entry, Limits, StoreError, sealed},
};
use redis::{
    AsyncConnectionConfig, Client, RedisResult,
    aio::{ConnectionManager, MultiplexedConnection},
    streams::{StreamId, StreamRangeReply, StreamReadReply},
};
use std::{fmt, time::Duration};

/// In milliseconds. The server rejects expiries that are too far away.
const CENTURY: u64 = 3_155_760_000_000;

/// Keeps events in a Valkey or Redis server, version 5 or later. Clones share the
/// connection.
///
/// ```no_run
/// use sse_resume::{Streams, Valkey};
///
/// # async fn example() -> redis::RedisResult<()> {
/// let client = redis::Client::open("redis://127.0.0.1/")?;
/// let streams = Streams::new(Valkey::connect(client).await?);
/// # Ok(()) }
/// ```
///
/// Every stream is a key with an expiry. All writes and replays share one
/// connection. A client that has caught up and waits for new events uses another
/// one of its own, because waiting blocks it, so allow for as many connections
/// as simultaneous clients.
#[cfg_attr(docsrs, doc(cfg(feature = "valkey")))]
#[derive(Clone)]
pub struct Valkey {
    client: Client,
    connection: ConnectionManager,
    prefix: String,
}

impl Valkey {
    /// Connects to the server. If the connection is lost later, it is opened
    /// again.
    ///
    /// # Errors
    ///
    /// Returns an error if the server cannot be reached.
    pub async fn connect(client: Client) -> RedisResult<Self> {
        let connection = ConnectionManager::new(client.clone()).await?;
        Ok(Self {
            client,
            connection,
            prefix: "sse:".into(),
        })
    }

    /// What to put before the name of a stream to form its key. The default is
    /// `sse:`.
    #[must_use]
    pub fn key_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    fn key(&self, stream: &str) -> String {
        format!("{}{stream}", self.prefix)
    }
}

impl Store for Valkey {}

impl sealed::Store for Valkey {
    type Reader = Option<MultiplexedConnection>;

    async fn append(&self, stream: &str, entry: Entry, limits: Limits) -> Result<(), StoreError> {
        let key = self.key(stream);
        let retention =
            u64::try_from(limits.retention.as_millis()).map_or(CENTURY, |ms| ms.min(CENTURY));
        let mut add = redis::cmd("XADD");
        add.arg(&key)
            .arg("MAXLEN")
            .arg("~")
            .arg(limits.max_events)
            .arg("*");
        match entry {
            Entry::Start => add.arg("start").arg(""),
            Entry::End => add.arg("end").arg(""),
            Entry::Event(event) => {
                if let Some(name) = event.name {
                    add.arg("name").arg(name);
                }
                add.arg("data").arg(event.data)
            }
        };
        let mut both = redis::pipe();
        both.atomic().add_command(add).ignore();
        both.cmd("PEXPIRE").arg(&key).arg(retention).ignore();
        both.exec_async(&mut self.connection.clone()).await?;
        Ok(())
    }

    async fn range(
        &self,
        stream: &str,
        from: EventId,
        count: usize,
    ) -> Result<Vec<(EventId, Entry)>, StoreError> {
        let mut command = redis::cmd("XRANGE");
        command
            .arg(self.key(stream))
            .arg(from.to_string())
            .arg("+")
            .arg("COUNT")
            .arg(count);
        let reply: StreamRangeReply = command.query_async(&mut self.connection.clone()).await?;
        reply.ids.into_iter().map(|id| entry(&id)).collect()
    }

    async fn wait(
        &self,
        reader: &mut Self::Reader,
        stream: &str,
        after: EventId,
        timeout: Duration,
    ) -> Result<Option<Vec<(EventId, Entry)>>, StoreError> {
        let key = self.key(stream);
        let connection = if let Some(connection) = reader {
            connection
        } else {
            // The reply may take as long as `timeout`, plus the network.
            let limit = timeout + Duration::from_secs(10);
            let config = AsyncConnectionConfig::new().set_response_timeout(Some(limit));
            reader.insert(
                self.client
                    .get_multiplexed_async_connection_with_config(&config)
                    .await?,
            )
        };
        let mut read = redis::cmd("XREAD");
        read.arg("COUNT").arg(100);
        read.arg("BLOCK")
            .arg(u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX >> 1));
        read.arg("STREAMS").arg(&key).arg(after.to_string());
        let reply: Option<StreamReadReply> = read.query_async(connection).await?;
        let new = reply.into_iter().flat_map(|r| r.keys).flat_map(|k| k.ids);
        let new: Vec<_> = new.map(|id| entry(&id)).collect::<Result<_, _>>()?;
        if new.is_empty() {
            let exists: bool = redis::cmd("EXISTS")
                .arg(&key)
                .query_async(connection)
                .await?;
            return Ok(exists.then_some(new));
        }
        Ok(Some(new))
    }
}

fn entry(entry: &StreamId) -> Result<(EventId, Entry), StoreError> {
    let id = entry.id.parse()?;
    let kind = if entry.contains_key("end") {
        Entry::End
    } else if let Some(data) = entry.get("data") {
        Entry::Event(Event {
            name: entry.get("name"),
            data,
        })
    } else {
        Entry::Start
    };
    Ok((id, kind))
}

impl fmt::Debug for Valkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The client may contain a password.
        f.debug_struct("Valkey")
            .field("prefix", &self.prefix)
            .finish_non_exhaustive()
    }
}
