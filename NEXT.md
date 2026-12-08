<!-- NEXT-ACTION -->
L 변경 · dev:build · SPEC 05 Windows 서비스(잠긴 PC 도 폰에서) — 배포·설치 끝, 정답지 절반 (커밋 e16611c·7c7e6b3, 2026-11-30)
- 다음 할 일: ① SPEC 05 끝(잠금 풀기 확인). UAC 폰 승인은 이 PC 설정(관리자 묻지 않음)으로 해당 없음 — tasks.md 6번. ② 키보드: 노치 여백(7c7e6b3)·맨 위 탭·숫자 줄·마지막 탭 기억(c85a85f, 웹앱 판 ce7bc2ea) — 사용자 실기기 의견 대기. ③ 리뷰에서 미룬 것: 자식 토큰 특권 줄이기(CreateRestrictedToken), Downloads 에서 관리자로 켤 때 DLL 끼워 넣기, 자식 바탕 화면 핸들 1개 누수, 판이 같아도 두 번 누르면 다시 설치.
- 주의: 자료 폴더 `C:\ProgramData\WebDesktop`(설정·키·로그)는 설치 뒤 SYSTEM·Administrators 만 — 로그는 관리자 PowerShell 로 읽는다. 끝난 이유는 `logs\fatal.log`.
- 주의: 에이전트 실행 파일은 모르는 인자를 받아도 상주로 켜진다. 서비스가 있으면 두 번 누르기 = UAC 로 새 판 설치.
- 시험: `scripts/verify.ps1`, `node --test tools/hub.test.mjs`(23), `node --test tools/agent.test.mjs`(6), `node --test tools/web.test.mjs`(13), `node tools/check-access.mjs`. 허브 배포는 `PATH` 에 `~/.cargo/bin`.
- 허브 https://webdesktop-hub.sangchane87.workers.dev(판 7e9851d8 = fd4a7b6, 허브 코드 그대로) · 웹앱 https://webdesktop-app.sangchane87.workers.dev(판 c6a9a82f = f4cd7ce 첫 화면 30초 시한, 직전 ce7bc2ea) · 설치 파일 R2 webdesktop-releases/windows/webdesktop-agent.exe(sha256 94d4926a… = e16611c, 직전 c762fc24…) · 이 PC: 서비스 `WebDesktopAgent`(LocalSystem 자동 시작, `C:\Program Files\WebDesktop\webdesktop-agent.exe --service`) + 자식 `--session`(콘솔 세션). HKCU Run 은 지움. 다운로드 폴더 옛 판 4개는 2026-11-30 지움(사용자 요청).
- 남은 확인(옛): Ctrl 눌림 재발 시 `input.stuck_mods`, iPhone·iPad 실기기, T11 SC-006, ICE 재시작(FR-010), T12 uptime, macOS 에이전트 최소판은 맥에서 동작(SPEC 03, 2026-12-01 — 진행·남은 일은 docs/specs/03-macos/START.md 「진행」).
- 맥(Sang’s Laptop) 2026-12-08: 연결(직접)은 되는데 영상이 한 장도 안 옴. 원인: 덮개를 닫고 Amphetamine 으로 깨워 둠(사용자 확인) — 내장 화면이 꺼져 캡처할 모니터가 없다. 해결 후보: 덮개 열기·HDMI 더미 플러그·가상 모니터(BetterDisplay 또는 에이전트가 CGVirtualDisplay 로 직접). 옛 추정: 에이전트가 캡처를 못 열거나 빈 화면만 받음(Windows 에서 본 것: 허브 신호 정상, 에이전트가 세션을 끝내지 않음). 맥 로그 `~/Library/Application Support/WebDesktop/logs` 의 `capture.open_failed` 부터 본다. 웹앱은 이제 30초 뒤 이유를 보이고 끝낸다(f4cd7ce). 에이전트도 첫 화면 시한으로 세션을 끝내게 할지는 맥에서 원인 본 뒤.
<!-- /NEXT-ACTION -->
