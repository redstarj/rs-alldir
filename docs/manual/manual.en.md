# R.S AllDir User Manual

<!-- manual-version: 0.21.69 -->

This manual is built into the app, so it updates together with the app version. Open it from Help > User manual, or press Ctrl+K and search for "manual". Type in the search box at the top to filter the table of contents.

- Button labels have roomy vertical padding, and the selection check sits in its own fixed-width slot so letter spacing does not shift.
All images are mockups, not real screenshots. See `CAPTURE-CHECKLIST.md` for the rules to replace them with real captures.

## Getting started and layout
<!-- actions: help_manual help help_about help_update help_changelog settings theme_dark theme_light toggle_index toggle_parallel toggle_scan_cache quit -->

- Top menu bar: File, Edit, View, Go, Tabs, Tools, Settings, Help.
- The center holds file panels. Up to 4 panels can be shown, with a preview panel on the right or below.
- The status line shows the current state, job progress, and the basket and job-history buttons.
- There is no left sidebar. Favorites and recent folders open from the Go menu and the command palette.
- Help > Shortcut guide opens the shortcut page in Settings. Help > Check for updates checks immediately; Change history opens the GitHub CHANGELOG.
- Pick dark or light under Theme in the View or Settings menu. Every screen is made to stay readable in both themes.
- Frequently changed options can be changed from the menus without opening Settings. The View menu has view mode, sort, panel count, preview, folder sizes, hidden files, file extensions, and theme; the Settings menu has index on/off, parallel processing, and the check cache. The current value is checked, changes apply immediately and are saved, and the menus and Settings window show the same values.

## Basic navigation
<!-- actions: open go_back go_forward go_up path_input fav_add refresh toggle_hidden toggle_ext reveal properties open_with shell_menu shell_verb_link shell_verb_print shell_verb_runas shell_verb_pintohome shell_verb_pintostartscreen shell_verb_mount -->

- Double-click a folder or press Enter to open it. Files open in their associated program.
- Back, Forward, and Up are on the panel toolbar and the Go menu. Address input lets you type a path, with subfolder completion while typing.
- F5 refreshes. Hidden files toggle under the View menu.
- Add frequent folders to Favorites and open them from the Go menu.
- The right-click menu puts R.S AllDir features first and Windows features below the separator: open location in Explorer, Properties, Open with, create shortcut, print, run as administrator, pin to Quick access or Start, and mount ISO images.

## Panels and tabs
<!-- actions: new_tab close_tab reopen_tab next_tab prev_tab switch_panel panels_1 panels_2 panels_3 panels_4 toggle_sync view_grid_l view_grid view_grid_s view_list view_simple sort_name sort_size sort_date sort_ext sort_created sort_link sort_attrs sort_tags -->

- Panel count is 1 to 4: side by side, one large plus two stacked, or 2x2. Drag boundaries to resize; ratios are saved.
- Each panel has its own tabs: new tab, close tab, reopen closed tab.
- View modes: large icons, medium icons, small icons, details, simple list.
- Sort by name, size, modified date, type, created date, link target, attributes, or tags. Column headers also sort.
- Sync browsing makes the other panel follow into the same-named subfolder.

## Select, copy, move, delete
<!-- actions: copy cut paste copy_path copy_other move_other delete undo redo select_all select_pattern invert_selection select_none filter filter_clear -->

- Ctrl+C copy, Ctrl+X cut, Ctrl+V paste. Ctrl+F5 copies to the other panel, Ctrl+F6 moves there.
- On a name conflict, choose overwrite, keep both, skip, or cancel. The default can be changed in Settings. Once decided in AllDir, Windows does not ask again.
- Choice popups for copy, move, delete, overwrite, and cleanup show each option as a large box button. The chosen box is clearly marked with a filled color, bold text, a check mark, and a focus border. The confirm button names the action (for example Move to Recycle Bin, Overwrite) and is separate from Cancel; dangerous actions are red. Selected count, size, and representative paths are summarized in a box. Move between boxes with arrow keys or Tab, run with Enter, cancel with Esc.
- Delete sends to the Recycle Bin without asking. Only Shift+Delete asks for permanent deletion.
- Ctrl+Z undoes and Ctrl+Y redoes copy, move, rename, and Recycle Bin moves. Permanent deletion cannot be undone.
- The list filter narrows the current list by name. Select by pattern picks files with a pattern such as `*.jpg`.

## Rename
<!-- actions: rename batch_rename new_folder new_text -->

- F2 renames, Ctrl+F2 batch-renames with rules such as `{name}_{n}`.
- New folder (Ctrl+N) and new text file are under File > New and the empty-area right-click menu.

## Archives
<!-- actions: zip_create archive_create_7z archive_create_tar zip_create_named zip_extract zip_extract_folder zip_extract_pick zip_add edit terminal -->

- Create Zip, 7z, and TAR archives. Extra options set split archives and passwords (Zip and 7z). TAR does not support passwords. For zip files you share, a password in English letters and numbers is safest.
- Archives open like folders. Inside zip/cbz you can add, delete, rename, and create folders. 7z and cb7 are read-only.
- Split archives (`name.zip.001` and similar) can be opened from any part; reading starts from the first part. A missing middle part is named.
- Extract here, into a named folder, or into a chosen folder. Name conflicts use the same policy as copy and move.
- Edit (F4) opens the selected file in an editor. Open terminal starts a terminal in the current folder.

## Preview: images, documents, PDF
<!-- actions: toggle_preview preview_side compare_preview -->

- Selecting a file shows an image, document text, or the first PDF page in the preview panel. Ctrl+P toggles it; its position can move right or below.
- Images and PDFs zoom with Ctrl+ +/- and Ctrl+wheel, pan by dragging, and rotate 90 degrees. Images can flip horizontally.
- Documents are shown as text and tables. hwp/hwpx and docx/xlsx/pptx are read. Encrypted documents may show only the front part or an error.
- Compare preview overlays two images for comparison.

## Video and audio preview with subtitles
<!-- actions: -->

![Video preview mockup](images/media-preview-mockup.png)
Mockup image (not a real screenshot)

- Selecting a video (mp4, m4v, mov, wmv, avi, mkv, webm) or audio file (mp3, m4a, aac, wav, flac, ogg, opus, wma) plays it inside the preview panel. There is no separate player window; the goal is finding the right file and scene, not professional playback.
- Play/pause, seek bar, -10s/+10s, volume, and mute live in the panel. Space toggles play; with preview focus, Left/Right seek 5 seconds.
- Autoplay is off by default and can be enabled in Settings. Volume and mute are saved.
- A same-name subtitle file (.srt, .vtt, .ko.srt, and similar) shows one subtitle line in the panel. The subtitle toggle is saved. Subtitle styling and multi-track management are not supported.
- Playback depends on Windows codecs. Without a codec, a notice is shown instead. No FFmpeg or codec pack is bundled.
- Changing the file or closing the panel or preview stops playback.
- Video and audio inside an archive can also play in the preview panel. The file is extracted to an app-only temporary folder for playback; choosing another file, closing preview, or quitting the app deletes the temporary file. Leftovers from an abnormal exit are cleaned on the next start.
- Large-file limits: video is extracted only up to 512 MB and audio up to 128 MB. Larger files are not extracted, and the file size and limit are shown. Both the declared archive size and the actual extracted size are checked.
- A same-name subtitle inside the archive (.srt, .vtt, .ko.srt, and similar) is extracted together and shown as one subtitle line. Encrypted archives require the password entered when opening the archive; without it, playback does not start and the reason is shown.
- The archive preview notice is split into three short lines for temporary extraction, deletion timing, and size limits. Even in a narrow preview, the text stays inside its box and does not overlap the content below.

## Search and search preview
<!-- actions: find_here search_window search_big -->

- Ctrl+F searches this folder; Ctrl+Shift+F opens the full search window. Open search window large opens a separate large window.
- Query syntax: `a | b` (either), `!word` (exclude), `(a|b) c`, `size:>10mb`, `date:>2026-01-01`, `date:today`, `date:last7d`, `ext:mp4;mkv`, `tag:work`, `label:red`, combined freely.
- Document-content search runs only when the Document contents chip is on, so normal search stays fast.
- Search results also play video and audio previews. Changing the query or selection stops the previous sound. Main preview and search preview never play at the same time.
- Video results show a representative thumbnail and a duration badge. Only visible items are captured, and network paths skip automatic capture.

## Saved searches
<!-- actions: -->

- Save frequent search conditions with a name and reopen them later. Scope (all or current folder), kind chips, and the document-content switch are saved too.
- Up to 100 are kept and survive restart. Open them from the search overlay, the separate search window, or the command palette.
- Presets: videos from the last 7 days, files over 100 MB, and document-content search.

## Command palette
<!-- actions: command_palette -->

![Basket and command palette mockup](images/basket-palette-mockup.png)
Mockup image (not a real screenshot)

- Open with Ctrl+K. Find features by Korean name, English name, or Korean initials (for example, initials for "duplicates").
- Run menu, tool, settings-page, favorite, recent-folder, workspace, user-command, and saved-search actions from one place.
- Use Up/Down to choose, Enter to run, Esc to close. Recent commands come first.
- It does not open while renaming or typing a path, so it never interrupts input.

## Basket
<!-- actions: basket_add basket_open -->

- Collect files from many folders and search results and process them together. Ctrl+B adds; Ctrl+Shift+B or the status-line button opens it. No left sidebar is used.
- Count and total size are shown and survive restart. The same file is added once.
- Copy or move to the other panel or current folder, archive, or send to the Recycle Bin in one batch, using the same conflict policy and job queue.
- Missing files are reported first, with a choice to continue without them.

## Labels, tags, and new columns
<!-- actions: tag_edit -->

![Classification mockup](images/classify-mockup.png)
Mockup image (not a real screenshot)

- Attach 6 color labels and text tags to files and folders from Tools > Labels & tags, the right-click menu, or search results.
- Label dots and tags appear in lists and search results. Search with `tag:work`, `label:red`, combined with other conditions.
- Records are not stored inside the file; they are saved by path in this PC's app settings. Renaming or moving inside AllDir carries them, but copies, files moved or renamed outside the app, and other PCs do not. Records are not silently deleted, so they reappear if a file returns to the original path. The cap is 20,000 records.
- New columns: Date created, Link target, Attributes, Tags. Toggle them in Settings, sort from headers, resize from the right boundary; widths are saved per panel. In a narrow panel they hide first, in the order link target, attributes, tags, type, date created.
- There is no video duration or resolution column. Duration appears on video thumbnail badges, and probing resolution for every row could slow scrolling.

## Flat subfolder list
<!-- actions: flat_toggle -->

- From the View menu, everything below the current folder is shown in one list with relative paths. Grouping by date, type, or size is supported.
- Caps are 20,000 shown items and 300,000 visited items, with progress and cancel. Link folders are not followed, so cycles cannot trap the scan.
- Search finds by condition, filter narrows the current list by name, and the flat list shows everything below this folder. They have different jobs.

## Folder sizes, disk usage, large files
<!-- actions: toggle_folder_size space_map space_large -->

![Space cleanup mockup](images/space-map-mockup.png)
Mockup image (not a real screenshot)

- Folder sizes toggle under the View menu. When the index is ready, visible folders are totaled in one pass and marked with a small dot and tooltip as index-based. F5 recalculates. Network folders are not calculated, to avoid freezes.
- The disk usage map opens on the current folder by default. At the top you can switch the target between the current folder, a folder selected in the list, a folder you pick directly, or a drive (C:, D:, ...). The actual path, basis (index-based/direct scan), total size, and file count are shown. Changing the target cancels the previous scan and rescans only the new target. The large-files tab uses the same target.
- Bar length is the share of the total. An item that is 32.4% of the total fills only 32.4% of the width, with the remaining track visible. Name, size, share, and path use fixed columns with ellipsis; hovering a bar shows the full path.
- Clicking a folder bar or a folder name in the tree goes inside that folder. Use the breadcrumb path and Back/Parent buttons to return. The subtree expands and collapses with ▶, and each row shows name, size, share, and a bar.
- Cleanup candidates such as target, node_modules, .cache, Temp, old installers, Cargo/Gradle/npm/pip caches, and local AI models are shown with a reason, last-modified date, and safety grade (can be rebuilt / check first / excluded as system). A name alone never means it is safe to delete, and nothing is selected by default. System folders and standard user folders themselves (Documents, Downloads, ...) are excluded. Selected items are reviewed with paths and total size, then sent to the Recycle Bin through the existing confirmation.
- Filter by kind (video/image/audio/archive/document/other), size, age, and search. Kind colors are used sparingly, on bars only. Folders skipped for permissions and read errors are shown as a partial scan. Interim results appear during the scan, and cancelling keeps what was found.
- The large-files list shows the top 100 files under the current folder or drive with size, path, and modified date. Open location and add-to-basket are available. It is a separate entry from the `size:` search condition.

## Job history, redo, and queue
<!-- actions: jobs_open -->

![Job queue mockup](images/job-queue-mockup.png)
Mockup image (not a real screenshot)

- Copy, move, delete, archive creation, and extraction enter a queue and run one at a time. The status line shows progress and the waiting count.
- Waiting jobs can be cancelled, and the running copy/move/delete can be cancelled from the status line. Jobs that cannot cancel midway, such as archive creation, say why.
- Name conflicts and archive passwords are asked when the job reaches the front. Later jobs do not jump ahead.
- Job history keeps only the latest 100 jobs in memory and writes no log file. Archive passwords are not stored. Details shows the untruncated error, succeeded/failed/cancelled counts, and failed files, and can copy the full error. Retrying a failed, cancelled, or partial job requires a confirmation, and name decisions are asked again.
- Ctrl+Y redoes an undone copy, move, rename, or Recycle Bin move. Existing names are never silently overwritten.

## Duplicate finder
<!-- actions: find_duplicates -->

![Duplicate finder mockup](images/duplicates-mockup.png)
Mockup image (not a real screenshot)

- Files with the same size and contents are grouped. Each group shows image or video thumbnails side by side; other files show icons.
- One file per group is recommended to keep, with a plain-language reason. Nothing is selected right after checking; press Select recommendations to select the rest. Selecting the last remaining file in a group is blocked.
- Selected files go to the basket or the Recycle Bin. The Recycle Bin button first opens a confirmation with count, size, check scope, and sample paths; 100 or more items also require typing the count. Each group has its own This group only button. Nothing is permanently deleted; job history and undo are reused. Windows will not ask again, but a file that cannot go to the Recycle Bin may trigger a Windows permanent-delete question—cancel there if unsure.
- Only the first 40 groups render at first, with Show more, so thumbnails are made only for visible groups.
- Checking differs from the index. The index knows names, sizes, and dates, so it gathers candidates quickly, but proving files identical requires reading their contents. Only same-size candidates are read; large files are first compared by their opening part, and only remaining candidates are read in full. After collecting, the plan is shown first (step 1 prefix count, then step 2 content check up to a maximum), so the count growing at the step change is expected. Progress and time left are based on bytes read, not file count, and speed counts only recent actual reading. Cache hits do not inflate speed, the cache count is shown per step, and time left shows as estimating until there are enough samples. Regardless of the parallel setting, SSD and unknown drives use up to 4 workers, network/HDD/USB up to 2, and candidates are read in path order.
- Right before sending to the Recycle Bin, exact-duplicate selections and the files to keep are read again without the cache to confirm they are truly identical. Files that differ are excluded and reported, and the confirmation reopens with the remaining count. The re-check shows progress and can be cancelled. Putting files in the basket is not deletion, so it is not re-checked.

## Photo cleanup
<!-- actions: photo_cleanup -->

![Photo cleanup mockup](images/photo-cleanup-mockup.png)
Mockup image (not a real screenshot)

- No setup: pick a folder and it is checked including subfolders. Open it from Tools, the command palette, or the tools window card.
- Exact duplicate photos come first as thumbnail groups. Nothing is selected right after checking; press Select recommendations to select the rest. Sending to the Recycle Bin first shows count, size, scope, and sample paths, and 100 or more items require typing the count. One-group sending is separate.
- Exact groups and cleanup candidates appear first, while similar photos continue checking in the background. You can review exact groups and candidates during that check, cancel only the similar check, and start it again later.
- Similar photos are shown separately. Resized or slightly edited photos are never selected automatically; check them visually and choose. Similar checking covers up to 6,000 representative photos.
- Cleanup candidates: large photos (10 MB or more), old photos (3 years or more), copy-style names, and temp/download folders. Candidates are not selected automatically either.
- Selected photos go only to the basket or the Recycle Bin. The summary shows checked photos, exact groups, similar groups, candidates, selected count, and selected size.

## Scan scope choice
<!-- actions: -->

![Scan scope mockup](images/scan-scope-mockup.png)
Mockup image (not a real screenshot)

- At the top of the scope screen you can pick a minimum size (All, 100KB and up, 1MB and up). The default is All. Small duplicates save little space but make up most of the count, so raising the minimum makes whole-drive checks much faster. It applies to both duplicate finder and photo cleanup (exact, similar, and candidates) and is shown in the result scope.
- Duplicate finder and photo cleanup first ask for a check scope: current folder (the folder you are viewing), folder selected in the list, pick a folder yourself, whole current drive, or all fixed drives. Each card shows the real path. Picking a folder yourself checks only the folder chosen in the Windows folder picker.
- Whole-drive checks exclude system folders such as Windows, Program Files, and AppData. The result header states the scope, roots, whether the index was used, and what was excluded.
- When the index covers the chosen drives, candidates are collected quickly from indexed files; otherwise a direct scan runs with progress and cancel. Index-based checks do not see files missing from the index or folders excluded from it.
- Even with zero results, the checked count, scope, reason, and wider-scope buttons are shown. Change scope and rescan from the results.
- If another tool job is running, the reason and a Cancel button appear in the same window. Clicking never appears to do nothing.

## Folder compare and list export
<!-- actions: compare_folders export_csv export_txt export_html tools ntfs_index terminal -->

- Folder compare compares the current panel with the other panel: only left, only right, different, and same.
- List export saves the current list as CSV, TXT, or HTML.
- The tools window collects tools as cards. Rebuild NTFS fast index recreates the name index from scratch and may need administrator rights.

## Settings and updates
<!-- actions: -->

- Settings cover theme, view, columns, shortcuts, autoplay, volume, and parallel processing. Parallel processing is off by default and helps most on many-core PCs with an SSD. Duplicate and photo checks read in parallel automatically within safe limits, regardless of this option.
- The check cache is on by default. It stores file path, size, and modified time with hashes and photo fingerprints in scan-cache.txt in the settings folder, up to 50,000 entries, so the same file is not read again on the next check. Least-recently-used entries are removed first. Long checks save periodically, and cancelling still saves the hashes and fingerprints computed so far for the next check. If you do not want file paths stored, turn the check cache off in Settings or press Clear check cache. Turning it off stops new records; clearing deletes all stored paths, hashes, and fingerprints.
- Updates are checked at startup and hourly. When a new version exists, click the badge right of the menu bar to install. This manual is built into the app and changes with the same version.
- Version and update history are under Settings > Info and the Help menu.

## Shortcuts
<!-- actions: -->

- Ctrl+K command palette, Ctrl+B add to basket, Ctrl+Shift+B open basket
- Ctrl+F search this folder, Ctrl+Shift+F full search, Ctrl+P toggle preview
- F2 rename, Ctrl+F2 batch rename, F4 edit, F5 refresh
- Ctrl+F5 copy to other panel, Ctrl+F6 move to other panel
- Ctrl+Z undo, Ctrl+Y redo, Delete Recycle Bin, Shift+Delete permanent delete
- Space play/pause video and audio; with preview focus, Left/Right seek 5 seconds
- Keys that collide with Windows defaults are not used as program shortcuts.

## Troubleshooting
<!-- actions: -->

- If a video does not play, Windows may lack the codec. The file information still shows in preview; use a dedicated player for playback.
- If duplicate or photo checks look empty, check the scope. Only the current folder may have been checked. Rescan with a wider scope.
- If tags do not show, check whether the path changed. Copies and files moved outside the app do not carry tag records.
- If search is slow, check whether the Document contents chip is on. Document-content search runs only when it is on.
- If memory seems to grow, check Memory return and the memory diagnostic log under Settings > Info and updates.
