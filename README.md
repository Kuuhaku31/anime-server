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

The root Cargo workspace contains `library`, `tools`, and the media-watch backend while keeping all command names.

## Setup

See [service build and deployment](documents/service-deployment.md) for both services and [environment variables](documents/environment.md) for configuration. Tool options and operations are documented in [the tool reference](documents/tools/docs/bin-programs.md).

## Services and ownership

- `media_watch` reads indexed media and danmaku from PostgreSQL, updates playback position and selected streams, and creates persistent HLS caches. It does not scan files or call DandanPlay.
- `tools` and `library` handle media indexing, episode identification, danmaku synchronization, and shared data-processing features.
- `view_watch` provides the database view website through Nginx and PostgREST.

The detailed documentation is indexed in [`documents/README.md`](documents/README.md). Never commit `.env` or database credentials.
