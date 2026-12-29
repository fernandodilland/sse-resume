# sse-resume

[English](../README.md) · [Español](README.es.md) · **Português** · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![crates.io downloads](https://img.shields.io/crates/d/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![docs.rs](https://img.shields.io/docsrs/sse-resume?style=social&logo=docsdotrs)](https://docs.rs/sse-resume)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/sse-resume/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/sse-resume/actions/workflows/ci.yml)

Server-Sent Events que sobrevivem a reconexões.

Quando uma conexão SSE cai, o navegador reconecta e informa qual foi o último
evento que recebeu. A maioria dos servidores ignora isso: os eventos do
intervalo se perdem, ou uma resposta que levou um minuto para ser gerada começa
de novo. O `sse-resume` mantém os eventos por um tempo e continua de onde o
cliente parou, mesmo que ele reconecte a outro servidor.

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

Nada muda no navegador: `new EventSource("/events/42")` é suficiente. Execute o
exemplo [`chat`](../examples/chat.rs) e recarregue a página no meio da resposta
para vê-lo funcionando.

## Do que ele cuida

- **Nada se perde nem se repete.** Os eventos já guardados e os novos são
  entregues em ordem, sem lacunas entre eles.
- **Eventos ausentes são informados.** Se o cliente ficou fora por tempo demais,
  ele recebe um `410 Gone` em vez de uma resposta incompleta.
- **Ele termina.** Os navegadores reconectam mesmo depois do último evento. Eles
  recebem um `204 No Content`, que diz para pararem.
- **As conexões continuam abertas.** Um comentário é enviado a cada 15 segundos
  sem eventos, e o nginx é instruído a não fazer buffer da resposta.
- **Vários clientes** podem acompanhar o mesmo stream, por exemplo em duas abas.

## Respostas

| Status | Significado |
|---|---|
| 200 | Seguem os eventos |
| 204 | O cliente já tem todos eles |
| 400 | O cabeçalho `Last-Event-ID` não é válido |
| 404 | O stream não existe ou expirou |
| 410 | O último evento recebido não é mais mantido: comece de novo |
| 503 | O armazenamento falhou |

## Antes de usar

- **Crie o stream antes de informar o nome dele ao cliente**, com
  `Streams::create`. Caso contrário, o cliente pode chegar primeiro e receber um
  404.
- **Decida quem pode ler um stream.** Verifique isso no handler ou use nomes que
  não possam ser adivinhados.
- **Com o Valkey, cada cliente que espera usa uma conexão própria.** Configure o
  `maxclients` do servidor de acordo.
- **Prefira HTTP/2.** Em HTTP/1.1, os navegadores permitem seis conexões por
  site, e cada stream aberto ocupa uma.

## Features

| Feature | O que adiciona |
|---|---|
| `axum-08` | `LastEventId` e respostas para [axum](https://crates.io/crates/axum) 0.8 |
| `valkey` | `Valkey`, que mantém os eventos no Valkey ou no Redis 5 ou posterior, por meio do crate [`redis`](https://crates.io/crates/redis) |

Sem features, os eventos são mantidos em memória e `Follow::into_sse` entrega o
corpo da resposta para qualquer framework. Ele precisa de um runtime Tokio.

## Versão mínima de Rust suportada

Rust 1.88.

## Como contribuir

Relatos de bugs, ideias e pull requests são bem-vindos. Leia primeiro o
[CONTRIBUTING.md](../CONTRIBUTING.md) e use as
[Discussions](https://github.com/fernandodilland/sse-resume/discussions) para
perguntas.

## Licença

O [sse-resume](https://github.com/fernandodilland/sse-resume) é distribuído sob
a [licença MIT](../LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).

Inspirado no [resumable-stream](https://github.com/vercel/resumable-stream) para
JavaScript. Este projeto não é afiliado ao Valkey nem ao Redis.
