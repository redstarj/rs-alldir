# R.S AllDir 사용설명서 자동 갱신 규칙

설명서 원본은 이 폴더에 있고, 앱 빌드에 그대로 포함됩니다(`src/manual.rs`의 `include_str!`).
앱이 자동업데이트되면 설명서도 같은 버전으로 함께 바뀝니다. 따로 내려받는 설명서 파일은 없습니다.

## 파일

- `manual.ko.md` — 한국어 설명서 (기본)
- `manual.en.md` — 영어 설명서
- `images/` — 설명서 그림. 지금은 모두 목업이며, 본문에 "목업 이미지 (실제 캡처 아님)"이라고 표시합니다.
- `CAPTURE-CHECKLIST.md` — 실제 Windows 캡처로 바꿀 때의 파일명 규칙과 개인정보 확인 목록

일본어·중국어는 설명서 창 UI 문자열만 번역돼 있고, 본문은 아직 한국어/영어 중 하나로 보여 줍니다.
본문 번역이 생기면 `manual.ja.md` / `manual.zh.md`를 같은 형식으로 추가하고 `src/manual.rs`에 연결합니다.

## 버전 연동 (테스트가 강제)

- 두 설명서 파일 첫머리의 `<!-- manual-version: X.Y.Z -->`는 `Cargo.toml` 버전과 같아야 합니다.
  다르면 `manual::tests::manual_version_matches_cargo`가 실패합니다.
- 버전을 올릴 때는 설명서 버전 표기도 같은 커밋에서 함께 올립니다.
  내용이 바뀌지 않은 버전이라도 표기는 맞춥니다. 설명서가 앱과 같은 버전임을 사용자가 확인할 수 있어야 하기 때문입니다.
- `CHANGELOG.md`와 `CHANGELOG.en.md`에도 같은 버전 제목이 있어야 합니다
  (`manual::tests::changelog_has_current_version`).

## 새 기능 연동 (테스트가 강제)

- 각 장(## 제목) 아래에 `<!-- actions: 액션id ... -->` 줄로 그 장이 설명하는 메뉴 액션을 적습니다.
- 메뉴(`theme::MENUS`와 하위 메뉴), 우클릭 메뉴(`CONTEXT_ITEMS`), 추가 항목(`EXTRA_ITEMS`)에 있는
  모든 액션 id는 설명서 어딘가의 actions 줄에 있어야 합니다.
  새 기능을 메뉴에 넣고 설명서를 안 고치면 `manual::tests::every_menu_action_is_documented`가 실패합니다.
- 반대로 설명서 actions 줄에 적힌 id가 실제 메뉴에 없으면
  `manual::tests::documented_actions_exist`가 실패합니다. 기능을 지울 때 설명서도 함께 지우라는 뜻입니다.
- 메뉴에 없는 기능(저장 검색, 검사 범위처럼 화면 안 버튼으로만 여는 것)은 actions 줄을 비워 두고 본문으로 설명합니다.
- 한국어와 영어 설명서는 장 수와 actions 집합이 같아야 합니다
  (`manual::tests::korean_and_english_manuals_match`). 한쪽만 고치면 실패합니다.
- 본문이 참조하는 `images/...` 파일은 실제로 있어야 합니다
  (`manual::tests::manual_images_exist`).

## 릴리스 연동 규칙

1. 기능 변경 커밋에는 코드와 함께 설명서(ko/en) 변경을 넣습니다.
2. `CHANGELOG.md` / `CHANGELOG.en.md`의 이번 버전 항목과 `.github/release-notes/v<버전>.md`를
   설명서 변경과 같은 내용으로 맞춥니다. 릴리스 노트에는 "사용설명서도 함께 갱신" 여부를 적습니다.
3. 태그를 올리면 GitHub Actions가 빌드하고, 설명서는 실행 파일 안에 포함돼 자동업데이트로 배포됩니다.
4. 릴리스 zip에도 설명서 Markdown과 이미지를 함께 넣는 것이 목표입니다.
   패키징 단계(`.github/workflows/release.yml`의 포장 단계)에 `docs/manual` 복사를 추가하면 됩니다.
   워크플로 파일은 Muse GitHub 앱 권한으로 직접 push할 수 없어, 저장소 소유자가 한 번 넣어 줘야 합니다.
   그 전까지는 앱 내장 설명서가 기준입니다.

## 캡처 규칙 요약

- 실제 캡처 파일명: `<장-이름>-<dark|light>-<버전>.png` (예: `photo-cleanup-dark-0.21.61.png`)
- 목업 파일명은 `-mockup.png`로 끝납니다. 실제 캡처로 바꾸면 본문의 목업 표시를 지웁니다.
- 개인정보(이름, 경로, 메일, 문서 제목)가 보이는 캡처는 넣지 않습니다. 자세한 목록은 `CAPTURE-CHECKLIST.md`.
