# Version history

[한국어](CHANGELOG.md) | **English**

## 0.21.69 (2026-12-29)

- Fixed: Zip files locked with a Korean password by Bandizip and similar programs now open. The right password used to be reported as wrong.
- Note: For zip files you share, a password in English letters and numbers is safest, because programs store Korean passwords differently. A zip made here with a Korean password may not open in some other programs.

## 0.21.68 (2026-12-28)

### English

- Duplicate and photo checks now show the plan after collecting (step 1 prefix count, then step 2 content check up to a maximum), so the count growing at the step change is expected instead of looking like the time suddenly exploded.
- Progress and time left are based on bytes read, not file count. Speed counts only recent actual reading; cache hits no longer inflate it, the cache count is shown per step, and time left stays at estimating until there are enough samples.
- Added a minimum-size choice on the scope screen (All / 100KB and up / 1MB and up, default All). It applies to duplicate finder and photo cleanup and is shown in the result scope. Raising it makes whole-drive checks much faster because small files are most of the count.
- Cancelling a check now saves the hashes and photo fingerprints computed so far, and long checks save periodically, so the next check picks up where the last one stopped.
- Safety: right before sending exact duplicates to the Recycle Bin, the selected files and the files to keep are read again without the cache to confirm they are truly identical. Files that differ are excluded and reported, and the confirmation reopens with the remaining count. The re-check can be cancelled. Similar photos and cleanup candidates are visual choices, not identity claims, so they are not hash-checked; the basket is not deletion and is not re-checked.
- The Open location button now sits at the same height on every duplicate and photo card; badge rows and date lines have fixed height.
- Workers: SSD and unknown drives up to 4, network/HDD/USB up to 2, and candidates are read in path order so disk positions scatter less.
- Note: The built-in manual was updated together with this version.

### 한국어

- 중복·그림 검사는 수집이 끝나면 검사 계획(1단계 앞부분 개수 → 2단계 내용 비교 최대 개수)을 먼저 표시합니다. 단계가 바뀔 때 개수가 늘어나는 것이 예고된 일이라 남은 시간이 갑자기 폭증한 것처럼 보이지 않습니다.
- 진행률과 남은 시간은 개수가 아니라 읽은 용량 기준입니다. 속도는 최근 구간 실제 읽기만 세고, 캐시 적중은 속도를 부풀리지 않으며, 캐시 개수는 단계마다 따로 표시합니다. 표본이 적으면 남은 시간은 계산 중으로 표시합니다.
- 범위 화면에 크기 하한 선택지(전체·100KB 이상·1MB 이상, 기본 전체)를 넣었습니다. 중복 찾기와 그림 정리 모두에 적용되고 결과 범위에 표시됩니다. 작은 파일이 개수의 대부분이라 하한을 올리면 드라이브 전체 검사가 크게 빨라집니다.
- 검사를 취소해도 그때까지 계산한 해시·그림 지문을 저장하고, 긴 검사는 주기적으로 저장해 다음 검사가 이어받습니다.
- 안전: 완전히 같은 파일을 휴지통으로 보내기 직전에 선택 파일과 남길 파일을 캐시 없이 새로 읽어 정말 같은지 다시 확인합니다. 내용이 다르면 제외하고 알려 주며 남은 개수 확인창이 다시 열립니다. 재확인은 취소할 수 있습니다. 비슷한 그림·정리 후보는 눈으로 고른 것이라 해시로 따지지 않고, 바구니는 삭제가 아니라 재확인하지 않습니다.
- 위치 열기 버튼이 중복·그림 카드마다 같은 높이에 옵니다. 배지 줄과 날짜 줄 높이를 고정했습니다.
- 일꾼 수: SSD·알 수 없는 드라이브 최대 4개, 네트워크·HDD·USB 최대 2개로 읽고, 후보는 경로순으로 읽어 디스크 위치가 덜 흩어집니다.
- 참고: 사용설명서도 이번 버전과 함께 갱신했습니다.

## 0.21.67 (2026-12-28)

- Fixed: Button labels no longer clip at the top or bottom or look squeezed. Target, tab, choice, delete, overwrite, and settings buttons now use roomier height and line height that follow the font-size setting, labels never shrink, and the selection check sits in a fixed-width slot so spacing stays steady.
- Note: The built-in manual was updated together with this version.

## 0.21.66 (2026-12-28)

- Menu convenience: view mode, sort, panel count, preview, folder sizes, hidden files, file extensions, and theme are in the View menu; index, parallel processing, and the check cache toggles are in the Settings menu. Current values are checked, apply immediately, and stay in sync with the Settings window.
- Photo cleanup and duplicate checks now read in parallel automatically (local up to 4 workers, network up to 2), regardless of the parallel-processing setting. Exact duplicates and cleanup candidates appear first while similar photos continue in the background; progress shows stage, count, speed, and estimated time left.
- Added a check cache (Settings, on by default): path, size, and modified time with hashes/photo fingerprints are stored in scan-cache.txt in the settings folder, up to 50,000 entries, so unchanged files are not read again. It can be turned off or cleared. Large same-size files are filtered by a prefix hash before full hashing.
- Disk usage map: opens on the current folder, target can be switched to a selected folder, a picked folder, or a drive, with path, basis, total, and file count shown. Bar length is now the true share of the total. Folder bars drill inside, with breadcrumb, Back/Parent, and an expandable subtree. Cleanup candidates with reasons, dates, and safety grades, kind/size/age/search filters, partial-scan counts, and interim results were added. Nothing is selected by default.
- Choice popups (copy/move/delete/overwrite/cleanup) now use large box buttons: the chosen box is filled, bold, checked, and focus-bordered; confirm buttons name the action and dangerous actions are red; count, size, and representative paths are summarized. Arrow keys/Tab move, Enter runs, Esc cancels.
- Note: The built-in manual was updated together with this version.

## 0.21.65 (2026-12-28)

- Changed: File sizes are now shown with the familiar KB, MB, GB, and TB labels everywhere, including archive preview limits (video 512MB, audio 128MB) and photo-cleanup candidates (large photos 10MB or more). The underlying size calculations and limits are unchanged.
- Note: The built-in manual was updated together with this version.

## 0.21.64 (2026-12-28)

- Fixed: The archive media preview notice no longer overflows the preview box or overlaps the content below it. Temporary extraction, deletion timing, and the 512 MB video / 128 MB audio limits are now three short lines that wrap inside narrow previews; extraction progress, errors, and the subtitle notice use the same width limits.
- Note: The built-in manual was updated together with this version.

## 0.21.63 (2026-12-28)

- Added: Video and audio inside archives now play in the preview panel. The selected file is extracted to an app-only temporary folder, with progress and cancel, and the temporary file is deleted when another file is chosen, preview closes, or the app quits. Leftovers from an abnormal exit are cleaned on the next start.
- Added (limits): Temporary extraction is limited to 512 MB for video and 128 MB for audio. Larger files are not extracted; the preview shows the file size and limit. Both declared and actual extracted sizes are checked.
- Added: Same-name subtitles inside the archive are extracted together and shown as one line. Encrypted archives use the password already entered for that archive; without a password, playback does not start and the reason is shown.
- Note: The built-in manual was updated together with this version.

## 0.21.62 (2026-12-28)

- Fixed (safety): Duplicate finder and photo cleanup no longer select everything except the keeper by default. A check now finishes with nothing selected; press Select recommendations to select the rest.
- Added (safety): Sending duplicates or photos to the Recycle Bin first opens a confirmation showing the exact count, total size, check scope, and sample paths. Sending 100 or more items also requires typing the count. Each group has a separate This group only button.
- Fixed: Job history details now show the untruncated error, succeeded/failed/cancelled counts, and the failed-file list, with Copy full error. Retry requires a confirmation because file state may have changed.
- Added: Check scope now includes Pick a folder yourself through the Windows folder picker. Current folder and folder selected in the list show their real paths, removing ambiguity.
- Fixed: Cancelling a duplicate or photo check returns to the Tools title and tool cards with a fixed-height notice, instead of leaving the photo-cleanup title over the cards with a misaligned Cancelled box.
- Note: Ordinary Recycle Bin moves do not show a second Windows confirmation after the app confirmation. The Windows progress window may still appear, and a file that cannot go to the Recycle Bin may trigger a Windows permanent-delete question; cancel there if unsure.

## 0.21.61 (2026-12-28)

- Added: A built-in user manual (Help > User manual, or Ctrl+K and search "manual"). It has a table of contents, full-text search, a version display, and dark/light support, and covers recent features in detail: video/audio preview with subtitles, search preview, basket, command palette, video thumbnails, folder sizes/disk usage/large files, job history/redo/queue, labels/tags/saved searches/flat list/new columns, duplicate finder, photo cleanup, and scan scope choice, plus basic navigation, search, archives, preview, and shortcuts.
- Added: The manual source lives in `docs/manual/` (Korean and English) and is embedded in the build, so the manual updates together with the app version. Tests enforce the link: the manual version must match the Cargo version, every menu action must be documented, documented actions must exist, the Korean and English manuals must match, referenced images must exist and be embedded, and the changelog must carry the current version. Adding a feature without updating the manual now fails tests.
- Added: Existing mockup images are included under `docs/manual/images/` and labeled as mockups, not real screenshots, both in the manual text and in the app. `docs/manual/CAPTURE-CHECKLIST.md` defines real-capture file naming (`<section>-<dark|light>-<version>.png`), the scene list, and a privacy checklist; user screenshots with personal paths or document titles are never put into the manual.
- Note: Japanese and Chinese manual window strings are translated, but the body still shows in English for now. Including the manual Markdown and images in the release zip needs one packaging line in `.github/workflows/release.yml`, which the repository owner must add because the Muse GitHub app cannot push workflow files; until then the built-in manual is the reference.

## 0.21.60 (2026-12-28)

- Fixed: Duplicate finding and photo cleanup no longer appear to do nothing. Opening either tool closes the disk-usage popup that could cover the tools window, brings the scope screen to the front, and shows a clear busy notice with Cancel inside the same window when another tool job is already running.
- Added: A scope choice before duplicate and photo checks: current folder, selected folder when one is selected, whole current drive, or all fixed drives. Whole-drive checks exclude Windows, Program Files, AppData, and other system folders, and the result header states the scope, roots, whether indexed files or a direct scan were used, and what was excluded. A Change scope button is available on results.
- Improved: Whole-drive checks use indexed files to collect candidates quickly when the index covers the chosen drives; otherwise they scan directly in the background with progress and cancel. Duplicate scanning counts sizes first and only collects same-size candidates, so it does not hold every path in memory. Empty results now show how many files or photos were checked, the scope, why nothing was found, and buttons for a wider scope.
- Fixed: Disk usage map bars no longer collapse into unnamed lines. Each bar keeps its height and shows the item name, full path, size, and percentage of the total in both dark and light themes.

## 0.21.59 (2026-12-28)

- Improved: Large folders, list filters, tag/label search, photo cleanup, thumbnails, and startup now avoid repeated work measured in the VM. Folder reading no longer stats or read-links every regular file, filters parse their pattern once, tag-only search does not build a path for every indexed item, old index searches stop when the query changes, similar-photo grouping compares only hash-bucket candidates, image thumbnails decode at most four at a time, and startup reads settings and panel folders once.

## 0.21.58 (2026-12-28)

- Added: Photo cleanup mode with no setup. Open it from Tools, the command palette, or the tools window card; it checks the selected folder or the current folder, including subfolders, with progress and cancel. Exact duplicate photos are shown first as thumbnail groups, reusing the duplicate recommendation and selection rules: one keeper is recommended with a plain-language reason and the rest are selected by default, while at least one file in each group must remain.
- Added: Similar-photo candidates are shown separately using a lightweight perceptual hash. Resized or slightly edited photos are never selected automatically; the user must check them visually and choose, and the last photo in a similar group cannot be selected. Similar checking is capped at 6,000 representative photos and the screen says when that cap applies.
- Added: Cleanup candidates for large photos (10 MB or more), old photos (3 years or more), copy-style names, and temp/download folders. They are not selected automatically, can be selected by category, and selected photos from all sections can be added to the basket or queued for the Recycle Bin. Nothing is permanently deleted; the existing job queue, job history, and undo are reused. The summary shows checked photos, exact groups, similar groups, cleanup candidates, selected count, and selected size.

## 0.21.57 (2026-12-28)

- Improved: Duplicate finding now shows each duplicate group as cards with image or video thumbnails side by side; other files show their icon. Each card shows the name, size, modified date, folder path, and an Open location button. Only the first 40 groups are rendered at first, with a Show more button, so thumbnails are made only for visible groups.
- Improved: One file in each group is recommended to keep, with a plain-language reason such as not having a copy-style name, being outside temp/download folders, being closer to the checked folder, looking like the older original, or having the shortest path. The other files are selected by default, but at least one file in every group must remain. Apply recommendations or clear selection for all groups or one group, and see the selected count and size update immediately.
- Improved: Selected duplicates can be added to the basket or queued for the Recycle Bin. Nothing is permanently deleted; the existing job queue, job history, and undo are reused. Scanning shows checked-file and same-size comparison counts and can be cancelled without freezing the window.

## 0.21.56 (2026-12-28)

- Added: Color labels and text tags for files and folders. Select items and use Tools > Labels & tags, the right-click menu, or the search overlay button. Label dots and a Tags column distinguish items in lists and search results. Search with `tag:work`, `label:red`, or combine them with existing conditions such as `tag:work ext:mp4;mkv`. Records are capped at 20,000 and saved by path in this PC's app settings, not inside the file or NTFS alternate data. Renaming or moving inside R.S AllDir carries the record, including records below a moved folder; copies, moves or renames outside the app, and other PCs do not. Records are not silently deleted when a path disappears, so they reappear if a file returns to the original path. This also lets tagged NAS, FAT, or cloud-sync paths be found by tag even when they are not in the name index, as long as the same path still exists.
- Added: Saved searches and frequent-search presets. Save the current query with a name from the search overlay, reopen or delete it there, in the separate search window, or from the command palette. Scope, kind chips, and the document-content switch are saved too, up to 100 searches, and they survive restart. Presets cover videos from the last 7 days (`date:last7d`), files over 100 MB, and document-content search.
- Added: A flat subfolder list for the current real folder (View > Show subfolders in one list). Everything below the folder is shown in one details list with relative paths, optional grouping by date, type, or size, progress, cancel, and caps of 20,000 shown items / 300,000 visited items. Link folders are not followed, so cycles cannot trap the scan. This is separate from search, which finds by condition, and from the list filter, which narrows the current list by name.
- Added: Date created, Link target, Attributes, and Tags columns. Each can be shown or hidden in Settings, sorted from its header, resized from its right boundary, and keeps its width per panel. In a narrow panel they hide before the older columns so name, size, and modified date stay readable. Video duration and resolution columns were not added: duration already appears on visible video thumbnails, and probing every list row for resolution could slow scrolling.

## 0.21.55 (2026-12-28)

- Added: A sequential job queue for copy, move, delete, archive creation, and extraction. Queue several large jobs and they run one at a time; the status line shows progress and the waiting count. Waiting jobs can be cancelled, the current copy/move/delete can be cancelled, and failed or partly finished jobs can be retried from history. Name conflicts and archive passwords are asked when the job reaches the front, so later jobs do not jump ahead.
- Added: Job history in a bottom-right popup. The latest 100 jobs are kept in memory only, with state, item count, representative file, and a plain-language result. Nothing is written to a log file, and archive passwords are never kept for retry.
- Added: Redo with Ctrl+Y or Edit > Redo. Undoing copy, move, rename, batch rename, or Recycle Bin move can be redone; if the destination name now exists, the existing conflict policy or dialog is used instead of silently overwriting. Permanent delete still cannot be undone or redone.

## 0.21.54 (2026-12-28)

- Added: Folder sizes now use the index when it is ready. Visible folders are totaled in one index pass without storing a sum for every folder, marked with a small dot and tooltip, and F5 recalculates them. When the index is unavailable, still scanning, or excludes the folder, the previous background calculation is used.
- Added: A disk usage map for the selected drive or folder. Large top-level folders and files are shown as proportional bars and a list; clicking a bar opens that folder. The index is used when ready, otherwise a cancellable background scan shows progress. This view never deletes anything.
- Added: A large-files list for the current folder or drive, separate from the `size:` search condition. It shows the top 100 files with size, path, and modified date, and can open the file location or add a file to the basket.

## 0.21.53 (2026-12-28)

- Added: A basket for collecting files from different folders, panels, and search results. Press Ctrl+B to add the selection and Ctrl+Shift+B or the status-line basket button to open it. It shows the item count and total size, survives restart, removes duplicates, warns about missing files before a batch action, and can copy/move to the other panel or current folder, archive, or send everything to the Recycle Bin using the existing conflict policy. No left sidebar is added.
- Added: A command palette on Ctrl+K. Search existing menu, tool, settings, favorite, recent-folder, workspace, and user commands by Korean name, English name, or Korean initials; use ↑↓ and Enter to run, Esc to close. Recent commands are kept at the top.
- Added: Video thumbnails with duration badges in grid view, the in-app search overlay, and the separate search window. Only visible items are processed, at most two at a time, using one muted Media Foundation frame. Network paths are skipped and failures fall back to the normal icon.

## 0.21.52 (2026-12-28)

- Fixed: Video and audio now play in search previews too, both in the in-app search overlay and the separate search window. The same play/pause, seek, ±10 seconds, volume, mute, and same-name SRT/VTT subtitle controls are available inside the preview area, so a found file can be checked without opening another program. Starting playback in one preview pauses the other, and changing the query or selection stops the previous sound.

## 0.21.51 (2026-12-28)

- Fixed: After choosing overwrite in R.S AllDir, Windows no longer shows its own replace/skip dialog again for copy, move, or archive extraction. The Windows progress window, administrator elevation prompt, and permanent-delete warning when the Recycle Bin cannot be used remain.
- Fixed: “Replace only if newer” now checks files inside merged folders one by one, so an older inner file is not overwritten just because its folder overlaps. Extracting without a folder now follows the same conflict setting and in-app dialog.

- Fixed: Name, date modified, type, and size columns can each be resized from their right boundary; dragging right widens the column on the left. Headers and cells are clipped with an ellipsis instead of overlapping, and minimum widths keep the date readable.

## 0.21.50 (2026-12-28)

- Added: Video and audio preview inside the main preview panel, using only Windows' built-in Media Foundation. Play/pause, seek, ±10 seconds, volume and mute are included; autoplay is off by default. A same-name external `.srt` or `.vtt` subtitle is shown as one line in the panel. No separate player window, codec pack, FFmpeg or libVLC is added.

## 0.21.49 (2026-12-25)

- Fixed: In the English UI, backslashes in paths were drawn as the won sign (for example `R:₩Backup₩`). The English UI now uses Segoe UI, so they show as `\`.

## 0.21.48 (2026-12-25)

- Fixed: In icon view, the "This PC" screen was broken: the drive list was cut off on the left and drive names were hidden. It now shows as a normal list.

## 0.21.47 (2026-12-24)

- Changed: Column widths (date modified, type, size) are now kept separately for each panel. Resizing a column in one panel no longer moves the others. Your current widths carry over to every panel.

## 0.21.46 (2026-12-24)

- Fixed: The screen could freeze after minimizing the window, leaving the program running but nothing visibly reacting to clicks. It happened when Windows reported the minimize twice in a row.

## 0.21.45 (2026-12-23)

- Fixed: Taking items out of an archive did not ask about existing names and silently made `name (1)`. It now follows the conflict setting like a normal copy (skip, keep both, overwrite).
- Fixed: Copy (Ctrl+C, the Copy button) did not work inside an archive. You can now copy there and paste into another panel or Windows Explorer.
- Fixed: Dropping archive items onto another archive did nothing. It now says why it cannot be done.
- Fixed: Extracting from an encrypted archive before entering its password now asks for the password.

## 0.21.44 (2026-12-23)

Changed
- The delete confirmation is much easier to notice. Permanent delete has a red banner with a warning sign and a solid red confirm button, the file names sit in their own box, and the window around it is darker. The dialog for deleting inside an archive looks the same
- Every centered dialog (compress, new folder, name conflicts, delete) now dims the window behind it the same way. The compress dialog did not stand out before
- Right-click menu: "New & rename" and the extra "New" at the bottom are one "New" submenu now (it includes New folder), and "Rename" and "Batch rename" are shown directly instead of inside a submenu

## 0.21.43 (2026-12-22)

Fixed
- Split archives could not be opened ("invalid Zip archive: Could not find EOCD"). Parts named `name.zip.001`, `name.7z.001`, plain `name.001`, and the old `name.z01` + `name.zip` form now open from any part: the parts are read as one continuous file in place, without joining them into a temporary file. Listing, preview, and extraction work; editing inside a split archive is refused as read-only, and a missing part is reported by name
- F5 copied to the other panel instead of refreshing, so trying to refresh made stray copies. Refresh is now F5 like Windows (Ctrl+R also still works), and copy/move to the other panel moved to Ctrl+F5 / Ctrl+F6. Menu labels, help, and the README follow; keys you customized yourself are kept
- Turning search off or closing it dropped CPU but never returned memory. Candidates are now collected as index numbers and only turned into paths after selection, folder-walk candidates keep only the most recent ones up to the limit, and ending/turning off search, closing the search window, or turning the content index off clears results and cache and returns the working set to Windows
- Settings > About & updates now shows memory usage with a "Return memory" button and a "Memory diagnostic log" switch. With the log on, each return appends before/after usage to `memory-log.txt` in the settings folder (restarting at 256KB). Icon, type-name, and image-size caches also shrink their capacity when cleared. Other habitual holders are all capped: thumbnails 512/32MB, icons and type names 512, document text cache 5,000/32MB, image sizes 128
- Document content search read at most 5,000 files but never said so, and it took them in index order, so it searched one end of the drive. There is no separate content index (the Settings option is a cache of text already read), so candidates must be read one by one. They are now taken most-recently-modified first, and when the 5,000 limit cuts candidates off, the status line says so with the candidate count

## 0.21.42 (2026-12-22)

### English

Fixed
- Memory kept creeping up with a large index (1.14 million entries). Measured, the index itself is about 56MB (48 bytes per entry), but three things made the process hold much more: saving the index cache cloned the whole index every minute (a second ~56MB that the heap then kept), the index storage doubled its capacity when it grew (tens of MB of empty space), and compaction rebuilt a fresh index alongside the old one. The cache is now written in place under a read lock, storage grows by an eighth instead of doubling, shrinking keeps a little headroom so the next new file does not trigger a big regrowth, and compaction now happens in place. The per-file type-name cache also had no limit and is now capped like the icon cache

### 한국어

고친 것
- 색인이 클 때(114만 개) 메모리가 점점 올라갔습니다. 실측하면 색인 자체는 약 56MB(항목당 48바이트)인데, 세 가지가 그보다 훨씬 많이 붙잡고 있었습니다. 색인 캐시를 저장할 때마다(1분 간격) 색인 전체를 복제했고(또 다른 약 56MB를 힙이 계속 붙잡음), 색인 저장 공간은 자랄 때 두 배로 늘어 수십 MB 빈자리가 남았고, 정리는 옛 색인 옆에 새 색인을 통째로 만들었습니다. 이제 캐시는 읽기 잠금을 잡고 그 자리에서 쓰고, 저장 공간은 두 배가 아니라 1/8씩 자라며, 줄일 때 조금 여유를 남겨 새 파일 하나에 크게 다시 자라지 않고, 정리는 제자리에서 합니다. 파일마다 쌓이던 유형 이름 캐시에도 아이콘 캐시와 같은 상한을 뒀습니다

## 0.21.41 (2026-12-21)

### English

Added
- Parallel processing option (Settings > Explore > Tools, "Parallel processing (recommended for powerful PCs)", off by default). When on, archive extraction (zip entries, several archives, several selected entries) and document content search are split across up to 8 CPU cores. Measured on a shared 4-core VM: extracting a 24-entry zip 839ms to 649ms, content search over 300 documents 1.19s to 0.80s. Thumbnails already ran in parallel in the background (24 photos 1.50s sequential vs 1.11s parallel in the same test), so they are unchanged. 7z extraction stays sequential because of its solid blocks. On older PCs or HDDs the option can be slower or make other work stutter, which is why it is off by default

### 한국어

새 기능
- 병렬처리 옵션 추가 (설정 > 탐색 > 도구, "병렬처리 (고사양 PC 추천)", 기본 꺼짐). 켜면 압축 풀기(zip 안 항목, 압축 파일 여러 개, 고른 항목 여러 개)와 문서 내용 검색을 최대 8개 코어에 나눠 돌립니다. 공유 4코어 가상 PC 실측: 항목 24개 zip 풀기 839ms에서 649ms, 문서 300개 내용 검색 1.19초에서 0.80초. 썸네일은 원래 백그라운드에서 병렬로 돌고 있어(같은 시험에서 사진 24장 순차 1.50초, 병렬 1.11초) 바꾸지 않았습니다. 7z 풀기는 솔리드 블록 때문에 순차 그대로입니다. 오래된 PC나 HDD에서는 오히려 느려지거나 다른 작업이 버벅일 수 있어 기본은 꺼짐입니다

## 0.21.40 (2026-12-21)

### English

Fixed
- The network folder badge looked like a fan. It is now a small globe on the yellow folder
- Dialogs (delete, name conflict, compress, and other popups) blended into the background, especially in dark mode. The background now dims, dialog borders are thicker, and menu/dialog backgrounds and borders have stronger contrast in both themes
- Favorites in Settings were read-only. They can now be added (current folder), removed, and reordered with up/down buttons, and the order shown in the address-bar list and Go menu can be manual, most used, or recently used
- Memory crept up over time: per-file icons (exe/lnk/ico/msi/url) were cached without a limit, and the search index only compacted after a quarter of its entries were dead. The icon cache is now capped and the index compacts earlier, so its name storage shrinks too

### 한국어

고친 것
- 네트워크 폴더 배지가 선풍기처럼 보였습니다. 이제 노란 폴더에 작은 지구본 모양입니다
- 삭제·이름 겹침·압축하기 등 팝업창이 배경에 묻혀 잘 안 보였습니다(다크 모드에서 더 심함). 이제 배경이 어두워지고 팝업 테두리가 두꺼워졌으며, 다크·라이트 모두 메뉴·팝업 배경과 테두리 대비를 키웠습니다
- 설정의 즐겨찾기를 수정할 수 없었습니다. 이제 현재 폴더 추가, 삭제, 위/아래 순서 바꾸기가 되고, 주소창 ▼ 목록과 이동 메뉴에 보이는 순서를 직접 정한 순서·자주 쓰는 순·최근 쓴 순 중에서 고를 수 있습니다
- 메모리가 조금씩 늘던 원인: exe·lnk·ico·msi·url 파일마다 다른 아이콘을 제한 없이 쌓아 두고, 검색 색인은 지운 항목이 전체의 1/4을 넘어야 정리했습니다. 이제 아이콘 캐시에 상한을 두고 색인을 더 일찍 정리해 이름 저장 공간도 줄어듭니다

## 0.21.39 (2026-12-21)

### English

Fixed
- Pasting or copying over existing names never asked what to do. A dialog now asks: replace, keep both, skip, or cancel (Settings > Copy and move > Ask when names conflict, now the default for new settings)
- Ctrl+dragging a file onto its own folder did nothing. It now makes a copy with a "- Copy" name, like Explorer
- Pressing F5 with both panels on the same folder made stray copies, and an archive could be added into itself. Both are now refused with a message
- Right-clicking blank parts of a panel (tab/tool/header areas) often opened nothing, and the file menu had no New submenu. Blank areas anywhere in the panel now open the blank menu, and the file/folder menu includes New (folder, text file, and templates)

- The network drive icon was a globe, hard to read as a folder. It is now a normal yellow folder with a small network badge

## 0.21.38 (2026-12-21)

### English

Fixed
- Zooming a PDF or image preview pushed the page down and there was no way to move around it. The preview now stays anchored to the top-left, and when zoomed you can scroll with the wheel or drag the page itself to move around

Added
- Rotate button (⟳) in the preview header turns images and PDFs 90 degrees at a time
- Flip button (⇋) mirrors images left-right, handy when comparing

## 0.21.37 (2026-12-21)

### English

Fixed
- Dragging a file from inside an archive to Explorer or another app showed the copy sign and the file count, but no file was actually handed over. The selected entries are now extracted to a temp folder in the background while you drag, and those real files are handed over as a copy. Dropping them on another panel or folder also extracts them there

## 0.21.36 (2026-12-21)

### English

Fixed
- Junction and symbolic-link folders were treated as files and opened in Windows Explorer. They now open as folders inside the app
- Archive passwords were remembered as one shared password and reused for other archives. Each archive now keeps its own password
- Opening a file inside an archive extracted it on the UI thread and left temp folders behind forever. It now runs in the background, uses a fresh temp folder each time, and deletes temp folders older than a day
- Find results stopped at 300 (everywhere) or 500 (this folder) with no sign they were cut off. The result line now says only the first ones are shown
- Folder watching re-read the whole folder on every change, so a busy download folder was read constantly. Changes are now gathered for 0.4 seconds and read once
- exe, lnk, ico, msi and url files all showed the same generic icon. They now show their own icon
- The session file was written directly, so a sudden exit could leave it half-written. It is now written to a temp file and swapped in
- COM0 and LPT0 were missing from the reserved-name check

## 0.21.35 (2026-12-21)

### English

0.21.34 was not released on its own; its fixes are part of this version.

Fixed
- Windows hidden and system files (such as desktop.ini) stayed visible with Show hidden files turned off. They now follow that setting together with names starting with a dot
- Folders you can't open, or that no longer exist, looked empty. The list now says why (no permission, not found, could not read) and the status bar reports it too
- Opening a folder with a very large number of items froze the window until it was read. Slow folders are now read in the background with "Reading folder…" shown, and you can move elsewhere without waiting

New
- List filter (Ctrl+E, View > Filter list…): narrows the current list by text in the name or a pattern such as `*.jpg; *.png`. It applies as you type; Esc or View > Clear filter removes it, and moving to another folder or switching tabs clears it
- Select by pattern (Ctrl+M), Invert selection (Ctrl+I) and Select none under Edit > Select. Select by pattern adds matching files to what is already selected
- Address bar completion: while you type a path, the folders under it are listed below. Use ↑↓ to pick, Tab to fill in and Enter to go. It works on local drive paths, not network paths
- Recent folders: local folders you open are remembered (up to 15) in the address bar ▼ list and Go > Recent folders. Before, only network addresses were remembered
- Reopen closed tab (Ctrl+Shift+T, up to 20) and Previous tab (Ctrl+Shift+Tab)
- A long Find (Ctrl+F) can be stopped with Esc or the Stop search button. Results found so far stay, and a second Esc closes Find

Changed
- Before installing an update, the downloaded file's SHA-256 is checked against the value listed in the release. If the value can't be fetched or doesn't match, the update is not installed and the reason is shown
- The menus are reorganized. New Go (Back, Forward, Up, Enter address, Favorites, Recent folders) and Tabs menus; Undo moved to Edit, Properties and Open with to File, and Rebuild the NTFS index to Tools. Duplicate tool entries are merged into one Tools menu, and Help now has Shortcut guide, Check for updates, Changelog and About
- Shortcuts that were fixed in code and missing from Settings (Ctrl+N new folder, Ctrl+1–4 panel count, Ctrl+= / Ctrl+- / Ctrl+0 preview zoom, Alt+← / Alt+→ / Alt+↑, Alt+Enter properties) are now defaults in Settings > Shortcuts. The default keys work as before and can now be changed or cleared; after a change the old key no longer does that action
- Ctrl+Shift+T used to open a new tab; it now reopens the last closed tab. Ctrl+T still opens a new tab

### 한국어

0.21.34는 따로 내놓지 않고 이 판에 합쳤습니다.

고친 것
- 윈도우의 숨김·시스템 속성 파일(desktop.ini 같은 것)이 숨김 파일 보기를 꺼도 보이던 것을 고쳤습니다. 이제 점(.)으로 시작하는 이름과 함께 숨김 파일 보기 설정을 따릅니다
- 권한이 없거나 사라진 폴더가 그냥 빈 폴더처럼 보이던 것을 고쳤습니다. 목록 자리에 까닭(권한 없음, 폴더 없음, 읽기 실패)을 보여 주고 상태 줄에도 알립니다
- 항목이 아주 많은 폴더를 열면 다 읽을 때까지 창이 멈추던 것을 고쳤습니다. 오래 걸리는 폴더는 따로 읽고 그동안 "폴더를 읽는 중…"을 보여 주며, 기다리지 않고 다른 곳으로 가도 됩니다

새 기능
- 목록 필터(Ctrl+E, 보기 > 목록 필터): 이름에 든 글이나 `*.jpg; *.png` 같은 패턴으로 지금 목록을 좁힙니다. 치는 대로 바로 걸리고, Esc나 보기 > 필터 풀기로 풉니다. 다른 폴더로 가거나 탭을 바꾸면 풀립니다
- 패턴으로 고르기(Ctrl+M), 선택 반전(Ctrl+I), 선택 해제가 편집 > 선택에 생겼습니다. 패턴으로 고르기는 맞는 파일을 이미 고른 것에 더합니다
- 주소창 자동 완성: 주소를 치는 동안 그 아래 폴더를 목록으로 보여 줍니다. ↑↓로 고르고 Tab으로 채우며 Enter로 갑니다. 로컬 드라이브 경로에서만 나오고 네트워크 경로에서는 나오지 않습니다
- 최근 폴더: 들어간 로컬 폴더를 15개까지 기억해 주소창 ▼ 목록과 이동 > 최근 폴더에서 다시 엽니다. 예전에는 네트워크 주소만 기억했습니다
- 닫은 탭 다시 열기(Ctrl+Shift+T, 20개까지)와 이전 탭(Ctrl+Shift+Tab)이 생겼습니다
- 찾기(Ctrl+F)가 오래 걸리면 Esc나 "검색 멈추기" 단추로 멈출 수 있습니다. 멈춘 때까지 찾은 결과는 남고, Esc를 한 번 더 누르면 찾기 창이 닫힙니다

바뀐 것
- 업데이트를 설치하기 전에 내려받은 파일의 SHA-256을 릴리스에 적힌 값과 맞춰 봅니다. 값을 못 받거나 다르면 설치하지 않고 까닭을 알립니다
- 메뉴를 다시 짰습니다. 이동(뒤로·앞으로·위로·주소 입력·즐겨찾기·최근 폴더)과 탭 메뉴가 생겼고, 되돌리기는 편집으로, 속성·연결 프로그램은 파일로, NTFS 빠른 색인 다시 만들기는 도구로 옮겼습니다. 겹치던 도구 항목은 도구 메뉴 하나로 모았고, 도움말에 단축키 안내·업데이트 확인·변경 기록·버전 정보가 있습니다
- 코드 안에 고정돼 설정에서 보이지 않던 단축키(Ctrl+N 새 폴더, Ctrl+1~4 패널 수, Ctrl+= / Ctrl+- / Ctrl+0 미리보기 확대·축소·원래대로, Alt+← / Alt+→ / Alt+↑, Alt+Enter 속성)를 설정 > 단축키의 기본값으로 올렸습니다. 기본 키는 전과 같이 동작하고, 이제 설정에서 바꾸거나 끌 수 있습니다. 바꾸면 예전 키는 더는 그 동작을 하지 않습니다
- Ctrl+Shift+T는 전에는 새 탭을 열었지만 이제 닫은 탭을 다시 엽니다. 새 탭은 Ctrl+T 그대로입니다

### 日本語

0.21.34 は単独では公開せず、その修正をこの版に含めました。

修正
- Windows の隠し・システム属性ファイル（desktop.ini など）が「隠しファイルを表示」をオフにしても見えていた問題を修正しました。ドットで始まる名前と同じくこの設定に従います
- 権限のないフォルダーや存在しないフォルダーが空のフォルダーに見えていた問題を修正しました。一覧に理由（権限なし、フォルダーなし、読み込み失敗）を表示し、ステータスバーにも知らせます
- 項目が非常に多いフォルダーを開くと読み終わるまでウィンドウが固まっていた問題を修正しました。時間がかかるフォルダーはバックグラウンドで読み込み「フォルダーを読み込み中…」を表示し、待たずに別の場所へ移動できます

新機能
- 一覧フィルター（Ctrl+E、表示 > 一覧フィルター…）: 名前に含まれる文字や `*.jpg; *.png` のようなパターンで今の一覧を絞り込みます。入力するとすぐ反映され、Esc または 表示 > フィルター解除 で解除します。別のフォルダーへ移動したりタブを切り替えたりしても解除されます
- 編集 > 選択 に「パターンで選択」（Ctrl+M）、「選択の切り替え」（Ctrl+I）、「選択解除」を追加しました。パターンで選択は、一致するファイルを今の選択に加えます
- アドレスバーの補完: パスを入力している間、その下のフォルダーを一覧で表示します。↑↓で選び、Tab で補完し、Enter で移動します。ローカルドライブのパスでのみ表示され、ネットワークパスでは表示されません
- 最近のフォルダー: 開いたローカルフォルダーを最大 15 件記憶し、アドレスバーの ▼ 一覧と 移動 > 最近のフォルダー から再び開けます。以前はネットワークアドレスだけを記憶していました
- 閉じたタブを再び開く（Ctrl+Shift+T、最大 20 件）と前のタブ（Ctrl+Shift+Tab）を追加しました
- 時間のかかる検索（Ctrl+F）を Esc または「検索を停止」ボタンで止められます。それまでに見つかった結果は残り、もう一度 Esc を押すと検索が閉じます

変更
- アップデートをインストールする前に、ダウンロードしたファイルの SHA-256 をリリースに記載された値と照合します。値を取得できないか一致しない場合はインストールせず、理由を表示します
- メニューを再構成しました。移動（戻る・進む・上へ・アドレス入力・お気に入り・最近のフォルダー）とタブのメニューを新設し、元に戻すは編集へ、プロパティ・プログラムから開くはファイルへ、NTFS 高速索引を作り直すはツールへ移しました。重複していたツール項目はツールメニューひとつにまとめ、ヘルプにショートカット案内・アップデートを確認・変更履歴・バージョン情報があります
- コードに固定され設定に表示されなかったショートカット（Ctrl+N 新しいフォルダー、Ctrl+1〜4 パネル数、Ctrl+= / Ctrl+- / Ctrl+0 プレビューの拡大・縮小・元のサイズ、Alt+← / Alt+→ / Alt+↑、Alt+Enter プロパティ）を 設定 > ショートカット の既定値にしました。既定のキーは今までどおり動作し、変更や解除ができるようになりました。変更すると古いキーではその動作をしなくなります
- Ctrl+Shift+T は以前は新しいタブを開いていましたが、閉じたタブを再び開くようになりました。新しいタブは Ctrl+T のままです

### 中文

0.21.34 没有单独发布，其修复包含在此版本中。

修复
- 修复了关闭“显示隐藏文件”后，Windows 隐藏和系统属性文件（如 desktop.ini）仍然可见的问题。现在它们与以点开头的名称一样遵循此设置
- 修复了无权访问或已不存在的文件夹看起来像空文件夹的问题。列表中会显示原因（无权限、文件夹不存在、读取失败），状态栏也会提示
- 修复了打开项目极多的文件夹时，窗口在读完之前卡住的问题。耗时较长的文件夹会在后台读取并显示“正在读取文件夹…”，无需等待即可前往其他位置

新功能
- 列表筛选（Ctrl+E，视图 > 列表筛选…）：按名称中的文字或 `*.jpg; *.png` 之类的模式缩小当前列表。输入时立即生效，按 Esc 或 视图 > 清除筛选 取消；前往其他文件夹或切换标签页时也会清除
- 编辑 > 选择 中新增“按模式选择”（Ctrl+M）、“反向选择”（Ctrl+I）和“取消选择”。按模式选择会把匹配的文件加入当前选择
- 地址栏自动补全：输入路径时，在下方列出其中的文件夹。用 ↑↓ 选择，Tab 补全，Enter 前往。仅适用于本地驱动器路径，不适用于网络路径
- 最近的文件夹：记住最近打开的本地文件夹（最多 15 个），可从地址栏 ▼ 列表和 转到 > 最近的文件夹 再次打开。以前只记住网络地址
- 新增重新打开已关闭的标签页（Ctrl+Shift+T，最多 20 个）和上一个标签页（Ctrl+Shift+Tab）
- 耗时较长的查找（Ctrl+F）可用 Esc 或“停止搜索”按钮停止。已找到的结果保留，再按一次 Esc 关闭查找

变更
- 安装更新前，会将下载文件的 SHA-256 与发布中列出的值核对。无法获取或不一致时不安装，并显示原因
- 重新整理了菜单。新增 转到（后退、前进、向上、输入地址、收藏夹、最近的文件夹）和 标签页 菜单；撤销移到 编辑，属性和打开方式移到 文件，重建 NTFS 快速索引移到 工具。重复的工具项合并为一个 工具 菜单，帮助中有快捷键说明、检查更新、更新日志和版本信息
- 原先固定在代码中、设置里看不到的快捷键（Ctrl+N 新建文件夹、Ctrl+1～4 面板数、Ctrl+= / Ctrl+- / Ctrl+0 预览放大·缩小·原始大小、Alt+← / Alt+→ / Alt+↑、Alt+Enter 属性）现为 设置 > 快捷键 中的默认值。默认按键照常工作，现在可以修改或清除；修改后旧按键不再执行该操作
- Ctrl+Shift+T 以前会打开新标签页，现在改为重新打开刚关闭的标签页。新标签页仍是 Ctrl+T

## 0.21.33 (2026-12-21)

New
- User commands: in Settings → Shortcut menu → User commands, add a name and a command to run; it appears under User commands in the right-click menu. {files} expands to all selected files, {file} to the first file, {dir} to the current folder and {name} to the file name. Without a placeholder, selected paths are appended to the command, so selected files can be handed to scripts and programs for automation

Changed
- Shortcut menu settings no longer stack explanation cards on top. Profile choice, Add group, Add separator, Reset, User commands and Help sit in one toolbar row, and the editing area uses all remaining height. Explanations open from the Help button as text with pictures
- On narrow windows the menu and Hidden items stack vertically and scroll independently instead of squeezing side by side, so the lower pane no longer disappears off-screen

## 0.21.32 (2026-12-21)

Changed
- The File menu tools and the View menu workspaces/tools entry are now one: tools live under File > Tools (export list, find duplicates, compare folders, open tools) and the blank-area right-click menu; the View menu entry is gone
- The Tools window groups its cards under Browsing / File tools / Workspaces & rules, two equal-width cards per row, instead of one long stretched list

## 0.21.31 (2026-12-21)

Fixed
- Drives in This PC all showed the same local-disk icon. The storage query input was too short and drivers rejected it; SSD, HDD, USB (including external SSDs), virtual and network drives now get their own icons and labels. Devices that refuse the volume query are asked again through the physical disk
- Updates no longer climb one version at a time. Pressing install re-checks and installs the newest release directly, and the badge refreshes to the newest version while the app stays open

- The view button only toggled between grid and details; it is now a dropdown with small pictures for all five view modes (large, medium and small icons, details, simple list), with a ✓ on the current one

## 0.21.30 (2026-12-21)

Fixed
- The logo at the left of the menu row showed an "R" letter box; it now uses the existing app icon (red star)

## 0.21.29 (2026-12-21)

New
- A first-run welcome dialog shows panels, search, preview and right-click menu editing on one screen. Choose "Do not show again" and it will not appear next time. It does not appear for existing users with a settings file

Changed
- The system title bar is gone and the menu row is now the window drag handle. A small logo sits on the left; minimize, maximize and close buttons are on the right. Drag the empty menu row or the logo to move the window
- The settings category "Sidebar & home" is now "Favorites & home" to match what it contains, and the favorites text now points to the ▼ list at the right of a panel address bar. The "Sidebar" situation in right-click menu settings is now "Favorites". No sidebar or extra top bar was added

## 0.21.28 (2026-12-21)

New
- Command buttons in the empty space of the search row: Copy, Paste, Rename, Delete and Compress with icon and label. They dim when nothing is selected or there is nothing to paste, and hovering shows the reason and the shortcut

Changed
- Menus now show the current value with a ✓ in a fixed-width slot and bold text (hidden files, sync navigation, preview, view mode, sorting, panel count, theme, and more), so labels never shift
- Menu actions that cannot run right now are dimmed, do not respond to clicks, and explain why on hover
- Menu shortcut labels follow the actual keymap. Fixed labels baked into menu text drifting from the real key (New folder said Ctrl+N); changing a shortcut now shows up immediately in menus, the settings preview and button tooltips
- The search box no longer looks like a text field. It is a button naming its scope (this folder / everywhere) with its shortcut; clicking opens the search window, and typing still jumps to a name
- The status line separates errors (red ⚠), completions (green ✓) and information (ⓘ). Errors stay at least 6 seconds instead of being overwritten at once, and overwritten messages remain under Recent messages when hovering the status line

## 0.21.27 (2026-12-21)

Fixed
- The "Custom" split button in the archive dialog no longer sticks out of the window; the split-size buttons wrap onto two lines

Changed
- Open terminal now appears in file and folder right-click menus too, not only on empty space. It is also in the Recommended (simple) layout; custom layouts can drag it in from Hidden items
- Settings → Shortcut menu is now preview-centered. The left item list is gone; the menu (left) and Hidden items (right) sit side by side for drag in/out, and hidden items also have a + button. Default / Recommended (simple) / Custom 1-3 selection is unchanged, and submenu groups are handled with Add here / Rename / Ungroup buttons on the group row or by dropping items onto it. Both lists scroll with the wheel

## 0.21.26 (2026-12-21)

New
- This PC drive visualization: SSD, HDD, USB, virtual, network, CD/DVD and RAM drives are detected and shown with per-kind vector icons drawn in code (no image files). Network drives get a globe icon so they read as network at a glance, and the kind text now says SSD/HDD/USB drive and so on
- Drive rows are larger, Explorer-style, with a capacity bar and "4.47GB free of 208GB" text. The bar turns red past 90% full. Both dark and light themes are followed

## 0.21.25 (2026-12-21)

New
- Zoom for image and PDF previews: Ctrl+ + / Ctrl+ - from 25% to 400%, Ctrl+0 resets. Ctrl+wheel over the preview and the − / % / + buttons in the preview title bar also work. Zoomed previews scroll, and picking another file resets the zoom. The full-search window preview works the same way

Changed
- The preview title bar now reads "Preview (filename.ext)" and PDF page navigation (◀ Previous 1 / 7 Next ▶) moved from the bottom into the title bar, so it is never cut off in a small window
- Document previews (Word, Excel, PowerPoint, Hangul, and similar) are easier to read: stronger table headers, empty cells kept in the grid, numeric cells right-aligned, a rule under headings, and adjusted line spacing. Still text-and-structure based, so it stays light
- New folder, view mode, and refresh buttons moved from the right end of the search row (above the preview) into each panel's toolbar next to Back/Forward/Up, and apply to the panel you click

## 0.21.24 (2026-12-21)

Fixed
- Large deletes, copies, and moves now show progress in the status bar (done / total, percent, processed items) and elapsed time. The "Cancel operation" button in the status bar stops at the next item, and the Windows progress dialog is owned by the app window so it no longer hides behind it
- Pressing Shift+Delete or Delete while a previous file operation is still running no longer vanishes silently. The app says what is running, and the delete confirmation stays open so Enter can continue once the previous operation finishes. This reduces the stuck "moving to Recycle Bin" state that blocked a new delete after cancelling
- Holding Shift while choosing Delete in a menu now asks for permanent deletion, like Explorer. If Windows tries to recycle something that was asked to be permanently deleted, the operation stops and says so instead of quietly recycling it

## 0.21.23 (2026-12-20)

New
- Content search now covers config text files (cfg, conf, properties, env, and similar) and PDF contents. PDFs are searched by decoding their text streams, including Korean PDFs with a ToUnicode table. Encrypted or image-only PDFs may yield no text

Fixed
- Content search progress numbers (e.g. 100 / 5,000) no longer look broken at the start: candidate collection shows its own message, the done count never exceeds the total, and numbers use thousands separators

## 0.21.22 (2026-12-20)

New
- Right-click menu settings now preview by situation: file, folder, empty space, multiple items, archive, inside archive, server, search results, and sidebar. Drag items to reorder, drag to the Hidden items box to remove, and drag hidden items back into the preview to add. The ⠿ handles in the left list drag too; arrow buttons and switches remain
- Settings gain a "Sidebar & home" page and "Shortcuts" becomes "Keyboard shortcuts". Columns to show are toggled with chips
- Folder views are remembered per folder (view mode and sorting, up to 200 folders; can be turned off or cleared in Settings)

Changed
- Folder size display stays off by default; when on, only visible folders are calculated in the background. Turning it off stops running calculations, and remote folders or views without the size column are not calculated

## 0.21.21 (2026-12-20)

New
- You can build your own right-click submenus. In Settings → Shortcut menu, pick Custom 1-3, add a named group, then put items into it or take them out, reorder, and ungroup. The group folds under its name in the real right-click menu, and the settings preview shows its children too. When a group exists, the default bundles (Compress and the like) no longer fold again; the menu looks exactly as arranged
- A "Recommended (simple)" right-click layout joins the choices: only the frequently used actions, plus Windows features (create shortcut, print, run as administrator, properties)

Changed
- Panels open up to 4 at most. Old settings with 5-8 panels are read as 4. The grid is: 1 fills the window, 2 side by side, 3 a large panel on the left with two stacked on the right, 4 a 2x2 grid

Fixed
- A custom menu listing the same item twice now shows it once. Even a custom layout with everything removed keeps the Windows menu instead of showing an empty menu

## 0.21.20 (2026-12-20)

New
- Update notices are easier to spot. The app checks at startup and every hour while running (retrying after 15 minutes if a check fails), and when a new version exists an "Update version" badge appears at the right end of the menu bar. Clicking it installs right away
- Opening Settings → About & updates starts a check immediately and shows the state in words (checking, up to date, update available). Turning automatic checks on also checks right away

## 0.21.19 (2026-12-20)

New
- The Compress submenu can now create Zip, 7z, or TAR files directly. "More options" lets you pick the format, split by size (20/50/100 MB or a custom size, saved as name.zip.001 parts), and set a password (AES-256, ZIP and 7z only). TAR only bundles files and cannot have a password
- Right-click and main menus are tidied into submenus. In the right-click menu, Compress, To other panel, Location & favorites, New & rename, and Windows features fold away; in empty space, New, Sort, and Tools fold away. The File, Edit, View, and Settings menus group Search, Preview, View mode, Sort, Panels, Theme, and more into submenus. Panel count can now be picked from 1 to 8 in the menu

## 0.21.18 (2026-12-20)

Fixed
- Document-content search now shows progress (files checked / total). When it finishes it shows the result count, or "No results". Turning on document-content search without a word now asks you to type one

## 0.21.17 (2026-12-20)

New
- Panels now use a grid layout by default: 1 panel fills the window, 2 sit side by side, 3 put a large panel on the left with two stacked on the right, and 4 form a 2x2 grid. 5 to 8 panels continue the grid
- Settings → Tabs & windows lets you pick the panel layout from diagrams (grid, horizontal row, vertical column). Drag panel borders to resize; the proportions are saved, and a reset button restores equal sizes

## 0.21.16 (2026-12-20)

Fixed
- pdfium.dll is no longer bundled. PDF preview uses only the built-in Windows.Data.Pdf, and the pdfium.dll and license folder left by older packages are removed automatically on first launch of the new version. The download is smaller by that much

## 0.21.15 (2026-12-20)

New
- PDF preview now uses the built-in Windows.Data.Pdf first, so it works without pdfium.dll; files it cannot open fall back to pdfium
- Richer search syntax: `a | b` (or), `!word` (exclude), `(a|b) c` (groups), and size/date filters such as `size:>10mb`, `date:>2026-01-01`, `date:today`
- Settings → Search gains a "Document content index" option (off by default). When on, text read during content search is cached for faster repeat searches; turning it off clears the cache

## 0.21.14 (2026-12-19)

Fixed
- Dot folders (.git and the like) seemed to vanish when hidden files were shown and the ".." row was hidden: toggling either setting now reloads the list and scrolls to the top, so dot entries at the top are not covered
- The right-click "add to existing zip" item now appears only when a zip file is selected. With a zip plus other files selected it adds them straight into that zip; with only a zip selected it asks which file to add. With only regular files selected, pick the target zip from the File menu's archive submenu instead
- Archive name, new folder, archive password, batch rename, workspace name and extension color rule inputs now open as a centered popup dialog instead of the bottom-left bar. Enter confirms and Esc cancels, as before

## 0.21.13 (2026-12-19)

Fixed
- Internal cleanup: panel data and sorting moved from main.rs to panel.rs, size/date and other display text to format.rs, and screen rendering to ui_main.rs. No behavior changes

## 0.21.12 (2026-12-19)

New
- Settings → Navigation can show or hide the ".." (parent folder) row at the top of the list. Hiding it reduces mouse slips; go up with the toolbar button or Backspace
- Empty folders show a hint and a New folder button
- Archive commands and list export in the File menu are folded into submenus

Fixed
- Emoji icons in search, preview and search results are replaced with the Segoe icon font and Explorer icons
- The Tools window uses the same cards as Settings, with switches for on/off items and CSV/TXT/HTML grouped as one export control
- Muted text in the light theme and accent text in the dark theme now meet 4.5:1 contrast, and disabled buttons no longer reuse the border color. Icon buttons have tooltips, including the reason when disabled
- In delete confirmations, Cancel sits on the left and the destructive button on the right in red, with the same corner radius as other dialogs
- Text sizes are reduced to three: 12.5 captions, body (your setting), and 20 titles

## 0.21.11 (2026-12-19)

Fixed
- Surrogate-pair characters (such as emoji) no longer break in Hangul (hwp) previews and document content search. Body extraction is tested with a synthetic hwp file

## 0.21.10 (2026-12-19)

New
- Document previews keep their structure: Word, Hangul and OpenDocument files show headings, paragraphs, lists and tables; Excel shows sheet names with tables; PowerPoint shows slide headings and tables
- Search inside documents: only when "Document contents" is turned on in the search overlay or search window are document and text file contents read, with the matching passage shown in the results. It stays off otherwise, so everyday search is not slowed down

Fixed
- Grid view builds only the visible rows, and thumbnails are decoded in the background so the window does not freeze. Changed files get fresh thumbnails
- Preview images use scaled-down copies, and images no longer shown are released from memory. The main preview also loads in the background
- Dragging and the selection-size readout no longer slow down with many selected items. Sorting does not re-case names on every comparison, and clicking a sort header no longer re-reads the folder
- The search overlay and Tools window no longer build every result row
- Indexed files get their size and modification time updated, newly created folders are read in the background, and bursts of renames sweep the index only once
- Tool jobs refuse to start twice and can be cancelled. The folder-size cache and concurrent network jobs are capped
- Cut-and-paste clears the clipboard only after it succeeds, so a failed paste can be retried
- The app cannot quit while an update is installing, and update zips with duplicate entries or too many license files are rejected
- UNC addresses with `..` variants (`.. `, `...`, etc.) are rejected. Extraction caps entry count and total size, and duplicate entries are kept side by side instead of overwriting
- CSV export neutralizes names that would be read as formulas, an unreadable settings file is backed up, and the index limit is clamped to its allowed range

## 0.21.9 (2026-12-19)

Fixed
- The search window and whole-index search freezing on every keystroke: searching now runs in the background, typing is debounced by 120ms, and stale results are discarded
- Folder checks no longer stat the disk for every match. Folders known from the index are used as-is, and only names without an extension are checked on disk
- The search window result cap is lowered from 20,000 to 2,000, and sort keys are built once per item

## 0.21.8 (2026-12-19)

Fixed
- Update installation failing: release zips whose files sit at the archive root, without an `rs-alldir/` folder, are now accepted too

## 0.21.7 (2026-12-18)

Fixed
- Cleaned up all 48 build warnings. Unused code was removed or marked test-only, and the window create/destroy declarations now match the ones other modules use
- If the global shortcut cannot be registered (for example another program is using it), the status bar now says so instead of failing silently
- "Extract here (R.S AllDir)" in the right-click menu is now greyed out unless an archive is selected

## 0.21.6 (2026-12-18)

New
- Network (UNC) access: type `\\server\share` in the address bar to connect, or just `\\server` to list its shared folders. The Windows credential prompt appears when an account is needed. Map a share to a drive letter (with a reconnect-at-sign-in option) and disconnect network drives from This PC. The address drop-down keeps favorite network places and recent addresses. Connecting happens in the background so the window never freezes
- Synchronized navigation: turn it on in the View menu or Settings and the other panels follow to the same relative place when one panel moves down, up or sideways
- Workspaces: save the current panel/tab layout under a name and restore or delete it from the Tools window (View → Workspaces & tools…)
- Extension color rules: defaults for images, archives, executables, documents and media are included; add or remove rules like `jpg,png=#e5c07b` in the Tools window
- Export folder list: write the current list to a CSV, TXT or HTML file in the same folder from the File menu or the Tools window
- Folder size column: turn it on in the View menu or Settings to calculate folder sizes in the size column in the background (cached)
- Find duplicate files: filters by size, then compares SHA-256 hashes under the current folder and shows the duplicate groups and reclaimable space
- Compare folders: compares with the other panel (left only / right only / different / same) and selects the differing items in the left panel

## 0.21.5 (2026-12-18)

New
- Edit inside an archive (zip/cbz): add files and folders (drag and drop, paste, copy/move from the other panel), delete entries, rename, and create a new folder. Name clashes get a number so both are kept, and deletion asks first because it cannot be undone. 7z/cb7 and password-protected zips stay read-only, with the reason shown
- Tray icon right-click menu: Open, Search, Check for updates, Quit. Double-click opens the window
- Turning "Stay in tray" on or off in Settings applies at once, without restarting

Fixed
- Audit fixes: archive entry names such as `.. ` or `.. .`, reserved names (CON, COM1, …) and forbidden characters can no longer escape the extraction folder; extracting onto a broken symlink no longer overwrites its target; previews of archives with duplicated entry names no longer accumulate copies; cancelling or skipping during flat extraction is no longer reported as done; "This PC" is back in the address drop-down; a Settings action under the recommended context-menu profile can no longer crash the program

## 0.21.4 (2026-12-16)

New
- "Compress to name.zip" creates the zip right away without asking. One item gives its own name, several give the current folder name. Use "Compress with R.S AllDir…" to type a name (custom menu profiles need it added in Settings)
- Drag files onto a folder, a tab, a part of the address or ".." to move or copy them
- Arrow keys and rubber-band selection work in icon views
- Ctrl+↑↓ (move without changing the selection) and Ctrl+Space, the Menu key and Shift+F10, middle click (folder opens in a new tab, tab closes)
- Drag the left edge of the date, type or size column to resize it
- "Last opened folder" as a start location in Settings
- Selected size and free space in the status bar; a tooltip for cut-off names
- New Word, Excel, PowerPoint, Hangul and zip files from the empty-area menu (installed formats only)
- Program icon

Fixed
- "More Windows options" appears faster: the menu is prepared in the background on right-click, so it opens at once when picked about a second later (about a third faster when picked immediately). Opening it from the File menu, on network drives, or with more than 32 items selected is unchanged
- Long names overflowed their tile in icon views

## 0.21.3 (2026-12-16)

New
- Five view modes: large icons, medium icons, small icons, details and simple list (names only). Choose from the View menu or Settings, and change size with Ctrl+wheel (up = bigger, down = smaller)
- The mouse back and forward buttons (4 and 5) go to the previous and next folder

## 0.21.2 (2026-12-16)

New
- "This PC" is grouped into Folders / Devices and drives / Network locations, each item with the same icon as Explorer
- Drag from empty space (beside a name, the date/type/size columns, or below the list) to select several rows with a rubber band. Dragging a file out starts only on the file name or icon, and clicking anywhere on a row selects or opens it
- Context menu profiles: Default, Recommended (compact) and Custom 1-3. Custom lets you reorder items, add separators, and add Windows items (Create shortcut, Print, Run as administrator, Pin to Quick access, Pin to Start, Mount)
- Font size setting (Small, Normal, Large, Extra large); the default text is a little smaller
- Type-ahead (type the start of a name to jump to it), Alt+Left/Right/Up (back, forward, up) and Alt+Enter (properties), Home/End in search results
- Name sorting compares numbers by value like Explorer (1, 2, ... 9, 10)

Fixed
- Only the window frame showed at startup and the content appeared later: reading the index cache and starting folder watching now happen in the background
- A menu closes when you click elsewhere, and moving over another title switches menus while one is open. The dropdown opens right under its title
- Removed the Graphics setting and the alternating row colors

## 0.21.1 (2026-12-16)

New
- Search is now a centered overlay that does not push the screen. Scope (this folder / all), kind chips, results and a preview pane are in one place. Ctrl+F searches this folder, Ctrl+Shift+F searches all (index); Tab switches scope and Esc closes. "Open in big window" still opens the separate search window
- Tidier screen: the selected tab is marked with an underline instead of a red fill, and the preview toggle looks calmer when on. The tool row and address row are merged into one (New folder, view mode and Refresh moved to the right of the top search row); narrow panels show only the last address parts. The status bar shows messages and item counts on the left and the index state, dimmed, on the right
- Results are shown as a table with name, folder, size and modified date columns; click a header to sort (click again to reverse). Scope and kind chips are tidied into two rows
- Top search results can be chosen with Up, Down, PageUp and PageDown (preview without moving). Enter goes to the chosen result; Enter after editing the box searches again

## 0.21.0 (2026-12-16)

New
- You can drag files with the mouse out of the window onto Explorer or another program. Hold a file in the list and move out of the window to switch to a Windows drag and drop (Esc cancels)
- The search box on top now searches only the current tab's folder (subfolders included) and lists results below. One click previews on the right without moving; a double click or "Go to location" goes to the folder holding that file. There is an "Open" button too
- Full search opens from the accent-colored "Full search window" button at the start of the search row and from the Edit menu

## 0.20.0 (2026-12-16)

New
- Search window: opens apart from the main window (Ctrl+Shift+F or the "Search window" button on the search row). Stack type filters (images, documents, archives, video, music, programs, folders) and drive filters on top of the name query; several types can be on at once. Click the Name, Path, Size and Date modified columns to sort; buttons open the item, show it in the main window, or show it in Explorer. The index must be on
- Preview pane in the search window: images, PDFs (with page turning) and text files show as you select them; the "Preview" button toggles it. Word, Excel and Hangul documents are read too (below)
- Document viewing: text and tables of Word (docx), Excel (xlsx), PowerPoint (pptx), Hangul (hwpx) and OpenDocument (odt, ods, odp) files show in the preview, also in the main window preview. Old formats are read too: Word (doc), Excel (xls), PowerPoint (ppt) and Hangul 5.x (hwp), including files with an old extension that really hold a new format. Password-protected documents and Hangul distribution documents cannot be read, and formatting, pictures and Excel date formats are not shown
- Menu cleanup: the top menus are split into groups with separators. "About" is removed from Help because Settings already has "About and updates"; "Shortcuts" opens the shortcut page in Settings. "Drag out to Explorer", which did nothing, is removed. "Windows menu" became "More Windows menu items" and sits at the bottom. "Add files to zip" became "Add selected files to an existing zip"
- The context-menu preview in Settings now looks like the real right-click menu (with separators) and can switch between file and archive

## 0.19.1 (2026-12-15)

New
- "This PC" view: shown at startup and when going up from a drive root. Known folders and drives with free and total size at a glance
- The address bar is now clickable path segments. Click a segment to go there, click the empty part to copy or edit the address, click elsewhere to go back. Right-click shows favorites and drives
- Ctrl+A, C and X in the address input
- Settings window rebuilt: icon categories on the left (General, Appearance, Browsing, Tabs and panes, File operations, Search, Context menu, Shortcuts, Integration, About and updates) plus a "Find a setting" box that filters live over every category's names and descriptions
- The Context menu page now previews the real right-click menu beside the list, so hiding and reordering show at once
- New settings: theme "Follow system", 8 accent colors, show file extensions, open with a single click, start location (This PC / user folder), open settings folder

Fixed
- A disconnected network drive made the Search settings page and the address list stall on every redraw

## 0.19.0 (2026-12-15)

The GPUI interface becomes the stable version.

New
- Built-in editor (F4): Python, Rust and Markdown highlighting; keeps UTF-8, UTF-16 LE, CP949 and line endings. Notepad or another program can be chosen in settings
- Date modified and type columns
- "Replace if newer" for clashing names, copy naming, confirm before the Recycle Bin
- Touch: swipe to scroll, long press for the right-click menu

Fixed
- The program closed when a file was opened with its associated program
- "Drag out to Explorer" could close the program for the same reason
- A folder did not open when the finger or mouse moved slightly while pressing

## 0.18.0 (2026-12-15, pre-release)

The interface moved from egui to GPUI.

- The search index uses less memory
- Later starts read only the folders that changed, using the NTFS change journal (no administrator prompt)
- No graphics mode choice (DirectX 11 on Windows)

## 0.17.1 (2026-12-15)

Brings back the 0.16.2 features that 0.17.0 did not have.

Changed
- The OpenGL mode draws with the lightweight OpenGL renderer instead of wgpu, to use less memory
- Checks for a new version at every start (no once-a-day limit)
- Only one instance: starting it again brings the running window to the front
- "Compress to zip" asks for the name first (the folder or file name is filled in; Enter compresses)
- Extract submenu: current folder / folder named after the file / choose folder / other panel. "Current folder" and "choose folder" extract straight into that folder, and clashing names get a number. "Extract here" in the Windows menu extracts directly too
- "Add files to archive" on zip files (not password-protected ones; a clashing name gets a number)

## 0.17.0 (2026-12-14)

0.17.0 continues from the 0.16.1 source. These 0.16.2 features are not in it yet: the OpenGL lightweight renderer, the update check at every start, single-instance behaviour, naming a zip when compressing, the extract submenu, and adding files to an archive.

New
- Fast NTFS index (Settings → Search, off by default): reads the file table (MFT) of the disk directly. Windows asks for administrator approval when it is turned on, at startup and on reindex; the program itself stays unprivileged. Drives that are not NTFS, or a declined approval, use the ordinary method
- F2 renames right in the list: Enter applies, Esc cancels (the part before the extension is selected)
- Fixed "Currently running" saying DirectX 12 when the WGPU_BACKEND environment variable had chosen another mode
- The extract menu shows the folder it will create; several selected archives extract into their own folders
- Indexing time is shown (Settings → Search)
- Edit the right-click menu: in Settings → Context menu, hide items or change their order (on files and folders, and on empty space, separately). Reset puts it back

## 0.16.2 (2026-12-14)

New
- A name window when compressing to zip (the folder or file name is filled in)
- Add outside files to an archive; extract submenu (current folder / folder named after the file / choose folder)

Changed
- The OpenGL mode draws with the lightweight OpenGL renderer instead of wgpu, to use less memory
- Checks for a new version at every start (no once-a-day limit); only one instance can run

## 0.16.1 (2026-12-14)

Changed
- Delete now moves to the Recycle Bin without asking; only Shift+Delete asks, before deleting permanently
- Fixed overlapping settings screen and OpenGL selection going back to DirectX 12 on the next start; the settings show the mode in use

## 0.16.0 (2026-12-14)

New
- Automatic graphics mode: Vulkan where it works, otherwise OpenGL, DirectX 12 over Remote Desktop. Settings can also pick Auto/Vulkan/DirectX 12/OpenGL. Fixes slowness on old integrated graphics that fell back to software DirectX 12
- Text file preview (txt/md/log/ini/json/xml/csv and others, UTF-8/CP949 detected)
- "Extract here" on right-click; the Windows menu shows the app's own items on top
- Drag items inside an archive out to Explorer or the desktop
- OneDrive, Dropbox and Google Drive sync folders are detected
- Interface scale setting (80/90/100/110/125/150%)
- A screen for copy/move name clashes: keep both, replace, skip or add (1), item by item, with size and date
- File operation and context menu pages in Settings

## 0.15.0 (2026-12-13)

Changed
- Vulkan is now the default renderer (about 270 MB less memory on the test PC). It goes back to DirectX 12 if a start fails and uses DirectX 12 in Remote Desktop sessions; you can turn it off in Settings → General
- Faster search: less stutter while typing (about 4× faster with 600,000 files)
- Large pictures are shrunk while being read, so previews and thumbnails need far less memory and appear sooner
- Previews and thumbnails keep less memory
- Moving between folders inside an archive no longer re-reads it (from over 1 s to about 0.01 s with 100,000 entries)
- Hiding to the tray now really frees the memory of thumbnails and previews; they come back when you reopen

## 0.14.0 (2026-12-13)

New
- Japanese and Simplified Chinese. With a Japanese or Simplified Chinese Windows the app starts in that language
- Language files: put a translation file in the lang folder next to the program and pick it in Settings (Settings → General → Create template). Untranslated text appears in English

## 0.13.0 (2026-12-13)

New
- Checks for a new version once a day and shows it in the menu bar (you choose when to install; can be turned off in Settings → General)

Fixed
- Several windows from the Help menu (How to use, Check for updates, About) could be open side by side

## 0.12.0 (2026-12-13)

New
- Copy, move and delete use the Windows progress window: time remaining, pause, cancel. The app stays responsive with large files
- When a name already exists, Windows asks whether to replace, skip or keep both
- Ctrl+Z (Edit → Undo): undoes copy, move, delete to the Recycle Bin and rename, up to the last 20. Permanent deletes and replaced files cannot be undone
- The app closes only after file operations have finished

Fixed
- A message from an earlier action looked like an error in the delete and rename windows

## 0.11.0 (2026-12-13)

New
- Drag files out of the window into Windows Explorer, mail or a messenger
- Changes on drives added to search show up right away (fixed disks only; use "Reindex now" for USB and network drives)
- Select several files and press F2 to rename them together (numbers, dates, find and replace, preview, Edit → Undo rename)

Fixed
- Text overlapping on the "This PC" page in a narrow window (the Type and Total size columns are hidden to fit)

## 0.10.0 (2026-12-13)

New
- Explorer basics in the right-click menu: open, open with, open in new tab, show in Explorer, copy path, create shortcut, compress to zip, properties
- Right-click on empty space in a list: new folder, new text file, paste, refresh, select all, sort, open terminal, properties
- Copy, cut and paste work with Windows Explorer (Ctrl+C / Ctrl+X / Ctrl+V and the right-click menu)
- "More Windows options": opens the Explorer right-click menu as it is (including Send to and items added by installed programs)

## 0.9.0 (2026-12-13)

### New
- Update window: shows the installed version next to the latest one on GitHub. If there is a new version, "Update now" installs it, or you can open the release page. Settings are kept.
- A new "How to use" window with topics, a shortcut table and screenshots.

### Changed
- "Check for updates" and "About" in the Help menu are now separate windows.

## 0.8.0 (2026-12-13)

New
- Stays in the tray (Settings → General → Background, off at first). Closing the window hides it; quit from the tray menu or the File menu
- Start with Windows: starts in the tray without a window
- Global search hotkey (Ctrl+Alt+F by default): when hidden, only the search screen appears, and Esc hides it again. Double-click a result to open its location in the explorer
- While it stays in the tray, running it again brings up the existing window
- The search index can be turned off (Settings → Search). Uses less memory; file search is unavailable
- Update check (Help → Check for updates): asks GitHub for the latest version only when you press it, and points to the download page
- About and version history are in the Help menu (the "About" page in settings was removed)

Memory
- Memory saving setting (Settings → General → Memory): draws with Vulkan and uses much less memory. Off at first. If Vulkan cannot start, the next run goes back to DirectX 12
- Fonts are mapped instead of read into memory, so they use almost none
- Much less graphics memory is reserved in advance
- Memory is returned to Windows when hiding in the tray
- The index stores each folder path once and only names for files, so large collections use far less memory

CPU
- While indexing, the screen redraws only every 0.1 seconds and the indexing work runs at lower priority
- Fixed one CPU core staying busy while hidden in the tray

## 0.7.1 (2026-12-12)

- When sorting by name in This PC, drives follow drive letter order, like Windows Explorer

## 0.7.0 (2026-12-12)

New
- English interface (Settings → General). At first it follows the Windows display language
- Panel toolbar: back, forward, up, new folder, list/thumbnail view, refresh
- Each tab keeps its own back and forward history
- Sort This PC by name, type, total size or free space, ascending or descending
- Changeable shortcuts (Settings → Shortcuts). Quick search is now Ctrl+F by default
- Choice of index limit (600,000, 1.5 million, 3 million)
- Portable mode: with portable.txt next to the program, settings go to the data folder beside it

Screen
- New settings window: categories on the left, cards with descriptions, on/off switches, reset per page
- Pick the theme from pictures
- Windows default icons in lists, tabs, address bar and toolbar
- Cleaner colors in the light and dark themes

Fixed
- The window title showed an old version (v0.5)

Internal
- Code split into modules by feature

## 0.6.0 (2026-12-12)

- Settings window (Ctrl+,): general, view and search settings in one place
- Search: extensions and wildcards, quick search (Ctrl+P), search window (Ctrl+Shift+F), drives to search and excluded folders
- Preview: fit to window, fold and pin details, the previous picture is cleared when you change folders
- Drives and favorites merged into the address bar, saved sorting, hidden files not shown
- Panel number before the tabs, icons in empty cells of the thumbnail view
- Pictures whose extension differs from the real format also open
- License changed to MIT + Commons Clause (only selling is forbidden)
- Added the version history view

## 0.5.1 (2026-12-12)

- Menu bar (File, Edit, View, Settings, Help) and right-click menu
- Help window and About window

## 0.5.0 (2026-12-11)

- Renamed to R.S AllDir
- 1 to 4 panels with tabs per panel
- Open and extract zip, cbz, 7z and cb7
- Keyboard navigation and selection in lists
- Changed the rendering method to fix a startup crash with some graphics drivers

## 0.4.0 (2026-12-11)

- Live watching of file changes, saved index
- Multiple selection, drag and drop

## 0.3.0 (2026-12-11)

- Copy, move, rename and delete files (Recycle Bin first)
- Thumbnails, slideshow, shortcuts

## 0.2.0 (2026-12-11)

- PDF page view

## 0.1.0 (2026-12-11)

- File search, four-pane browsing, image preview
