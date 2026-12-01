# Architecture

Anime Server is a PostgreSQL-backed HLS playback service. It does not own media discovery, content hashing, episode matching, or danmaku ingestion. Those jobs belong to `anime-tool`.

## Runtime components

| Component | Responsibility |
| --- | --- |
| `AppConfigManager` | Parse and validate PostgreSQL, media-folder, process, and danmaku-default environment variables |
| `DatabaseManager` | Own the PostgreSQL pool, validate required schema with read-only queries, list indexed media, update playback fields, and read danmaku |
| `ProcessManager` | Probe media, manage FFmpeg and ffprobe processes, and enforce resource budgets |
| `CacheManager` | Own HLS cache handles under `/cache/playback` and coordinate generation, retry, deletion, and shutdown |
| `api` | Validate request values and connect browser routes to the repositories and managers |
| Browser frontend | Select indexed media, manage HLS playback, draw Canvas danmaku, and control caches |

Managers are process-level `OnceLock` instances. Constructors receive dependencies explicitly. API handlers use getters from `services.rs`; managers do not look up other managers globally.

## Data flow

1. `anime-tool` indexes paths and full SHA-256 identities in PostgreSQL. Anime Server lists complete `path JOIN path_file JOIN media_file` rows for the IDs in `FOLDER_IDS`.
2. The browser selects a media path and stream preferences. Anime Server confirms the path in PostgreSQL, checks the local file and its size, and probes the media.
3. The cache manager identifies a cache by SHA-256, actual stream indices, and cache contract version. FFmpeg publishes validated HLS segments under `/cache`.
4. The browser loads HLS resources using the opaque cache handle. Playback position and stream preferences are saved to the four permitted columns in `media_file`.
5. The user enters an episode ID in the danmaku area. Anime Server reads ordered comments from `dandanplay_danmaku`; the same browser result feeds the Canvas overlay and time-synchronized list.

## Ownership boundaries

- `anime-tool` owns media scanning, file hashes, path associations, episode IDs, and danmaku synchronization.
- Anime Server reads those records and never attempts to repair or re-index them.
- Anime Server writes only `watch_position` and the three stream-index columns.
- User danmaku display preferences are stored in browser `localStorage`. Server defaults come from environment variables.
- The Docker named volume `anime-server-cache` owns persistent HLS cache files. `/media` is the only host directory bind mount.

## Cache identity and lifecycle

Cache handles are derived from the serialized ordered cache descriptor. It includes the full SHA-256 content ID, actual video/audio/subtitle stream indices, and `CACHE_VERSION`. Paths, playback positions, browser sessions, and runtime thread counts do not affect identity.

Cache phases are `loading`, `ready`, `running`, `failed`, `completed`, and the transient `stopping` phase during deletion or shutdown. `GET` operations only inspect state. Retry is explicit. Delete stops writers before removing the cache directory. A container recreation preserves the named volume; removing the volume deletes the cache.

The version string changes when the encoding or cache contract changes. Old incompatible cache descriptors are rejected and preserved for explicit operator cleanup rather than silently rewritten.

## Paths and media safety

Database paths are relative to the configured folder. The repository rejects traversal components and invalid separators. Before media access, the service canonicalizes the path and verifies it remains under `/media`. It also checks the actual file size against both indexed sizes. The service does not hash the file again.
