# Path-based database architecture

This document describes the path-based PostgreSQL schema and the `path`, `media`, and `qb` command boundaries. The migration is based on the `db` and `流程` pages in the approved Draw.io design. `music_path` and `music` are excluded.

## Address model

The database stores no local absolute paths. A file address consists of `folder_id` and `related_path`. `folder_id` selects a configured root, and `related_path` is a nonempty relative path that uses `/` separators. Leading or trailing slashes, `\`, empty segments, `.` segments, and `..` segments are invalid.

`MEDIA_FOLDERS` is a JSON object mapping stable IDs to local roots:

```env
MEDIA_FOLDERS='{"qb":"D:\\qb\\downloads","archive":"/mnt/archive/anime"}'
```

Folder IDs contain 1 to 64 ASCII letters, digits, underscores, or hyphens. Roots must be absolute. Windows drive paths are mapped to `/mnt/<drive>/...` under Linux/WSL.

## Core tables

### `path`

`path(folder_id, related_path, file_size, edited_time, created_time, update_time)` has a composite primary key on `(folder_id, related_path)`. `file_size` is nonnegative. `edited_time` and `created_time` are filesystem timestamps when available. `update_time` records the most recent successful discovery by a synchronizer.

### `path_file`

`path_file(folder_id, related_path, file_sha256)` uses the same composite key and cascades on deletion of its `path` row. `file_sha256` must be 32 bytes and is deliberately not a foreign key. This table is the authoritative hash mapping for a logical path.

### `media_file`

`media_file(file_sha256, pre16mib_md5, file_size, ddp_epi_id, offset, watch_position, video_stream_index, audio_stream_index, subtitle_stream_index)` is keyed by SHA-256. SHA-256 and MD5 must have 32 and 16 bytes respectively. `file_size` is positive. `ddp_epi_id` accepts NULL, positive values, and the `-1` no-match sentinel, with no cross-domain foreign key. Position values must be nonnegative and `offset` must be finite.

The old `file` table is removed. Its MD5 and byte count are stored on `media_file`. `postiton` is renamed to `watch_position`.

### Torrent tables

- `torrent` is keyed by 20-byte `torrent_hash_v1` and stores the original contents, title, and category.
- `torrent_file` is keyed by `(torrent_hash_v1, relative_path)`. It stores one nullable `file_size` and an optional 32-byte `file_sha256`. The torrent hash references `torrent`; the file hash deliberately has no foreign key.
- `in_qb` stores the current set of 20-byte qBittorrent hashes without a foreign key.
- The empty duplicate table `torrent_in_qb` is removed.

### Domain tables

Bangumi, Dandanplay, Mikan, `ids`, and `watch_episode` retain their existing business data. The Dandanplay episode and danmaku relationship uses `ON DELETE CASCADE`. Cross-domain IDs and the `media_file.ddp_epi_id` sentinel do not gain foreign keys. `mikan_rss.update_datetime` is non-null with a current-time default.

## Commands

### `path <folder_id...>`

`path` recursively scans every regular file in each selected folder. It does not filter extensions or calculate hashes. A complete scan upserts every discovered `path` row, including unchanged rows, to refresh `update_time`; it then deletes rows no longer present in that folder. Deleting a path cascades to its `path_file` row. Any scan error aborts before database writes, so an incomplete scan cannot delete data.

### `media <folder_id...>`

`media` does not scan directories and does not create or delete `path` rows. It queries `path LEFT JOIN path_file LEFT JOIN media_file` for selected folders and supported media extensions. Existing SHA-256 is reused. Missing SHA-256 triggers a full SHA-256 and prefix MD5 calculation; a missing MD5 triggers only the prefix MD5 calculation. Existing Dandanplay associations, offset, watch position, and stream indexes are preserved. A single file failure is reported without preventing other successful rows from being committed.

### `qb`

`qb` refreshes `in_qb`, upserts torrent metadata and file sizes, removes stale files within each refreshed torrent, and resolves file hashes. It reuses either saved hash. If Torrent File and Path File hashes conflict, Path File wins and Torrent File is corrected. If neither has a hash, qBittorrent reads the local file and computes SHA-256 only. Successfully accessed and mapped files upsert `path` and `path_file`. `qb` never writes `media_file` or computes MD5. File-level failures do not block other files.

The absolute address returned by qBittorrent is used only in process memory to resolve `folder_id` and `related_path`; it is never stored in PostgreSQL.

## Views and access

- `view_path_file` exposes logical path fields, filename, extension, timestamps, hash, and a database-generated OpenList URL.
- OpenList URLs retain the existing `https://files.kuuhaku.dedyn.io/d/yani-d/qb/downloads/` root and percent-encode each UTF-8 path byte while preserving `/`.
- `view_media_file` joins Media File data with all matching logical paths and related torrent, Mikan, and Dandanplay data.
- `view_watch` replaces the absolute path output with `file_folder_id` and `file_related_path`. The front end passes through `file_url` from the view.
- `view_watch_episode` keeps its existing 882-row semantics.
- `watch_user` retains the minimum SELECT and update permissions required by the watch application.

## Migration and rollback

The migration script is `database/migrations/20261130_path_based_storage.sql`. It has transactional preconditions for the audited database baseline and aborts on unexpected path or content-hash conflicts. It folds the 70 case-only download-root aliases, yielding 13374 logical paths and 12378 distinct hashes.

The migration was rehearsed on an isolated PostgreSQL 18.6 restore and applied to production `main`. Production verification confirmed 13374 `path` and `path_file` rows, 12378 distinct path hashes, 620 media records, 1823 torrents, 14598 torrent files, 796 qBittorrent snapshot hashes, and no path-hash foreign-key orphans. The old `file` and `torrent_in_qb` tables were removed, all views and watch permissions were verified, and PostgREST was notified to reload its schema. This migration is one-time; do not rerun it on the migrated database.

Before any future production schema change, save a custom-format `main` dump and PostgreSQL globals under `/mnt/C/bk`, generate SHA-256 checksums, verify the dump with `pg_restore --list`, stop all writers, and coordinate deployment of compatible binaries and the watch application.

For a complete rollback, restore the verified custom-format database dump and globals backup. A path-only rollback must use the generated path snapshot and is not safe if new paths were created after the snapshot without a reverse mapping.
