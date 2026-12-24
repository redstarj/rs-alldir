# 수정한 사본

crates.io의 `gpui_platform_windows` 0.3.0(Apache-2.0, `LICENSE-APACHE`)을 가져온 사본입니다.

고친 곳: 윈도우 터치 입력을 GPUI 터치 이벤트로 넘깁니다(`src/touch.rs`, `src/events.rs`, `src/window.rs`,
`src/gpui_platform_windows.rs`). GPUI를 올릴 때는 새 원본을 덮어쓴 뒤 이 변경만 다시 적용합니다.

또 하나: 최소화 알림(`WM_SIZE`, `SIZE_MINIMIZED`)이 연달아 두 번 오면 그리기 함수를 잃어 화면이 멈추던
것을 고쳤습니다(`src/events.rs`의 `handle_size_msg`). 새 원본에도 같은 코드가 있으면 다시 적용합니다.
