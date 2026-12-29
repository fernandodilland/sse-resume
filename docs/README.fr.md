# sse-resume

[English](../README.md) · [Español](README.es.md) · [Português](README.pt-BR.md) · **Français** · [Deutsch](README.de.md) · [日本語](README.ja.md) · [简体中文](README.zh-CN.md)

[![Software License](https://img.shields.io/badge/license-MIT-brightgreen.svg?style=social)](../LICENSE)
[![crates.io version](https://img.shields.io/crates/v/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![crates.io downloads](https://img.shields.io/crates/d/sse-resume?style=social&logo=rust)](https://crates.io/crates/sse-resume)
[![docs.rs](https://img.shields.io/docsrs/sse-resume?style=social&logo=docsdotrs)](https://docs.rs/sse-resume)
[![CI](https://img.shields.io/github/actions/workflow/status/fernandodilland/sse-resume/ci.yml?style=social&logo=githubactions&label=CI)](https://github.com/fernandodilland/sse-resume/actions/workflows/ci.yml)

Des Server-Sent Events qui survivent aux reconnexions.

Lorsqu'une connexion SSE est interrompue, le navigateur se reconnecte et indique
quel est le dernier événement qu'il a reçu. La plupart des serveurs l'ignorent :
les événements intermédiaires sont perdus, ou une réponse qui a mis une minute à
être générée recommence depuis le début. `sse-resume` conserve les événements
pendant un certain temps et reprend là où le client s'était arrêté, même s'il se
reconnecte à un autre serveur.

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

Rien ne change dans le navigateur : `new EventSource("/events/42")` suffit.
Exécutez l'exemple [`chat`](../examples/chat.rs) et rechargez la page au milieu de
la réponse pour le voir fonctionner.

## Ce qu'il prend en charge

- **Rien n'est perdu ni répété.** Les événements déjà conservés et les nouveaux
  sont livrés dans l'ordre, sans trou entre eux.
- **Les événements manquants sont signalés.** Si le client s'est absenté trop
  longtemps, il reçoit un `410 Gone` au lieu d'une réponse incomplète.
- **Le flux se termine.** Les navigateurs se reconnectent même après le dernier
  événement. Ils reçoivent un `204 No Content`, qui leur indique d'arrêter.
- **Les connexions restent ouvertes.** Un commentaire est envoyé toutes les 15
  secondes en l'absence d'événements, et il est demandé à nginx de ne pas mettre
  la réponse en tampon.
- **Plusieurs clients** peuvent suivre le même flux, par exemple dans deux
  onglets.

## Réponses

| Statut | Signification |
|---|---|
| 200 | Les événements suivent |
| 204 | Le client les a déjà tous |
| 400 | L'en-tête `Last-Event-ID` n'est pas valide |
| 404 | Le flux n'existe pas ou a expiré |
| 410 | Le dernier événement reçu n'est plus conservé : recommencez depuis le début |
| 503 | Le stockage a échoué |

## Avant de l'utiliser

- **Créez le flux avant de communiquer son nom au client**, avec
  `Streams::create`. Sinon, le client risque d'arriver le premier et de recevoir
  un 404.
- **Décidez qui peut lire un flux.** Vérifiez-le dans le handler, ou utilisez des
  noms impossibles à deviner.
- **Avec Valkey, chaque client en attente utilise sa propre connexion.**
  Configurez le `maxclients` du serveur en conséquence.
- **Préférez HTTP/2.** En HTTP/1.1, les navigateurs autorisent six connexions par
  site, et chaque flux ouvert en occupe une.

## Fonctionnalités

| Fonctionnalité | Ajoute |
|---|---|
| `axum-08` | `LastEventId` et les réponses pour [axum](https://crates.io/crates/axum) 0.8 |
| `valkey` | `Valkey`, qui conserve les événements dans Valkey ou Redis 5 ou ultérieur, au moyen de la crate [`redis`](https://crates.io/crates/redis) |

Sans fonctionnalités, les événements sont conservés en mémoire et
`Follow::into_sse` vous fournit le corps de la réponse pour n'importe quel
framework. Un runtime Tokio est nécessaire.

## Version minimale de Rust prise en charge

Rust 1.88.

## Contribuer

Les signalements de bugs, les idées et les pull requests sont les bienvenus.
Lisez d'abord [CONTRIBUTING.md](../CONTRIBUTING.md), et utilisez les
[Discussions](https://github.com/fernandodilland/sse-resume/discussions) pour vos
questions.

## Licence

[sse-resume](https://github.com/fernandodilland/sse-resume) est distribué sous la
[licence MIT](../LICENSE).
Copyright (c) 2026 [Fernando Dilland](https://github.com/fernandodilland).

Inspiré de [resumable-stream](https://github.com/vercel/resumable-stream) pour
JavaScript. Ce projet n'est pas affilié à Valkey ni à Redis.
