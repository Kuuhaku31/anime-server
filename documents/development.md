# Development and deployment

## Environment

Copy `examples/.env.example` to the repository-root `.env`. Compose passes these values into the container; the application does not parse a `.env` file itself.

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `PORT` | Yes | - | Host port mapped to container port `8080` |
| `MEDIA_DIR` | Yes | - | Host directory mounted read-only at `/media` |
| `PG_HOST` | Yes | - | PostgreSQL host |
| `PG_PORT` | Yes | - | PostgreSQL TCP port |
| `PG_USER` | Yes | - | PostgreSQL role |
| `PG_PASSWORD` | Yes | - | PostgreSQL password |
| `PG_DB` | Yes | - | PostgreSQL database |
| `MEDIA_FOLDER_ID` | Yes | - | Indexed media folder, for example `qb` |
| `DEFAULT_DARK_MODE` | No | `true` | Default browser theme |
| `MAX_PROCESSES` | No | `2` | Process budget, valid range `2..16` |
| `FFMPEG_THREADS` | No | `2` | Per-cache FFmpeg thread request, valid range `1..32` |
| `MAX_TOTAL_FFMPEG_THREADS` | No | `16` | Shared FFmpeg thread budget, valid range `FFMPEG_THREADS..256` |
| `STARTUP_TIMEOUT_SECONDS` | No | `90` | Media subprocess startup timeout, valid range `10..600` |
| `DANMAKU_ENABLED` | No | `true` | Default Canvas visibility |
| `DANMAKU_FONT_SIZE` | No | `28` | Default font size in CSS pixels, valid range `12..72` |
| `DANMAKU_OUTLINE_WIDTH` | No | `1.5` | Default outline width, valid range `0..6` |
| `DANMAKU_OPACITY` | No | `0.9` | Default opacity, valid range `0.1..1` |
| `DANMAKU_DISPLAY_AREA_PERCENT` | No | `75` | Scrolling comment area, valid range `10..100` |
| `DANMAKU_TIME_OFFSET_SECONDS` | No | `0` | Playback-time offset, valid range `-120..120` |

All values are parsed and validated at startup. Missing required settings or invalid values stop startup. The password is not logged or returned through HTTP.

## Storage and startup

The only host bind mount is `${MEDIA_DIR}:/media:ro`. HLS caches live in Docker named volume `anime-server-cache:/cache`; there are no `/config` or `/data` mounts and no `config.json`.

The service listens on `0.0.0.0:8080`. Compose maps `${PORT}:8080`. Verify the deployment with:

```sh
docker compose config
docker compose up -d --build
docker compose ps
curl http://127.0.0.1:${PORT}/health
```

The bundled [anime-tool](../anime-tool/README.md) must populate the configured folder and media index before the browser list can return files. It also owns episode matching and danmaku ingestion. Anime Server startup performs only read-only schema validation. The tool runs separately from the service container and has its own Cargo manifest and lockfile.

From the repository root, configure the shared PostgreSQL variables and set `MEDIA_FOLDERS` to a JSON object mapping the `MEDIA_FOLDER_ID` to the same host directory as `MEDIA_DIR`, then run `cargo run --manifest-path anime-tool/Cargo.toml --bin path -- <folder_id>` followed by `cargo run --manifest-path anime-tool/Cargo.toml --bin media -- <folder_id>`. These commands write to PostgreSQL, and `path` deletes stale paths in the selected folder; confirm that the mount and ID are correct before running them. Tool commands read `.env` from the current working directory. See the [tool command reference](../anime-tool/docs/bin-programs.md) for authentication and other commands.

Recreating the container preserves the named volume. `docker compose down -v` removes named volumes and therefore deletes all HLS caches.

## Local checks

Run backend tests from `backend/`:

```sh
cargo test
cargo build
```

Run frontend checks from `frontend/`:

```sh
npm test
npm run build
```

The backend tests use generated local media for media-processing and cache behavior. PostgreSQL integration checks must use a disposable PostgreSQL instance or isolated test database. Never run write tests against the production database.

Build the container image with:

```sh
docker compose build
```

Inspect the effective mounts with `docker compose config`. The service must have one `/media:ro` host bind mount and one `/cache` named volume.

## Runtime credentials and privacy

Use a PostgreSQL role limited to `SELECT` on the four documented tables and column-level `UPDATE` on playback position and stream indexes. Do not grant DDL. Keep `.env` out of version control and use a deployment secret manager for production passwords.
