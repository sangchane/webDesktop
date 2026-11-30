# SPEC 03 — macOS 에이전트(호스트) 최소판

등급 M · 목표 2(호스트 Windows·Mac) · 목표 1(OS 확인 창 Mac 5개 이하) · 시작점 `START.md`

## FRAME
- 사용자: 맥북을 밖에서 폰·다른 PC 브라우저로 열고 싶은 본인.
- 성공: 맥에서 `cargo build -p agent` 가 되고, 등록한 맥이 웹앱 목록에 「macOS」로 떠서 화면을 보고 마우스·키보드·글자를 보낼 수 있다.
- 안 할 것(이번): 로그인 창·잠긴 맥(LaunchDaemon, FR-014), VideoToolbox 하드웨어 인코딩, 키체인, 서명·공증된 설치 파일, 여러 모니터.

## 완료 기준
1. `cargo build -p agent`·`cargo clippy -p agent --all-targets -D warnings`·`cargo test -p agent` 가 맥에서 통과한다. Windows 코드는 cfg 로 그대로 둔다.
2. 캡처: ScreenCaptureKit(기본 모니터, 커서 없음, 30fps 상한). 바뀐 장만 `Some` — Windows `Capturer::next` 와 같은 뜻.
3. 입력: CGEvent. HID 키 → 맥 키 코드 표, 수정키 플래그를 이벤트마다 붙인다, 끌기(drag)·두 번 누르기(click state), 글자는 유니코드 문자열. `apply`·`release_all`·`Drop`·`release_stuck_mods` 이름과 뜻은 Windows 와 같다.
4. 자료 폴더 `~/Library/Application Support/WebDesktop`(0700), 키 파일 0600. 기기 이름은 맥 컴퓨터 이름, `os = macos`.
5. 로그인 때 자동 시작: `~/Library/LaunchAgents/com.webdesktop.agent.plist`(`--autostart`).
6. 처음 켤 때 화면 기록·손쉬운 사용 권한 창을 OS 가 띄우게 요청한다.
7. `tools/agent.test.mjs` 를 맥에서 돌려 실제 화면 한 장이 뷰어에 온다(정답지: 실제 맥 화면).

## 코드 위치
- `crates/agent/src/platform/macos/` — `capture.rs`·`inject.rs`·`mod.rs`(키 보호·파일·자동 시작·권한·서비스 없음).
- `platform/mod.rs` 는 OS 별로 같은 이름을 내보낸다. `helper/mod.rs` 는 GPU 길 줄만 `#[cfg(windows)]`.
- 바닥선: 바깥 값(캡처 실패·권한 없음)으로 죽지 않음 — 1초 뒤 다시, 로그 한 번(기존 helper 규칙). 새 의존은 MIT/Apache(objc2 계열) — `cargo deny`.

## 참고 구현
- screencapturekit-rs(MIT/Apache) — Swift 다리 빌드가 명령줄 도구(SDK 14.4)에서 실패해 버림. objc2-screen-capture-kit(MIT, 순수 Rust)을 쓴다.
