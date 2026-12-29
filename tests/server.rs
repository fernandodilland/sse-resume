//! Streams kept in a real server.
//!
//! ```sh
//! VALKEY_SERVER=/usr/bin/valkey-server cargo test --all-features --test server -- --ignored
//! ```
mod support;

use sse_resume::{Error, Event, Streams, Valkey};
use std::time::Duration;
use support::{Reply, Server};
use tokio::time::{Instant, sleep, timeout};

async fn connect(server: &Server) -> Streams<Valkey> {
    let client = redis::Client::open(server.url()).unwrap();
    Streams::new(Valkey::connect(client).await.unwrap())
}

#[tokio::test]
#[ignore = "needs a server"]
async fn producers_and_clients_can_be_on_different_servers() {
    let server = Server::start();
    let (producer, consumer) = (connect(&server).await, connect(&server).await);
    producer.create("s").await.unwrap();
    let mut follow = consumer.follow("s", None).await.unwrap();
    assert!(!follow.is_finished());

    let writer = tokio::spawn(async move {
        for i in 0..500 {
            let event = if i % 2 == 0 {
                Event::new(format!("{i}\r\nñ"))
            } else {
                Event::named("odd", format!("{i}"))
            };
            producer.append("s", &event).await.unwrap();
        }
        // Long enough for the client to be waiting.
        sleep(Duration::from_millis(300)).await;
        producer.append("s", &Event::new("last")).await.unwrap();
        producer.finish("s").await.unwrap();
    });
    let mut events = Vec::new();
    while let Some(event) = follow.next().await {
        events.push(event.unwrap());
    }
    writer.await.unwrap();
    assert_eq!(events.len(), 501);
    assert_eq!(events[0].1, Event::new("0\r\nñ"));
    assert_eq!(events[1].1, Event::named("odd", "1"));

    let mut resumed = consumer.follow("s", Some(events[249].0)).await.unwrap();
    for expected in &events[250..] {
        assert_eq!(resumed.next().await.unwrap().unwrap(), *expected);
    }
    assert!(resumed.next().await.is_none());
    assert!(
        consumer
            .follow("s", Some(events[500].0))
            .await
            .unwrap()
            .is_finished()
    );
}

#[tokio::test]
#[ignore = "needs a server"]
async fn events_arrive_without_delay() {
    let server = Server::start();
    let streams = connect(&server).await;
    streams.create("s").await.unwrap();
    let mut follow = streams.follow("s", None).await.unwrap();
    // Cancelled while it was waiting.
    assert!(
        timeout(Duration::from_millis(100), follow.next())
            .await
            .is_err()
    );
    let waiting = tokio::spawn(async move { follow.next().await.unwrap().unwrap().1 });
    sleep(Duration::from_millis(100)).await;
    let start = Instant::now();
    streams.append("s", &Event::new("now")).await.unwrap();
    assert_eq!(waiting.await.unwrap(), Event::new("now"));
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
#[ignore = "needs a server"]
async fn streams_are_limited_and_expire() {
    let mut server = Server::start();
    let streams = connect(&server)
        .await
        .max_events(100)
        .retention(Duration::from_millis(1500));
    streams.append("s", &Event::new("first")).await.unwrap();
    let first = streams
        .follow("s", None)
        .await
        .unwrap()
        .next()
        .await
        .unwrap()
        .unwrap()
        .0;
    for i in 0..500 {
        streams
            .append("s", &Event::new(format!("{i}")))
            .await
            .unwrap();
    }
    assert!(matches!(
        streams.follow("s", Some(first)).await,
        Err(Error::Gap)
    ));
    let Reply::Text(length) = server.send(&["XLEN", "sse:s"]) else {
        panic!()
    };
    assert!(
        (100..=300).contains(&length.parse::<u32>().unwrap()),
        "{length}"
    );

    sleep(Duration::from_millis(1600)).await;
    assert!(matches!(
        streams.follow("s", Some(first)).await,
        Err(Error::NotFound)
    ));

    let forever = connect(&server).await.retention(Duration::MAX);
    forever.create("t").await.unwrap();
}

#[tokio::test]
#[ignore = "needs a server"]
async fn a_lost_server_is_an_error() {
    let server = Server::start();
    let streams = connect(&server).await;
    streams.create("s").await.unwrap();
    let mut follow = streams.follow("s", None).await.unwrap();
    let waiting = tokio::spawn(async move { follow.next().await });
    sleep(Duration::from_millis(100)).await;
    drop(server);
    let result = timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(result, Some(Err(Error::Store(_)))));
}
