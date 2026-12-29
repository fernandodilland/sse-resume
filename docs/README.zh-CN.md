# sse-resume

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · **简体中文**

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![crates.io downloads](https://img.shields.io/crates/d/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![docs.rs](https://img.shields.io/docsrs/sse-resume?style=social&logo=docsdotrs)](https://docs.rs/sse-resume)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/sse-resume/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/sse-resume/actions/workflows/ci.yml)

断线重连后仍能续传的 Server-Sent Events。

当 SSE 连接中断时，浏览器会重新连接，并告知它最后收到的是哪个事件。大多数服务器会忽略这个信息：中间的事件丢失了，或者花了一分钟生成的回答要从头再来。`sse-resume` 将事件保留一段时间，并从客户端中断的地方继续，即使它重连到了另一台服务器。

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

浏览器端无需任何改动：`new EventSource("/events/42")` 就够了。运行 [`chat`](../examples/chat.rs) 示例，在回答进行到一半时刷新页面，即可看到效果。

## 它替你处理的事情

- **不丢失，不重复**。已保留的事件和新事件按顺序投递，两者之间没有缺口。
- **缺失事件会被报告**。如果客户端离开得太久，它会收到 `410 Gone`，而不是一个不完整的回答。
- **有明确的结束**。即使收到了最后一个事件，浏览器仍会重连。这时它们会收到 `204 No Content`，从而停止重连。
- **连接保持打开**。连续 15 秒没有事件时就发送一条注释，并告知 nginx 不要缓冲响应。
- **多个客户端**可以跟随同一个流，例如在两个标签页中。

## 响应

| 状态码 | 含义 |
|---|---|
| 200 | 随后是事件 |
| 204 | 客户端已经收到了全部事件 |
| 400 | `Last-Event-ID` 头无效 |
| 404 | 流不存在或已过期 |
| 410 | 最后收到的事件已不再保留：请从头开始 |
| 503 | 存储出错 |

## 使用之前

- **先创建流，再把它的名称告诉客户端**，使用 `Streams::create` 创建。否则客户端可能先到一步，得到 404。
- **决定谁可以读取某个流**。在处理函数中检查权限，或使用无法被猜到的名称。
- **使用 Valkey 时，每个处于等待状态的客户端都占用一个独立连接**。请相应地设置服务器的 `maxclients`。
- **优先使用 HTTP/2**。在 HTTP/1.1 上，浏览器对每个站点只允许六个连接，而每个打开的流占用一个。

## Features

| Feature | 添加的内容 |
|---|---|
| `axum-08` | 适用于 [axum](https://crates.io/crates/axum) 0.8 的 `LastEventId` 和响应 |
| `valkey` | `Valkey`，通过 [`redis`](https://crates.io/crates/redis) crate 将事件保存在 Valkey 或 Redis 5 及以上版本中 |

不启用任何 feature 时，事件保存在内存中，`Follow::into_sse` 为任意框架提供响应体。它需要 Tokio 运行时。

## 最低支持的 Rust 版本

Rust 1.88。

## 参与贡献

欢迎提交 bug 报告、想法和 pull request。请先阅读 [CONTRIBUTING.md](../CONTRIBUTING.md)，有问题请到 [Discussions](https://github.com/fernandodilland/sse-resume/discussions) 提问。

## 许可证

[sse-resume](https://github.com/fernandodilland/sse-resume) 基于 [MIT 许可证](../LICENSE)发布。Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland)。

灵感来自 JavaScript 的 [resumable-stream](https://github.com/vercel/resumable-stream)。本项目与 Valkey 或 Redis 没有任何关联。
