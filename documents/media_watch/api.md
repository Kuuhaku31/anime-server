# HTTP API

The browser and API share the same origin. Service configuration is read from process environment variables. PostgreSQL addresses and credentials are never returned by the API.

## Read-only configuration and media

### `GET /api/config`

Returns the dark-mode default and danmaku display defaults.

### `GET /api/media`

Returns indexed media for `MEDIA_FOLDER_ID`. Each item contains `file_id` as 64-character SHA-256 hex, `/media/<related_path>` path, indexed `file_size`, saved playback `configs`, nullable `episode_id`, `anime_title`, `episode_number`, and `episode_title`. Title fields are nullable when local Dandanplay metadata is missing. The endpoint does not scan or probe files.

### `PUT /api/media/{file_id}/episode`

Set the episode ID using `{ "episode_id": 123 }`, or clear it with
`{ "episode_id": null }`. The field is required and must be a positive
JavaScript-safe integer or null. Returns `204`; an invalid request returns `400`
and an unknown or unauthorized content ID returns `404`. The association belongs
to the SHA-256 identity and affects all copies of the same content. If the
database has an episode foreign key, the ID must already exist in local
Dandanplay metadata; otherwise the request returns `422`.

### `POST /api/media/{file_id}/identify`

Provide the specific authorized indexed copy as
`{ "path": "/media/series/episode.mkv" }`. The service sends its filename,
indexed first 16 MiB MD5, and size to Dandanplay using `hashOnly` matching.
It returns `{ "episode_id": 123 }` on a unique exact match and writes the ID,
or `{ "episode_id": null }` when unmatched without changing the existing ID.
API errors and invalid responses also leave the ID unchanged. A concurrent
association or path change returns `409`. The request requires configured
Dandanplay credentials and does not download local episode metadata or danmaku.
If the database enforces the episode foreign key, a matched episode must already
exist locally or the request returns `422` and preserves the association.

### `POST /api/media/{file_id}/anime/refresh`

Refreshes the complete anime package for the media's currently saved episode ID.
No request body is required. The SHA-256 identity must have an indexed path in
the configured folder. A missing or unauthorized media identity returns `404`;
an invalid identity returns `400`; a missing or invalid episode association
returns `422`. Unsaved editor text is not used.

The shared library first reads the episode's local `ddp_ani_id`. If the episode
metadata is absent, it derives the anime ID by integer division of `ddp_epi_id`
by `10000`. It always fetches a fresh DDP anime package, verifies the returned
anime ID and that its episode list includes the requested episode, then upserts
the anime and all returned episodes in one transaction. Historical episodes
absent from the response are retained. The operation does not change the media
association, playback configuration, or danmaku.

Success returns `{"anime_id":18319,"episode_count":12}`. Configuration, upstream,
validation, and database-write failures return `422` and are logged. Failed
transactions leave the previous metadata intact. The browser then reloads the
media list to display updated season and episode titles.

### `POST /api/media/index-task`

Starts one background scan-and-hash task for the mounted directory. No request
body is required. The service scans the directory, synchronizes paths and removes stale
path rows in a transaction, then calculates missing media hashes. The media mount
is read-only; PostgreSQL must allow the index writes described in
[`database.md`](database.md).

Returns `202` with the task snapshot. Only one task can run in a service process. A repeated submission while a
task is active returns `409` with the existing task snapshot instead of starting
another worker.

### `GET /api/media/index-task`

Returns the current or most recently completed task snapshot, or `204` before any
task has been submitted in this process. Snapshots include the stage, current
logical path, current folder ID, start/end Unix timestamps, counters, bytes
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

Reads comments from `public.dandanplay_danmaku` for a positive episode ID and returns a JSON array ordered by appearance time and comment ID. Empty results return `[]`. Automatic media selection and `刷新数据库` use this read-only query without calling Dandanplay or reading a file cache.

Each item has `time`, `mode`, `color`, `sender`, `comment_id`, and `content`. `comment_id` is text to preserve large IDs.

### `POST /api/danmaku/{episode_id}/refresh`

No request body. Requires a positive JavaScript-safe episode ID associated with
an indexed media file in the configured `MEDIA_FOLDER_ID`; an invalid ID returns
`400`, and a missing authorized association returns `404`.
Uses `ANIME_TOOL_APPID`, `ANIME_TOOL_APPSECRET`, `DANDANPLAY_API_BASE`, and
`REQUEST_TIMEOUT` to fetch the complete episode comments with `from=0`,
`withRelated=true`, and `chConvert=0`. The shared library validates the entire
response before upserting `(ddp_epi_id, cid)` in a single transaction. Comments
absent from the response are retained. Empty successful responses preserve
existing rows.

Local episode metadata is not required: the danmaku table has no episode foreign
key, and synchronization does not pre-check `dandanplay_episode`. The indexed
media association in `MEDIA_FOLDER_ID` remains required for authorization.

On success, queries PostgreSQL again and returns the same array format as GET.
Configuration, upstream, parsing, or write failures return `422` and are logged;
failed writes roll back, leaving previous comments intact. A post-commit read
failure returns `500` even though the transaction was saved. Aborting the
browser request does not guarantee cancellation of server-side synchronization.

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

### `POST /api/cache/{handle_id}/priority`

No request body. Validates the indexed source, makes this cache the process-wide
playback priority, and returns a cache snapshot. A ready or loading incomplete
cache is explicitly resumed with the same identity; failed caches still require
Retry. Completed caches need no generation and do not block queued work.

The browser sends this POST when selecting or resuming playback, before waiting
for an uncovered range. Priority requests are serialized with browser playback
actions so an obsolete action cannot send a later priority update.
The most recently processed selection wins across browsers.
Background generation is interrupted and reaped before the preferred task
starts. Published segments remain playable and unchanged. Waiting and preempted
tasks retain `running` phase but report zero worker resources; they resume
automatically in original queue order after the priority task completes,
fails, or is deleted. GET and HLS resource requests remain read-only.

### `POST /api/cache/{handle_id}/pause`

No request body. Cancels a running or queued generation and waits for encoder
reaping, private work-directory cleanup, and queue release. Returns a cache
snapshot in `ready` phase, or `completed` if generation finished concurrently.
Published playlists and segments are preserved and remain playable. Other
queued caches can proceed. Paused jobs do not rejoin the queue automatically;
retry, a new build of the same identity, or explicit playback priority resumes
them. Pausing does not require the source file to still exist.

An already ready, failed, or completed cache has no generation to pause and is
left unchanged. Loading or stopping returns `409`; an unknown handle returns
`404`. The server finishes the pause even if the HTTP caller disconnects.

### `DELETE /api/cache/{handle_id}`

Stops cache writers and deletes the named-volume cache directory. This may interrupt other browsers using the same cache.

### `GET /playback/{handle_id}/{asset_name}`

Serves an allowlisted HLS playlist or segment from an existing cache. It never creates or resumes a cache.

## Health

### `GET /health`

Returns `{"status":"ok"}` when the HTTP server is available.

## Removed routes

There are no server-side danmaku-settings or cache-stop routes.
The index endpoints only scan and hash media paths; anime metadata ingestion
remains an `anime-tool` operation. Online danmaku ingestion uses the explicit
POST refresh endpoint, never a GET.

## Access control

The API has no built-in authentication. Protect the whole site and especially
the media indexing, episode-write, and danmaku-refresh endpoints with a trusted
reverse proxy and access control. These endpoints can read media files, use
server-side Dandanplay credentials, and modify PostgreSQL tables.
