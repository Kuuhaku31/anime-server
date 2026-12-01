# HTTP API

The browser and API share the same origin. Service configuration is read from process environment variables. PostgreSQL addresses and credentials are never returned by the API.

## Read-only configuration and media

### `GET /api/config`

Returns the dark-mode default and danmaku display defaults.

### `GET /api/media`

Returns indexed media in the configured `FOLDER_IDS`. Each item contains `file_id` as 64-character SHA-256 hex, `/media/<folder_id>/<related_path>` path, indexed `file_size`, saved playback `configs`, and a nullable read-only `episode_id`. The endpoint does not scan or probe files.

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

There are no scan, rescan, identify, episode-write, server-side danmaku-settings, upstream danmaku, or cache-stop routes. Anime Server does not own those operations.
