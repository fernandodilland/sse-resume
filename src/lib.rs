//! Server-Sent Events that survive reconnections.
//!
//! When the connection of an SSE response drops, the browser reconnects and
//! sends the identifier of the last event it received. Most servers ignore it:
//! the events in between are lost, or an answer that took a minute to generate
//! starts over. This crate keeps the events for a while and continues where the
//! client left off, even if it reconnects to another server.
//!
//! The code that produces events and the responses that deliver them are
//! independent. A producer appends to a named stream:
//!
//! ```
//! use sse_resume::{Event, Streams};
//!
//! # #[tokio::main(flavor = "current_thread")] async fn main() -> Result<(), sse_resume::Error> {
//! let streams = Streams::in_memory();
//! streams.create("chat:42").await?;
//! streams.append("chat:42", &Event::new("Hello")).await?;
//! streams.append("chat:42", &Event::new("world")).await?;
//! streams.finish("chat:42").await?;
//!
//! // Any number of clients can follow it, from the start or from an event.
//! let mut follow = streams.follow("chat:42", None).await?;
//! let (id, event) = follow.next().await.unwrap()?;
//! assert_eq!(event.data(), "Hello");
//!
//! let mut resumed = streams.follow("chat:42", Some(id)).await?;
//! assert_eq!(resumed.next().await.unwrap()?.1.data(), "world");
//! assert!(resumed.next().await.is_none());
//! # Ok(()) }
//! ```
//!
//! # In a web server
//!
//! With the `axum-08` feature, a handler takes the identifier from the request
//! and returns the stream:
//!
//! ```
//! # #[cfg(feature = "axum-08")] {
//! use axum::{Router, extract::{Path, State}, routing::get};
//! use sse_resume::{Error, Follow, LastEventId, Memory, Streams};
//!
//! async fn events(
//!     State(streams): State<Streams<Memory>>,
//!     Path(chat): Path<String>,
//!     LastEventId(last): LastEventId,
//! ) -> Result<Follow<Memory>, Error> {
//!     streams.follow(&format!("chat:{chat}"), last).await
//! }
//!
//! let app: Router = Router::new()
//!     .route("/chats/{chat}/events", get(events))
//!     .with_state(Streams::in_memory());
//! # }
//! ```
//!
//! It also takes care of the end: a browser reconnects even if the server closes
//! the connection because there is nothing left to send. That request gets a
//! `204 No Content`, which tells the browser to stop.
//!
//! With another framework, send [`Follow::into_sse`] as the body of the response.
//!
//! # Storage
//!
//! - [`Memory`] keeps the events in the process. It is enough for one server.
//! - `Valkey`, with the `valkey` feature, keeps them in a Valkey or Redis stream,
//!   so that producers and clients can be on different servers.
//!
//! Events are kept for an hour after the last one, and at most about 10,000 per
//! stream. Both can be [changed](Streams::retention).
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "axum-08")]
mod axum;
mod event;
mod memory;
mod store;
mod streams;
#[cfg(feature = "valkey")]
mod valkey;

#[cfg(feature = "axum-08")]
pub use axum::{InvalidEventId, LastEventId};
pub use event::{Event, EventId, ParseEventIdError};
pub use memory::Memory;
pub use store::Store;
pub use streams::{Error, Follow, Streams};
#[cfg(feature = "valkey")]
pub use valkey::Valkey;

#[cfg(all(doctest, feature = "axum-08", feature = "valkey"))]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
