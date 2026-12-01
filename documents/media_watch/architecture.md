# Architecture

Anime Server is a PostgreSQL-backed HLS playback service. It offers explicit media indexing, manual episode association, Dandanplay hash identification, and explicit online danmaku synchronization. Anime metadata ingestion remains an `anime-tool` operation.

## Runtime components

| Component | Responsibility |
| --- | --- |
| `AppConfigManager` | Parse and validate PostgreSQL, media-folder, process, and danmaku-default environment variables |
| `DatabaseManager` | Own the PostgreSQL pool, validate required schema with read-only queries, list indexed media, update playback and episode fields, and read danmaku |
| `ProcessManager` | Probe media, manage FFmpeg and ffprobe processes, serialize generation with playback preemption, and enforce resource budgets |
| `CacheManager` | Own HLS cache handles under `/cache/playback` and coordinate generation, pause, retry, deletion, and shutdown |
| `MediaIndexManager` | Run one cancellable scan-and-hash task on a blocking worker and retain its in-memory progress snapshot |
| `api` | Validate request values and connect browser routes to the repositories and managers |
| Browser frontend | Start indexing of the mounted folder, monitor tasks, select indexed media, manage HLS playback, draw Canvas danmaku, and control caches |

Managers are process-level `OnceLock` instances. Constructors receive dependencies explicitly. API handlers use getters from `services.rs`; managers do not look up other managers globally.

## Data flow

1. The browser starts a task without a request body. `MediaIndexManager` maps `MEDIA_FOLDER_ID` to `/media` and invokes the shared `anime-tool-library` scan and hash implementation on a blocking worker, updating `path`, `path_file`, and `media_file` in PostgreSQL.
2. The browser polls the task snapshot. After completion, the media list reloads complete `path JOIN path_file JOIN media_file` rows for `MEDIA_FOLDER_ID`.
3. The browser selects a media path and stream preferences. Anime Server confirms the path in PostgreSQL, checks the local file and its size, and probes the media.
4. The cache manager identifies a cache by SHA-256, actual stream indices, and cache contract version. FFmpeg publishes validated HLS segments under `/cache`.
5. The browser loads HLS resources using the opaque cache handle. Playback position and stream preferences are saved to the four permitted columns in `media_file`.
6. Media selection loads its associated episode comments from `dandanplay_danmaku`. The console can edit or identify the playing file's episode association through the existing media endpoints, then refresh the library and associated comments. Separate database-refresh and DDP-fetch-and-save buttons retrieve comments. The latter runs the shared `ddp_danmaku::sync_episode` implementation on a blocking worker, commits validated comments, then re-reads the saved array. The same browser result feeds the Canvas overlay and time-synchronized list.

## Ownership boundaries

- `anime-tool-library` owns the shared implementation for path scanning, path synchronization, and media hash calculation. The `path` and `media` CLI commands and Anime Server's index task use the same library logic.
- Anime Server's index task updates only its configured folder paths and their media hashes. `anime-tool` remains responsible for anime metadata synchronization.
- `anime-tool-library` owns the shared danmaku parsing and transactional upsert implementation. Both `ddp-danmaku-db` and the explicit online refresh endpoint use it. The HTTP handler validates the episode's media association in the configured folder before requesting Dandanplay.
- Explicit playback and episode operations update only `watch_position`, the three stream-index columns, and `ddp_epi_id`.
- User danmaku display preferences are stored in browser `localStorage`. Server defaults come from environment variables.
- The Docker named volume `anime-server-cache` owns persistent HLS cache files. `/media` is the only host directory bind mount.

## Cache identity and lifecycle

Cache handles are derived from the serialized ordered cache descriptor. It includes the full SHA-256 content ID, actual video/audio/subtitle stream indices, and `CACHE_VERSION`. Paths, playback positions, browser sessions, and runtime thread counts do not affect identity.

Cache phases are `loading`, `ready`, `running`, `failed`, `completed`, and the transient `stopping` phase during pause, deletion, or shutdown. An explicit pause cancels the queued or active generation, waits for all writers to exit, then returns to `ready` with a fresh cancellation channel. It preserves the published prefix and removes the job from the automatic queue. `GET` operations only inspect state. Resume is explicit through retry, build, or playback priority. Delete stops writers before removing the cache directory. A container recreation preserves the named volume; removing the volume deletes the cache.

The version string changes when the encoding or cache contract changes. Old incompatible cache descriptors are rejected and preserved for explicit operator cleanup rather than silently rewritten.

Cache generation uses one process-wide execution queue. Explicit playback
selection posts a priority request; the newest selection wins. A queued
preferred cache interrupts the current attempt, waits for encoder reaping and
temporary-file cleanup, then takes exclusive generation ownership. The old
task retains its original queue position and resumes from its published prefix
automatically. Cancellation for pause, deletion, or shutdown removes the task instead
of resuming it. Completed and failed tasks release the queue. A completed
selection does not interrupt an unrelated active generation task.

The service detects available CPU parallelism at startup, including limits
reported by the runtime, and uses that value for each generation's video
decoder, encoder, and filter thread settings. Only one generation runs at a
time, so background work does not compete for its encoding budget. Probing and
validation retain bounded process slots. Thread settings are hints, not CPU
utilization guarantees, and do not change cache identity.

## Paths and media safety

Database paths are relative to the configured folder. The repository rejects traversal components and invalid separators. Before media access, the service canonicalizes the path and verifies it remains under `/media`. It also checks the actual file size against both indexed sizes. Playback does not hash files again; hashing is explicit through the index task.

## Media index task

Only one task runs per process. Task progress and the most recent snapshot are
kept in memory, so a service restart loses task history. The scan phase completes
before stale paths are deleted inside a transaction. Hash workers use at most
eight threads, isolate per-file failures, and write successful hashes in a
separate transaction. Cancellation is cooperative and the service waits for the
worker to exit during graceful shutdown.
