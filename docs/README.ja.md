# sse-resume

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **日本語** · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![crates.io downloads](https://img.shields.io/crates/d/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![docs.rs](https://img.shields.io/docsrs/sse-resume?style=social&logo=docsdotrs)](https://docs.rs/sse-resume)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/sse-resume/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/sse-resume/actions/workflows/ci.yml)

再接続をまたいで継続できる Server-Sent Events です。

SSE 接続が切れると、ブラウザは再接続し、最後に受信したイベントを伝えます。ほとんどのサーバーはこれを無視するため、その間のイベントが失われたり、生成に 1 分かかった回答が最初からやり直しになったりします。`sse-resume` はイベントをしばらく保持し、クライアントが別のサーバーに再接続した場合でも、中断した位置から続きを送ります。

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

ブラウザ側の変更は不要で、`new EventSource("/events/42")` だけで十分です。[`chat`](../examples/chat.rs) のサンプルを実行し、回答の途中でページを再読み込みすると、動作を確認できます。

## 対応していること

- **欠落も重複もありません。** 保持済みのイベントと新しいイベントを、間に抜けを作らず順番どおりに配信します。
- **失われたイベントは通知します。** クライアントが長時間離れていた場合は、不完全な回答ではなく `410 Gone` を返します。
- **ストリームを終了できます。** ブラウザは最後のイベントを受信した後でも再接続します。その場合は `204 No Content` を返し、再接続をやめるよう伝えます。
- **接続を維持します。** イベントがない状態では 15 秒ごとにコメントを送信し、nginx にはレスポンスをバッファリングしないよう指示します。
- **複数のクライアント**が、同じストリームを追跡できます。たとえば 2 つのタブから追跡できます。

## レスポンス

| ステータス | 意味 |
|---|---|
| 200 | イベントが続きます |
| 204 | クライアントはすべてのイベントを受信済みです |
| 400 | `Last-Event-ID` ヘッダーが不正です |
| 404 | ストリームが存在しないか、期限切れです |
| 410 | 最後に受信したイベントはもう保持されていません。最初からやり直してください |
| 503 | ストアで障害が発生しました |

## 使う前に

- **クライアントにストリーム名を伝える前に**、`Streams::create` でストリームを作成してください。そうしないと、クライアントが先に到着して 404 が返される可能性があります。
- **ストリームを読み取れる相手を決めてください。** ハンドラーで確認するか、推測できない名前を使ってください。
- **Valkey を使う場合、待機中のクライアントはそれぞれ専用の接続を 1 つ使います。** サーバーの `maxclients` をそれに合わせて設定してください。
- **HTTP/2 を推奨します。** HTTP/1.1 では、ブラウザが許可する接続はサイトごとに 6 本で、開いているストリームは 1 つにつき 1 本を使います。

## フィーチャー

| フィーチャー | 追加されるもの |
|---|---|
| `axum-08` | [axum](https://crates.io/crates/axum) 0.8 向けの `LastEventId` とレスポンス |
| `valkey` | `Valkey`。[`redis`](https://crates.io/crates/redis) クレートを通じて、イベントを Valkey、または Redis 5 以降に保持します |

フィーチャーを有効にしない場合、イベントはメモリに保持され、`Follow::into_sse` で任意のフレームワーク向けのレスポンスボディを取得できます。Tokio ランタイムが必要です。

## サポートする最小の Rust バージョン

Rust 1.88 です。

## コントリビューション

バグ報告、アイデア、プルリクエストを歓迎します。まず [CONTRIBUTING.md](../CONTRIBUTING.md) をお読みください。質問には [Discussions](https://github.com/fernandodilland/sse-resume/discussions) をご利用ください。

## ライセンス

[sse-resume](https://github.com/fernandodilland/sse-resume) は [MIT ライセンス](../LICENSE)の下で公開されています。Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).

JavaScript 向けの [resumable-stream](https://github.com/vercel/resumable-stream) に着想を得ています。このプロジェクトは Valkey および Redis とは提携していません。
