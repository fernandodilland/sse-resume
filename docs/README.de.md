# sse-resume

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · [Français](README.fr.md) · **Deutsch** · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![crates.io downloads](https://img.shields.io/crates/d/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![docs.rs](https://img.shields.io/docsrs/sse-resume?style=social&logo=docsdotrs)](https://docs.rs/sse-resume)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/sse-resume/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/sse-resume/actions/workflows/ci.yml)

Server-Sent Events, die Verbindungsabbrüche überstehen.

Wenn eine SSE-Verbindung abbricht, verbindet sich der Browser neu und sagt,
welches Event er zuletzt erhalten hat. Die meisten Server ignorieren das: Die
Events dazwischen gehen verloren, oder eine Antwort, deren Erzeugung eine Minute
gedauert hat, beginnt von vorn. `sse-resume` hält die Events eine Weile vor und
macht dort weiter, wo der Client aufgehört hat, selbst wenn er sich mit einem
anderen Server neu verbindet.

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

Im Browser ändert sich nichts: `new EventSource("/events/42")` genügt. Starte das
Beispiel [`chat`](../examples/chat.rs) und lade die Seite mitten in der Antwort neu,
um es in Aktion zu sehen.

## Worum es sich kümmert

- **Nichts geht verloren oder wird wiederholt.** Bereits gespeicherte und neue
  Events werden der Reihe nach und ohne Lücke dazwischen ausgeliefert.
- **Fehlende Events werden gemeldet.** War der Client zu lange weg, bekommt er
  ein `410 Gone` statt einer unvollständigen Antwort.
- **Es hat ein Ende.** Browser verbinden sich selbst nach dem letzten Event neu.
  Sie bekommen ein `204 No Content`, das ihnen sagt, dass sie aufhören sollen.
- **Verbindungen bleiben offen.** Nach jeweils 15 Sekunden ohne Events wird ein
  Kommentar gesendet, und nginx wird angewiesen, die Response nicht zu puffern.
- **Mehrere Clients** können demselben Stream folgen, zum Beispiel in zwei Tabs.

## Responses

| Status | Bedeutung |
|---|---|
| 200 | Events folgen |
| 204 | Der Client hat bereits alle |
| 400 | Der Header `Last-Event-ID` ist ungültig |
| 404 | Der Stream existiert nicht oder ist abgelaufen |
| 410 | Das zuletzt empfangene Event wird nicht mehr vorgehalten: von vorn beginnen |
| 503 | Der Store ist ausgefallen |

## Bevor du es verwendest

- **Erzeuge den Stream, bevor du dem Client seinen Namen nennst**, mit
  `Streams::create`. Sonst ist der Client womöglich zuerst da und bekommt ein
  404.
- **Lege fest, wer einen Stream lesen darf.** Prüfe das im Handler oder verwende
  Namen, die sich nicht erraten lassen.
- **Mit Valkey belegt jeder wartende Client eine eigene Verbindung.** Setze
  `maxclients` des Servers entsprechend.
- **Bevorzuge HTTP/2.** Über HTTP/1.1 erlauben Browser sechs Verbindungen pro
  Site, und jeder offene Stream belegt eine.

## Features

| Feature | Ergänzt |
|---|---|
| `axum-08` | `LastEventId` und Responses für [axum](https://crates.io/crates/axum) 0.8 |
| `valkey` | `Valkey`, das die Events in Valkey oder Redis 5 oder neuer speichert, über das Crate [`redis`](https://crates.io/crates/redis) |

Ohne Features werden die Events im Speicher gehalten, und `Follow::into_sse`
liefert dir den Body der Response für jedes beliebige Framework. Eine
Tokio-Runtime ist erforderlich.

## Minimal unterstützte Rust-Version

Rust 1.88.

## Mitwirken

Fehlerberichte, Ideen und Pull Requests sind willkommen. Lies zuerst
[CONTRIBUTING.md](../CONTRIBUTING.md) und nutze die
[Discussions](https://github.com/fernandodilland/sse-resume/discussions) für
Fragen.

## Lizenz

[sse-resume](https://github.com/fernandodilland/sse-resume) wird unter der
[MIT-Lizenz](../LICENSE) veröffentlicht.
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).

Inspiriert von [resumable-stream](https://github.com/vercel/resumable-stream) für
JavaScript. Dieses Projekt steht in keiner Verbindung zu Valkey oder Redis.
