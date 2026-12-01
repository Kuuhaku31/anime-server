# PostgreSQL database contract

Anime Server connects to the existing PostgreSQL database using `PG_HOST`, `PG_PORT`, `PG_USER`, `PG_PASSWORD`, and `PG_DB`. Every media query is constrained by the IDs in `FOLDER_IDS`. The service validates required tables and columns at startup with read-only `SELECT ... LIMIT 0` queries. It never creates or migrates schema.

## Tables used

| Table | Use |
| --- | --- |
| `public.media_file` | SHA-256 identity, file size, read-only `ddp_epi_id`, playback position, and stream preferences |
| `public.path_file` | Join from `(folder_id, related_path)` to `file_sha256` |
| `public.path` | Indexed path and size within a folder |
| `public.dandanplay_danmaku` | Read-only danmaku records indexed by episode ID |

`media_file.file_sha256` is a 32-byte SHA-256 value. The API represents it as 64 lowercase hexadecimal characters. `pre16mib_md5` and `offset` are not read or modified. `ddp_epi_id` is read-only; `NULL` and `-1` are returned as no episode association.

Media paths are returned as `/media/<folder_id>/<related_path>`. The repository rejects unconfigured IDs, absolute paths, empty path components, `.` and `..`, backslashes, and NUL bytes. Before probing, playback, or retry, it canonicalizes the file, checks that the result remains below its own folder mount, and verifies that the file size matches both path and media index rows. Copies with the same hash are ordered by folder ID and relative path.

## Database operations

| Operation | SQL action | Entry point |
| --- | --- | --- |
| Validate media schema | `SELECT` | Startup |
| Validate danmaku schema | `SELECT` | Startup |
| List indexed media in the configured folder | `SELECT` | `GET /api/media` |
| Find media paths by SHA-256 | `SELECT` | Metadata and cache operations |
| Find one indexed path | `SELECT` | Add cache and save playback settings |
| Resolve cache sources in a batch | `SELECT` | `GET /api/cache` |
| Save playback position and stream choices | `UPDATE` | `PUT /api/media/configs` |
| Read ordered comments for an episode | `SELECT` | `GET /api/danmaku/{episode_id}` |

The only write updates exactly these four columns in one statement:

```sql
UPDATE public.media_file AS mf
SET watch_position = $3,
    video_stream_index = $4,
    audio_stream_index = $5,
    subtitle_stream_index = $6
FROM public.path AS p
JOIN public.path_file AS pf
  ON pf.folder_id = p.folder_id
 AND pf.related_path = p.related_path
WHERE p.folder_id = $1
  AND p.related_path = $2
  AND mf.file_sha256 = pf.file_sha256
RETURNING encode(mf.file_sha256, 'hex')
```

All parameters are bound values. The update never changes `ddp_epi_id`, `offset`, hashes, file sizes, paths, or danmaku. Missing or no-longer-indexed paths do not produce a successful update.

Danmaku reads select `appear_time`, `mode`, `color`, `user_id`, `cid`, and `content`, filter rows without an appearance time, and order by `(appear_time, cid)`. The response maps nullable text fields to empty strings and returns an array directly. Refresh means querying the database again; no local JSON cache or upstream DandanPlay request is involved.

## Prohibited operations

Anime Server must not issue `INSERT`, `DELETE`, `TRUNCATE`, DDL, grants, schema migrations, `COPY`, or maintenance commands. It must not update episode IDs or indexing fields, and it must not repair orphan rows. `anime-tool` is the index and danmaku data owner.

## Recommended runtime permissions

The shared account also serves tools and PostgREST, so its effective permissions must cover their requirements as well as `CONNECT`, schema `USAGE`, `SELECT` on the four tables above, and updates to playback settings. Review the shared-account risks and role switching in the [environment reference](../environment.md). Do not grant unnecessary permissions.

Never use production credentials for write tests. Run database integration checks only against a disposable PostgreSQL instance or isolated test database.
