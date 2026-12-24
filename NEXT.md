<!-- NEXT-ACTION -->
M · dev:build · SPEC 07 보관함 — 배포 끝, PC 정리 도구 합침(DL-27, 2026-12-24)
- 다음 할 일: **맥(DL-29, 커밋 ad68a0e)**: 새 에이전트를 빌드만 해 둠, 도는 것은 옛 판. 사용자가 시스템 설정에서 `webdesktop-agent` 의 화면 기록·손쉬운 사용을 다시 켠 뒤 `launchctl kickstart -k gui/$(id -u)/com.webdesktop.agent` → `AGENT_PROFILE=release node --test tools/agent.test.mjs`(START.md 맨 아래). 켜기 전에 재부팅하면 맥 화면이 안 온다. **웹앱 PC 폭 새 화면(ad68a0e) 배포 전** — `crates/web` 에서 `trunk build --release`, `crates/app` 에서 `npx wrangler deploy`, `node tools/check-access.mjs`, 새 판 ID 를 아래에. Windows 화질(DL-28)은 설치함, 의견 받기. `vault.test` 「두 곳에서 고침」이 맥에서 늘 실패(DL-29 전 코드도 같음) — 원인 볼 것. ⓪ 매일 자동 정리 여부(사용자 답 대기) — 「받은 것 정리해」는 2026-12-24 실제 링크 하나로 처음부터 끝까지 됨. ① 사용자 iPhone 의견 받기(보관함·새 화면·패널). ② 맥 에이전트를 새로 빌드하기 전까지 맥 패널은 「답이 없습니다」(위 맥 절차 2번). ③ 패널에서 아직 안 눌러 본 것: 캡처·창 바꾸기·VS Code·브라우저·이전/다음 곡·재생·붙여넣기·복사(운영)·잠그기.
- 주의: 사용자가 쓰는 PC 의 단추·소리를 시험 삼아 누르지 않는다(AGENTS.md).
- 주의: 자료 폴더 `C:\ProgramData\WebDesktop` 는 SYSTEM·Administrators 만 — 로그는 관리자 PowerShell 로. 에이전트 실행 파일은 모르는 인자를 받아도 상주로 켜진다.
- 시험: `scripts/verify.ps1`, `node --test tools/hub.test.mjs`(30)·`tools/vault.test.mjs`(11)·`tools/agent.test.mjs`(7)·`tools/web.test.mjs`(15, 화면 검사는 `UI_CHECK=<dev 플러그인>/skills/ui/scripts/ui-check.mjs` 를 줘야 돈다) — 같은 포트라 차례로. `node tools/check-access.mjs`. `PATH` 에 `~/.cargo/bin`.
- 배포판: 허브 19e0d48c(직전 12d0cf1b) · 웹앱 10493002(직전 e2fddba7) · 설치 파일 R2 `webdesktop-releases/windows/webdesktop-agent.exe` sha256 66c82c74…(화질 DL-28, 직전 cb0ad59b…, 사본 `target/agent-prev/cb0ad59b.exe`) · 이 PC 서비스 `WebDesktopAgent` 도 66c82c74(2026-12-24 설치).
- 남은 확인(옛): SPEC 05 리뷰에서 미룬 것(자식 토큰 특권 줄이기, Downloads 에서 관리자로 켤 때 DLL 끼워 넣기, 바탕 화면 핸들 1개 누수), Ctrl 눌림 재발 시 `input.stuck_mods`, T11 SC-006, FR-010, T12 uptime.
- 보관함: PC 도구는 `tools/research/`(`track`·`collect` 스킬), 자료는 저장소 밖(`~/.webdesktop-research-dir`). DL-27 전 허브(12d0cf1b)로는 되돌리지 않는다(목록이 500), 열쇠는 `~/.webdesktop-vault-key`(허브 비밀 VAULT_TOKEN 과 같은 값, 저장소·글에 적지 않는다).
- 맥: 덮개를 닫으면 캡처할 모니터가 없어 영상이 안 온다(덮개 열기·더미 플러그·가상 모니터). 화면 기록 권한이 없어도 빈 화면이고 이유가 안 뜬다.
<!-- /NEXT-ACTION -->
