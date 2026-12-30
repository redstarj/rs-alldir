# R.S AllDir

[English](README.md) | **한국어** | [日本語](README.ja.md) | [中文](README.zh.md)

Rust와 [GPUI](https://www.gpui.rs/)로 만든 빠른 Windows 파일 탐색기입니다.
탐색기, 이미지 뷰어, 검색 프로그램, PDF 뷰어. 이제 따로 쓰지 마세요. R.S AllDir 하나로 끝.

> ⭐ 써 보고 괜찮으면 [이 저장소에 스타](https://github.com/redstarj/rs-alldir)를 눌러 주세요. 다른 사람이 찾는 데 도움이 됩니다.

📱 **안드로이드판도 있습니다:** [안드로이드판 내려받기](https://github.com/redstarj/rs-alldir-android-releases/releases/latest).

![R.S AllDir 동작 화면](docs/demo-ko.gif)

![R.S AllDir 화면](docs/screenshot-ko.png)

## 기능

- **패널 1~4개**와 탭(닫은 탭 다시 열기), 주소줄(하위 폴더 자동 완성), 즐겨찾기, 최근 폴더
- **파일 목록**: 이름·날짜·유형·크기 열, 정렬, 목록 필터·패턴 선택, 목록/격자(섬네일) 보기,
  확장자 색상, 폴더 크기 열(선택)
- **미리보기**: 그림, 글, PDF(Windows 내장 Windows.Data.Pdf, 별도 DLL 없음),
  워드·엑셀·파워포인트·한글(hwp, hwpx) 문서의 표·제목 구조, 두 파일 비교
- **즉시 검색**: 드라이브 전체 파일 이름 색인(NTFS 변경 기록으로 최신 유지,
  선택 시 NTFS 파일 목록을 직접 읽는 빠른 색인).
  문법: `a | b`(또는), `!낱말`(제외), `(a|b) c`(그룹), `ext:jpg;png`,
  `size:>10mb`, `date:today`, 와일드카드 `*`와 `?`
- **문서 내용 검색**(선택): 문서·글 파일 속까지 검색하고 맞는 대목을 보여 줍니다.
  기본 꺼짐이라 평소 검색은 느려지지 않습니다
- **압축 파일**(zip·cbz·7z·cb7): 폴더처럼 열고 풀기(암호 지원),
  zip/cbz 안쪽 편집(넣기·삭제·이름 변경·새 폴더)
- **파일 작업**: Windows 진행창으로 복사·이동·삭제, 휴지통 삭제(Shift+Delete는 영구 삭제),
  되돌리기, 일괄 이름 변경, 끌어 놓기, 중복 파일 찾기(SHA-256), 두 폴더 비교
- **네트워크(UNC)**: 주소줄에 `\\서버\공유` 입력, `\\서버`로 공유 목록, 네트워크 드라이브 연결
- **작업공간**: 패널·탭 배치를 저장하고 복원, 패널 동기 탐색
- **내장 글 편집기**(F4): Python·Rust·Markdown 색 구분,
  UTF-8·UTF-16 LE·CP949 인코딩과 줄바꿈 그대로 저장
- **우클릭 메뉴**: 자체 기능을 위에, Windows 메뉴를 아래에. 항목 숨기기·순서 변경 가능
- **트레이 상주**와 검색 전역 단축키(기본 Ctrl+Alt+Space), Windows 시작 시 실행
- **화면 언어**: English, 한국어, 日本語, 简体中文. 어둡게/밝게 테마
- **자동 업데이트**: GitHub Releases에서 새 버전을 확인해 설치

## 내려받기

[Releases](https://github.com/redstarj/rs-alldir/releases/latest)에서 받아 압축을 풀고
`rs-alldir` 폴더의 `rs-alldir.exe`를 실행합니다 (Windows 64비트).

| 파일 | 설정 저장 위치 |
|---|---|
| `rs-alldir-<버전>-win-x64.zip` (일반판) | `%LOCALAPPDATA%\rs-alldir` |
| `rs-alldir-<버전>-win-x64-portable.zip` (포터블판) | 실행 파일 옆 `data` 폴더 |

코드 서명이 없어 Windows가 "알 수 없는 게시자" 경고를 띄울 수 있습니다.
이 판은 DirectX 11로만 그립니다. OpenGL이 필요한 구형 PC는
[0.17.1](https://github.com/redstarj/rs-alldir/releases/tag/v0.17.1)을 쓰세요.

### 안드로이드판

폰에서 쓰는 별도의 앱입니다(안드로이드 8.0 이상). [안드로이드판 받는 곳](https://github.com/redstarj/rs-alldir-android-releases)에서 APK를 받으세요. 안드로이드판 소스 코드는 공개하지 않습니다.

## 단축키 요약

| 키 | 동작 |
|---|---|
| Enter / Backspace | 열기 / 상위 폴더 |
| Tab | 패널 전환 |
| Ctrl+T / Ctrl+W / Ctrl+Tab | 새 탭 / 탭 닫기 / 탭 전환 |
| Ctrl+Shift+T / Ctrl+Shift+Tab | 닫은 탭 다시 열기 / 이전 탭 |
| Ctrl+C / X / V / A | 복사 / 잘라내기 / 붙여넣기 / 모두 선택 |
| Ctrl+E / Ctrl+M / Ctrl+I | 목록 필터 / 패턴으로 고르기 / 선택 반전 |
| F2 / Ctrl+F2 | 이름 변경 / 일괄 이름 변경 |
| F4 | 편집 |
| F5 | 새로 고침 (Ctrl+R도 됨) |
| Ctrl+F5 / Ctrl+F6 | 반대 패널로 복사 / 이동 |
| Delete / Shift+Delete | 삭제(휴지통) / 영구 삭제 |
| Ctrl+Z | 되돌리기 |
| Ctrl+Shift+N (Ctrl+N) | 새 폴더 |
| Alt+← / Alt+→ / Alt+↑ | 뒤로 / 앞으로 / 위로 |
| Ctrl+L / Ctrl+F / Ctrl+Shift+F | 경로 입력 / 검색 / 검색 창 |
| Ctrl+, | 설정 |

단축키는 설정에서 바꿀 수 있습니다.

## 빌드

```powershell
cargo +nightly build --release
```

Rust nightly와 Visual Studio C++ 빌드 도구가 필요합니다(GPUI가 nightly를 요구합니다).

- **릴리스 파일**은 직접 만들 필요가 없습니다. `v0.21.35` 같은 태그를 올리면 GitHub Actions의
  Windows 러너가 nightly로 빌드해 일반판·포터블판 zip과 SHA-256 값을 릴리스에 올립니다
  ([`.github/workflows/release.yml`](.github/workflows/release.yml)). 태그 없이 수동 실행하면 zip을 아티팩트로만 남깁니다.
- **Visual Studio 없이 확인만** 하려면 GNU 툴체인으로 Windows 대상 검사를 돌릴 수 있습니다.
  리눅스·WSL에서는 MinGW(`gcc-mingw-w64-x86-64`, `binutils-mingw-w64-x86-64`)를 설치한 뒤:

  ```sh
  rustup +nightly target add x86_64-pc-windows-gnu
  cargo +nightly clippy --target x86_64-pc-windows-gnu --locked
  cargo +nightly test --locked   # 윈도우 경로·API를 쓰는 테스트는 윈도우에서만 돕니다
  ```

  이렇게 만든 실행 파일은 배포용이 아닙니다. 배포판은 위 Actions가 만든 MSVC 빌드입니다.

## 버전 기록

[CHANGELOG.md](CHANGELOG.md)

## 라이선스

[MIT + Commons Clause](LICENSE). 개인과 회사 모두 무료로 사용·수정·재배포할 수 있고,
돈을 받고 팔 수는 없습니다. 판매 제한이 있으므로 OSI 기준의 "오픈소스" 라이선스는 아닙니다.
외부 구성 요소는 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)를 보세요.
