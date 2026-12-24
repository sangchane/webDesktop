<!-- NEXT-ACTION -->
M · dev:build · SPEC 07 보관함 — 배포 끝, PC 정리 도구 합침(DL-27, 2026-12-24)
- 다음 할 일: 화질(DL-28) — 보이는 쪽 PC 에서 설치 파일을 다시 받아 실행한 뒤 사용자 의견 받기. 맥은 다시 빌드해야 하고, 맥 캡처가 점 크기라 레티나 글자가 거친 것은 남아 있다. ⓪ 매일 자동 정리 여부(사용자 답 대기) — 「받은 것 정리해」는 2026-12-24 실제 링크 하나로 처음부터 끝까지 됨. ① 사용자 iPhone 의견 받기(보관함·새 화면·패널). ② 맥 에이전트 새로 빌드 — 맥에서 `git pull` 뒤 `cargo build -p agent --release`, 다시 켠 뒤 화면 기록·손쉬운 사용 권한 확인(docs/specs/03-macos/START.md). 그 전까지 맥 패널은 「답이 없습니다」. ③ 패널에서 아직 안 눌러 본 것: 캡처·창 바꾸기·VS Code·브라우저·이전/다음 곡·재생·붙여넣기·복사(운영)·잠그기.
- 주의: 사용자가 쓰는 PC 의 단추·소리를 시험 삼아 누르지 않는다(AGENTS.md).
- 주의: 자료 폴더 `C:\ProgramData\WebDesktop` 는 SYSTEM·Administrators 만 — 로그는 관리자 PowerShell 로. 에이전트 실행 파일은 모르는 인자를 받아도 상주로 켜진다.
- 시험: `scripts/verify.ps1`, `node --test tools/hub.test.mjs`(30)·`tools/vault.test.mjs`(11)·`tools/agent.test.mjs`(7)·`tools/web.test.mjs`(15, 화면 검사는 `UI_CHECK=<dev 플러그인>/skills/ui/scripts/ui-check.mjs` 를 줘야 돈다) — 같은 포트라 차례로. `node tools/check-access.mjs`. `PATH` 에 `~/.cargo/bin`.
- 배포판: 허브 19e0d48c(직전 12d0cf1b) · 웹앱 10493002(직전 e2fddba7) · 설치 파일 R2 `webdesktop-releases/windows/webdesktop-agent.exe` sha256 66c82c74…(화질 DL-28, 직전 cb0ad59b…, 사본 `target/agent-prev/cb0ad59b.exe`) · 이 PC 서비스 `WebDesktopAgent` 는 아직 cb0ad59b.
- 남은 확인(옛): SPEC 05 리뷰에서 미룬 것(자식 토큰 특권 줄이기, Downloads 에서 관리자로 켤 때 DLL 끼워 넣기, 바탕 화면 핸들 1개 누수), Ctrl 눌림 재발 시 `input.stuck_mods`, T11 SC-006, FR-010, T12 uptime.
- 보관함: PC 도구는 `tools/research/`(`track`·`collect` 스킬), 자료는 저장소 밖(`~/.webdesktop-research-dir`). DL-27 전 허브(12d0cf1b)로는 되돌리지 않는다(목록이 500), 열쇠는 `~/.webdesktop-vault-key`(허브 비밀 VAULT_TOKEN 과 같은 값, 저장소·글에 적지 않는다).
- 맥: 덮개를 닫으면 캡처할 모니터가 없어 영상이 안 온다(덮개 열기·더미 플러그·가상 모니터). 화면 기록 권한이 없어도 빈 화면이고 이유가 안 뜬다.
<!-- /NEXT-ACTION -->
