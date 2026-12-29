# 버전 기록

**한국어** | [English](CHANGELOG.en.md)

## 0.21.69 (2026-12-29)

### English

- Fixed: Zip files locked with a Korean password by Bandizip and similar programs now open. The right password used to be reported as wrong.
- Note: For zip files you share, a password in English letters and numbers is safest, because programs store Korean passwords differently. A zip made here with a Korean password may not open in some other programs.

### 한국어

- 수정: 반디집 같은 프로그램에서 한글 암호로 잠근 zip이 열립니다. 전에는 암호를 맞게 넣어도 틀렸다고 나왔습니다.
- 참고: 프로그램마다 한글 암호를 저장하는 방식이 달라, 다른 사람과 주고받을 zip은 영문과 숫자 암호가 안전합니다. 이 프로그램에서 한글 암호로 만든 zip은 다른 프로그램에서 안 열릴 수 있습니다.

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

### English

- Fixed: Button labels no longer clip at the top or bottom or look squeezed. Target, tab, choice, delete, overwrite, and settings buttons now use roomier height and line height that follow the font-size setting, labels never shrink, and the selection check sits in a fixed-width slot so spacing stays steady.
- Note: The built-in manual was updated together with this version.

### 한국어

- 수정: 버튼 글자가 위아래로 잘리거나 자간이 줄어든 것처럼 보이지 않습니다. 대상·탭·선택·삭제·덮어쓰기·설정 버튼의 높이와 줄높이를 글자 크기 설정에 맞춰 넉넉히 하고, 글자는 줄이지 않으며, 선택 체크 표시는 고정 폭 칸에 따로 둬 간격이 일정합니다.
- 참고: 사용설명서도 이번 버전과 함께 갱신했습니다.

## 0.21.66 (2026-12-28)

### English

- Menu convenience: view mode, sort, panel count, preview, folder sizes, hidden files, file extensions, and theme are in the View menu; index, parallel processing, and the check cache toggles are in the Settings menu. Current values are checked, apply immediately, and stay in sync with the Settings window.
- Photo cleanup and duplicate checks now read in parallel automatically (local up to 4 workers, network up to 2), regardless of the parallel-processing setting. Exact duplicates and cleanup candidates appear first while similar photos continue in the background; progress shows stage, count, speed, and estimated time left.
- Added a check cache (Settings, on by default): path, size, and modified time with hashes/photo fingerprints are stored in scan-cache.txt in the settings folder, up to 50,000 entries, so unchanged files are not read again. It can be turned off or cleared. Large same-size files are filtered by a prefix hash before full hashing.
- Disk usage map: opens on the current folder, target can be switched to a selected folder, a picked folder, or a drive, with path, basis, total, and file count shown. Bar length is now the true share of the total. Folder bars drill inside, with breadcrumb, Back/Parent, and an expandable subtree. Cleanup candidates with reasons, dates, and safety grades, kind/size/age/search filters, partial-scan counts, and interim results were added. Nothing is selected by default.
- Choice popups (copy/move/delete/overwrite/cleanup) now use large box buttons: the chosen box is filled, bold, checked, and focus-bordered; confirm buttons name the action and dangerous actions are red; count, size, and representative paths are summarized. Arrow keys/Tab move, Enter runs, Esc cancels.
- Note: The built-in manual was updated together with this version.

### 한국어

- 메뉴 편의: 보기 방식·정렬·패널 수·미리보기·폴더 크기·숨김 파일·파일 확장명·테마를 보기 메뉴에서, 색인·병렬처리·검사 캐시를 설정 메뉴에서 바로 바꿉니다. 지금 값에 체크가 붙고 바로 적용·저장되며 설정 창과 같은 값을 봅니다.
- 그림 정리와 중복 검사가 설정 병렬 옵션과 무관하게 자동으로 나눠 읽습니다(로컬 최대 4개, 네트워크 최대 2개). 완전히 같은 그림과 정리 후보를 먼저 보여 주고 비슷한 그림은 뒤에서 이어서 검사하며, 진행 단계·개수·속도·남은 시간을 표시합니다.
- 검사 캐시를 추가했습니다(설정, 기본 켜짐). 파일 경로·크기·수정시각과 해시·그림 지문을 설정 폴더 scan-cache.txt에 최대 50,000개까지 저장해 바뀌지 않은 파일을 다시 읽지 않습니다. 끄기와 지우기가 됩니다. 큰 같은 크기 파일은 앞부분 해시로 먼저 거른 뒤 전체를 읽습니다.
- 디스크 사용량 지도: 현재 폴더를 기본으로 열고, 목록에서 고른 폴더·직접 고른 폴더·드라이브로 대상을 바꿀 수 있으며 실제 경로·검사 기준·총 크기·파일 수를 표시합니다. 막대 길이는 전체 대비 비율 그대로입니다. 폴더 막대를 누르면 안으로 들어가고, 위쪽 경로·뒤로·상위 버튼과 펼치는 하부 트리가 있습니다. 이유·날짜·안전 등급이 있는 정리 후보, 종류·크기·오래된 정도·검색 필터, 부분 검사 표시, 중간 결과를 추가했습니다. 기본 선택은 0개입니다.
- 복사·이동·삭제·덮어쓰기·정리 확인 팝업의 선택지를 큰 박스 버튼으로 만들었습니다. 고른 박스는 색 채움·굵은 글자·체크·포커스 테두리로 표시되고, 확인 버튼에는 동작 이름이 적히며 위험한 동작은 빨간색입니다. 개수·크기·대표 경로를 요약합니다. 방향키·Tab 이동, Enter 실행, Esc 취소가 됩니다.
- 참고: 사용설명서도 이번 버전과 함께 갱신했습니다.

## 0.21.65 (2026-12-28)

### English

- Changed: File sizes are now shown with the familiar KB, MB, GB, and TB labels everywhere, including archive preview limits (video 512MB, audio 128MB) and photo-cleanup candidates (large photos 10MB or more). The underlying size calculations and limits are unchanged.
- Note: The built-in manual was updated together with this version.

### 한국어

- 변경: 파일 크기를 모든 화면에서 익숙한 KB·MB·GB·TB 단위로 표시합니다. 압축 미리보기 제한(영상 512MB, 음성 128MB)과 그림 정리 후보(큰 그림 10MB 이상)도 포함됩니다. 실제 크기 계산과 제한값은 바뀌지 않았습니다.
- 참고: 사용설명서도 이번 버전과 함께 갱신했습니다.

## 0.21.64 (2026-12-28)

### English

- Fixed: The archive media preview notice no longer overflows the preview box or overlaps the content below it. Temporary extraction, deletion timing, and the 512 MB video / 128 MB audio limits are now three short lines that wrap inside narrow previews; extraction progress, errors, and the subtitle notice use the same width limits.
- Note: The built-in manual was updated together with this version.

### 한국어

- 수정: 압축 미디어 미리보기 안내가 미리보기 상자 밖으로 넘치거나 아래 내용과 겹치지 않습니다. 임시 추출, 삭제 시점, 영상 512MB·음성 128MB 제한을 짧은 세 줄로 나누어 좁은 미리보기에서도 상자 안에서 줄바꿈되며, 추출 진행·오류·자막 안내도 같은 폭 제한을 받습니다.
- 참고: 사용설명서도 이번 버전과 함께 갱신했습니다.

## 0.21.63 (2026-12-28)

### English

- Added: Video and audio inside archives now play in the preview panel. The selected file is extracted to an app-only temporary folder, with progress and cancel, and the temporary file is deleted when another file is chosen, preview closes, or the app quits. Leftovers from an abnormal exit are cleaned on the next start.
- Added (limits): Temporary extraction is limited to 512 MB for video and 128 MB for audio. Larger files are not extracted; the preview shows the file size and limit. Both declared and actual extracted sizes are checked.
- Added: Same-name subtitles inside the archive are extracted together and shown as one line. Encrypted archives use the password already entered for that archive; without a password, playback does not start and the reason is shown.
- Note: The built-in manual was updated together with this version.

### 한국어

- 추가: 압축 파일 안의 영상·음성을 미리보기 패널에서 재생할 수 있습니다. 고른 파일을 앱 전용 임시 폴더에 풀며 진행률과 취소를 표시하고, 다른 파일을 고르거나 미리보기를 닫거나 앱을 종료하면 임시 파일을 지웁니다. 비정상 종료 잔여물은 다음 시작 때 정리합니다.
- 추가(제한): 임시 추출은 영상 512MB, 음성 128MB까지만 합니다. 더 큰 파일은 풀지 않고 파일 크기와 제한을 표시합니다. 압축 목록 크기와 실제 풀린 크기를 모두 검사합니다.
- 추가: 압축 안 같은 이름 자막도 함께 임시로 풀어 한 줄로 표시합니다. 암호 압축은 그 압축 파일에 이미 입력한 암호를 쓰며, 암호가 없으면 재생하지 않고 이유를 표시합니다.
- 참고: 사용설명서도 이번 버전과 함께 갱신했습니다.

## 0.21.62 (2026-12-28)

### English

- Fixed (safety): Duplicate finder and photo cleanup no longer select everything except the keeper by default. A check now finishes with nothing selected; press Select recommendations to select the rest.
- Added (safety): Sending duplicates or photos to the Recycle Bin first opens a confirmation showing the exact count, total size, check scope, and sample paths. Sending 100 or more items also requires typing the count. Each group has a separate This group only button.
- Fixed: Job history details now show the untruncated error, succeeded/failed/cancelled counts, and the failed-file list, with Copy full error. Retry requires a confirmation because file state may have changed.
- Added: Check scope now includes Pick a folder yourself through the Windows folder picker. Current folder and folder selected in the list show their real paths, removing ambiguity.
- Fixed: Cancelling a duplicate or photo check returns to the Tools title and tool cards with a fixed-height notice, instead of leaving the photo-cleanup title over the cards with a misaligned Cancelled box.
- Note: Ordinary Recycle Bin moves do not show a second Windows confirmation after the app confirmation. The Windows progress window may still appear, and a file that cannot go to the Recycle Bin may trigger a Windows permanent-delete question; cancel there if unsure.

### 한국어

- 수정(안전): 중복 찾기와 그림 정리가 남길 파일 외 전체를 기본 선택하지 않습니다. 검사가 끝나면 아무것도 선택되지 않으며, 추천대로 선택을 눌러야 나머지가 선택됩니다.
- 추가(안전): 중복·그림을 휴지통으로 보내기 전에 정확한 개수, 전체 크기, 검사 범위, 대표 경로 확인창이 열립니다. 100개 이상이면 보낼 개수를 직접 입력해야 합니다. 묶음마다 이 묶음만 버튼도 따로 있습니다.
- 수정: 작업 기록 상세에서 잘리지 않은 오류, 성공·실패·취소 개수, 실패한 파일 목록을 보고 오류 전체를 복사할 수 있습니다. 파일 상태가 바뀌었을 수 있어 다시 시도 전에 확인창을 거칩니다.
- 추가: 검사 범위에 Windows 폴더 선택창으로 고르는 폴더 직접 고르기를 넣었습니다. 현재 폴더와 목록에서 고른 폴더는 실제 경로를 표시해 애매함을 없앴습니다.
- 수정: 중복·그림 검사를 취소하면 그림 정리 제목 아래 도구 카드와 어긋난 취소 칸이 남지 않고, 도구 제목·카드와 고정 높이 안내로 돌아갑니다.
- 참고: 일반적인 휴지통 이동은 앱 확인 뒤 Windows 확인창이 다시 뜨지 않습니다. Windows 진행 창은 보일 수 있고, 휴지통에 넣을 수 없는 파일은 Windows가 영구 삭제 여부를 물을 수 있으니 확신이 없으면 그 창에서 취소하세요.

## 0.21.61 (2026-12-28)

### English

- Added: A built-in user manual (Help > User manual, or Ctrl+K and search "manual"). It has a table of contents, full-text search, a version display, and dark/light support, and covers recent features in detail: video/audio preview with subtitles, search preview, basket, command palette, video thumbnails, folder sizes/disk usage/large files, job history/redo/queue, labels/tags/saved searches/flat list/new columns, duplicate finder, photo cleanup, and scan scope choice, plus basic navigation, search, archives, preview, and shortcuts.
- Added: The manual source lives in `docs/manual/` (Korean and English) and is embedded in the build, so the manual updates together with the app version. Tests enforce the link: the manual version must match the Cargo version, every menu action must be documented, documented actions must exist, the Korean and English manuals must match, referenced images must exist and be embedded, and the changelog must carry the current version. Adding a feature without updating the manual now fails tests.
- Added: Existing mockup images are included under `docs/manual/images/` and labeled as mockups, not real screenshots, both in the manual text and in the app. `docs/manual/CAPTURE-CHECKLIST.md` defines real-capture file naming (`<section>-<dark|light>-<version>.png`), the scene list, and a privacy checklist; user screenshots with personal paths or document titles are never put into the manual.
- Note: Japanese and Chinese manual window strings are translated, but the body still shows in English for now. Including the manual Markdown and images in the release zip needs one packaging line in `.github/workflows/release.yml`, which the repository owner must add because the Muse GitHub app cannot push workflow files; until then the built-in manual is the reference.

### 한국어

- 추가: 앱 내장 사용설명서를 넣었습니다(도움말 > 사용설명서, 또는 Ctrl+K에서 "사용설명서" 검색). 목차, 본문 검색, 버전 표시, 다크·라이트를 지원하고, 최근 기능을 자세히 설명합니다: 영상·음성 미리보기와 자막, 검색 미리보기, 담기 바구니, 명령 팔레트, 영상 섬네일, 폴더 크기·디스크 사용량·큰 파일, 작업 기록·다시 실행·대기열, 라벨·태그·저장 검색·한 목록·새 열, 중복 찾기, 그림 정리, 검사 범위 선택. 기본 탐색·검색·압축·미리보기·단축키도 목차에 있습니다.
- 추가: 설명서 원본은 `docs/manual/`(한국어·영어)에 두고 빌드에 포함해, 앱 자동업데이트와 함께 설명서도 같은 버전으로 바뀝니다. 테스트가 연동을 강제합니다: 설명서 버전은 Cargo 버전과 같아야 하고, 모든 메뉴 액션이 설명서에 있어야 하며, 설명서 액션은 실제 메뉴에 있어야 하고, 한국어·영어 설명서가 서로 맞아야 하며, 참조 그림이 실제로 있고 앱에 포함돼야 하고, 변경 기록에 이번 버전이 있어야 합니다. 설명서를 안 고치고 기능을 추가하면 테스트가 실패합니다.
- 추가: 기존 목업 이미지를 `docs/manual/images/`에 넣고 실제 캡처가 아닌 목업임을 본문과 앱 화면에 표시했습니다. `docs/manual/CAPTURE-CHECKLIST.md`에 실제 캡처 파일명 규칙(`<장>-<dark|light>-<버전>.png`), 찍을 장면 목록, 개인정보 확인 목록을 만들었습니다. 개인 경로·문서 제목이 보이는 사용자 스크린샷은 설명서에 넣지 않습니다.
- 참고: 일본어·중국어는 설명서 창 문자열만 번역돼 있고 본문은 아직 영어로 보여 줍니다. 릴리스 zip에 설명서 Markdown과 이미지를 함께 넣으려면 `.github/workflows/release.yml` 포장 단계에 한 줄이 필요한데, Muse GitHub 앱은 워크플로 파일을 직접 push할 수 없어 저장소 소유자가 한 번 넣어 줘야 합니다. 그 전까지는 앱 내장 설명서가 기준입니다.

## 0.21.60 (2026-12-28)

### English

- Fixed: Duplicate finding and photo cleanup no longer appear to do nothing. Opening either tool closes the disk-usage popup that could cover the tools window, brings the scope screen to the front, and shows a clear busy notice with Cancel inside the same window when another tool job is already running.
- Added: A scope choice before duplicate and photo checks: current folder, selected folder when one is selected, whole current drive, or all fixed drives. Whole-drive checks exclude Windows, Program Files, AppData, and other system folders, and the result header states the scope, roots, whether indexed files or a direct scan were used, and what was excluded. A Change scope button is available on results.
- Improved: Whole-drive checks use indexed files to collect candidates quickly when the index covers the chosen drives; otherwise they scan directly in the background with progress and cancel. Duplicate scanning counts sizes first and only collects same-size candidates, so it does not hold every path in memory. Empty results now show how many files or photos were checked, the scope, why nothing was found, and buttons for a wider scope.
- Fixed: Disk usage map bars no longer collapse into unnamed lines. Each bar keeps its height and shows the item name, full path, size, and percentage of the total in both dark and light themes.

### 한국어

- 수정: 중복 찾기와 그림 정리를 눌러도 아무것도 안 나오는 것처럼 보이던 문제를 고쳤습니다. 두 도구를 열면 도구 창을 가릴 수 있던 디스크 사용량 팝업을 닫고 범위 화면을 앞으로 가져오며, 다른 도구 작업이 돌고 있으면 같은 창 안에 이유와 취소 버튼을 분명히 보여 줍니다.
- 추가: 중복·그림 검사 전에 현재 폴더, 선택한 폴더(하나를 고른 경우), 현재 드라이브 전체, 모든 고정 드라이브 중 검사 범위를 고릅니다. 전체 검사에서는 Windows·Program Files·AppData 같은 시스템 폴더를 빼고, 결과 제목에 범위·뿌리·색인 사용 여부·제외 범위를 표시합니다. 결과에서 범위를 바꿔 다시 검사할 수 있습니다.
- 개선: 전체 검사는 색인이 고른 드라이브를 덮으면 색인 파일로 후보를 빠르게 모으고, 아니면 진행·취소가 되는 직접 스캔을 합니다. 중복 검사는 크기 개수만 먼저 세고 같은 크기 후보만 모아 모든 경로를 메모리에 쌓지 않습니다. 결과가 0개여도 검사한 파일·그림 수, 범위, 없는 이유, 더 넓은 범위 버튼을 보여 줍니다.
- 수정: 디스크 사용량 지도 막대가 이름 없는 줄로 눌리던 문제를 고쳤습니다. 막대 높이를 지키고 항목 이름·전체 경로·크기·전체 비율을 다크·라이트 모두에서 읽을 수 있게 했습니다.

## 0.21.59 (2026-12-28)

### English

- Improved: Large folders, list filters, tag/label search, photo cleanup, thumbnails, and startup now avoid repeated work measured in the VM. Folder reading no longer stats or read-links every regular file, filters parse their pattern once, tag-only search does not build a path for every indexed item, old index searches stop when the query changes, similar-photo grouping compares only hash-bucket candidates, image thumbnails decode at most four at a time, and startup reads settings and panel folders once.

### 한국어

- 개선: 큰 폴더, 목록 필터, 태그·라벨 검색, 그림 정리, 섬네일, 시작 과정에서 VM 측정으로 확인한 반복 작업을 줄였습니다. 폴더를 읽을 때 일반 파일마다 다시 확인하거나 링크를 읽지 않고, 필터 패턴은 한 번만 해석하며, 태그만으로 찾을 때 색인 전체 경로를 만들지 않고, 검색어를 바꾸면 옛 색인 검색이 멈추고, 비슷한 그림은 해시 조각이 같은 후보만 비교하고, 그림 섬네일은 한 번에 네 개까지만 만들며, 시작할 때 설정과 패널 폴더를 한 번씩만 읽습니다.

## 0.21.58 (2026-12-28)

### English

- Added: Photo cleanup mode with no setup. Open it from Tools, the command palette, or the tools window card; it checks the selected folder or the current folder, including subfolders, with progress and cancel. Exact duplicate photos are shown first as thumbnail groups, reusing the duplicate recommendation and selection rules: one keeper is recommended with a plain-language reason and the rest are selected by default, while at least one file in each group must remain.
- Added: Similar-photo candidates are shown separately using a lightweight perceptual hash. Resized or slightly edited photos are never selected automatically; the user must check them visually and choose, and the last photo in a similar group cannot be selected. Similar checking is capped at 6,000 representative photos and the screen says when that cap applies.
- Added: Cleanup candidates for large photos (10 MB or more), old photos (3 years or more), copy-style names, and temp/download folders. They are not selected automatically, can be selected by category, and selected photos from all sections can be added to the basket or queued for the Recycle Bin. Nothing is permanently deleted; the existing job queue, job history, and undo are reused. The summary shows checked photos, exact groups, similar groups, cleanup candidates, selected count, and selected size.

### 한국어

- 추가: 세팅 없는 그림 정리 모드를 넣었습니다. 도구 메뉴, 명령 팔레트, 도구 창 카드에서 열면 고른 폴더 또는 지금 폴더를 하위 폴더까지 진행 표시와 취소로 검사합니다. 완전히 같은 그림을 섬네일 묶음으로 먼저 보여 주고 중복 추천·선택 규칙을 재사용합니다. 남길 파일 하나를 쉬운 말 이유와 함께 추천하고 나머지는 기본 선택되지만, 묶음마다 최소 한 개는 남겨야 합니다.
- 추가: 가벼운 지각 해시로 비슷한 그림 후보를 따로 보여 줍니다. 크기가 다르거나 조금 편집된 그림은 자동으로 선택하지 않으며, 눈으로 확인한 뒤 직접 골라야 하고 비슷한 묶음의 마지막 한 개는 선택할 수 없습니다. 비슷한 그림 검사는 대표 그림 6,000개까지만 확인하고, 상한에 걸리면 화면에 알려 줍니다.
- 추가: 큰 그림(10MB 이상), 오래된 그림(3년 이상), 복사본 이름, 임시·다운로드 폴더 그림을 정리 후보로 보여 줍니다. 자동으로 선택하지 않고 종류별로 고를 수 있으며, 모든 구역에서 고른 그림을 바구니에 담거나 휴지통 작업에 넣을 수 있습니다. 영구 삭제는 하지 않고 기존 작업 대기열·작업 기록·되돌리기를 그대로 씁니다. 요약에는 검사한 그림, 같은 그림 묶음, 비슷한 그림 묶음, 정리 후보, 선택 개수와 크기가 보입니다.

## 0.21.57 (2026-12-28)

### English

- Improved: Duplicate finding now shows each duplicate group as cards with image or video thumbnails side by side; other files show their icon. Each card shows the name, size, modified date, folder path, and an Open location button. Only the first 40 groups are rendered at first, with a Show more button, so thumbnails are made only for visible groups.
- Improved: One file in each group is recommended to keep, with a plain-language reason such as not having a copy-style name, being outside temp/download folders, being closer to the checked folder, looking like the older original, or having the shortest path. The other files are selected by default, but at least one file in every group must remain. Apply recommendations or clear selection for all groups or one group, and see the selected count and size update immediately.
- Improved: Selected duplicates can be added to the basket or queued for the Recycle Bin. Nothing is permanently deleted; the existing job queue, job history, and undo are reused. Scanning shows checked-file and same-size comparison counts and can be cancelled without freezing the window.

### 한국어

- 개선: 중복 찾기 결과를 묶음별 카드로 바꿨습니다. 그림·영상은 섬네일을 나란히 보여 주고, 일반 파일은 아이콘을 보여 줍니다. 카드마다 이름·크기·수정한 날짜·폴더 경로·위치 열기가 있습니다. 처음에는 40묶음만 그리고 더 보기 버튼으로 펼치므로 보이는 묶음의 섬네일만 만듭니다.
- 개선: 묶음마다 남길 파일 하나를 추천하고, 복사본 이름이 아님, 임시·다운로드 폴더가 아님, 검사 폴더에 가까움, 오래된 원본으로 보임, 경로가 짧음처럼 쉬운 말로 이유를 보여 줍니다. 나머지는 기본 선택되지만 묶음마다 최소 한 개는 남겨야 합니다. 전체 또는 묶음별로 추천 적용·선택 해제가 되고 선택 개수와 크기가 바로 바뀝니다.
- 개선: 고른 중복 파일을 담기 바구니에 넣거나 휴지통 작업에 넣을 수 있습니다. 영구 삭제는 하지 않고 기존 작업 대기열·작업 기록·되돌리기를 그대로 씁니다. 검사 중에는 확인한 파일 수와 같은 크기 파일 비교 수를 보여 주고, 화면이 멈추지 않게 취소할 수 있습니다.

## 0.21.56 (2026-12-28)

### English

- Added: Color labels and text tags for files and folders. Select items and use Tools > Labels & tags, the right-click menu, or the search overlay button. Label dots and a Tags column distinguish items in lists and search results. Search with `tag:work`, `label:red`, or combine them with existing conditions such as `tag:work ext:mp4;mkv`. Records are capped at 20,000 and saved by path in this PC's app settings, not inside the file or NTFS alternate data. Renaming or moving inside R.S AllDir carries the record, including records below a moved folder; copies, moves or renames outside the app, and other PCs do not. Records are not silently deleted when a path disappears, so they reappear if a file returns to the original path. This also lets tagged NAS, FAT, or cloud-sync paths be found by tag even when they are not in the name index, as long as the same path still exists.
- Added: Saved searches and frequent-search presets. Save the current query with a name from the search overlay, reopen or delete it there, in the separate search window, or from the command palette. Scope, kind chips, and the document-content switch are saved too, up to 100 searches, and they survive restart. Presets cover videos from the last 7 days (`date:last7d`), files over 100 MB, and document-content search.
- Added: A flat subfolder list for the current real folder (View > Show subfolders in one list). Everything below the folder is shown in one details list with relative paths, optional grouping by date, type, or size, progress, cancel, and caps of 20,000 shown items / 300,000 visited items. Link folders are not followed, so cycles cannot trap the scan. This is separate from search, which finds by condition, and from the list filter, which narrows the current list by name.
- Added: Date created, Link target, Attributes, and Tags columns. Each can be shown or hidden in Settings, sorted from its header, resized from its right boundary, and keeps its width per panel. In a narrow panel they hide before the older columns so name, size, and modified date stay readable. Video duration and resolution columns were not added: duration already appears on visible video thumbnails, and probing every list row for resolution could slow scrolling.

### 한국어

- 추가: 파일·폴더에 색상 라벨과 텍스트 태그를 붙일 수 있습니다. 항목을 고른 뒤 도구 > 라벨·태그, 우클릭 메뉴, 검색 오버레이 버튼에서 편집합니다. 목록과 검색 결과에 라벨 점과 태그 열로 구분해 보여 주고, `tag:작업`, `label:빨강`, `tag:작업 ext:mp4;mkv`처럼 기존 조건과 함께 검색할 수 있습니다. 기록은 최대 20,000개이며 파일 안이나 NTFS 부가 데이터가 아니라 이 PC의 앱 설정에 경로 기준으로 저장합니다. R.S AllDir 안에서 이름 변경·이동하면 폴더 아래 기록까지 따라가지만, 복사본, 앱 밖에서 옮기거나 이름 바꾼 파일, 다른 PC에서는 따라가지 않습니다. 경로가 사라져도 기록을 조용히 지우지 않으므로 원래 경로에 파일이 다시 생기면 다시 보입니다. 같은 경로가 남아 있으면 이름 색인에 없는 NAS·FAT·클라우드 동기화 경로도 태그로 찾을 수 있습니다.
- 추가: 저장 검색과 자주 쓰는 검색 프리셋을 넣었습니다. 검색 오버레이에서 지금 검색어를 이름 붙여 저장하고, 그곳·따로 뜨는 검색 창·명령 팔레트에서 다시 열거나 지울 수 있습니다. 전체/현재 폴더 범위, 종류 칩, 문서 내용 스위치까지 최대 100개 저장되며 재시작 뒤에도 남습니다. 프리셋은 최근 7일 영상(`date:last7d`), 100MB 넘는 파일, 문서 내용 검색입니다.
- 추가: 현재 실제 폴더의 하위 폴더 한 목록 보기를 넣었습니다(보기 > 하위 폴더 한 목록 보기). 폴더 아래를 상대 경로와 함께 한 상세 목록으로 펼치고 날짜·유형·크기 그룹, 진행 표시, 취소, 표시 20,000개·확인 300,000개 상한을 둡니다. 링크 폴더는 따라가지 않아 순환에 걸리지 않습니다. 조건으로 찾는 검색, 지금 목록을 이름으로 좁히는 필터와 역할이 다릅니다.
- 추가: 만든 날짜, 링크 대상, 파일 속성, 태그 열을 넣었습니다. 설정에서 각각 켜고 끄고, 머리글 정렬, 오른쪽 경계 너비 조절, 패널별 너비 저장이 됩니다. 패널이 좁으면 기존 열보다 먼저 감춰 이름·크기·수정한 날짜가 읽히게 합니다. 영상 길이·해상도 열은 넣지 않았습니다. 길이는 보이는 영상 섬네일에 이미 나오고, 목록 행마다 해상도를 확인하면 스크롤이 느려질 수 있기 때문입니다.

## 0.21.55 (2026-12-28)

### English

- Added: A sequential job queue for copy, move, delete, archive creation, and extraction. Queue several large jobs and they run one at a time; the status line shows progress and the waiting count. Waiting jobs can be cancelled, the current copy/move/delete can be cancelled, and failed or partly finished jobs can be retried from history. Name conflicts and archive passwords are asked when the job reaches the front, so later jobs do not jump ahead.
- Added: Job history in a bottom-right popup. The latest 100 jobs are kept in memory only, with state, item count, representative file, and a plain-language result. Nothing is written to a log file, and archive passwords are never kept for retry.
- Added: Redo with Ctrl+Y or Edit > Redo. Undoing copy, move, rename, batch rename, or Recycle Bin move can be redone; if the destination name now exists, the existing conflict policy or dialog is used instead of silently overwriting. Permanent delete still cannot be undone or redone.

### 한국어

- 추가: 복사·이동·삭제·압축·압축 풀기를 차례대로 처리하는 작업 대기열을 넣었습니다. 큰 작업을 여러 개 걸어 두면 한 번에 하나씩 실행하고, 상태줄에 진행과 대기 개수를 보여 줍니다. 대기 작업 취소, 현재 복사·이동·삭제 취소, 실패·일부 완료 작업 다시 시도가 됩니다. 같은 이름 결정과 압축 암호는 작업 차례가 왔을 때 묻기 때문에 뒤 작업이 앞으로 새지 않습니다.
- 추가: 오른쪽 아래 팝업에 작업 기록을 넣었습니다. 최근 100개만 메모리에 보관하고 상태·개수·대표 파일·쉬운 결과 문구를 보여 줍니다. 로그 파일에는 남기지 않으며, 압축 암호는 다시 시도용으로 보관하지 않습니다.
- 추가: Ctrl+Y 또는 편집 > 다시 실행을 넣었습니다. 복사·이동·이름 변경·일괄 이름 변경·휴지통 이동을 되돌린 뒤 다시 실행할 수 있고, 그 자리에 같은 이름이 생겼으면 조용히 덮지 않고 기존 충돌 설정이나 확인 창을 거칩니다. 영구 삭제는 여전히 되돌리거나 다시 실행할 수 없습니다.

## 0.21.54 (2026-12-28)

### English

- Added: Folder sizes now use the index when it is ready. Visible folders are totaled in one index pass without storing a sum for every folder, marked with a small dot and tooltip, and F5 recalculates them. When the index is unavailable, still scanning, or excludes the folder, the previous background calculation is used.
- Added: A disk usage map for the selected drive or folder. Large top-level folders and files are shown as proportional bars and a list; clicking a bar opens that folder. The index is used when ready, otherwise a cancellable background scan shows progress. This view never deletes anything.
- Added: A large-files list for the current folder or drive, separate from the `size:` search condition. It shows the top 100 files with size, path, and modified date, and can open the file location or add a file to the basket.

### 한국어

- 추가: 색인이 준비됐으면 폴더 크기를 색인으로 계산합니다. 보이는 폴더를 색인 한 번 훑기로 합치고 폴더마다 합계를 저장하지 않으며, 작은 점과 툴팁으로 색인 기준임을 표시하고 F5로 다시 계산합니다. 색인이 없거나 읽는 중이거나 제외한 폴더면 기존 백그라운드 계산으로 돌아갑니다.
- 추가: 고른 드라이브·폴더의 디스크 사용량 지도를 넣었습니다. 맨 위 큰 폴더·파일을 크기에 비례한 막대와 목록으로 보여 주고, 막대를 누르면 그 폴더로 이동합니다. 색인이 준비됐으면 색인을 쓰고, 아니면 취소 가능한 백그라운드 스캔과 진행 표시를 씁니다. 이 화면에서는 삭제하지 않습니다.
- 추가: 현재 폴더·드라이브 아래 큰 파일 목록을 넣었습니다. `size:` 검색 조건과는 별도 진입점이며, 큰 파일 상위 100개의 크기·경로·수정일을 보여 주고 위치 열기와 바구니 담기를 할 수 있습니다.

## 0.21.53 (2026-12-28)

### English

- Added: A basket for collecting files from different folders, panels, and search results. Press Ctrl+B to add the selection and Ctrl+Shift+B or the status-line basket button to open it. It shows the item count and total size, survives restart, removes duplicates, warns about missing files before a batch action, and can copy/move to the other panel or current folder, archive, or send everything to the Recycle Bin using the existing conflict policy. No left sidebar is added.
- Added: A command palette on Ctrl+K. Search existing menu, tool, settings, favorite, recent-folder, workspace, and user commands by Korean name, English name, or Korean initials; use ↑↓ and Enter to run, Esc to close. Recent commands are kept at the top.
- Added: Video thumbnails with duration badges in grid view, the in-app search overlay, and the separate search window. Only visible items are processed, at most two at a time, using one muted Media Foundation frame. Network paths are skipped and failures fall back to the normal icon.

### 한국어

- 추가: 여러 폴더·패널·검색 결과에서 파일을 모아 두는 담기 바구니를 넣었습니다. Ctrl+B로 선택 파일을 담고 Ctrl+Shift+B나 상태줄 바구니 버튼으로 엽니다. 개수와 총 크기를 보여 주고 재시작 뒤에도 남으며, 중복은 한 번만 담고, 일괄 실행 전에 사라진 파일을 알려 줍니다. 반대 패널/현재 폴더 복사·이동, 압축, 휴지통 이동은 기존 충돌 정책을 그대로 씁니다. 왼쪽 사이드바는 넣지 않았습니다.
- 추가: Ctrl+K 명령 팔레트를 넣었습니다. 기존 메뉴·도구·설정·즐겨찾기·최근 폴더·작업공간·사용자 명령을 한국어 이름, 영어 이름, 초성으로 찾고 ↑↓와 Enter로 실행하며 Esc로 닫습니다. 최근 실행 명령은 위에 남습니다.
- 추가: 격자 보기, 앱 안 검색 오버레이, 따로 뜨는 검색 창에 영상 대표 장면과 재생시간 배지를 보여 줍니다. 보이는 항목만 한 번에 두 개까지 음소거 Media Foundation 한 장으로 처리하고, 네트워크 경로는 건너뛰며 실패하면 기존 아이콘으로 돌아갑니다.

## 0.21.52 (2026-12-28)

### English

- Fixed: Video and audio now play in search previews too, both in the in-app search overlay and the separate search window. The same play/pause, seek, ±10 seconds, volume, mute, and same-name SRT/VTT subtitle controls are available inside the preview area, so a found file can be checked without opening another program. Starting playback in one preview pauses the other, and changing the query or selection stops the previous sound.

### 한국어

- 고친 것: 검색 미리보기에서도 영상·음성이 재생됩니다. 앱 안 검색 오버레이와 따로 뜨는 검색 창 모두 미리보기 영역 안에서 재생/일시정지, 탐색, ±10초, 음량, 음소거, 같은 이름 SRT/VTT 자막을 쓸 수 있어 찾은 파일이 맞는지 다른 프로그램 없이 바로 확인할 수 있습니다. 한쪽에서 재생을 시작하면 다른 쪽은 일시정지하고, 검색어나 선택을 바꾸면 이전 소리가 멈춥니다.

## 0.21.51 (2026-12-28)

### English

- Fixed: After choosing overwrite in R.S AllDir, Windows no longer shows its own replace/skip dialog again for copy, move, or archive extraction. The Windows progress window, administrator elevation prompt, and permanent-delete warning when the Recycle Bin cannot be used remain.
- Fixed: “Replace only if newer” now checks files inside merged folders one by one, so an older inner file is not overwritten just because its folder overlaps. Extracting without a folder now follows the same conflict setting and in-app dialog.

- Fixed: Name, date modified, type, and size columns can each be resized from their right boundary; dragging right widens the column on the left. Headers and cells are clipped with an ellipsis instead of overlapping, and minimum widths keep the date readable.

### 한국어

- 고친 것: R.S AllDir에서 덮어쓰기를 고른 뒤 복사·이동·압축 풀기에서 Windows 파일 바꾸기/건너뛰기 창이 다시 뜨지 않습니다. Windows 진행창, 관리자 권한 승격, 휴지통을 쓸 수 없을 때의 영구 삭제 경고는 그대로 둡니다.
- 고친 것: “더 새 파일이면 바꾸기”가 합쳐지는 폴더 안쪽 파일까지 하나씩 비교합니다. 폴더가 겹친다는 이유만으로 오래된 안쪽 파일이 덮이지 않습니다. 폴더 없이 풀기도 같은 겹침 설정과 앱 확인 창을 따릅니다.

- 고친 것: 이름·수정한 날짜·유형·크기 칸을 각각 오른쪽 경계에서 조절할 수 있습니다. 오른쪽으로 끌면 경계 왼쪽 칸이 넓어집니다. 머리글과 셀은 겹치지 않게 말줄임으로 자르고, 날짜가 읽히는 최소 너비를 보장합니다.

## 0.21.50 (2026-12-28)

### English

- Added: Video and audio preview inside the main preview panel, using only Windows' built-in Media Foundation. Play/pause, seek, ±10 seconds, volume and mute are included; autoplay is off by default. A same-name external `.srt` or `.vtt` subtitle is shown as one line in the panel. No separate player window, codec pack, FFmpeg or libVLC is added.

### 한국어

- 추가: 메인 미리보기 패널 안에서 영상·음성을 재생합니다. Windows 내장 Media Foundation만 쓰며 재생/일시정지, 탐색, ±10초, 음량, 음소거를 넣었습니다. 자동 재생은 기본 꺼짐입니다. 같은 이름의 외부 `.srt`/`.vtt` 자막은 패널 안에 한 줄로 보입니다. 별도 재생 창, 코덱 팩, FFmpeg, libVLC는 넣지 않았습니다.

## 0.21.49 (2026-12-25)

### English

- Fixed: In the English UI, backslashes in paths were drawn as the won sign (for example `R:₩Backup₩`). The English UI now uses Segoe UI, so they show as `\`.

### 한국어

- 고친 것: 영어 화면에서 경로의 `\`가 원화 기호(`₩`)로 보이던 문제를 고쳤습니다. 영어 화면은 Segoe UI 글꼴을 씁니다.

## 0.21.48 (2026-12-25)

### English

- Fixed: In icon view, the "This PC" screen was broken: the drive list was cut off on the left and drive names were hidden. It now shows as a normal list.

### 한국어

- 고친 것: 아이콘 보기에서 "내 PC" 화면이 깨져 드라이브 목록이 왼쪽으로 잘리고 이름이 보이지 않던 문제를 고쳤습니다. 이제 목록으로 제대로 보입니다.

## 0.21.47 (2026-12-24)

### English

- Changed: Column widths (date modified, type, size) are now kept separately for each panel. Resizing a column in one panel no longer moves the others. Your current widths carry over to every panel.

### 한국어

- 바뀐 것: 열 너비(수정한 날짜·유형·크기)를 패널마다 따로 저장합니다. 한 패널에서 열을 조절해도 다른 패널은 움직이지 않습니다. 지금 쓰던 너비는 모든 패널에 그대로 이어집니다.

## 0.21.46 (2026-12-24)

### English

- Fixed: The screen could freeze after minimizing the window, leaving the program running but nothing visibly reacting to clicks. It happened when Windows reported the minimize twice in a row.

### 한국어

- 고친 것: 창을 최소화한 뒤 화면이 멈춰, 프로그램은 켜져 있는데 눌러도 아무것도 바뀌지 않는 일이 있었습니다. Windows가 최소화를 연달아 두 번 알릴 때 생겼습니다.

## 0.21.45 (2026-12-23)

### English

- Fixed: Taking items out of an archive did not ask about existing names and silently made `name (1)`. It now follows the conflict setting like a normal copy (skip, keep both, overwrite).
- Fixed: Copy (Ctrl+C, the Copy button) did not work inside an archive. You can now copy there and paste into another panel or Windows Explorer.
- Fixed: Dropping archive items onto another archive did nothing. It now says why it cannot be done.
- Fixed: Extracting from an encrypted archive before entering its password now asks for the password.

### 한국어

- 고친 것: 압축 파일에서 꺼낼 때 같은 이름이 있으면 묻지 않고 `이름 (1)`을 만들었습니다. 이제 일반 복사처럼 겹침 설정을 따라 건너뛰기·둘 다 남기기·덮어쓰기를 묻습니다.
- 고친 것: 압축 파일 안에서는 복사(Ctrl+C, "복사" 단추)가 되지 않았습니다. 이제 복사해서 다른 패널이나 Windows 탐색기에 붙여넣을 수 있습니다.
- 고친 것: 압축 안 항목을 다른 압축 파일 위에 놓으면 아무 반응이 없었습니다. 이제 안 되는 까닭을 알려 줍니다.
- 고친 것: 암호를 아직 넣지 않은 압축 파일에서 꺼내면 암호 입력 창을 띄웁니다.

## 0.21.44 (2026-12-23)

### English

Changed
- The delete confirmation is much easier to notice. Permanent delete has a red banner with a warning sign and a solid red confirm button, the file names sit in their own box, and the window around it is darker. The dialog for deleting inside an archive looks the same
- Every centered dialog (compress, new folder, name conflicts, delete) now dims the window behind it the same way. The compress dialog did not stand out before
- Right-click menu: "New & rename" and the extra "New" at the bottom are one "New" submenu now (it includes New folder), and "Rename" and "Batch rename" are shown directly instead of inside a submenu

### 한국어

바꾼 것
- 삭제 확인 창이 눈에 잘 띄게 바뀌었습니다. 영구 삭제는 경고 표시가 있는 빨간 띠와 진한 빨강 확정 단추로 보이고, 파일 이름은 따로 상자에 담기며, 뒤 화면이 더 어두워집니다. 압축 파일 안에서 지울 때 뜨는 창도 같은 모양입니다
- 가운데에 뜨는 모든 창(압축, 새 폴더, 이름 충돌, 삭제)이 뒤 화면을 같은 방식으로 어둡게 덮습니다. 압축 창은 전에는 뒤와 구분이 잘 안 됐습니다
- 우클릭 메뉴: "새로 만들기·이름"과 맨 아래 "새로 만들기"를 하나의 "새로 만들기" 하위 메뉴로 합쳤고(새 폴더도 그 안에 있음), "이름 변경"과 "일괄 이름 변경"은 하위 메뉴에 넣지 않고 바로 보입니다

## 0.21.43 (2026-12-22)

### English

Fixed
- Split archives could not be opened ("invalid Zip archive: Could not find EOCD"). Parts named `name.zip.001`, `name.7z.001`, plain `name.001`, and the old `name.z01` + `name.zip` form now open from any part: the parts are read as one continuous file in place, without joining them into a temporary file. Listing, preview, and extraction work; editing inside a split archive is refused as read-only, and a missing part is reported by name
- F5 copied to the other panel instead of refreshing, so trying to refresh made stray copies. Refresh is now F5 like Windows (Ctrl+R also still works), and copy/move to the other panel moved to Ctrl+F5 / Ctrl+F6. Menu labels, help, and the README follow; keys you customized yourself are kept
- Turning search off or closing it dropped CPU but never returned memory. Candidates are now collected as index numbers and only turned into paths after selection, folder-walk candidates keep only the most recent ones up to the limit, and ending/turning off search, closing the search window, or turning the content index off clears results and cache and returns the working set to Windows
- Settings > About & updates now shows memory usage with a "Return memory" button and a "Memory diagnostic log" switch. With the log on, each return appends before/after usage to `memory-log.txt` in the settings folder (restarting at 256KB). Icon, type-name, and image-size caches also shrink their capacity when cleared. Other habitual holders are all capped: thumbnails 512/32MB, icons and type names 512, document text cache 5,000/32MB, image sizes 128
- Document content search read at most 5,000 files but never said so, and it took them in index order, so it searched one end of the drive. There is no separate content index (the Settings option is a cache of text already read), so candidates must be read one by one. They are now taken most-recently-modified first, and when the 5,000 limit cuts candidates off, the status line says so with the candidate count

### 한국어

고친 것
- 분할 압축 파일을 열 수 없었습니다("올바른 zip 파일이 아닙니다: Could not find EOCD"). `이름.zip.001`, `이름.7z.001`, 그냥 `이름.001`, 옛 `이름.z01`+`이름.zip` 꼴을 어느 조각에서 열어도 전체가 열립니다. 조각을 임시 파일로 합치지 않고 그 자리에서 이어 읽습니다. 목록·미리보기·풀기가 되고, 안에서 고치는 것은 읽기 전용으로 거절하며, 빠진 조각은 이름으로 알려 줍니다
- F5가 새로 고침이 아니라 반대 패널 복사로 동작해서, 새로 고침하려다 엉뚱한 복사본이 생겼습니다. 새로 고침은 윈도우처럼 F5로 바꾸고(Ctrl+R도 그대로 됨), 반대 패널 복사/이동은 Ctrl+F5/Ctrl+F6으로 옮겼습니다. 메뉴 표기·도움말·README도 맞췄고, 직접 바꾼 단축키는 그대로 둡니다
- 검색을 켰다 끄거나 닫아도 CPU만 줄고 메모리는 돌아오지 않았습니다. 후보 경로를 전부 만들던 것을 번호만 모아 골라낸 뒤에만 경로를 만들게 바꾸고, 폴더 순회 후보도 최근 것 상한만큼만 들고 있게 했으며, 검색 종료·끄기·창 닫기·내용 색인 끄기 때 결과와 캐시를 비우고 힙을 다듬어 작업 집합을 윈도우에 돌려줍니다
- 설정 → 정보 및 업데이트에 메모리 사용량 표시와 "메모리 반환" 버튼, "메모리 진단 로그" 스위치를 넣었습니다. 로그를 켜면 반환할 때마다 설정 폴더 `memory-log.txt`에 전후 사용량을 한 줄씩 남깁니다(256KB에서 새로 시작). 아이콘·유형 이름·그림 크기 캐시도 비울 때 용량을 줄입니다. 다른 상습 보유자는 모두 상한이 있습니다: 썸네일 512개/32MB, 아이콘·유형 이름 512개, 문서 글 캐시 5,000개/32MB, 그림 크기 128개
- 문서 내용 검색은 최대 5,000개 파일까지만 읽으면서 그 사실을 알리지 않았고, 색인 순서대로 앞부분만 읽어 드라이브 한쪽만 뒤졌습니다. 문서 내용 전용 색인은 없어(설정 옵션은 읽은 글 캐시입니다) 후보를 하나씩 읽어야 합니다. 이제 최근 수정한 파일부터 읽고, 5,000개 상한에 걸리면 상태 줄에 후보 수와 함께 알려 줍니다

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

### 한국어

고친 것
- 같은 이름 위에 붙여넣기·복사할 때 어떻게 할지 묻지 않았습니다. 이제 덮어쓰기·둘 다 남기기·건너뛰기·취소를 묻는 창이 뜹니다 (설정 > 복사 및 이동 > 겹칠 때 묻기, 새 설정 기본값)
- 같은 폴더에 Ctrl을 누르고 끌어다 놓으면 아무 일도 없었습니다. 이제 탐색기처럼 "- 복사본" 이름으로 복사됩니다
- 두 패널이 같은 폴더일 때 F5를 누르면 엉뚱한 복사본이 생겼고, 압축 파일이 자기 안으로 들어갈 수도 있었습니다. 이제 둘 다 막고 알려 줍니다
- 패널 빈 곳(탭·도구·제목 줄 쪽) 우클릭이 안 열리는 곳이 많았고, 파일 메뉴에는 새로 만들기가 없었습니다. 이제 패널 빈 곳 어디서든 빈 곳 메뉴가 열리고, 파일·폴더 메뉴에도 새로 만들기(폴더·텍스트 파일·양식)가 들어갑니다
- 네트워크 드라이브 아이콘이 지구본이라 폴더인지 알기 어려웠습니다. 이제 일반 노란 폴더에 작은 네트워크 배지를 붙인 모양입니다


## 0.21.38 (2026-12-21)

### English

Fixed
- Zooming a PDF or image preview pushed the page down and there was no way to move around it. The preview now stays anchored to the top-left, and when zoomed you can scroll with the wheel or drag the page itself to move around

Added
- Rotate button (⟳) in the preview header turns images and PDFs 90 degrees at a time
- Flip button (⇋) mirrors images left-right, handy when comparing

### 한국어

고친 것
- PDF·그림 미리보기를 확대하면 페이지가 아래로 치우치고, 커진 내용을 움직여 볼 방법이 없었습니다. 이제 왼쪽 위에 붙어 보이고, 확대한 상태에서는 휠로 굴리거나 페이지를 직접 끌어서 옮겨 볼 수 있습니다

새로 생긴 것
- 미리보기 머리줄 회전 단추(⟳)로 그림·PDF를 90도씩 돌릴 수 있습니다
- 좌우 반전 단추(⇋)로 그림을 거울처럼 뒤집어 비교할 수 있습니다

## 0.21.37 (2026-12-21)

### English

Fixed
- Dragging a file from inside an archive to Explorer or another app showed the copy sign and the file count, but no file was actually handed over. The selected entries are now extracted to a temp folder in the background while you drag, and those real files are handed over as a copy. Dropping them on another panel or folder also extracts them there

### 한국어

고친 것
- 압축 안 파일을 탐색기나 다른 프로그램으로 끌면 복사 표시와 파일 수량은 나오는데 실제 파일이 전달되지 않았습니다. 이제 끄는 동안 고른 항목을 따로 임시 폴더에 풀어 그 실제 파일을 복사로 넘깁니다. 다른 패널이나 폴더에 놓아도 그곳에 풀어 넣습니다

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

### 한국어

고친 것
- 정션·심볼릭 링크 폴더가 파일로 잡혀 윈도우 탐색기가 따로 열렸습니다. 이제 앱 안에서 폴더로 열립니다
- 압축 암호를 하나만 기억해 다른 압축 파일에도 같은 암호를 썼습니다. 이제 압축 파일마다 따로 기억합니다
- 압축 안 파일을 열 때 화면이 멈출 수 있었고 임시 폴더가 계속 쌓였습니다. 이제 따로 풀어 열고, 하루 지난 임시 폴더는 지웁니다
- 찾기 결과가 300개(전체)·500개(이 폴더)에서 잘려도 표시가 없었습니다. 이제 처음 것만 보여 준다고 알립니다
- 폴더 감시가 바뀔 때마다 폴더 전체를 다시 읽어 다운로드 폴더를 열어 두면 계속 읽었습니다. 이제 0.4초 모아 한 번만 읽습니다
- exe·lnk·ico·msi·url이 모두 같은 아이콘으로 나왔습니다. 이제 각 파일의 아이콘이 나옵니다
- 세션 파일을 바로 써서 갑자기 꺼지면 반쪽이 남을 수 있었습니다. 이제 임시 파일에 쓰고 바꿔치기합니다
- 예약 이름 검사에 COM0·LPT0이 빠져 있었습니다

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

새 기능
- 사용자 명령이 생겼습니다. 설정 → 바로 가기 메뉴 → 사용자 명령에서 이름과 실행할 명령을 적으면 우클릭 메뉴의 사용자 명령 안에 나옵니다. {files}는 고른 파일 전체, {file}은 첫 파일, {dir}은 지금 폴더, {name}은 파일 이름으로 바뀌고, 자리표시자가 없으면 고른 파일 경로를 명령 뒤에 붙입니다. 선택한 파일을 스크립트나 프로그램에 넘겨 자동화할 수 있습니다

바뀐 것
- 설정 → 바로 가기 메뉴에서 설명 글을 위쪽 카드에서 걷어냈습니다. 구성 선택·그룹 추가·구분선 추가·되돌리기·사용자 명령·도움말은 한 줄 도구막대로 모으고, 설정 영역이 남은 높이를 모두 씁니다. 설명은 도움말 단추를 눌러 글과 그림으로 봅니다
- 창이 좁으면 메뉴와 숨긴 항목을 오른쪽에 억지로 끼우지 않고 위아래로 쌓아 각자 굴려 봅니다. 작은 화면에서도 아래칸이 사라지지 않습니다

## 0.21.32 (2026-12-21)

바뀐 것
- 파일 메뉴의 도구와 보기 메뉴의 작업공간·도구가 따로 있던 것을 하나로 합쳤습니다. 도구 진입점은 파일 > 도구(목록 내보내기·중복 파일 찾기·폴더 비교·도구 열기)와 빈 곳 우클릭 메뉴로 정리했고, 보기 메뉴에서는 뺐습니다
- 도구 화면을 쭉 늘어놓은 카드 나열에서 탐색 / 파일 도구 / 작업공간·규칙 묶음으로 나누고, 카드를 한 줄에 두 개씩 같은 폭으로 맞췄습니다

## 0.21.31 (2026-12-21)

고친 것
- 내 PC에서 드라이브가 전부 같은 로컬 디스크 아이콘으로 보이던 것을 고쳤습니다. 저장장치 조회 입력이 짧아 드라이버가 거절하던 것이 원인이라, SSD·HDD·USB(외장 SSD 포함)·가상·네트워크 드라이브가 종류별 아이콘과 이름으로 구분됩니다. 볼륨 조회가 막히는 장치는 실제 디스크로 다시 묻습니다
- 업데이트가 한 버전씩 올라가던 것을 고쳤습니다. 설치를 누르면 그때의 최신 버전을 다시 확인해 바로 그 버전으로 설치하고, 켜 둔 동안에도 주기 확인으로 배지가 가장 최신 버전으로 바뀝니다

- 보기 방식 단추가 격자·자세히 두 가지만 오가던 것을, 지원하는 다섯 가지(큰·보통·작은 아이콘, 자세히, 간단히)를 작은 그림과 함께 고르는 드롭다운으로 바꿨습니다. 지금 방식에는 ✓가 붙습니다

## 0.21.30 (2026-12-21)

고친 것
- 메뉴 줄 왼쪽 로고가 R 글자 상자로 보이던 것을 기존 앱 아이콘(빨간 별)으로 바꿨습니다

## 0.21.29 (2026-12-21)

새 기능
- 첫 실행 안내 창이 생겼습니다. 패널·검색·미리보기·우클릭 메뉴 편집을 한 화면에 보여 주고, "다시 보지 않기"를 고르면 다음부터 뜨지 않습니다. 기존 설정 파일이 있는 사용자에게는 뜨지 않습니다

바뀐 것
- 시스템 타이틀바를 없애고 메뉴 줄이 창 이동 손잡이가 됐습니다. 왼쪽에는 작은 로고만, 오른쪽에는 최소화·최대화·닫기 단추가 있습니다. 메뉴 줄 빈 공간이나 로고를 끌면 창이 움직입니다
- 설정 분류 "사이드바 및 홈"을 실제 내용에 맞게 "즐겨찾기 및 홈"으로 바꾸고, 즐겨찾기 이동 설명을 패널 주소창 오른쪽 ▼ 목록으로 정정했습니다. 우클릭 메뉴 설정의 "사이드바" 상황 이름도 "즐겨찾기"로 바꿨습니다. 사이드바나 상단바를 새로 넣은 것은 아닙니다

## 0.21.28 (2026-12-21)

새 기능
- 검색 줄 빈 공간에 명령 단추가 생겼습니다. 복사·붙여넣기·이름 변경·삭제·압축을 아이콘과 이름으로 바로 누를 수 있고, 고른 것이 없거나 붙여넣을 것이 없으면 흐리게 꺼지며 마우스를 올리면 사유와 단축키를 보여 줍니다

바뀐 것
- 메뉴에서 지금 켜진 항목(숨김 파일·동기 탐색·미리보기·보기 방식·정렬·패널 수·테마 등)에 ✓ 표시와 굵은 글씨로 현재 값을 보여 줍니다. 체크 자리는 고정이라 이름이 밀리지 않습니다
- 지금 할 수 없는 메뉴 동작은 흐리게 보이고 눌리지 않으며, 마우스를 올리면 왜 안 되는지 알려 줍니다
- 메뉴 단축키 표기가 실제 설정값을 따릅니다. 새 폴더가 Ctrl+N으로 적혀 있던 것처럼 라벨에 박힌 옛 표기와 실제 키가 어긋나던 것을 고쳤고, 단축키를 바꾸면 메뉴·설정 미리보기·단추 도움말에 바로 반영됩니다
- 검색 상자가 입력칸처럼 생긴 단추에서 단추 모양으로 바뀌고, 이름에 범위(이 폴더/전체)와 단축키를 적었습니다. 누르면 검색 창이 열리고, 그냥 글자를 치면 이름으로 찾아가는 동작은 그대로입니다
- 상태 줄에서 오류는 빨강 ⚠, 완료는 초록 ✓, 안내는 ⓘ로 구분합니다. 오류는 최소 6초 동안 남아 다른 안내에 바로 덮이지 않고, 덮어써진 문구도 상태 줄에 마우스를 올리면 최근 알림으로 볼 수 있습니다

## 0.21.27 (2026-12-21)

고친 것
- 압축하기 대화상자에서 "직접 입력" 단추가 창 밖으로 나가던 것을 고쳤습니다. 크기 나누기 단추들이 두 줄로 접힙니다

바뀐 것
- 터미널 열기가 빈 곳 우클릭만이 아니라 파일·폴더 우클릭 메뉴에도 항상 나옵니다. 추천(간소) 구성에도 들어갑니다. 커스텀 구성은 숨긴 항목에서 끌어 넣으면 됩니다
- 설정 → 바로 가기 메뉴를 미리보기 중심으로 바꿨습니다. 왼쪽 항목 목록을 없애고, 메뉴(왼쪽)와 숨긴 항목(오른쪽)을 나란히 놓고 끌어 넣고 빼며, 숨긴 항목의 + 단추로도 넣습니다. 기본·추천(간소)·커스텀 1~3 선택은 그대로이고, 하위메뉴 그룹은 그룹 줄의 여기에 추가·이름 변경·그룹 풀기 단추와 그룹 줄로 끌어다 놓기로 다룹니다. 메뉴와 숨긴 항목은 각각 휠로 굴려 볼 수 있습니다

## 0.21.26 (2026-12-21)

새 기능
- 내 PC 드라이브 시각화: SSD·HDD·USB·가상 드라이브·네트워크 드라이브·CD/DVD·RAM 드라이브를 인식해 종류별 벡터 아이콘(그림 파일 없이 코드로 그림)으로 보여 줍니다. 네트워크는 지구본 아이콘이라 딱 봐도 네트워크입니다. 종류 글자도 SSD/HDD/USB 드라이브처럼 바뀝니다
- 드라이브 줄이 탐색기처럼 커지고 용량 막대와 "208GB 중 4.47GB 사용 가능" 글자가 함께 보입니다. 90% 넘게 차면 막대가 빨개집니다. 다크·라이트 테마 모두 따라갑니다

## 0.21.25 (2026-12-21)

새 기능
- 그림·PDF 미리보기 확대·축소: Ctrl+ + / Ctrl+ - 로 25%~400%까지, Ctrl+0은 원래 크기입니다. 미리보기 위에서 Ctrl+휠도 되고, 제목줄의 − / % / + 단추로도 조절합니다. 확대하면 굴려서 볼 수 있고, 다른 파일을 고르면 원래 크기로 돌아갑니다. 전체 검색 창의 미리보기도 같습니다

바뀐 것
- 미리보기 제목줄이 "미리보기 (파일명.확장자)"로 바뀌고, PDF 쪽 이동(◀ 이전 1 / 7쪽 다음 ▶)이 아래쪽에서 제목줄 오른쪽으로 올라갔습니다. 창이 작아도 쪽 이동이 잘리지 않습니다
- 문서 미리보기(워드·엑셀·파워포인트·한글 등)의 표·제목·목록을 더 잘 보이게 다듬었습니다. 표 머리줄 강조, 빈 칸까지 칸 맞추기, 숫자 칸 오른쪽 맞춤, 제목 아래 구분선, 줄 간격 조정입니다. 원본 그대로 그리는 방식이 아니라 가벼움은 그대로입니다
- 새 폴더·보기 방식·새로 고침 단추가 검색 줄 오른쪽 끝(미리보기 위)에서 각 패널의 도구줄(뒤로·앞으로·상위 폴더 옆)로 옮겼습니다. 누른 패널에 바로 적용됩니다

## 0.21.24 (2026-12-21)

고친 것
- 대량 삭제·복사·이동 중 상태 줄에 진행 숫자(끝난 양 / 전체, 퍼센트, 처리한 항목 수)와 지난 시간이 보입니다. 상태 줄 오른쪽 "작업 취소" 버튼으로 다음 항목부터 멈출 수 있고, Windows 진행창도 앱 창을 주인으로 떠서 뒤에 숨지 않습니다
- 앞 파일 작업이 도는 동안 Shift+Delete나 삭제를 눌러도 조용히 사라지지 않습니다. 무엇이 도는지 알려 주고, 삭제 확인창은 닫히지 않아 작업이 끝난 뒤 Enter로 이어서 지울 수 있습니다. 취소해도 "휴지통 이동 중"이 남아 새 삭제를 막던 상태를 줄였습니다
- 메뉴에서 Shift를 누른 채 "삭제"를 고르면 탐색기처럼 영구 삭제 확인창이 뜹니다. 영구 삭제를 시켰는데 Windows가 휴지통으로 보내려 하면 조용히 넣지 않고 멈춰서 알립니다

## 0.21.23 (2026-12-20)

새 기능
- 문서 내용 검색에 cfg·conf·properties·env 같은 설정 글 파일과 PDF 내용 검색이 들어갔습니다. PDF는 글자 스트림을 풀어 찾으며, ToUnicode 표가 있는 한글 PDF도 찾습니다. 암호 PDF와 그림으로만 된 PDF는 글이 안 나올 수 있습니다

고친 것
- 문서 내용 검색 진행 숫자(예: 100 / 5,000)가 처음에 깨져 보이던 것을 고쳤습니다. 후보를 모으는 동안은 "후보 모으는 중"으로 보여 주고, 본 파일 수는 전체를 넘지 않으며, 숫자에 쉼표를 넣었습니다

## 0.21.22 (2026-12-20)

새 기능
- 우클릭 메뉴 설정이 상황별 미리보기로 바뀌었습니다. 파일·폴더·빈 공간·여러 항목·압축 파일·압축 안·서버·검색 결과·사이드바 상황을 골라 실제 메뉴 모양을 보고, 항목을 마우스로 끌어 순서를 바꾸고, 숨긴 항목 칸으로 끌면 빼고, 숨긴 항목을 미리보기로 끌면 넣습니다. 왼쪽 목록의 ⠿ 손잡이도 끌 수 있고, 위·아래 단추와 스위치는 그대로 남았습니다
- 설정 분류에 "사이드바 및 홈"이 생기고 "단축키"가 "키보드 바로 가기"로 바뀌었습니다. 표시할 열은 칩을 눌러 켜고 끕니다
- 폴더별 보기 기억: 폴더마다 보기 방식과 정렬을 기억해 다시 열 때 그대로 보여 줍니다(최대 200개, 설정에서 끄거나 지울 수 있음)

바뀐 것
- 폴더 크기 표시는 기본 꺼짐 그대로이고, 켜도 보이는 폴더만 뒤에서 계산합니다. 끄면 돌던 계산을 멈추고, 원격 폴더와 크기 칸이 숨은 보기에서는 계산하지 않습니다

## 0.21.21 (2026-12-20)

새 기능
- 우클릭 메뉴 하위메뉴를 직접 만들 수 있습니다. 설정 → 바로 가기 메뉴에서 커스텀 1~3을 고르고 "그룹 추가"로 이름 붙인 그룹을 만든 뒤, 원하는 항목을 그룹 안에 넣거나 빼고, 순서를 바꾸고, 그룹을 풀 수 있습니다. 만든 그룹은 실제 우클릭 메뉴에서 그 이름으로 접혀 나오고, 설정 미리보기에도 자식까지 보입니다. 그룹이 있으면 기본 묶음(압축 등)으로 또 접지 않고 정한 모양 그대로 나옵니다
- 우클릭 메뉴 구성에 "추천 (간소)"가 생겼습니다. 자주 쓰는 기능만 모으고 Windows 기능(바로 가기 만들기, 인쇄, 관리자 권한으로 실행, 속성)을 함께 넣은 구성입니다

바뀐 것
- 패널은 최대 4개까지만 엽니다. 예전 설정에 5~8개가 남아 있으면 4개로 읽습니다. 격자 배치는 1개 전체, 2개 좌우, 3개 왼쪽 큰 패널과 오른쪽 위아래, 4개 2x2입니다

고친 것
- 커스텀 메뉴에 같은 항목이 두 번 적혀 있어도 메뉴에는 한 번만 나옵니다. 항목을 다 지운 커스텀이라도 빈 메뉴가 뜨지 않고 Windows 메뉴가 남습니다

## 0.21.20 (2026-12-20)

새 기능
- 업데이트 알림이 눈에 띄게 바뀌었습니다. 시작할 때와 켜 둔 동안 한 시간마다(확인 실패 시 15분 뒤 다시) 새 버전을 확인하고, 있으면 메뉴 줄 오른쪽에 "업데이트 버전" 배지가 생깁니다. 배지를 누르면 바로 설치합니다
- 설정 → 정보 및 업데이트에 들어가면 바로 확인을 시작하고, 확인 중·최신·새 버전 있음 같은 상태가 글자로 보입니다. 자동 확인을 켤 때도 바로 확인합니다

## 0.21.19 (2026-12-20)

새 기능
- 압축 하위 메뉴에서 Zip·7z·TAR 파일로 바로 압축할 수 있습니다. "추가 옵션"에서는 형식 선택, 크기별로 나누기(20·50·100MB 또는 직접 입력, 이름.zip.001 조각으로 저장), 비밀번호(AES-256, ZIP·7z만)를 정할 수 있습니다. TAR은 묶기만 하고 비밀번호를 걸 수 없습니다
- 우클릭 메뉴와 전체 메뉴를 하위 메뉴로 정리했습니다. 우클릭에서는 압축·반대 패널로·위치·즐겨찾기·새로 만들기·이름·Windows 기능이 접히고, 빈 곳에서는 새로 만들기·정렬·도구가 접힙니다. 파일·편집·보기·설정 메뉴도 검색·미리보기·보기 방식·정렬·패널·테마 등을 하위 메뉴로 묶어 짧아졌습니다. 패널 수는 메뉴에서 1~8개까지 고를 수 있습니다

## 0.21.18 (2026-12-20)

고친 것
- 문서 내용 검색 중 진행 숫자가 보입니다(본 파일 / 전체 파일). 끝나면 결과 개수, 없으면 "결과 없음"으로 표시합니다. 찾을 낱말 없이 문서 내용 검색을 켜면 낱말을 입력하라고 안내합니다

## 0.21.17 (2026-12-20)

새 기능
- 패널 배치가 격자 기본으로 바뀌었습니다. 1개는 전체, 2개는 좌우, 3개는 왼쪽 큰 패널과 오른쪽 위아래, 4개는 2x2로 놓입니다. 5~8개도 격자로 이어집니다
- 설정 → 탭 및 창에서 패널 배치를 그림으로 보고 고를 수 있습니다(격자·가로 나열·세로 나열). 패널 경계를 끌어 크기를 바꿀 수 있고, 바꾼 비율은 저장됩니다. 같은 크기로 되돌리는 초기화 단추도 있습니다

## 0.21.16 (2026-12-20)

고친 것
- pdfium.dll 동봉을 그만뒀습니다. PDF 미리보기는 Windows 내장 기능(Windows.Data.Pdf)만 쓰며, 예전 배포본이 남긴 pdfium.dll과 라이선스 폴더는 새 버전을 처음 켤 때 자동으로 치웁니다. 배포 파일이 그만큼 가벼워졌습니다

## 0.21.15 (2026-12-20)

새 기능
- PDF 미리보기가 Windows 내장 기능(Windows.Data.Pdf)으로 먼저 열립니다. pdfium.dll이 없어도 보이며, 내장 기능으로 못 여는 파일은 기존 pdfium으로 넘어갑니다
- 검색 문법 확장: `a | b`(또는), `!낱말`(제외), `(a|b) c`(그룹), `size:>10mb`, `date:>2026-01-01`, `date:today` 같은 크기·날짜 조건을 쓸 수 있습니다
- 설정 → 검색에 "문서 내용 색인" 옵션이 생겼습니다(기본 꺼짐). 켜면 문서 내용 검색 때 읽은 글을 캐시해 재검색이 빨라지고, 끄면 캐시를 지웁니다

## 0.21.14 (2026-12-19)

고친 것
- 숨김 파일 보기를 켜고 ".." 줄 표시를 끄면 점 폴더(.git 등)가 사라져 보이던 문제: 두 설정을 바꿀 때 목록을 다시 읽고 맨 위로 굴려, 맨 위에 생기는 점 항목이 가려지지 않습니다
- 우클릭 메뉴의 "기존 zip에 넣기"는 zip 파일을 골랐을 때만 보입니다. zip과 다른 파일을 같이 고르면 그 zip에 바로 넣고, zip만 고르면 넣을 파일을 고르는 창이 열립니다. 일반 파일만 고른 경우에는 파일 메뉴의 압축 하위 메뉴에서 넣을 zip을 고릅니다
- 압축 파일 이름, 새 폴더, 압축 암호, 일괄 이름 변경, 작업공간 이름, 확장자 색상 규칙 입력이 좌측 하단 바가 아니라 가운데 팝업 대화상자로 뜹니다. Enter 확인·Esc 취소는 그대로입니다

## 0.21.13 (2026-12-19)

고친 것
- 내부 구조 정리: main.rs의 패널 데이터·정렬을 panel.rs로, 크기·날짜 등 표시 글자를 format.rs로, 화면 그리기를 ui_main.rs로 나눴습니다. 동작 변경은 없습니다

## 0.21.12 (2026-12-19)

새 기능
- 설정 → 탐색에서 목록 맨 위의 ".."(상위 폴더) 줄을 켜고 끌 수 있습니다. 끄면 마우스 오조작이 줄고, 위로 가기는 도구줄 단추와 Backspace로 합니다
- 빈 폴더에 안내 문구와 새 폴더 단추가 보입니다
- 파일 메뉴의 압축 항목과 목록 내보내기가 하위 메뉴로 접혔습니다

고친 것
- 검색·미리보기·검색 결과의 이모지 아이콘을 Segoe 아이콘 글꼴과 탐색기 아이콘으로 바꿨습니다
- 도구 창이 설정창과 같은 카드 모양이 됐고, 켜고 끄는 항목은 스위치로, 내보내기는 CSV·TXT·HTML 한 묶음으로 보입니다
- 밝은 테마 흐린 글자와 어두운 테마 강조 글자의 대비를 4.5:1 이상으로 올리고, 비활성 단추 색을 테두리색과 분리했습니다. 아이콘 단추에 도움말이 붙고, 비활성일 때는 까닭도 보여 줍니다
- 삭제 확인 창에서 취소는 왼쪽, 삭제는 오른쪽에 빨갛게 보이며 모서리 반경을 다른 창과 맞췄습니다
- 글자 크기를 설명 12.5, 본문(설정값), 제목 20 세 가지로 정리했습니다

## 0.21.11 (2026-12-19)

고친 것
- 한글(hwp) 미리보기와 문서 내부 검색에서 이모지 같은 서로게이트 쌍 글자가 깨지지 않습니다. 합성 hwp 파일로 본문 추출을 테스트합니다

## 0.21.10 (2026-12-19)

새 기능
- 문서 미리보기가 구조 있게 보입니다: 워드·한글·오픈도큐먼트는 제목·문단·목록·표로, 엑셀은 시트 이름과 표로, 파워포인트는 슬라이드 제목과 표로 나눠 보여 줍니다
- 문서 내부 검색: 검색 오버레이와 검색 창에서 "문서 내용"을 켤 때만 문서·글 파일 내용을 읽어 찾고, 맞은 둘레 글을 결과에 보여 줍니다. 평소에는 꺼져 있어 느려지지 않습니다

고친 것
- 아이콘(격자) 보기가 보이는 행만 만들고, 썸네일은 백그라운드에서 만들어 화면이 멈추지 않습니다. 파일이 바뀌면 썸네일도 새로 만듭니다
- 미리보기 그림은 축소본을 쓰고, 보지 않게 된 그림은 메모리에서 뺍니다. 메인 미리보기도 백그라운드에서 읽습니다
- 고른 항목이 많을 때 끌기·선택 용량 표시가 느려지던 것을 고쳤습니다. 정렬은 비교마다 글자를 바꾸지 않고, 정렬 머리글을 눌러도 폴더를 다시 읽지 않습니다
- 검색 오버레이와 도구 창이 결과를 전부 그리지 않게 했습니다
- 색인에 이미 있는 파일의 크기·수정시간이 새 값으로 고쳐지고, 새로 생긴 폴더 안은 백그라운드에서 읽습니다. 이름 변경이 몰릴 때 색인을 한 번만 거릅니다
- 도구 작업은 이미 돌고 있으면 또 시작하지 않고, 취소할 수 있습니다. 폴더 크기 캐시와 네트워크 작업 수에 상한을 뒀습니다
- 잘라내기 붙여넣기는 성공한 뒤에만 클립보드를 비웁니다. 실패하면 다시 붙여넣을 수 있습니다
- 업데이트 설치 중에는 앱을 끝낼 수 없고, 같은 파일을 두 번 담은 업데이트 zip과 라이선스 파일이 너무 많은 zip은 받지 않습니다
- UNC 주소의 `..` 변형(`.. `, `...` 등)을 거절합니다. 압축 풀기는 항목 수·총량 상한을 두고, 중복 항목이 앞엣것을 덮어쓰지 않게 나란히 둡니다
- CSV 내보내기에서 수식으로 읽힐 이름을 글자로 만들고, 설정 파일을 못 읽으면 백업을 남기며, 색인 상한 값을 범위 안으로 묶습니다

## 0.21.9 (2026-12-19)

고친 것
- 검색 창과 전체 검색에서 글자를 칠 때마다 창이 멈추던 문제: 검색을 백그라운드에서 하고, 입력을 120ms 모아 찾으며, 늦게 끝난 옛 검색 결과는 버립니다
- 폴더인지 확인할 때 디스크를 읽던(stat) 횟수를 크게 줄였습니다. 색인으로 아는 폴더는 그대로 쓰고, 모르는 것은 확장명 없는 이름만 확인합니다
- 검색 창 결과 상한을 20,000개에서 2,000개로 낮추고, 정렬 키를 항목마다 한 번만 만들게 했습니다

## 0.21.8 (2026-12-19)

고친 것
- 업데이트 설치가 실패하던 문제: 압축 파일 안에 `rs-alldir/` 폴더 없이 파일이 바로 든 배포 zip도 받게 했습니다

## 0.21.7 (2026-12-18)

고친 것
- 빌드 경고 48개를 모두 정리했습니다. 안 쓰는 코드는 지우거나 시험 전용으로 표시하고, 창 만들기·없애기 선언은 다른 모듈과 같은 것으로 통일했습니다
- 전역 단축키를 등록하지 못하면(다른 프로그램이 쓰는 중 등) 상태 줄에 알려 줍니다. 전에는 조용히 안 됐습니다
- 우클릭 메뉴의 "여기에 압축 풀기 (R.S AllDir)"는 압축 파일이 골라져 있을 때만 고를 수 있게 회색으로 보입니다

## 0.21.6 (2026-12-18)

새 기능
- 네트워크(UNC) 접속: 주소창에 `\\서버\공유`를 치면 접속하고, `\\서버`만 치면 공유 폴더 목록을 보여 줍니다. 계정이 필요하면 Windows 자격증명 창이 뜹니다. 공유 폴더를 드라이브 문자에 연결(다시 접속 유지 옵션 포함)하고, 내 PC에서 네트워크 드라이브 연결을 끊을 수 있습니다. 주소 ▼ 목록에 즐겨찾기 네트워크 항목과 최근 접속 주소가 남습니다. 접속은 백그라운드에서 해 화면이 멈추지 않습니다
- 동기 탐색: 보기 메뉴나 설정에서 켜면 한 패널이 하위·상위·옆 폴더로 옮길 때 다른 패널도 같은 상대 위치로 따라갑니다
- 작업공간: 지금 패널·탭 구성을 이름 붙여 저장하고 도구 창(보기 → 작업공간·도구…)에서 복원·삭제합니다
- 확장자 색상 규칙: 기본 규칙(이미지·압축·실행 파일·문서·미디어)이 들어 있고, 도구 창에서 `jpg,png=#e5c07b` 꼴로 추가·삭제합니다
- 폴더 목록 내보내기: 파일 메뉴나 도구 창에서 지금 목록을 CSV·TXT·HTML 파일로 같은 폴더에 씁니다
- 폴더 크기 열: 보기 메뉴나 설정에서 켜면 크기 칸에 폴더 크기를 백그라운드로 계산해 보여 줍니다(캐시 사용)
- 중복 파일 찾기: 지금 폴더 아래를 크기로 거른 뒤 SHA-256 해시로 비교해 같은 파일 묶음과 아낄 수 있는 공간을 보여 줍니다
- 폴더 비교: 반대 패널과 비교해 왼쪽에만·오른쪽에만·다름·같음을 보여 주고, 왼쪽 패널에서 다른 항목을 골라 둡니다

## 0.21.5 (2026-12-18)

새 기능
- 압축 파일 안에서 바로 고칩니다(zip/cbz): 파일·폴더 추가(끌어다 놓기·붙여넣기·반대 패널 복사/이동), 항목 삭제, 이름 변경, 새 폴더. 같은 이름이 있으면 번호를 붙여 둘 다 두고, 삭제는 되돌릴 수 없어 먼저 묻습니다. 7z/cb7과 암호가 걸린 zip은 읽기 전용이라 까닭을 알려 줍니다
- 트레이 아이콘 우클릭 메뉴: 열기, 검색, 업데이트 확인, 종료. 더블클릭하면 창을 엽니다
- 설정의 "트레이에 상주"를 켜고 끄면 다시 시작하지 않아도 바로 적용됩니다

고친 것
- 감사에서 찾은 문제를 고쳤습니다: 압축 항목 이름의 `.. `·`.. .` 같은 변형과 예약 이름(CON·COM1 등)·금지 문자로 풀기 대상 폴더를 벗어나던 길 차단, 깨진 심링크 자리에 압축을 풀어 링크 대상을 덮어쓰던 문제, 같은 이름 항목이 여럿인 압축에서 미리보기 내용이 중복으로 붙던 문제, 폴더 없이 풀 때 취소·건너뛰기를 완료로 알리던 문제, 주소 ▼ 목록에서 "내 PC"가 빠지던 문제, 추천 우클릭 메뉴 구성에서 설정 동작이 프로그램 오류로 이어질 수 있던 문제

## 0.21.4 (2026-12-16)

새 기능
- 압축 파일 이름을 묻지 않고 "○○.zip으로 압축하기"로 바로 만듭니다. 하나를 고르면 그 이름, 여럿이면 지금 폴더 이름입니다. 이름을 직접 정하려면 "R.S AllDir로 압축하기…"를 누릅니다(커스텀 메뉴 프로필을 쓰면 설정에서 추가해야 보입니다)
- 파일을 폴더, 탭, 주소의 조각, ".." 위에 끌어 놓아 옮기거나 복사합니다
- 아이콘 보기에서 방향키 이동과 네모 선택이 됩니다
- Ctrl+↑↓(선택을 두고 이동)와 Ctrl+Space, 메뉴 키와 Shift+F10, 가운데 버튼(폴더는 새 탭, 탭은 닫기)
- 날짜·유형·크기 열의 왼쪽 가장자리를 끌어 너비를 바꿉니다
- 설정의 시작 위치에 "마지막으로 연 폴더"가 생겼습니다
- 상태 줄에 선택한 크기와 남은 공간, 잘린 이름에 전체 이름 도움말
- 빈 곳 메뉴에서 Word·Excel·PowerPoint·한글·zip 새 파일(설치된 형식만)
- 프로그램 아이콘

고친 것
- "Windows 메뉴 더 보기"를 빨리 띄웁니다: 우클릭할 때 뒤에서 미리 만들어, 메뉴를 연 지 1초쯤 뒤에 고르면 바로 뜹니다(바로 고르면 약 3분의 1 빨라집니다). 파일 메뉴에서 여는 것, 네트워크 드라이브, 32개 넘게 고른 경우는 예전과 같습니다
- 아이콘 보기에서 긴 이름이 칸을 넘치던 문제

## 0.21.3 (2026-12-16)

새 기능
- 보기 방식이 큰 아이콘, 보통 아이콘, 작은 아이콘, 자세히, 간단히(이름만) 다섯 가지가 되었습니다. 위 메뉴의 보기와 설정의 "보기 방식"에서 고르고, Ctrl+휠로 크기를 바꿉니다(위로 돌리면 크게, 아래로 돌리면 작게)
- 마우스의 뒤로·앞으로 버튼(4번, 5번)으로 이전·다음 폴더로 갑니다

## 0.21.2 (2026-12-16)

새 기능
- "내 PC"가 폴더 / 장치 및 드라이브 / 네트워크 위치로 묶여 보이고, 항목마다 탐색기와 같은 아이콘이 붙습니다
- 줄의 빈 곳(이름 옆, 날짜·유형·크기 칸)이나 목록 아래 빈 곳에서 끌어 여러 줄을 네모로 고를 수 있습니다. 파일 끌어내기는 파일 이름이나 아이콘 위에서 시작할 때만 되고, 줄의 아무 칸이나 눌러도 선택·실행됩니다
- 바로 가기(우클릭) 메뉴 프로필: 기본, 추천(간소), 커스텀 1~3. 커스텀은 항목 순서·구분선을 고치고 Windows 항목(바로 가기 만들기, 인쇄, 관리자 권한으로 실행, 빠른 실행에 고정, 시작 화면에 고정, 탑재)을 넣을 수 있습니다
- 설정에 글자 크기(작게·보통·크게·아주 크게)가 생겼고, 기본 글자를 조금 줄였습니다
- 입력해서 찾기(파일 이름 앞 글자를 치면 그 파일로 이동), Alt+←/→/↑(뒤로·앞으로·위로)와 Alt+Enter(속성), 검색 결과에서 Home/End
- 이름 정렬이 탐색기처럼 숫자를 값으로 비교합니다(1월, 2월, … 9월, 10월)

고친 것
- 시작할 때 창 틀만 먼저 보이고 내용이 늦게 나타나던 문제: 색인 캐시 읽기와 폴더 감시 시작을 뒤에서 하도록 바꿨습니다
- 메뉴를 열고 다른 곳을 누르면 닫히고, 하나가 열린 상태에서 다른 메뉴 위로 가면 바뀝니다. 펼침 메뉴가 제목 바로 아래에 뜹니다
- 설정의 "그래픽" 항목과 줄마다 다른 바탕색을 뺐습니다

## 0.21.1 (2026-12-16)

새 기능
- 검색이 화면 가운데에 뜨는 오버레이로 바뀌었습니다. 뒤 화면을 밀지 않고, 범위(이 폴더/전체)와 종류 칩, 결과 목록, 오른쪽 미리보기가 한 곳에 있습니다. Ctrl+F는 이 폴더, Ctrl+Shift+F는 전체(색인)이며 Tab으로 범위를 바꾸고 Esc로 닫습니다. "큰 창으로 열기"로 별도 검색 창도 쓸 수 있습니다
- 화면 정돈: 선택된 탭은 빨간 바탕 대신 밑줄로 표시하고, 미리보기 단추도 눌린 상태를 차분하게 보입니다. 패널 위쪽의 도구줄과 주소줄을 한 줄로 합쳤고(새 폴더·보기 방식·새로 고침은 맨 위 검색 줄 오른쪽으로 옮김), 좁은 패널은 주소의 끝 조각만 보입니다. 아래 상태 줄은 알림·항목 수를 왼쪽에, 색인 상태를 오른쪽에 흐리게 둡니다
- 검색 결과가 표로 보입니다. 이름·폴더·크기·수정한 날짜 열이 있고, 머리를 눌러 정렬합니다(다시 누르면 방향 반대). 범위·종류 칩은 두 줄로 정리했습니다
- 위 검색 결과를 위·아래·PageUp·PageDown 키로 고를 수 있습니다(이동 없이 미리보기). Enter는 고른 결과의 위치로 가고, 칸의 글을 고친 뒤 Enter는 다시 찾습니다

## 0.21.0 (2026-12-16)

새 기능
- 파일을 마우스로 끌어서 창 밖(탐색기·다른 프로그램)에 놓을 수 있습니다. 목록의 파일을 누른 채 창 밖으로 나가면 Windows 끌어 놓기로 바뀝니다 (Esc로 취소)
- 위 검색 칸은 이제 지금 탭의 폴더(하위 폴더 포함)만 찾고, 결과를 아래 목록에 보여 줍니다. 한 번 누르면 이동하지 않고 오른쪽에 미리보기가 나오며, 두 번 누르거나 "위치로 이동"을 누르면 그 파일이 있는 폴더로 갑니다. "열기" 단추도 있습니다
- 전체 검색은 검색 줄 맨 앞의 "전체 검색 창" 단추(강조색)와 편집 메뉴에서 열 수 있습니다

## 0.20.0 (2026-12-16)

새 기능
- 검색 창: 메인 창과 따로 뜹니다 (Ctrl+Shift+F 또는 검색 줄의 "검색 창"). 이름 조건에 종류(이미지·문서·압축 파일·동영상·음악·프로그램·폴더)와 드라이브를 겹쳐 걸 수 있고, 종류는 여러 개를 함께 켤 수 있습니다. 이름·경로·크기·수정한 날짜 열을 눌러 정렬하고, 열기·메인 창에서 위치 보기·탐색기로 보기 단추가 있습니다. 색인이 켜져 있어야 합니다
- 검색 창 오른쪽 미리보기: 고른 파일의 그림, PDF(쪽 넘기기), 글 파일을 바로 봅니다. 아래 "미리보기" 단추로 끄고 켭니다. 워드·엑셀·한글 문서도 읽습니다(아래)
- 문서 열람: 워드(docx)·엑셀(xlsx)·파워포인트(pptx)·한글(hwpx)·오픈도큐먼트(odt·ods·odp)의 글과 표를 미리보기에서 바로 읽습니다. 메인 창 미리보기에도 적용됩니다. 옛 형식인 워드(doc)·엑셀(xls)·파워포인트(ppt)·한글 5.x(hwp)도 읽습니다. 확장자는 옛것인데 속은 새 형식인 파일도 알아봅니다. 암호가 걸린 문서와 배포용 한글 문서는 읽지 못하고, 서식·그림·엑셀 날짜 서식은 보이지 않습니다
- 메뉴 정리: 위 메뉴를 묶음별로 나누고 구분선을 넣었습니다. 도움말의 "정보"는 설정의 "정보 및 업데이트"와 겹쳐 뺐고, "단축키 안내"는 설정의 단축키 쪽을 엽니다. 아무 동작도 하지 않던 "탐색기로 끌어내기"를 뺐습니다. "Windows 메뉴"는 "Windows 메뉴 더 보기"로 바꿔 맨 아래에 둡니다. "zip에 파일 넣기"는 "선택한 파일을 기존 zip에 넣기"로 바꿨습니다
- 설정의 바로 가기 메뉴 미리보기가 실제 우클릭 메뉴와 같은 모양(구분선 포함)으로 나오고, 파일/압축 파일 상황을 바꿔 볼 수 있습니다

## 0.19.1 (2026-12-15)

새 기능
- "내 PC" 화면: 처음 시작할 때와 드라이브 뿌리에서 위로 갈 때 보입니다. 알려진 폴더와 드라이브의 남은 용량·전체 크기를 한눈에 봅니다
- 주소창을 경로 조각으로 바꿨습니다. 조각을 누르면 그 폴더로 가고, 빈 곳을 누르면 주소를 복사하거나 고칠 수 있으며, 다른 곳을 누르면 원래대로 돌아옵니다. 오른쪽 버튼은 즐겨찾기와 드라이브 목록입니다
- 주소 입력에서 Ctrl+A·C·X
- 설정창을 새로 짰습니다. 왼쪽에 아이콘 분류(일반·모양·탐색·탭 및 창·파일 작업·검색·바로 가기 메뉴·단축키·통합·정보 및 업데이트)와 "설정 찾기"가 있고, 찾기는 모든 분류의 이름과 설명에서 바로 걸러 줍니다
- 바로 가기 메뉴 설정 옆에 실제 우클릭 메뉴 미리보기: 감추기·순서 바꾸기가 바로 보입니다
- 새 설정: 테마 "시스템 따라가기", 강조 색 8가지, 파일 확장명 표시, 한 번 눌러서 열기, 처음 열 곳(내 PC/사용자 폴더), 설정 폴더 열기

고친 것
- 연결이 끊긴 네트워크 드라이브가 있으면 설정의 "검색" 화면과 주소 목록이 그릴 때마다 멈추던 문제

## 0.19.0 (2026-12-15)

GPUI 화면을 정식판으로 올립니다.

새 기능
- 내장 편집기 (F4): Python·Rust·Markdown 색 구분, UTF-8·UTF-16 LE·CP949와 줄바꿈 유지. 설정에서 메모장이나 다른 프로그램 선택
- 목록에 수정한 날짜·유형 열
- 이름이 겹칠 때 "더 새 파일이면 바꾸기", 복사본 이름 모양, 휴지통 전 확인 옵션
- 터치: 밀어서 스크롤, 길게 눌러 우클릭 메뉴

고침
- 파일을 연결 프로그램으로 열 때 프로그램이 꺼지던 것
- "탐색기로 끌어내기"가 같은 이유로 꺼질 수 있던 것
- 누를 때 손가락이나 마우스가 조금 움직이면 폴더가 열리지 않던 것

## 0.18.0 (2026-12-15, 시험판)

화면을 egui에서 GPUI로 바꿨습니다.

- 색인이 쓰는 메모리를 줄임
- 다시 켤 때 NTFS 변경 기록을 보고 바뀐 폴더만 읽음 (관리자 확인 없음)
- 그래픽 방식 선택은 없음 (Windows에서 DirectX 11)

## 0.17.1 (2026-12-15)

0.17.0에 빠져 있던 0.16.2의 기능을 다시 넣었습니다.

바뀜
- OpenGL 방식은 wgpu가 아닌 가벼운 OpenGL 렌더러로 그려 메모리 사용량을 줄임
- 시작할 때마다 새 버전 확인 (하루 한 번 제한 제거)
- 중복 실행 방지: 이미 떠 있으면 그 창을 앞으로 가져옴
- "zip으로 압축"을 누르면 이름 설정 창이 뜸 (기본값은 폴더·파일 이름, Enter로 바로 압축)
- 압축 해제 하위 메뉴: 현재 폴더에 / 파일명 폴더에 / 폴더 선택 / 다른 패널. "현재 폴더에"와 "폴더 선택"은 그 폴더에 바로 풀고, 겹치는 이름은 번호를 붙임. Windows 메뉴의 "여기에 압축 풀기"도 바로 풂
- zip 파일에 "압축 파일에 파일 추가" (암호가 걸린 zip 제외, 같은 이름은 번호를 붙임)

## 0.17.0 (2026-12-14)

0.17.0은 0.16.1 소스에서 이어 만든 판입니다. 0.16.2에 있던 다음 기능은 아직 없습니다: OpenGL 경량 렌더러, 시작할 때마다 업데이트 확인, 중복 실행 방지, zip 압축 이름 설정, 압축 해제 하위 메뉴, 압축 파일에 파일 추가.

새 기능
- NTFS 빠른 색인 (설정 → 검색, 기본 꺼짐): 디스크의 파일 목록(MFT)을 직접 읽습니다. 켤 때, 시작할 때, 다시 색인할 때 관리자 확인 창이 뜨고, 프로그램 자체는 일반 권한으로 남습니다. NTFS가 아니거나 거절하면 지금 방식으로 읽습니다
- F2 이름 바꾸기를 목록에서 바로: Enter로 바꾸고 Esc로 그만두기 (확장자 앞까지 선택됨)
- 환경 변수 WGPU_BACKEND로 그래픽 방식을 정했을 때 "지금 실행 중"이 DirectX 12로 잘못 표시되던 것 수정
- 압축 풀기 메뉴에 만들어질 폴더 이름 표시, 압축 파일 여러 개를 골라 각각의 폴더에 풀기
- 색인에 걸린 시간 표시 (설정 → 검색)
- 우클릭 메뉴 편집: 설정 → 바로 가기 메뉴에서 항목을 숨기거나 순서를 바꾸기 (파일·폴더 위, 빈 곳 따로). "초기값"으로 되돌리기

## 0.16.2 (2026-12-14)

새 기능
- zip으로 압축할 때 이름 설정 창 (기본값은 폴더·파일 이름)
- 압축 파일에 외부 파일 추가, 압축 해제 하위 메뉴 (현재 폴더에 / 파일명 폴더에 / 폴더 선택)

바뀜
- OpenGL 방식은 wgpu가 아닌 가벼운 OpenGL 렌더러로 그려 메모리 사용량을 줄임
- 시작할 때마다 새 버전 확인 (하루 한 번 제한 제거), 중복 실행 방지

## 0.16.1 (2026-12-14)

바뀜
- 삭제 방식: 일반 삭제는 묻지 않고 휴지통으로, Shift+Delete만 영구 삭제 확인
- 설정 화면 겹침 수정, 그래픽 현재 실행 방식 표시, OpenGL 선택이 다음 실행에 DirectX 12로 되돌아가던 버그 수정

## 0.16.0 (2026-12-14)

새 기능
- 그래픽 방식 자동 선택: Vulkan이 되면 Vulkan, 없으면 OpenGL, 원격 접속에서는 DirectX 12. 설정에서 자동/Vulkan/DirectX 12/OpenGL을 직접 고를 수도 있음. 구형 내장 그래픽에서 DirectX 12 소프트웨어 렌더링으로 느려지던 문제 해결
- 텍스트 파일 미리보기 (txt/md/log/ini/json/xml/csv 등, UTF-8/CP949 자동 판별)
- 우클릭 "여기에 압축 풀기", Windows 메뉴 맨 위에 자체 기능이 먼저 나오는 통합 메뉴
- 압축 파일 안 항목을 탐색기·바탕화면으로 끌어내기
- OneDrive, Dropbox, Google Drive 동기화 폴더 자동 감지
- 인터페이스 배율 설정 (80/90/100/110/125/150%)
- 복사·이동 이름 충돌 시 둘 다 유지/바꾸기/건너뛰기/(1) 붙이기를 항목별로 고르는 화면 (크기·날짜 비교 표시)
- 설정에 파일 작업, 바로 가기 메뉴 페이지 추가

## 0.15.0 (2026-12-13)

바뀜
- 화면을 Vulkan으로 그리는 것이 기본 (시험한 PC에서 메모리 약 270MB 절약). 시작에 실패하면 DirectX 12로 돌아가고, 원격 데스크톱 접속 중에는 DirectX 12를 씀. 설정 → 일반에서 끌 수 있음
- 검색이 빨라짐: 글자를 칠 때 끊김이 줄어듦 (60만 개에서 약 4배)
- 큰 사진을 읽으면서 줄여, 미리보기·썸네일을 만들 때의 메모리가 크게 줄고 빨라짐
- 미리보기와 썸네일이 쓰는 메모리를 줄임
- 압축 파일 안에서 폴더를 옮길 때 다시 읽지 않아 바로 열림 (항목 10만 개에서 1초 이상이던 것이 0.01초)
- 트레이로 숨으면 썸네일·미리보기가 쓰던 메모리를 실제로 반납하고, 다시 열면 되살림

## 0.14.0 (2026-12-13)

새 기능
- 일본어, 중국어(간체) 화면 추가. Windows 표시 언어가 일본어·중국어(간체)면 처음부터 그 언어로 시작
- 언어 파일: 실행 파일 옆 lang 폴더에 번역 파일을 넣으면 설정에서 고를 수 있음 (설정 → 일반 → 번역 틀 만들기). 번역이 없는 문구는 영어로 표시

## 0.13.0 (2026-12-13)

새 기능
- 하루 한 번 새 버전을 확인해 메뉴 줄에 알려 주기 (설치는 직접 누름, 설정 → 일반에서 끌 수 있음)

고침
- 도움말 메뉴의 창(사용 방법, 업데이트 확인, 프로그램 정보)이 나란히 여러 개 뜨던 문제

## 0.12.0 (2026-12-13)

새 기능
- 복사·이동·삭제에 Windows 진행창: 남은 시간, 일시 중지, 취소. 큰 파일을 옮겨도 앱이 멈추지 않음
- 같은 이름이 있으면 Windows가 덮어쓰기·건너뛰기·둘 다 유지를 물음
- Ctrl+Z (편집 → 되돌리기): 복사, 이동, 휴지통 삭제, 이름 변경을 최근 것부터 20번까지 되돌림. 영구 삭제와 덮어쓴 파일은 되돌릴 수 없음
- 파일 작업 중에는 작업이 끝난 뒤에 종료

고침
- 삭제·이름 변경 창에 앞선 작업의 안내가 오류처럼 보이던 문제

## 0.11.0 (2026-12-13)

새 기능
- 파일을 창 밖으로 끌어 Windows 탐색기, 메일, 메신저에 놓기
- 검색에 더한 드라이브의 변화를 바로 반영 (고정 디스크만. USB 메모리와 네트워크 드라이브는 "지금 다시 색인")
- 여러 파일을 고르고 F2: 이름을 한 번에 바꾸기 (순번, 날짜, 찾아 바꾸기, 미리보기, 편집 → 이름 변경 되돌리기)

고침
- 창이 좁을 때 "내 PC" 화면의 글자가 겹치던 문제 (폭에 따라 종류, 전체 크기 열을 감춤)

## 0.10.0 (2026-12-13)

새 기능
- 우클릭 메뉴에 탐색기 기본 항목: 열기, 연결 프로그램, 새 탭에서 열기, 탐색기에서 보기, 경로 복사, 바로가기 만들기, zip으로 압축, 속성
- 목록의 빈 곳 우클릭: 새 폴더, 새 텍스트 파일, 붙여넣기, 새로 고침, 모두 선택, 정렬, 터미널 열기, 속성
- 복사·잘라내기·붙여넣기를 Windows 탐색기와 주고받음 (Ctrl+C / Ctrl+X / Ctrl+V, 우클릭 메뉴)
- "Windows 메뉴 더 보기": 탐색기의 우클릭 메뉴를 그대로 띄움 (보내기, 설치한 프로그램이 넣은 항목 포함)

## 0.9.0 (2026-12-13)

### 새 기능
- 업데이트 확인 창: 설치된 버전과 GitHub 최신 버전을 나란히 보여 줍니다. 새 버전이 있으면 "지금 업데이트"로 바로 설치하거나 릴리스 페이지를 엽니다. 설정은 그대로 남습니다.
- 사용 방법 창을 새로 만들었습니다. 주제별 설명, 단축키 표, 화면 그림이 있습니다.

### 바뀜
- 도움말 메뉴의 "업데이트 확인"과 "프로그램 정보"를 서로 다른 창으로 나눴습니다.

## 0.8.0 (2026-12-13)

새 기능
- 트레이에 상주 (설정 → 일반 → 백그라운드, 처음에는 꺼짐). 창을 닫으면 트레이로 숨고, 끝내기는 트레이 메뉴나 파일 메뉴에서
- Windows 시작 시 실행: 창 없이 트레이에서 시작
- 검색 전역 단축키 (기본 Ctrl+Alt+F): 숨어 있으면 검색 화면만 띄우고, Esc로 다시 숨김. 결과를 두 번 누르면 탐색기에서 그 위치를 엶
- 트레이에 상주할 때 다시 실행하면 새 창 대신 떠 있는 창을 띄움
- 검색 색인 끄기 (설정 → 검색). 끄면 메모리를 덜 쓰고 파일 검색은 안 됨
- 업데이트 확인 (도움말 → 업데이트 확인): 누를 때만 GitHub에 최신 버전을 묻고, 새 버전이 있으면 내려받기 페이지를 알려 줌
- 프로그램 정보와 버전 기록은 도움말 메뉴로 모음 (설정의 "정보" 분류는 없앰)

메모리
- 메모리 절약 설정 (설정 → 일반 → 메모리): 화면을 Vulkan으로 그려 사용량을 크게 줄임. 처음에는 꺼짐. Vulkan으로 시작하지 못하면 다음 실행은 DirectX 12로 돌아감
- 글꼴 파일을 읽어 들이지 않고 바로 연결해, 글꼴이 쓰던 메모리를 거의 없앰
- 그래픽 메모리를 미리 크게 잡지 않게 바꿔 사용량을 크게 줄임
- 트레이에 숨을 때 메모리를 Windows에 반납
- 색인을 폴더 경로는 한 번만, 파일은 이름만 담는 구조로 바꿔, 파일이 많을 때의 사용량을 크게 줄임

CPU
- 색인하는 동안 화면을 0.1초 간격으로만 다시 그리고, 색인 작업의 우선순위를 낮춤
- 트레이에 숨은 상태에서 CPU 코어 하나를 계속 쓰던 것을 고침

## 0.7.1 (2026-12-12)

- "내 PC"에서 이름순으로 정렬할 때 드라이브는 Windows 탐색기처럼 드라이브 문자순을 따름

## 0.7.0 (2026-12-12)

새 기능
- 영어 화면 지원 (설정 → 일반). 처음에는 Windows 표시 언어를 따름
- 패널 도구줄: 뒤로, 앞으로, 상위, 새 폴더, 목록/썸네일 보기, 새로고침
- 뒤로·앞으로 기록은 탭마다 따로 기억
- "내 PC"의 이름·종류·전체 크기·사용 가능을 눌러 오름차순·내림차순 정렬
- 단축키 바꾸기 (설정 → 단축키). 빠른 검색 기본값이 Ctrl+F로 변경
- 색인 최대 개수 선택 (60만·150만·300만)
- 포터블 모드: 실행 파일 옆에 portable.txt가 있으면 설정을 옆 data 폴더에 저장

화면
- 설정 창 새 모양: 왼쪽 분류, 항목 카드와 설명, 켜기·끄기 스위치, 페이지 초기화
- 테마를 그림으로 고르기
- 목록·탭·주소창·도구줄에 Windows 기본 아이콘 사용
- 밝게·어둡게 테마의 색 정리

고침
- 창 제목에 예전 버전(v0.5)이 표시되던 문제

내부
- 코드를 기능별 모듈로 분리

## 0.6.0 (2026-12-12)

- 설정 창(Ctrl+,): 일반·보기·검색 설정을 한곳에 모음
- 검색: 확장자·와일드카드, 빠른 검색(Ctrl+P), 검색 창(Ctrl+Shift+F), 검색할 드라이브와 제외 폴더
- 미리보기: 창에 맞춤, 상세 정보 접기·고정, 폴더를 옮기면 이전 그림을 비움
- 주소줄에 드라이브·즐겨찾기 목록 통합, 정렬 상태 저장, 숨김 파일 감추기
- 탭 앞 패널 번호 표시, 썸네일 보기의 빈 칸에 아이콘
- 확장자가 실제 형식과 다른 그림도 열림
- 라이선스를 MIT + Commons Clause로 변경 (판매만 금지)
- 버전 기록 보기 추가

## 0.5.1 (2026-12-12)

- 메뉴 막대(파일·편집·보기·설정·도움말)와 우클릭 메뉴
- 도움말 창과 프로그램 정보 창

## 0.5.0 (2026-12-11)

- 이름을 R.S AllDir로 변경
- 패널 분할 1~4개, 패널별 탭
- zip·cbz·7z·cb7 열기와 풀기
- 키보드로 목록 이동·선택
- 화면 출력 방식 변경으로 일부 그래픽 드라이버의 시작 충돌 해결

## 0.4.0 (2026-12-11)

- 파일 변경 실시간 감시, 색인 저장
- 여러 항목 선택, 끌어다 놓기

## 0.3.0 (2026-12-11)

- 파일 복사·이동·이름 변경·삭제(휴지통 우선)
- 썸네일, 슬라이드쇼, 단축키

## 0.2.0 (2026-12-11)

- PDF 페이지 보기

## 0.1.0 (2026-12-11)

- 파일 검색, 4분할 탐색, 이미지 미리보기
