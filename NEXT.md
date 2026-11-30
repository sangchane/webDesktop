<!-- NEXT-ACTION -->
M · dev:build · Ctrl 눌림 대비·자동 시작·AI 단축키 층(그림·탭 이동)·Codex 리뷰 반영 배포 끝(커밋 046a81f, 2026-11-30)
- 다음 할 일: ① 사용자 폰 접속 뒤 Ctrl 이 또 눌린 듯하면 에이전트 로그 `input.stuck_mods` 확인(원인 미재현. Codex 리뷰가 찾은 유력 후보 — 폰에서 Ctrl 을 잡은 채 다른 앱으로 감 — 은 67da3ea 로 고침. 에이전트는 세션 시작에 Windows 상태로 수정키를 놓음). ② 잠긴 PC 도 폰에서 열기(첫 작업 2 — Windows 서비스, SC-004. 사용자에게는 번호 말고 이렇게 말한다). 들어오면 HKCU Run `WebDesktop` 값을 지운다. ③ 사용자 순서(2026-11-25): 웹 푸시, 클립보드(FR-011). 폰 마이크는 맨 마지막.
- Codex 리뷰(2026-11-30) 남은 것: 웹앱 `session.rs` send 가 전송 실패를 무시 — 에이전트가 채널 닫힘·끊김에 모두 놓으므로 미룸.
- 주의: 에이전트 실행 파일은 모르는 인자(`--help` 도)를 받아도 상주 에이전트로 켜진다 — 같은 PC 에서 켜면 돌던 에이전트가 「Replaced」로 끝난다.
- 시험: `scripts/verify.ps1`, `node --test tools/hub.test.mjs`(23), `node --test tools/agent.test.mjs`(6), `node --test tools/web.test.mjs`(13), `node tools/check-access.mjs`. 허브 배포는 `PATH` 에 `~/.cargo/bin` 이 있어야 함.
- 허브 https://webdesktop-hub.sangchane87.workers.dev(판 7e9851d8 = 커밋 fd4a7b6 — 이번엔 허브 코드 안 바뀜) · 웹앱 https://webdesktop-app.sangchane87.workers.dev(판 6702d5d8 = 커밋 046a81f, 직전 29295385) · 설치 파일 R2 webdesktop-releases/windows/webdesktop-agent.exe(sha256 c762fc24… = 커밋 046a81f, 직전 0db821b2…) · 에이전트 이 PC 에서 실행 중(`C:\Users\dev\Downloads\webdesktop-agent.exe` 046a81f 판, 창 없이 PID 43384 — 사용자 것, 끄지 않음. 로그인 때 HKCU Run `WebDesktop` 으로 저절로 켜짐. 직전 판 같은 폴더 `webdesktop-agent.3bfca11.exe`·`webdesktop-agent.fd4a7b6.exe`, 11-24 판 `webdesktop-agent.old.exe`)
- 아이폰 `?bench=10` 주소는 측정 모드 — 평소 주소는 `/`.
- 남은 확인(옛): C6 손맛, iPhone·iPad 실기기, T11 SC-006, ICE 재시작(FR-010), T12 `node tools/report.mjs --uptime DEV`, macOS(첫 작업 3 — docs/specs/03-macos/START.md).
<!-- /NEXT-ACTION -->
