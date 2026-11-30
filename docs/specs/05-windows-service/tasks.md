# SPEC 05 진행 장부 — 한 번에 한 줄

1. 실을 입력 바탕 화면으로 옮기기(desktop.rs) + helper 연결 — 검증: `cargo test -q -p agent` · 통과: 예(2026-11-30 시험 28개, desktop::same_desktop_is_not_switched)
2. 서비스 본체·자식 띄우기·감시(service.rs, --service·--session) — 검증: `cargo clippy -q -p agent --all-targets -- -D warnings` + 설치 뒤 `sc query WebDesktopAgent` RUNNING · 통과: 예(2026-11-30 sc query RUNNING, 자식 --session 세션 1)
3. --install·--uninstall + 등록 뒤 설치 권하기(UAC) — 검증: 관리자 `--install` 뒤 로그 `agent.connected`(자식), 사용자 에이전트 Replaced · 통과: 예(2026-11-30 관리자 --install, 사용자 에이전트 43384 끝남, 자료 폴더 SYSTEM·Administrators 만)
4. 자식 죽이기·서비스 재시작 뒤 다시 붙음 — 검증: `taskkill` 후 로그 `service.spawn` → `agent.connected` · 통과: 일부(설치 3번 동안 서비스 재시작마다 자식을 다시 띄움, 곧바로 끝날 때 늦춤 4→8→16→32초 로그 확인. 자식만 죽이는 시험은 안 함)
5. 잠금 화면 캡처·입력 — 검증: 잠근 뒤 tools 시험 뷰어로 프레임 디코딩 + `desktop.switch` Winlogon · 통과: 예(2026-11-30 08:27:37Z Winlogon → 08:28:03Z Default, 사용자 폰으로 확인)
6. 정답지 SC-004 — 사용자가 실제 폰으로 잠긴 PC 풀기·UAC 승인 · 통과: 잠금 풀기 예(1/1, 사용자 2026-11-30). UAC 는 이 PC 에서 해당 없음 — ConsentPromptBehaviorAdmin=0(관리자는 묻지 않고 승인)·PromptOnSecureDesktop=0 이라 확인 창이 아예 안 뜬다(사용자 「그런창 안떳는데」). 확인 창이 보안 바탕 화면에 뜨는 PC 에서는 잠금 화면과 같은 Winlogon 길
