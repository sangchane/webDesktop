<!-- NEXT-ACTION -->
M · dev:build · SPEC 09 끊지 않고 에이전트 바꾸기(FR-027, DL-32) — 맥 설치 끝, Windows 설치 남음(2026-12-31)
- **Windows 원격 화면이 안 오던 것(DL-33, 2027-01-01)**: 모니터가 꺼져 있으면 캡처가 빈손이었다 — 깨우게 고침. 모니터를 끈 채 `agent.test` 「실제 화면」 통과. 맥도 안 붙는다는 신고는 원인 미확인 — 맥의 `~/Library/Application Support/WebDesktop/logs/` 를 맥에서 읽는다(덮개 닫힘·권한·새 판). `agent.test` 「패널 복사」 는 이 PC 에서 실패(고치기 전 판도 같음).
- **끊지 않고 바꾸기(DL-32, 2026-12-31)**: 이 맥은 새 판이 돈다(launchd 이름 `com.webdesktop.agent.<숫자>`, 다시 로그인하면 원래 이름). 맥은 앞으로 `scripts/update-mac.sh`. **Windows 남은 일**: 거기서 빌드해 R2 에 올리고 `--install`. 이 첫 한 번은 열린 화면이 끊긴다. 그다음 폰으로 화면을 연 채 한 번 더 바꿔 SC-017 을 확인한다 — Windows 코드는 맥에서 형 검사만 했다.
- **눕힌 폰 자판 다시 배치(DL-31, 2026-12-31)**: 배포함(웹앱 658611de). 사용자 iPhone 의견 받기 — 볼 것: 키 크기, 자판을 열었을 때 입력 줄이 보이는지. 안 보이는 일이 잦으면 에이전트가 글자 커서 자리를 알려 주는 것이 다음 후보.
- 마우스·키보드 함께 쓰기(SPEC 08, DL-30): 맥에도 들어갔다(2026-12-31 판에 포함). 먼저 할 일: 웹앱에서 놓인 쪽을 고르고 두 컴퓨터에서 SC-016 확인(비상 단축키부터). 배포 전에는 `git fetch` 로 맥에서 올린 것이 있는지 먼저 본다 — 2026-12-30 푸시가 거절됐는데 배포해 웹앱을 한 번 되돌렸다.
- 다음 할 일: **맥(DL-29, 커밋 ad68a0e)**: 새 에이전트가 돌고 권한 둘 다 켜짐, 실제 원격 접속이 1920×1248 로 나가고 비트레이트가 16Mbps 까지 오름(2026-12-24) — 사용자 의견 받기. **고정 인증서 서명**: 적용함. 새로 빌드해 같은 인증서로 서명하니 화면 기록 권한이 남았다(2026-12-25). 다음 빌드도 서명까지(START.md 맨 아래). **바쁠 때 끊김 고침**(2026-12-25): 한 장 압축이 33ms 를 넘으면 에이전트가 받기를 건너뛰어 화면이 안 가고 끊겼다. 맥에는 넣음. Windows 에도 넣음(2026-12-30). 남은 것: 압축이 느리면 입력이 약 1초 늦다(VideoToolbox, START.md 남은 일 ③). 웹앱 PC 폭 새 화면(ad68a0e) 배포함 — 사용자 의견 받기. Windows 화질(DL-28)은 설치함, 의견 받기. ⓪ 매일 자동 정리 여부(사용자 답 대기) — 「받은 것 정리해」는 2026-12-24 실제 링크 하나로 처음부터 끝까지 됨. ① 사용자 iPhone 의견 받기(보관함·새 화면·패널). ② 패널에서 아직 안 눌러 본 것: 캡처·창 바꾸기·VS Code·브라우저·이전/다음 곡·재생·붙여넣기·복사(운영)·잠그기.
- 주의: 사용자가 쓰는 PC 의 단추·소리를 시험 삼아 누르지 않는다(AGENTS.md).
- 주의: 자료 폴더 `C:\ProgramData\WebDesktop` 는 SYSTEM·Administrators 만 — 로그는 관리자 PowerShell 로. 에이전트 실행 파일은 모르는 인자를 받아도 상주로 켜진다.
- 시험: `scripts/verify.ps1`, `node --test tools/hub.test.mjs`(31)·`tools/vault.test.mjs`(11)·`tools/agent.test.mjs`(9, 맥은 `AGENT_PROFILE=release AGENT_TARGET_DIR=<임시 폴더>` — 안 주면 상주 에이전트 파일을 덮어쓴다)·`tools/web.test.mjs`(17, 화면 검사는 `UI_CHECK=<dev 플러그인>/skills/ui/scripts/ui-check.mjs` 를 줘야 돈다) — 같은 포트라 차례로. `node tools/check-access.mjs`. `PATH` 에 `~/.cargo/bin`.
- 배포판: 허브 afe48d2a(직전 19e0d48c) · 웹앱 658611de(직전 ecc87f2d) · 설치 파일 R2 `webdesktop-releases/windows/webdesktop-agent.exe` sha256 c356c18d…(모니터 깨우기 DL-33, 직전 68e9c822…, 사본 `target/agent-prev/68e9c822.exe`) · 이 PC 서비스 `WebDesktopAgent` 도 c356c18d(2027-01-01 설치, DL-32 포함).
- 남은 확인(옛): SPEC 05 리뷰에서 미룬 것(자식 토큰 특권 줄이기, Downloads 에서 관리자로 켤 때 DLL 끼워 넣기, 바탕 화면 핸들 1개 누수), Ctrl 눌림 재발 시 `input.stuck_mods`, T11 SC-006, FR-010, T12 uptime.
- 보관함: PC 도구는 `tools/research/`(`track`·`collect` 스킬), 자료는 저장소 밖(`~/.webdesktop-research-dir`). DL-27 전 허브(12d0cf1b)로는 되돌리지 않는다(목록이 500), 열쇠는 `~/.webdesktop-vault-key`(허브 비밀 VAULT_TOKEN 과 같은 값, 저장소·글에 적지 않는다).
- 맥: 덮개를 닫으면 캡처할 모니터가 없어 영상이 안 온다(덮개 열기·더미 플러그·가상 모니터). 화면 기록 권한이 없어도 빈 화면이고 이유가 안 뜬다.
- **맥 로그인 항목 이름(사용자 요청 2026-12-29, 와우 애드온 세션에서 전달, 아직 안 함)**: 시스템 설정의 로그인 항목에 webDesktop 이 아니라 서명한 개발자 이름으로 나와 사용자가 못 알아본다. 「webDesktop」으로 보이게 한다. 판을 올려도 되풀이되지 않게 코드에서 고친다.
  - 까닭: 맥은 서명된 실행 파일을 개발자 이름으로 묶는다. 등록 파일(plist)만 고치면 안 된다. 켜질 때마다 `main.rs:196` 이 `set_autostart()`(`crates/agent/src/platform/macos/mod.rs:127`)를 불러 되돌린다.
  - 고칠 방법 후보: `set_autostart()` 가 `webDesktop` 이라는 실행 스크립트(`#!/bin/bash`, `exec <지금 실행 파일> --autostart`)를 만들고 plist 의 `ProgramArguments` 를 그것으로 적는다. 이 맥의 다른 자동 실행은 `~/.local/launch/` 에서 이렇게 해 이름이 바뀐 것을 `sfltool dumpbtm` 으로 확인했다. webDesktop 으로는 안 해 봤다.
  - 볼 것: 스크립트를 거쳐 켜도 화면 기록·손쉬운 사용 권한이 남는지. 바꾸기는 `scripts/update-mac.sh` 로 한다(끊기지 않음).
<!-- /NEXT-ACTION -->
