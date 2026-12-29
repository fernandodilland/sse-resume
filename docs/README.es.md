# sse-resume

[English](../README.md) · **Español** · [Português](README.pt-BR.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![crates.io downloads](https://img.shields.io/crates/d/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![docs.rs](https://img.shields.io/docsrs/sse-resume?style=social&logo=docsdotrs)](https://docs.rs/sse-resume)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/sse-resume/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/sse-resume/actions/workflows/ci.yml)

Server-Sent Events que sobreviven a las reconexiones.

Cuando se cae una conexión SSE, el navegador se reconecta y dice cuál fue el
último evento que recibió. La mayoría de los servidores lo ignoran: los eventos
intermedios se pierden, o una respuesta que tardó un minuto en generarse vuelve a
empezar. `sse-resume` conserva los eventos por un tiempo y continúa donde se quedó
el cliente, aunque se reconecte a otro servidor.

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

No cambia nada en el navegador: basta con `new EventSource("/events/42")`. Ejecuta
el ejemplo [`chat`](../examples/chat.rs) y recarga la página a la mitad de la
respuesta para verlo funcionar.

## De qué se encarga

- **Nada se pierde ni se repite.** Los eventos ya guardados y los nuevos se
  entregan en orden, sin huecos entre ellos.
- **Los eventos faltantes se informan.** Si el cliente estuvo ausente demasiado
  tiempo, recibe un `410 Gone` en lugar de una respuesta incompleta.
- **Sí termina.** Los navegadores se reconectan incluso después del último evento.
  Reciben un `204 No Content`, que les indica que se detengan.
- **Las conexiones se mantienen abiertas.** Se envía un comentario cada 15
  segundos sin eventos, y se le indica a nginx que no almacene en búfer la
  respuesta.
- **Varios clientes** pueden seguir el mismo stream, por ejemplo en dos pestañas.

## Respuestas

| Estado | Significado |
|---|---|
| 200 | Siguen eventos |
| 204 | El cliente ya los tiene todos |
| 400 | El encabezado `Last-Event-ID` no es válido |
| 404 | El stream no existe o ya expiró |
| 410 | El último evento recibido ya no se conserva: empieza de nuevo |
| 503 | Falló el almacenamiento |

## Antes de usarlo

- **Crea el stream antes de decirle su nombre al cliente**, con `Streams::create`.
  De lo contrario, el cliente puede llegar primero y recibir un 404.
- **Decide quién puede leer un stream.** Compruébalo en el handler, o usa nombres
  que no se puedan adivinar.
- **Con Valkey, cada cliente que espera usa su propia conexión.** Configura el
  `maxclients` del servidor de acuerdo con eso.
- **Es preferible HTTP/2.** Con HTTP/1.1, los navegadores permiten seis
  conexiones por sitio, y cada stream abierto ocupa una.

## Opciones

| Opción | Agrega |
|---|---|
| `axum-08` | `LastEventId` y respuestas para [axum](https://crates.io/crates/axum) 0.8 |
| `valkey` | `Valkey`, que guarda los eventos en Valkey o Redis 5 o posterior, mediante la biblioteca [`redis`](https://crates.io/crates/redis) |

Sin opciones, los eventos se guardan en memoria y `Follow::into_sse` te da el
cuerpo de la respuesta para cualquier framework. Necesita un runtime de Tokio.

## Versión mínima de Rust

Rust 1.88.

## Cómo contribuir

Los reportes de errores, las ideas y los pull requests son bienvenidos. Primero
lee [CONTRIBUTING.md](../CONTRIBUTING.md), y usa
[Discussions](https://github.com/fernandodilland/sse-resume/discussions) para las preguntas.

## Licencia

[sse-resume](https://github.com/fernandodilland/sse-resume) se publica bajo la [licencia MIT](../LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).

Inspirado en [resumable-stream](https://github.com/vercel/resumable-stream) para
JavaScript. Este proyecto no tiene relación con Valkey ni con Redis.
