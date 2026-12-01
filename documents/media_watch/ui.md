# Browser UI

The page has four areas. The player remains visible in the desktop layout. Media selection and cache management stay to its right. On narrow screens the areas stack and the player remains available while browsing.

## 1. Video player

The media-row Play button creates or reuses a cache and starts playback when its
requested range is ready. Play in the cache area reuses an existing cache.
Both explicitly prioritize generation of the selected cache. Background
generation yields without deleting published segments and automatically resumes
after the preferred cache finishes. An incomplete ready cache resumes when
selected; a failed cache still requires Retry.
The player supports play/pause, stop, restart, seek, volume, mute, keyboard shortcuts, fullscreen, and in-page fullscreen fallback. The page saves watch position and stream preferences through the playback-config API.

The Canvas overlay follows the media timeline and remains visible in supported fullscreen modes. Playback failures remain in the player area and expose Retry.

## 2. Danmaku controls

The danmaku console includes a `ddp_epi_id` editor with `保存` and `文件识别`
for the current playing file. Saving a positive integer writes the association
to PostgreSQL; leaving the field empty clears it. Enter submits the editor.
Invalid values are rejected without a request. Identification calls the existing
DDP hash-matching endpoint and preserves the association when no exact match is
found. Both operations refresh the media list, including titles and same-content
copies. Changing the saved association reloads database comments for the list
and Canvas without restarting playback. These controls are disabled when no
indexed playing file is selected or an operation is pending. Late operation
feedback cannot replace another file's editor or comments after switching media.

The two comment-fetching buttons remain separate:

- `刷新数据库` re-reads the associated episode's saved comments from PostgreSQL without calling Dandanplay.
- `从 DDP 获取并保存` requests the complete episode comments from Dandanplay, saves them in a database transaction, and refreshes the list and Canvas from the database.

Both buttons use the current playing media's indexed episode ID and are disabled
when no episode is associated or a request is pending. Both the console editor
and media row editor persist associations. Selecting media automatically loads its associated
comments from the database without calling Dandanplay.
The loaded array feeds the Canvas overlay and ordered comment list. Changing
the association or selected media cancels the old browser request and clears
comments; late responses cannot replace the new media's list. Cancelling a
browser request does not undo a server-side database transaction. A failed
refresh preserves the previous list and displays a local error. The list shows
content, time, mode, color, sender, and comment ID.

The user can change Canvas visibility, font size, outline width, opacity, scrolling display area, and time offset. `Apply` changes the current page. `Save in browser` stores validated settings in `localStorage`. If browser storage is missing or invalid, the page uses environment defaults returned by `GET /api/config`.

The opacity number input uses a `0.1` step for its spinner and arrow keys,
within the existing `0.1..1` range.

## 3. Media indexing and files

`Scan media` beside `Refresh library` scans the single mounted folder, synchronizes
paths and removes stale path rows, then calculates missing media hashes. A compact
progress bar shows the active task, and `Cancel scan` requests a cooperative stop.
Failures are reported in the player error area. The browser restores the current
task after a page refresh and reloads the media list when the task ends.

The list contains only complete PostgreSQL index joins for the configured folder ID.
`Refresh library` re-reads the database; it does not scan files. Each row shows
the season title, episode number, and episode title as the primary text when an
episode ID is associated, with the filename shown secondarily. If local episode
metadata is missing, the ID is the primary text. Collapsed rows have the same
compact height and exactly two single-line text fields. Unassociated files show
the filename followed by `该文件未匹配到剧集`. Playback and technical details
are shown only after expansion.
Matched rows use green accents and unmatched rows use amber accents. These
colors remain distinct from the current playback highlight.
Each summary has a Play button that does not expand the row. It uses saved
stream preferences or server defaults and resumes the saved playback position.
Expanding a row allows saving a positive episode ID or clearing it with an empty
value, and offers online identification of that particular path. Failed or
unmatched recognition preserves the association. Changes apply to all paths
with the same SHA-256. Databases enforcing the episode foreign key require the
episode metadata to be synchronized before either operation can save that ID.
Expanding a row also
requests metadata on demand and shows duration, format, streams, SHA-256, and
file size.

Each expanded row also offers `刷新番剧信息`. It uses the saved episode ID,
not an unsaved draft, to refresh the parent anime package and upsert the anime
and all returned episodes. Local episode metadata need not exist beforehand.
The button is disabled without an association or while a row's episode operation
is pending. Success reloads the media list, updating titles for every affected
file without interrupting playback or discarding editor drafts. Errors are
shown in the row. Failed package validation or writes leave previous metadata
intact.

The user can select video, audio, and subtitle streams, then choose `添加到缓存`.
This immediately creates or reuses the cache with that row's current selections,
including explicitly disabled audio or subtitles. It does not start playback or
save playback preferences. Repeated clicks are disabled while the request is
pending; failures appear in the row. There is no separate cache-source selection
or second Add cache button. A missing local file or a file size that disagrees
with the index is reported instead of being silently re-indexed.

## 4. Cache controls

Each compact cache summary shows only the filename, a thin progress bar, and
one primary button styled like the media-row button. Long filenames truncate
without changing row height. Percentages, times, state, and resource details
are not shown as extra summary text; progress remains available in the bar's
tooltip and accessible label. Completed items keep their distinct success color.

An incomplete cache shows `启动生成` when ready or failed and `暂停生成` while
running, including queued jobs. Loading and stopping disable the button until
the transition finishes. Only completed caches show `Play`, which still requires
a valid source and published content. Primary actions never expand or collapse
the row, and pending operations prevent duplicate submissions. Existing playback
and the media-row Play action can still use an incomplete cache.

The cache area is smaller by default. Its compact header contains `Caches`,
the count, a short worker/thread summary, and Refresh. Detailed resource counts
remain in each cache's expanded view and the header's resource tooltip. `Hide caches` and
`Show caches` still toggle the area; hiding it also hides its separator.

Expanded details show the complete handle, SHA-256, cache version, stream choices, published time, resource use, and error diagnostics. They retain the `Delete cache` button without duplicating the summary's primary action. Pausing waits for process reaping and temporary-file cleanup, releases queue ownership, and keeps published segments playable. The task becomes ready and does not automatically rejoin the background queue. Starting generation resumes the same cache without overwriting its published prefix. Explicitly selecting or resuming media playback can also restart a ready cache. `Delete cache` requires confirmation and stops its writers before removing the cache.

Only one cache generation runs at a time and uses the detected available CPU
parallelism for decoder, encoder, and filter threads. A `running` row with zero
worker resources is queued or yielding to playback priority, not failed.
Worker and FFmpeg thread values are scheduler budgets, not CPU utilization.
A cache without a valid local source remains visible and can be deleted, but it
cannot be played or retried.

## Responsive layout

Drag the visible separators between the player and sidebar, video and comments,
or files and caches to resize those areas directly. The former cache Size slider
is removed. Each area retains enough space for its main content and controls;
video height is never dragged below its minimum. Dragging uses pointer capture,
so moving outside the separator does not lose the gesture. Releasing the pointer,
cancelling the gesture, or leaving the page saves the current layout.

Separators also support their corresponding arrow keys, moving by two percentage
points, or ten with Shift. Home and End select the allowed minimum and maximum.
Sizes and cache visibility are saved in browser `localStorage` and restored
after refresh. Existing saved cache-size and visibility preferences remain
compatible. Window changes clamp the applied sizes without discarding the
preferred proportions.

Below the desktop breakpoint the columns stack automatically and the column
separator is hidden. Comments and the two library panels remain vertically
resizable. Only the video frame stays pinned, so a tall comments area cannot
cover the library or its separator. Fullscreen hides the comments separator
with the comments area and restores the saved layout on exit.

Long paths, titles, and diagnostics wrap or truncate within their own rows. Each list scrolls independently. On small screens media and cache controls remain usable below the player. The player supports iOS in-page fullscreen so the web Canvas overlay is not lost in native video fullscreen.
