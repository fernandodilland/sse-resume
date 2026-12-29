//! An answer that is generated word by word. Reload the page or cut the
//! connection halfway, and it continues.
//!
//! ```sh
//! cargo run --example chat --features axum-08
//! ```
use axum::{
    Router,
    extract::{Path, State},
    response::Html,
    routing::{get, post},
};
use sse_resume::{Error, Event, Follow, LastEventId, Memory, Streams};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

const PAGE: &str = r#"<!doctype html>
<title>sse-resume</title>
<button>Ask</button>
<p></p>
<script>
  const show = (id) => {
    const events = new EventSource(`/answers/${id}`);
    events.onmessage = (e) => document.querySelector("p").append(e.data, " ");
  };
  document.querySelector("button").onclick = async () => {
    location.hash = await (await fetch("/answers", { method: "POST" })).text();
    location.reload();
  };
  if (location.hash) show(location.hash.slice(1));
</script>"#;

/// Starts to generate an answer in the background and returns its name.
async fn ask(State(streams): State<Streams<Memory>>) -> Result<String, Error> {
    // In a real application, use a name that nobody can guess.
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    streams.create(&id).await?;
    let stream = id.clone();
    tokio::spawn(async move {
        for word in "This answer goes on even if nobody is listening to it".split(' ') {
            tokio::time::sleep(Duration::from_millis(400)).await;
            streams.append(&stream, &Event::new(word)).await?;
        }
        streams.finish(&stream).await
    });
    Ok(id)
}

async fn answer(
    State(streams): State<Streams<Memory>>,
    Path(id): Path<String>,
    LastEventId(last): LastEventId,
) -> Result<Follow<Memory>, Error> {
    streams.follow(&id, last).await
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new()
        .route("/", get(async || Html(PAGE)))
        .route("/answers", post(ask))
        .route("/answers/{id}", get(answer))
        .with_state(Streams::in_memory());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await?;
    println!("http://{}", listener.local_addr()?);
    axum::serve(listener, app).await
}
