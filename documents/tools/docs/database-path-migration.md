# Path-based database architecture

This document describes the path-based PostgreSQL schema and the `path`, `media`, and `qb` command boundaries. The migration is based on the `db` and `流程` pages in the approved Draw.io design. `music_path` and `music` are excluded.

## Address model

The database stores no local absolute paths. A file address consists of `folder_id` and `related_path`. `folder_id` selects a configured root, and `related_path` is a nonempty relative path that uses `/` separators. Leading or trailing slashes, `\`, empty segments, `.` segments, and `..` segments are invalid.

`FOLDER_IDS` is a JSON object mapping stable IDs to local roots:

```env
FOLDER_IDS='{"qb":"D:\\qb\\downloads","archive":"/mnt/archive/anime"}'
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

Bangumi, Dandanplay, Mikan, `ids`, and `watch_episode` retain their existing business data. The historical migration used `ON DELETE CASCADE` for the episode-to-danmaku relationship; that danmaku foreign key has since been removed. Danmaku can now exist without local episode metadata and is not deleted when episode metadata is removed. Do not rerun the historical migration to change the current schema. Cross-domain IDs and the `media_file.ddp_epi_id` sentinel do not gain foreign keys. `mikan_rss.update_datetime` is non-null with a current-time default.

## Commands

- [`path`](bin/path.md) scans selected folders and synchronizes logical path records.
- [`media`](bin/media.md) indexes media records for selected folders without scanning directories.
- [`qb`](bin/qb.md) synchronizes the downloader snapshot and file hashes.

The absolute address returned by qBittorrent is used only in process memory to resolve `folder_id` and `related_path`; it is never stored in PostgreSQL.

## Views and access

- `view_path_file` exposes logical path fields, filename, extension, timestamps, hash, and a database-generated OpenList URL.
- OpenList URLs retain the existing `https://files.kuuhaku.dedyn.io/d/yani-d/qb/downloads/` root and percent-encode each UTF-8 path byte while preserving `/`.
- `view_media_file` joins Media File data with all matching logical paths and related torrent, Mikan, and Dandanplay data.
- `view_watch` replaces the absolute path output with `file_folder_id` and `file_related_path`. The front end passes through `file_url` from the view.
- `view_watch_episode` retains its existing episode and watch-record semantics.
- `watch_user` retains the minimum SELECT and update permissions required by the watch application.

## Migration and rollback

The migration script is `database/migrations/20261130_path_based_storage.sql`. It has transactional preconditions for the audited database baseline and aborts on unexpected path or content-hash conflicts. It folds the 70 case-only download-root aliases, yielding 13374 logical paths and 12378 distinct hashes.

The migration was rehearsed on an isolated PostgreSQL 18.6 restore and applied to production `main`. Immediately after migration, verification confirmed 13374 `path` and `path_file` rows, 12378 distinct path hashes, 620 media records, 1823 torrents, 14598 torrent files, 796 qBittorrent snapshot hashes, and no path-hash foreign-key orphans. Subsequent synchronization changes these counts. The old `file` and `torrent_in_qb` tables were removed, all views and watch permissions were verified, and PostgREST was notified to reload its schema. This migration is one-time; do not rerun it on the migrated database.

Before any future production schema change, save a custom-format `main` dump and PostgreSQL globals under `/mnt/C/bk`, generate SHA-256 checksums, verify the dump with `pg_restore --list`, stop all writers, and coordinate deployment of compatible binaries and the watch application.

For a complete rollback, restore the verified custom-format database dump and globals backup. A path-only rollback must use the generated path snapshot and is not safe if new paths were created after the snapshot without a reverse mapping.
