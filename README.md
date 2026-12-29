# sse-resume

**English** · [Español](docs/README.es.md) · [Português](docs/README.pt-BR.md) · [Français](docs/README.fr.md) · [Deutsch](docs/README.de.md) · [日本語](docs/README.ja.md) · [简体中文](docs/README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](LICENSE)
[![crates.io version](https://img.shields.io/crates/v/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![crates.io downloads](https://img.shields.io/crates/d/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![docs.rs](https://img.shields.io/docsrs/sse-resume?style=social&logo=docsdotrs)](https://docs.rs/sse-resume)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/sse-resume/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/sse-resume/actions/workflows/ci.yml)

Server-Sent Events that survive reconnections.

When an SSE connection drops, the browser reconnects and says which event it
received last. Most servers ignore it: the events in between are lost, or an
answer that took a minute to generate starts over. `sse-resume` keeps the events
for a while and continues where the client left off, even if it reconnects to
another server.

```sh
cargo add sse-resume --features axum-08,valkey
```

```rust,no_run
use axum::{Router, extract::{Path, State}, routing::get};
use sse_resume::{Error, Event, Follow, LastEventId, Streams, Valkey};

/// Produces the events. It does not matter whether anybody is listening.
async fn generate(streams: Streams<Valkey>, id: &str) -> Result<(), Error> {
    for word in ["Hello", "world"] {
        streams.append(id, &Event::new(word)).await?;
    }
    streams.finish(id).await
}

/// Delivers them, from the beginning or from where the client left off.
async fn events(
    State(streams): State<Streams<Valkey>>,
    Path(id): Path<String>,
    LastEventId(last): LastEventId,
) -> Result<Follow<Valkey>, Error> {
    streams.follow(&id, last).await
}

async fn app() -> Result<Router, Box<dyn std::error::Error>> {
    let client = redis::Client::open("redis://127.0.0.1/")?;
    let streams = Streams::new(Valkey::connect(client).await?);
    Ok(Router::new().route("/events/{id}", get(events)).with_state(streams))
}
```

Nothing changes in the browser: `new EventSource("/events/42")` is enough. Run
the [`chat`](examples/chat.rs) example and reload the page halfway through the
answer to see it work.

## What it takes care of

- **Nothing is lost or repeated.** Events that are already kept and new ones are
  delivered in order, without a gap between them.
- **Missing events are reported.** If the client was away for too long, it gets a
  `410 Gone` instead of an incomplete answer.
- **It ends.** Browsers reconnect even after the last event. They get a
  `204 No Content`, which tells them to stop.
- **Connections stay open.** A comment is sent every 15 seconds without events,
  and nginx is told not to buffer the response.
- **Several clients** can follow the same stream, for instance in two tabs.

## Responses

| Status | Meaning |
|---|---|
| 200 | Events follow |
| 204 | The client already has all of them |
| 400 | The `Last-Event-ID` header is not valid |
| 404 | The stream does not exist or has expired |
| 410 | The last event received is no longer kept: start over |
| 503 | The store failed |

## Before you use it

- **Create the stream before telling the client its name**, with
  `Streams::create`. Otherwise the client may arrive first and get a 404.
- **Decide who may read a stream.** Check it in the handler, or use names that
  cannot be guessed.
- **With Valkey, every client that waits uses a connection of its own.** Set the
  server's `maxclients` accordingly.
- **Prefer HTTP/2.** Over HTTP/1.1, browsers allow six
  connections per site, and every open stream takes one.

## Features

| Feature | Adds |
|---|---|
| `axum-08` | `LastEventId` and responses for [axum](https://crates.io/crates/axum) 0.8 |
| `valkey` | `Valkey`, which keeps the events in Valkey or Redis 5 or later, through the [`redis`](https://crates.io/crates/redis) crate |

Without features, events are kept in memory and `Follow::into_sse` gives you the
body of the response for any framework. It needs a Tokio runtime.

## Minimum supported Rust version

Rust 1.88.

## Contributing

Bug reports, ideas and pull requests are welcome. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first, and use
[Discussions](https://github.com/fernandodilland/sse-resume/discussions) for questions.

## License

[sse-resume](https://github.com/fernandodilland/sse-resume) is released under the [MIT license](LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).

Inspired by [resumable-stream](https://github.com/vercel/resumable-stream) for
JavaScript. This project is not affiliated with Valkey or Redis.
