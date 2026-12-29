//! The behaviour of streams, with events kept in memory.
use proptest::prelude::*;
use sse_resume::{Error, Event, EventId, Follow, Memory, Streams};
use std::time::Duration;
use tokio::time::{sleep, timeout};

const SECOND: Duration = Duration::from_secs(1);

async fn data(follow: &mut Follow<Memory>) -> Option<String> {
    follow
        .next()
        .await
        .map(|event| event.unwrap().1.data().to_owned())
}

/// Reads everything until the stream ends.
async fn rest(mut follow: Follow<Memory>) -> Vec<String> {
    let mut all = Vec::new();
    while let Some(text) = data(&mut follow).await {
        all.push(text);
    }
    all
}

#[tokio::test]
async fn a_client_can_continue_after_any_event() {
    let streams = Streams::in_memory();
    for text in ["a", "b", "c"] {
        streams.append("s", &Event::new(text)).await.unwrap();
    }
    streams.finish("s").await.unwrap();

    let mut follow = streams.follow("s", None).await.unwrap();
    let mut ids = Vec::new();
    while let Some(event) = follow.next().await {
        ids.push(event.unwrap().0);
    }
    assert!(ids.is_sorted());
    for (i, expected) in [vec!["b", "c"], vec!["c"], vec![]].into_iter().enumerate() {
        let resumed = streams.follow("s", Some(ids[i])).await.unwrap();
        assert_eq!(resumed.is_finished(), expected.is_empty());
        assert_eq!(rest(resumed).await, expected);
    }
}

#[tokio::test(start_paused = true)]
async fn new_events_arrive_as_they_are_added() {
    let streams = Streams::in_memory();
    streams.create("s").await.unwrap();
    let followers: Vec<_> = futures(&streams, 3).await;
    for text in ["a", "b"] {
        sleep(20 * SECOND).await;
        streams.append("s", &Event::new(text)).await.unwrap();
    }
    streams.finish("s").await.unwrap();
    for follower in followers {
        assert_eq!(follower.await.unwrap(), ["a", "b"]);
    }
}

async fn futures(streams: &Streams<Memory>, n: usize) -> Vec<tokio::task::JoinHandle<Vec<String>>> {
    let mut tasks = Vec::new();
    for _ in 0..n {
        tasks.push(tokio::spawn(rest(streams.follow("s", None).await.unwrap())));
    }
    tasks
}

#[tokio::test]
async fn an_unknown_stream_is_not_found() {
    let streams = Streams::in_memory();
    let id: EventId = "0-1".parse().unwrap();
    assert!(matches!(
        streams.follow("s", None).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        streams.follow("s", Some(id)).await,
        Err(Error::NotFound)
    ));
}

#[tokio::test]
async fn missing_events_are_reported_and_not_skipped() {
    let streams = Streams::in_memory().max_events(2);
    streams.append("s", &Event::new("a")).await.unwrap();
    let first = streams
        .follow("s", None)
        .await
        .unwrap()
        .next()
        .await
        .unwrap()
        .unwrap()
        .0;
    for text in ["b", "c"] {
        streams.append("s", &Event::new(text)).await.unwrap();
    }
    assert!(matches!(
        streams.follow("s", Some(first)).await,
        Err(Error::Gap)
    ));
    let mut follow = streams.follow("s", None).await.unwrap();
    assert_eq!(data(&mut follow).await.as_deref(), Some("b"));
}

#[tokio::test(start_paused = true)]
async fn streams_expire_after_the_last_event() {
    let streams = Streams::in_memory().retention(60 * SECOND);
    streams.append("s", &Event::new("a")).await.unwrap();
    sleep(40 * SECOND).await;
    streams.append("s", &Event::new("b")).await.unwrap();
    sleep(40 * SECOND).await;
    let mut follow = streams.follow("s", None).await.unwrap();
    assert_eq!(data(&mut follow).await.as_deref(), Some("a"));
    assert_eq!(data(&mut follow).await.as_deref(), Some("b"));

    // Its producer died: the follower is told instead of waiting forever.
    assert!(matches!(follow.next().await, Some(Err(Error::NotFound))));
    assert!(follow.next().await.is_none());

    streams.create("other").await.unwrap();
    sleep(61 * SECOND).await;
    streams.create("another").await.unwrap();
    assert_eq!(format!("{streams:?}").matches("streams: 1").count(), 1);
}

#[tokio::test]
async fn an_endless_retention_is_accepted() {
    let streams = Streams::in_memory().retention(Duration::MAX);
    streams.create("s").await.unwrap();
    assert!(streams.follow("s", None).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn dropping_a_pending_read_loses_nothing() {
    let streams = Streams::in_memory();
    streams.create("s").await.unwrap();
    let mut follow = streams.follow("s", None).await.unwrap();
    assert!(timeout(SECOND, follow.next()).await.is_err());
    streams.append("s", &Event::new("a")).await.unwrap();
    assert_eq!(data(&mut follow).await.as_deref(), Some("a"));
}

#[test]
fn events_cannot_inject_fields() {
    let id = "1-0".parse().unwrap();
    let event = Event::named("a\nid: 9", "x\r\nid: 9\rretry: 0\n");
    assert_eq!(
        event.encode(id),
        "id: 1-0\nevent: a id: 9\ndata: x\ndata: id: 9\ndata: retry: 0\ndata: \n\n"
    );
    assert_eq!(Event::new("").encode(id), "id: 1-0\ndata: \n\n");
}

#[test]
fn identifiers_are_strict() {
    for bad in [
        "",
        "1",
        "1-",
        "-1",
        "1-2-3",
        "+1-0",
        "1-a",
        "99999999999999999999-0",
        " 1-0",
    ] {
        assert!(bad.parse::<EventId>().is_err(), "{bad}");
    }
}

/// Decodes an event the way browsers do.
fn decode(text: &str) -> (Option<String>, String) {
    let mut name = None;
    let mut data = Vec::new();
    for line in text.trim_end_matches('\n').split('\n') {
        match line.split_once(": ").unwrap() {
            ("event", value) => name = Some(value.to_owned()),
            ("data", value) => data.push(value),
            (field, _) => assert_eq!(field, "id"),
        }
    }
    (name, data.join("\n"))
}

proptest! {
    #[test]
    fn encoded_events_can_be_decoded(name in "[^\r\n]{0,9}", data in "(?s).{0,30}", a: u64, b: u64) {
        let id: EventId = format!("{a}-{b}").parse().unwrap();
        prop_assert_eq!(id.to_string(), format!("{a}-{b}"));
        let text = Event::named(name.clone(), data.clone()).encode(id);
        prop_assert!(text.ends_with("\n\n") && !text.contains('\r'));
        let expected = data.replace("\r\n", "\n").replace('\r', "\n");
        prop_assert_eq!(decode(&text), (Some(name), expected));
    }
}
