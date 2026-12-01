# Anime Server

Anime Server is a browser video player backed by PostgreSQL media indexes and FFmpeg HLS caches. The page has four areas: video playback, danmaku controls, the indexed media list, and cache controls.

## Deployment

The container listens on port `8080`. The host port and media directory come from the project-root `.env` file. Mount the host media directory read-only and use the Docker named volume for generated HLS data.

| Host resource                            | Container resource | Purpose               |
| ---------------------------------------- | ------------------ | --------------------- |
| `MEDIA_DIR`                              | `/media`           | Read-only media files |
| Docker named volume `anime-server-cache` | `/cache`           | Persistent HLS cache  |

Copy `examples/.env.example` to `.env` and set at least:

```dotenv
PORT=15608
MEDIA_DIR=/absolute/path/to/videos
PG_HOST=127.0.0.1
PG_PORT=5432
PG_USER=anime_server
PG_PASSWORD=replace-with-secret
PG_DB=main
MEDIA_FOLDER_ID=qb
```

The service also accepts `DEFAULT_DARK_MODE`, process and FFmpeg budget variables, and `DANMAKU_*` display defaults. See [development and deployment](documents/development.md) for all settings. Never commit `.env`.

Run `docker compose up -d --build`. Only `/media` is bind-mounted. Recreating the container preserves caches in `anime-server-cache`; `docker compose down -v` removes that cache volume.

## Ownership and database

The bundled [`anime-tool`](anime-tool/README.md) owns media path discovery, full SHA-256 indexing, episode identification, and danmaku synchronization. Run its path and media indexing commands before expecting files to appear here. Anime Server does not scan or hash media and does not call DandanPlay.

The tool remains a separate Cargo project with its own lockfile and commands. From the repository root, set `MEDIA_FOLDERS` and the shared PostgreSQL variables in `.env`, then run:

```sh
cargo run --manifest-path anime-tool/Cargo.toml --bin path -- qb
cargo run --manifest-path anime-tool/Cargo.toml --bin media -- qb
```

The tool's `MEDIA_FOLDERS` entry for `qb` must refer to the same host media directory mounted as `MEDIA_DIR`, and `MEDIA_FOLDER_ID` must be `qb`. Replace `qb` consistently when using another folder ID. These commands modify the database; `path` also removes stale paths for the selected folder, so verify the directory and mount before running it. Tool commands read `.env` from the current working directory, not from the manifest directory. See the [tool command reference](anime-tool/docs/bin-programs.md) and [media configuration](anime-tool/docs/bin/media.md) for all settings.

Anime Server reads `public.path`, `public.path_file`, `public.media_file`, and `public.dandanplay_danmaku`. It updates only `watch_position` and the video, audio, and subtitle stream indexes in `media_file`. Episode IDs are read-only. The service performs no DDL or schema migration. See [database access](documents/database.md).

## Browser features

- The player is always visible in the page layout and supports HLS playback, seek, volume, fullscreen, and saved playback position.
- Danmaku can be loaded by entering an episode ID. `Load comments` and `Refresh comments` query PostgreSQL; display preferences are saved in browser `localStorage`.
- Media entries show their indexed path, SHA-256, file size, saved position, and read-only episode ID. Expanding an entry probes available streams and lets the user select a source.
- The cache area creates, plays, retries, and deletes HLS caches. Encoding progress is shown in each row without expanding it.

## Project layout

```text
backend/src/       Rust API, PostgreSQL repository, playback and cache services
backend/tests/     Rust unit-test modules and generated media fixtures
frontend/src/      TypeScript player, danmaku renderer, media and cache controls
documents/         API, database, architecture, development, and UI notes
anime-tool/        Media indexing, data synchronization, tools and documentation
```

## Documentation

- [Architecture](documents/architecture.md)
- [HTTP API](documents/api.md)
- [Database contract](documents/database.md)
- [Development and deployment](documents/development.md)
- [UI behavior](documents/ui.md)
