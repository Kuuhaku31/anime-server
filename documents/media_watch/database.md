# PostgreSQL database contract

Anime Server connects to the existing PostgreSQL database using `PG_HOST`, `PG_PORT`, `PG_USER`, `PG_PASSWORD`, and `PG_DB`. Every media query is constrained by `MEDIA_FOLDER_ID`. The service validates required tables and columns at startup with read-only `SELECT ... LIMIT 0` queries. It never creates or migrates schema.

## Tables used

| Table | Use |
| --- | --- |
| `public.media_file` | SHA-256 identity, file size, `ddp_epi_id`, playback position, and stream preferences |
| `public.path_file` | Join from `(folder_id, related_path)` to `file_sha256` |
| `public.path` | Indexed path and size within a folder |
| `public.dandanplay_danmaku` | Read and explicitly synchronize danmaku records indexed by episode ID |
| `public.dandanplay_episode`, `public.dandanplay_anime` | Read-only episode number, episode title, and season title |

`media_file.file_sha256` is a 32-byte SHA-256 value. The API represents it as 64 lowercase hexadecimal characters. The media index task reads and upserts `pre16mib_md5`, `file_size`, and `file_sha256`. `offset` is not read or modified. `NULL` and `-1` are returned as no episode association. Episode updates are shared by all paths with the same SHA-256.

Media paths are returned as `/media/<related_path>` and mapped to the configured `MEDIA_FOLDER_ID`. The repository rejects paths outside `/media`, empty path components, `.` and `..`, backslashes, and NUL bytes. Before probing, playback, or retry, it canonicalizes the file, checks that the result remains below `/media`, and verifies that the file size matches both path and media index rows. Copies with the same hash are ordered by relative path.

## Database operations

Service-owned queries are maintained in `servers/media_watch/backend/sql/`.
`backend/src/db.rs` embeds them at compile time with `include_str!` and retains
parameter binding and result mapping. The SQL files are application queries,
not schema migrations, and do not need to be deployed separately at runtime.

| Operation | SQL action | Entry point |
| --- | --- | --- |
| Validate media schema | `SELECT` | Startup |
| Validate danmaku schema | `SELECT` | Startup |
| List indexed media in the configured folder | `SELECT` | `GET /api/media` |
| Find media paths by SHA-256 | `SELECT` | Metadata and cache operations |
| Find one indexed path | `SELECT` | Add cache and save playback settings |
| Resolve cache sources in a batch | `SELECT` | `GET /api/cache` |
| Save playback position and stream choices | `UPDATE` | `PUT /api/media/configs` |
| Set or identify an episode association | `SELECT`, `UPDATE` | `PUT /api/media/{file_id}/episode`, `POST /api/media/{file_id}/identify` |
| Read ordered comments for an episode | `SELECT` | `GET /api/danmaku/{episode_id}` |
| Validate folder association, synchronize comments, and read saved results | `SELECT`, `INSERT`, `UPDATE` | `POST /api/danmaku/{episode_id}/refresh` |
| Synchronize scanned paths and remove stale paths | `INSERT`, `UPDATE`, `DELETE` | `POST /api/media/index-task` |
| Upsert path and media content hashes | `INSERT`, `UPDATE` | `POST /api/media/index-task` |

The playback-settings write updates exactly these four columns in one statement:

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

The index task also requires these database operations:

- `public.path`: insert and update `folder_id`, `related_path`, `file_size`,
  `edited_time`, `created_time`, and `update_time`; delete stale rows only for
  the configured folder ID. Existing foreign-key behavior removes dependent
  `path_file` records when stale paths are deleted.
- `public.path_file`: insert or update `(folder_id, related_path, file_sha256)`.
- `public.media_file`: insert or update `(file_sha256, pre16mib_md5, file_size)`.
  Existing episode associations, offset, watch position, and stream preferences
  are preserved by the upsert.

The scan transaction is committed before hash calculation begins. Hash records
are written in a separate transaction after per-file processing; a cancelled or
failed transaction is rolled back. Individual media read or validation failures
are isolated, while successful records are still committed.

Danmaku reads select `appear_time`, `mode`, `color`, `user_id`, `cid`, and `content`, filter rows without an appearance time, and order by `(appear_time, cid)`. The response maps nullable text fields to empty strings and returns an array directly. The database-refresh GET only queries PostgreSQL again; no local JSON cache or upstream Dandanplay request is involved.

The separate POST refresh operation requires an episode associated with media in
the configured folder. A blocking worker uses the same library as
`ddp-danmaku-db` to fetch and fully parse the response, then upsert
`ddp_epi_id`, `cid`, `appear_time`, `mode`, `color`, `user_id`, `content`,
`raw_p`, and `update_at` in a transaction. The conflict key is
`(ddp_epi_id, cid)`; an existing row updates its parsed fields, raw parameters,
content, and timestamp. Rows absent from the response are not deleted.
The runtime account needs `INSERT` and `UPDATE` for those writes in addition to
the existing read access. Successful commits are re-read through the regular
database query so both UI views display saved data, not an unsaved API response.
The danmaku table has no episode foreign key. Synchronization does not query
`dandanplay_episode` for existence and can save comments before local metadata
is available. HTTP refresh still requires a media association in the configured
folder; this is an authorization check, not an episode-metadata requirement.
Deleting episode metadata no longer cascades to danmaku records.

Episode updates modify only `ddp_epi_id` and require an authorized indexed
path. Online identification verifies the requested path still points to the
same content and the old association has not changed before writing. It does
not insert episode metadata; a left join leaves titles empty until metadata is
synchronized separately.
When the database enforces the `ddp_epi_id` foreign key, a new episode ID must
already exist in `dandanplay_episode`; otherwise the API reports an error and
the previous association remains unchanged.

The explicit media anime-refresh endpoint reuses `ddp_package` from the shared
library. It resolves `ddp_ani_id` from the saved episode's local metadata, or
derives it as `ddp_epi_id / 10000` when metadata is missing. It fetches the
complete package and verifies the returned anime ID and episode membership
before any writes. A single transaction upserts `dandanplay_anime` and
`dandanplay_episode`, including their `update_at` values. Historical episodes
not returned by the API are retained. Media associations, playback preferences,
and danmaku rows are unchanged. Required runtime permissions are listed in the
[service deployment guide](../service-deployment.md#数据库权限和迁移).

## Prohibited operations

Anime Server must not issue `TRUNCATE`, DDL, grants, schema migrations, `COPY`, or maintenance commands. It must not update unrelated index columns or repair orphan rows. The index task is limited to the explicit path and hash upserts above; danmaku and anime metadata writes are restricted to their explicit refresh endpoints. `anime-tool` remains available for batch metadata ingestion.

Runtime permissions and shared-account risks are covered in the
[service deployment guide](../service-deployment.md#数据库权限和迁移).
