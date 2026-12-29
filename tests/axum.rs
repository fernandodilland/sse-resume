//! The extractor and the responses.
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::State,
    http::{Request, StatusCode},
    response::Response,
    routing::get,
};
use sse_resume::{Error, Event, Follow, LastEventId, Memory, Streams};
use tower::ServiceExt;

async fn handler(
    State(streams): State<Streams<Memory>>,
    LastEventId(last): LastEventId,
) -> Result<Follow<Memory>, Error> {
    streams.follow("s", last).await
}

async fn request(streams: &Streams<Memory>, last: Option<&str>) -> Response {
    let mut request = Request::get("/");
    if let Some(last) = last {
        request = request.header("Last-Event-ID", last);
    }
    let app = Router::new()
        .route("/", get(handler))
        .with_state(streams.clone());
    app.oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn text(response: Response) -> String {
    String::from_utf8(to_bytes(response.into_body(), 9999).await.unwrap().into()).unwrap()
}

#[tokio::test]
async fn a_browser_reconnects_until_it_has_everything() {
    let streams = Streams::in_memory().max_events(3);
    assert_eq!(
        request(&streams, None).await.status(),
        StatusCode::NOT_FOUND
    );

    streams.append("s", &Event::new("a")).await.unwrap();
    streams.append("s", &Event::named("n", "b")).await.unwrap();
    streams.finish("s").await.unwrap();

    let response = request(&streams, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    assert_eq!(response.headers()["cache-control"], "no-cache");
    assert_eq!(response.headers()["x-accel-buffering"], "no");
    assert_eq!(
        text(response).await,
        "id: 0-1\ndata: a\n\nid: 0-2\nevent: n\ndata: b\n\n"
    );

    let response = request(&streams, Some("0-1")).await;
    assert_eq!(text(response).await, "id: 0-2\nevent: n\ndata: b\n\n");
    assert_eq!(
        request(&streams, Some("0-2")).await.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&streams, Some("nope")).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(request(&streams, Some("")).await.status(), StatusCode::OK);

    streams.append("s", &Event::new("late")).await.unwrap();
    assert_eq!(
        request(&streams, Some("0-1")).await.status(),
        StatusCode::GONE
    );
}

#[tokio::test(start_paused = true)]
async fn idle_connections_are_kept_open() {
    let streams = Streams::in_memory();
    streams.create("s").await.unwrap();
    let response = request(&streams, None).await;
    let producer = streams.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(40)).await;
        producer.append("s", &Event::new("a")).await.unwrap();
        producer.finish("s").await.unwrap();
    });
    assert_eq!(text(response).await, ":\n\n:\n\nid: 0-2\ndata: a\n\n");
}
