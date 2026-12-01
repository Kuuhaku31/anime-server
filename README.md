# Anime media workspace

This repository contains two browser services, a shared Rust library, and the command-line tools that index media and synchronize anime metadata.

```text
documents/                  Project, service, tool, and database documentation
examples/                   Shared environment example
library/                    Shared Rust library
tools/bin/                  Media indexing, metadata, danmaku, and data tools
servers/media_watch/        Browser player, Rust API, and HLS cache service
servers/view_watch/         Database view website and its PostgREST companion
```

The root Cargo workspace builds `library`, `tools`, and the media-watch backend while keeping all command names. Each server retains its own frontend and deployment image. The root Compose file starts both websites, PostgREST, and the media cache volume.

## Setup

Copy `examples/.env.example` to `.env` and `examples/compose.yml` to `compose.yml`. Configure PostgreSQL and matching media mounts as described in the [environment reference](documents/environment.md), then run `docker compose up -d --build`. The media player is published at `http://localhost:${MEDIA_WATCH_PORT}` and the view website at `http://localhost:${VIEW_WATCH_PORT}`. `watch-rest` is only accessible from the Compose network.

Before using the media player, populate the configured folder and SHA-256 index with the bundled tools. From the repository root:

```sh
cargo run --bin path -- qb
cargo run --bin media -- qb
```

These commands modify PostgreSQL. `path` also deletes stale paths for the selected folder, so confirm the mounted media directory and folder ID first. Tool options and operations are documented in [the tool reference](documents/tools/docs/bin-programs.md).

## Services and ownership

- `media_watch` reads indexed media and danmaku from PostgreSQL, updates playback position and selected streams, and creates persistent HLS caches. It does not scan files or call DandanPlay.
- `tools` and `library` handle media indexing, episode identification, danmaku synchronization, and shared data-processing features.
- `view_watch` provides the database view website through Nginx and PostgREST.

The detailed documentation is indexed in [`documents/README.md`](documents/README.md). Never commit `.env` or database credentials.
