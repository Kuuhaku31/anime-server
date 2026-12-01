# HTTP API

The browser and API share the same origin. Service configuration is read from process environment variables. PostgreSQL addresses and credentials are never returned by the API.

## Read-only configuration and media

### `GET /api/config`

Returns the dark-mode default, danmaku display defaults, and authorized `folder_ids`.

### `GET /api/media`

Returns indexed media in the configured `FOLDER_IDS`. Each item contains `file_id` as 64-character SHA-256 hex, `/media/<folder_id>/<related_path>` path, indexed `file_size`, saved playback `configs`, and a nullable read-only `episode_id`. The endpoint does not scan or probe files.

### `POST /api/media/index-task`

Starts one background scan-and-hash task for the requested authorized folder IDs.
The service scans all selected folders first, synchronizes paths and removes stale
path rows in a transaction, then calculates missing media hashes. The media mount
is read-only; PostgreSQL must allow the index writes described in
[`database.md`](database.md).

```json
{ "folder_ids": ["series", "movies"] }
```

Returns `202` with the task snapshot. Empty, duplicate, or unauthorized IDs return
`400`. Only one task can run in a service process. A repeated submission while a
task is active returns `409` with the existing task snapshot instead of starting
another worker.

### `GET /api/media/index-task`

Returns the current or most recently completed task snapshot, or `204` before any
task has been submitted in this process. Snapshots include the stage, current
logical path, selected folder IDs, start/end Unix timestamps, counters, bytes
read, and a bounded list of per-file failures.
Task state is memory-only and is lost on service restart.

### `DELETE /api/media/index-task/{task_id}`

Requests cancellation and returns the task snapshot. An unknown task ID returns
`404`. Cancellation is cooperative: directory traversal and hashing stop at
their next checkpoint. A path sync already committed before cancellation remains
in the database; an uncommitted database transaction is rolled back.

### `GET /api/media/{file_id}/metadata`

Finds indexed copies of the SHA-256 identity in stable path order, verifies a usable file and its size, and returns:

```json
{
  "metadata": {
    "duration": 120.5,
    "format": "matroska,webm",
    "video_streams": [],
    "audio_streams": [],
    "subtitle_streams": []
  },
  "configs": {
    "position": 32.5,
    "video_stream_index": 0,
    "audio_stream_index": 1,
    "subtitle_stream_index": null
  }
}
```

### `PUT /api/media/configs`

Atomically replaces playback position and all three stream choices for the currently indexed path.

```json
{
  "path": "/media/series/episode.mkv",
  "configs": {
    "position": 32.5,
    "video_stream_index": 0,
    "audio_stream_index": 1,
    "subtitle_stream_index": null
  }
}
```

The update does not modify episode associations or indexing fields. Invalid numeric values are rejected.

## Danmaku

### `GET /api/danmaku/{episode_id}`

Reads comments from `public.dandanplay_danmaku` for a positive episode ID and returns a JSON array ordered by appearance time and comment ID. Empty results return `[]`. Both Load and Refresh in the browser issue this query; Refresh does not call an upstream service or read a file cache.

Each item has `time`, `mode`, `color`, `sender`, `comment_id`, and `content`. `comment_id` is text to preserve large IDs.

## HLS cache

### `GET /api/cache`

Returns `{ "entries": [...] }` with current cache snapshots and resolved source paths. Batch source resolution only reads PostgreSQL.

### `POST /api/cache`

Creates or reuses a cache without changing the selected browser player.

```json
{
  "path": "/media/series/episode.mkv",
  "video_stream_index": 0,
  "audio_stream_index": 1,
  "subtitle_stream_index": null
}
```

The audio and subtitle fields may be omitted to inherit saved preferences or explicitly set to `null` to disable those streams.

### `GET /api/cache/{handle_id}`

Returns one cache snapshot without starting generation.

### `POST /api/cache/{handle_id}/retry`

Revalidates an indexed source and explicitly resumes or retries cache generation.

### `DELETE /api/cache/{handle_id}`

Stops cache writers and deletes the named-volume cache directory. This may interrupt other browsers using the same cache.

### `GET /playback/{handle_id}/{asset_name}`

Serves an allowlisted HLS playlist or segment from an existing cache. It never creates or resumes a cache.

## Health

### `GET /health`

Returns `{"status":"ok"}` when the HTTP server is available.

## Removed routes

There are no identify, episode-write, server-side danmaku-settings, upstream danmaku, or cache-stop routes. The index endpoints only scan and hash media paths; anime identification and danmaku ingestion remain `anime-tool` operations.

## Access control

The API has no built-in authentication. Protect the whole site and especially
`/api/media/index-task` with a trusted reverse proxy and access control. These
endpoints read every file under selected media mounts and modify PostgreSQL index
tables.
