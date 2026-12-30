<!-- NEXT-ACTION -->
M · dev:build · SPEC 08 마우스·키보드 함께 쓰기(목표 7, FR-026, DL-30) — 구현·시험·리뷰 끝, 커밋·배포 전(2026-12-30)
- 먼저 할 일: ① 커밋·푸시 → 허브·웹앱 배포(허브 먼저) → `check-access`. ② 새 Windows 에이전트(`target/release/webdesktop-agent.exe` sha256 977cc907…, 직전 사본 `target/agent-prev/66c82c74.exe`)를 R2 에 올리고 이 PC 에 `--install`. ③ 맥에서 새로 빌드 — `docs/specs/03-macos/START.md` 맨 아래 「2026-12-30」. ④ 두 컴퓨터에서 SC-016 확인(비상 단축키부터).
- 다음 할 일: **맥(DL-29, 커밋 ad68a0e)**: 새 에이전트가 돌고 권한 둘 다 켜짐, 실제 원격 접속이 1920×1248 로 나가고 비트레이트가 16Mbps 까지 오름(2026-12-24) — 사용자 의견 받기. **고정 인증서 서명**: 적용함. 새로 빌드해 같은 인증서로 서명하니 화면 기록 권한이 남았다(2026-12-25). 다음 빌드도 서명까지(START.md 맨 아래). **바쁠 때 끊김 고침**(2026-12-25): 한 장 압축이 33ms 를 넘으면 에이전트가 받기를 건너뛰어 화면이 안 가고 끊겼다. 맥에는 넣음. **Windows 는 아직 옛 판** — 다음에 빌드·설치·R2. 남은 것: 압축이 느리면 입력이 약 1초 늦다(VideoToolbox, START.md 남은 일 ③). 웹앱 PC 폭 새 화면(ad68a0e) 배포함 — 사용자 의견 받기. Windows 화질(DL-28)은 설치함, 의견 받기. ⓪ 매일 자동 정리 여부(사용자 답 대기) — 「받은 것 정리해」는 2026-12-24 실제 링크 하나로 처음부터 끝까지 됨. ① 사용자 iPhone 의견 받기(보관함·새 화면·패널). ② 패널에서 아직 안 눌러 본 것: 캡처·창 바꾸기·VS Code·브라우저·이전/다음 곡·재생·붙여넣기·복사(운영)·잠그기.
- 주의: 사용자가 쓰는 PC 의 단추·소리를 시험 삼아 누르지 않는다(AGENTS.md).
- 주의: 자료 폴더 `C:\ProgramData\WebDesktop` 는 SYSTEM·Administrators 만 — 로그는 관리자 PowerShell 로. 에이전트 실행 파일은 모르는 인자를 받아도 상주로 켜진다.
- 시험: `scripts/verify.ps1`, `node --test tools/hub.test.mjs`(31)·`tools/vault.test.mjs`(11)·`tools/agent.test.mjs`(7, 맥은 `AGENT_PROFILE=release AGENT_TARGET_DIR=<임시 폴더>` — 안 주면 상주 에이전트 파일을 덮어쓴다)·`tools/web.test.mjs`(16, 화면 검사는 `UI_CHECK=<dev 플러그인>/skills/ui/scripts/ui-check.mjs` 를 줘야 돈다) — 같은 포트라 차례로. `node tools/check-access.mjs`. `PATH` 에 `~/.cargo/bin`.
- 배포판: 허브 19e0d48c(직전 12d0cf1b) · 웹앱 5c8f1ecf(직전 10493002) · 설치 파일 R2 `webdesktop-releases/windows/webdesktop-agent.exe` sha256 66c82c74…(화질 DL-28, 직전 cb0ad59b…, 사본 `target/agent-prev/cb0ad59b.exe`) · 이 PC 서비스 `WebDesktopAgent` 도 66c82c74(2026-12-24 설치).
- 남은 확인(옛): SPEC 05 리뷰에서 미룬 것(자식 토큰 특권 줄이기, Downloads 에서 관리자로 켤 때 DLL 끼워 넣기, 바탕 화면 핸들 1개 누수), Ctrl 눌림 재발 시 `input.stuck_mods`, T11 SC-006, FR-010, T12 uptime.
- 보관함: PC 도구는 `tools/research/`(`track`·`collect` 스킬), 자료는 저장소 밖(`~/.webdesktop-research-dir`). DL-27 전 허브(12d0cf1b)로는 되돌리지 않는다(목록이 500), 열쇠는 `~/.webdesktop-vault-key`(허브 비밀 VAULT_TOKEN 과 같은 값, 저장소·글에 적지 않는다).
- 맥: 덮개를 닫으면 캡처할 모니터가 없어 영상이 안 온다(덮개 열기·더미 플러그·가상 모니터). 화면 기록 권한이 없어도 빈 화면이고 이유가 안 뜬다.
<!-- /NEXT-ACTION -->
