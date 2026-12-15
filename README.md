# R.S AllDir 0.18.0 (GPUI) — 시험판

**한국어** | [English](README.en.md)

화면을 egui에서 GPUI로 바꾼 시험판입니다. 평소에 쓰는 정식판은 [0.17.1](https://github.com/redstarj/rs-alldir/releases/latest)입니다.
기능 설명은 [main 가지의 README](https://github.com/redstarj/rs-alldir/blob/main/README.md)를 보세요. 화면 배치는 0.17을 따랐습니다.

## 내려받기

[v0.18.0 사전 배포](https://github.com/redstarj/rs-alldir/releases/tag/v0.18.0)

| 파일 | 설정 저장 위치 |
|---|---|
| `rs-alldir-0.18.0-win-x64.zip` (일반판) | 사용자 폴더 |
| `rs-alldir-0.18.0-win-x64-portable.zip` (포터블판) | 실행 파일 옆 `data` 폴더 |

압축을 풀고 `rs-alldir` 폴더의 `rs-alldir.exe`를 실행합니다. `pdfium.dll`은 같은 폴더에 두어야 합니다.
일반판은 0.17.1과 같은 설정 폴더(`%LOCALAPPDATA%\rs-alldir`)를 씁니다. 처음에는 포터블판으로 써 보기를 권합니다.

## 0.17.1과 다른 점

- 색인이 쓰는 메모리가 줄었습니다. 한 PC에서 약 95만 항목을 쟀을 때 0.17.1은 127MB, 이 판은 약 60MB였습니다(NTFS 빠른 색인 끔).
- 처음 한 번만 전부 읽습니다. 다음 실행부터는 NTFS 변경 기록을 보고 바뀐 폴더만 읽습니다. 관리자 확인 창은 뜨지 않습니다.
- 다시 전부 읽는 경우: 색인 설정을 바꿨을 때, 변경 기록이 밀려났을 때, NTFS가 아닌 드라이브를 색인할 때, 0.17.1이 색인 파일을 다시 썼을 때.

## 없는 것

- 그래픽 방식 선택. Windows에서는 DirectX 11로만 그립니다.
- "내 PC" 화면, 테마의 "시스템 따라가기", 이름이 겹칠 때 고르는 목록.
- 실행 파일 아이콘.

## 아직 확인하지 못한 것

- 한글 입력기(IME) 조합 입력
- 터미널 열기
- GitHub에서 실제로 내려받는 업데이트
- Windows 시작 시 실행 설정 이어받기

## 알려진 한계

- 변경분을 읽을 때는 색인 최대 개수를 넘을 수 있습니다.
- 목록 읽기가 거부되는 폴더에서 지워진 것은, 전체를 다시 읽기 전까지 색인에 남을 수 있습니다.

## 빌드

```
cargo +nightly build --release
```

Rust nightly로 빌드했습니다. 실행 파일 옆에 [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)의 `pdfium.dll`을 두세요.

## 라이선스

MIT + Commons Clause (개인·회사 무료 사용, 판매 금지). [LICENSE](LICENSE), [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)
