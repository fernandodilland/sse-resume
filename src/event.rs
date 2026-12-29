use std::{fmt, str::FromStr};

/// What is sent to the clients.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Event {
    pub(crate) name: Option<String>,
    pub(crate) data: String,
}

impl Event {
    /// An event without a name, which browsers deliver to `onmessage`.
    #[must_use]
    pub fn new(data: impl Into<String>) -> Self {
        Self {
            name: None,
            data: data.into(),
        }
    }

    /// An event with a name, which browsers deliver to the listeners of that
    /// name. Line breaks in the name are replaced by spaces.
    #[must_use]
    pub fn named(name: impl Into<String>, data: impl Into<String>) -> Self {
        let name = name.into().replace(['\r', '\n'], " ");
        Self {
            name: Some(name),
            data: data.into(),
        }
    }

    /// The name, if it has one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The content.
    #[must_use]
    pub fn data(&self) -> &str {
        &self.data
    }

    /// Writes the event as [the standard][sse] defines, ready to be sent.
    ///
    /// ```
    /// use sse_resume::Event;
    ///
    /// let event = Event::named("token", "two\nlines");
    /// let id = "7-0".parse()?;
    /// assert_eq!(event.encode(id), "id: 7-0\nevent: token\ndata: two\ndata: lines\n\n");
    /// # Ok::<(), sse_resume::ParseEventIdError>(())
    /// ```
    ///
    /// A carriage return counts as a line break, so clients receive `\n` instead.
    ///
    /// [sse]: https://html.spec.whatwg.org/multipage/server-sent-events.html
    #[must_use]
    pub fn encode(&self, id: EventId) -> String {
        let mut out = format!("id: {id}\n");
        if let Some(name) = &self.name {
            out.extend(["event: ", name, "\n"]);
        }
        for line in self.data.replace("\r\n", "\n").split(['\r', '\n']) {
            out.extend(["data: ", line, "\n"]);
        }
        out.push('\n');
        out
    }
}

/// The position of an event within its stream, as sent in the `id` field.
///
/// Later events have greater identifiers. The format is that of Valkey streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventId {
    pub(crate) milliseconds: u64,
    pub(crate) sequence: u64,
}

impl EventId {
    /// Before the first event.
    pub(crate) const START: Self = Self {
        milliseconds: 0,
        sequence: 0,
    };
}

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.milliseconds, self.sequence)
    }
}

impl FromStr for EventId {
    type Err = ParseEventIdError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let number = |text: &str| {
            let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
            text.parse().ok().filter(|_| digits)
        };
        let parse = || {
            let (milliseconds, sequence) = text.split_once('-')?;
            Some(Self {
                milliseconds: number(milliseconds)?,
                sequence: number(sequence)?,
            })
        };
        parse().ok_or(ParseEventIdError(()))
    }
}

/// The text is not the identifier of an event from this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseEventIdError(());

impl fmt::Display for ParseEventIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid event identifier")
    }
}

impl std::error::Error for ParseEventIdError {}
