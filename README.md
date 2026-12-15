# R.S AllDir (rs-alldir)

**한국어** | [English](README.en.md)

Rust로 만든 Windows용 파일 탐색기입니다. 분할 탐색기, 이미지·PDF 미리보기, 파일 이름 검색,
간단한 글 편집기를 하나에 담았습니다. 0.19.0부터 화면을 [GPUI](https://www.gpui.rs/)로 그립니다.

## 내려받기

[Releases](https://github.com/redstarj/rs-alldir/releases/latest)에서 받아 압축을 풀고 `rs-alldir` 폴더의 `rs-alldir.exe`를 실행합니다 (Windows 64비트).

| 파일 | 설정 저장 위치 |
|---|---|
| `rs-alldir-<버전>-win-x64.zip` (일반판) | `%LOCALAPPDATA%\rs-alldir` |
| `rs-alldir-<버전>-win-x64-portable.zip` (포터블판) | 실행 파일 옆 `data` 폴더 |

`pdfium.dll`은 실행 파일과 같은 폴더에 두어야 합니다. 코드 서명이 없어 Windows가 "알 수 없는 게시자" 경고를 띄울 수 있습니다.

**구형 PC 안내:** 이 판은 DirectX 11로만 그립니다. OpenGL 방식이 필요하면 [0.17.1](https://github.com/redstarj/rs-alldir/releases/tag/v0.17.1)을 쓰세요.

## 기능

- **패널 1~4개**와 탭, 주소줄, 즐겨찾기
- **파일 목록**: 이름·수정한 날짜·유형·크기 열, 열 머리글로 정렬, 목록/격자 보기(격자는 그림 섬네일)
- **미리보기**: 그림, 글, PDF. 오른쪽/아래/끄기, 두 파일 비교
- **터치**: 손가락으로 밀어 스크롤, 길게 눌러 우클릭 메뉴
- **편집**: **F4** 또는 우클릭 "편집"으로 내장 편집기를 엽니다. Python·Rust·Markdown은 색으로 구분합니다.
  UTF-8, UTF-16 LE, CP949 파일의 인코딩과 줄바꿈을 그대로 저장하고, 저장하지 않은 내용이 있으면 닫기 전에 묻습니다.
  설정 → 파일 작업에서 메모장이나 다른 프로그램으로 바꿀 수 있습니다.
- **열기**: 더블클릭(Enter)한 파일은 Windows에 연결된 프로그램으로 엽니다.
- **압축 파일** (zip·cbz·7z·cb7): 폴더처럼 열고 풀기(암호 지원), zip 만들기와 파일 넣기
- **파일 작업**: 복사·이동·삭제(Windows 진행창), 되돌리기, 일괄 이름 변경, 끌어 놓기.
  이름이 겹칠 때의 동작(둘 다 남기기, 바꾸기, 더 새 파일만 바꾸기, 그대로 두기)은 설정에서 고릅니다.
- **우클릭 메뉴**: 항목을 숨기거나 순서를 바꿀 수 있고, Windows 메뉴도 띄울 수 있습니다.
- **화면 언어**: 한국어, English, 日本語, 简体中文. 테마는 어둡게/밝게.
- **트레이 상주**: 설정 → 일반에서 켜고 끕니다. 검색 전역 단축키(기본 Ctrl+Alt+Space), Windows 시작 시 실행.
- **업데이트**: 새 버전을 확인해 알려 줍니다.

## 검색

**Ctrl+F**를 누르고 이름을 입력합니다. 사용자 폴더는 항상 색인에 넣고, 설정 → 검색에서 드라이브를 더 넣거나 뺄 폴더를 정합니다.
색인 최대 개수는 설정에서 바꿉니다(기본 150만).

**Ctrl+Shift+F**(또는 검색 줄의 "검색 창")는 따로 뜨는 검색 창을 엽니다. 이미지·문서·압축 파일 같은 종류와 드라이브를 겹쳐 고르고, 이름·경로·크기·날짜로 정렬하며, 오른쪽에서 그림·PDF·글·워드·엑셀·파워포인트·한글 문서(옛 형식 포함)를 바로 미리 봅니다.

| 입력 | 뜻 |
|---|---|
| `증명` | 이름에 "증명"이 든 것 (대소문자 구분 없음) |
| `*.pdf` | `*`는 아무 글자들, `?`는 한 글자 |
| `ext:jpg;png` | 확장자가 jpg 또는 png |
| `*.pdf 증명` | 띄어 쓴 낱말은 모두 맞아야 합니다 |

- 처음 한 번만 전부 읽습니다. 다음 실행부터는 NTFS 변경 기록을 보고 바뀐 폴더만 읽습니다(관리자 확인 없음).
- **NTFS 빠른 색인**(설정 → 검색, 기본 꺼짐)은 디스크의 파일 목록을 직접 읽습니다. Windows 관리자 확인 창이 뜹니다.
- 목록 읽기가 거부되는 폴더에서 지워진 것은, 전체를 다시 읽기 전까지 색인에 남을 수 있습니다.

## 단축키

| 키 | 동작 |
|---|---|
| ↑ ↓ Home End PageUp PageDown | 이동 |
| Enter / Backspace | 열기 / 상위 폴더 |
| Tab | 패널 전환 |
| Ctrl+T / Ctrl+W / Ctrl+Tab | 새 탭 / 탭 닫기 / 탭 전환 |
| Ctrl+C / X / V / A | 복사 / 잘라내기 / 붙여넣기 / 모두 선택 |
| F2 / Ctrl+F2 | 이름 변경 / 일괄 이름 변경 |
| F4 | 편집 |
| F5 / F6 | 반대 패널로 복사 / 이동 |
| Delete / Shift+Delete | 삭제 / 영구 삭제 |
| Ctrl+Z | 되돌리기 |
| Ctrl+Shift+N | 새 폴더 |
| Ctrl+L / Ctrl+F | 경로 입력 / 검색 |
| Ctrl+, | 설정 |

단축키는 설정에서 바꿀 수 있습니다.

## 0.17.1에서 넘어오기

일반판은 같은 설정 폴더를 쓰며, 처음 실행할 때 기존 설정을 이어받습니다.
아직 없는 것: 그래픽 방식 선택(OpenGL·Vulkan), 파일을 끌어서 탐색기로 내보내기, 번역 파일 추가, 실행 파일 아이콘.
이전 소스는 [`dev-0.17` 가지](https://github.com/redstarj/rs-alldir/tree/dev-0.17)에 있습니다.

## 빌드

```powershell
cargo +nightly test
```

```powershell
cargo +nightly build --release
```

Rust nightly와 Visual Studio C++ 빌드 도구로 빌드했습니다. 실행 파일 옆에 [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)의 `pdfium.dll`을 두세요.

## 버전 기록

[CHANGELOG.md](CHANGELOG.md)

## 라이선스

[MIT + Commons Clause](LICENSE). 개인과 회사 모두 무료로 사용·수정·재배포할 수 있고, 돈을 받고 팔 수는 없습니다.
판매 제한이 있으므로 OSI 기준의 "오픈소스" 라이선스는 아닙니다. 외부 구성 요소는 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)를 보세요.
