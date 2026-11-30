# SPEC 05 — 잠긴 PC 도 폰에서 열기: Windows 서비스 (L 변경)

목표: goals.md 목표 2 「잠긴 Windows 까지」 · SC-004 · FR-008 · 04 「Windows 캡처(잠금·UAC 포함)」 줄 · 사용자 2026-11-30 「잠긴 PC 도 열 수 있게 서비스 작업 진행해」

## FRAME
- 사용자: 밖에서 폰으로 집 PC 를 여는 본인. PC 는 잠겨 있거나, 재부팅 뒤 아직 로그인 전이다.
- 문제: 지금 에이전트는 사용자가 로그인해야 켜지고(HKCU Run), 사용자 권한이라 잠금 화면·UAC 창(보안 바탕 화면)을 찍지도 누르지도 못한다.
- 안 할 것: Ctrl+Alt+Del 보내기(이 PC 는 DisableCAD 정책 없음 = Win11 기본으로 필요 없음, 위험 W1 SendSAS 는 뒤로), 설치 마법사·자동 업데이트·서명, 여러 사용자 동시 세션(원격 데스크톱 세션), macOS.

## 흐름
1. 사용자가 받은 `webdesktop-agent.exe` 를 두 번 누른다. 설정이 없으면 지금처럼 콘솔에서 등록 코드를 받는다(목표 1 3단계 그대로).
2. 등록이 끝나거나 이미 등록돼 있고 서비스가 없으면, 에이전트가 자기 자신을 `--install` 로 관리자 권한 요청(UAC 1회 — WIN_OS_PROMPTS 의 「서비스 설치 UAC 1」)해 띄우고 끝난다. 사용자가 UAC 를 거절하면 지금처럼 사용자 권한 상주 + HKCU Run 으로 계속 돈다.
3. `--install`(관리자): 실행 파일을 `%ProgramFiles%\WebDesktop\webdesktop-agent.exe` 로 복사 → 서비스 `WebDesktopAgent`(LocalSystem, 자동 시작, 실패하면 다시 시작) 만들기 → 시작 → HKCU Run `WebDesktop` 값 지우기. 이미 있으면 멈추고 파일을 바꾼 뒤 다시 시작(새 판 설치). `--uninstall` 은 멈추고 지운다.
4. 서비스(`--service`, 세션 0): SERVICE_WATCH_SEC 마다 활성 콘솔 세션 번호를 본다. 그 세션에 도는 자식이 없거나 세션이 바뀌었거나 자식이 죽었으면 자식을 끝내고 새로 띄운다. 자식 = 같은 실행 파일 `--session`, 서비스의 SYSTEM 토큰을 복제해 세션 번호만 바꾼 토큰으로 `winsta0\default` 에 띄운다. 서비스가 멈추면 자식을 끝낸다.
5. 자식(`--session`, SYSTEM, 콘솔 세션): 지금의 상주 에이전트 그대로(허브 연결·세션·권한 요청 입구). 다른 점 — 설정이 없으면 등록을 묻지 않고 끝남, HKCU Run 을 쓰지 않음.
6. 세션 실(helper): 시작할 때와 캡처가 바탕 화면을 잃었을 때(DXGI_ERROR_ACCESS_LOST·입력 막힘) 그 실을 지금 입력 바탕 화면(Default ↔ Winlogon)으로 옮긴다(`OpenInputDesktop` + `SetThreadDesktop`) 뒤 복제를 다시 만든다. 그래서 잠금 화면·로그인 화면·UAC 창이 찍히고 SendInput 이 들어간다.
7. 같은 기기 키를 쓰는 사용자 권한 에이전트가 돌고 있으면 자식이 붙을 때 허브가 앞 것을 「Replaced」로 끝낸다(지금 동작).

## 코드 위치 (04 「코드 구조」)
- `crates/agent/src/main.rs` — 인자 분기(`--install`·`--uninstall`·`--service`·`--session`), 등록 뒤 설치 권하기.
- `crates/agent/src/platform/service.rs`(새, Windows) — SCM 등록·제거·서비스 본체·자식 띄우기·감시. `windows-service` 크레이트(MIT·Apache-2.0)로 SCM 배관, 토큰·CreateProcessAsUser 는 windows-sys.
- `crates/agent/src/platform/desktop.rs`(새, Windows) — 실을 입력 바탕 화면으로 옮기기.
- `crates/agent/src/helper/mod.rs` — 세션 시작·캡처 잃음 때 desktop 부르기.
- 03 상수 표에 SERVICE_WATCH_SEC.

## 참고 구현 (구조만 — 코드 복사 없음)
Chromium Remote Desktop(BSD, `remoting/host/win` — 서비스가 콘솔 세션에 호스트를 띄우고 바탕 화면을 따라감), RustDesk·Sunshine·UltraVNC(AGPL·GPL — 같은 꼴: SYSTEM 서비스 → 활성 콘솔 세션에 SYSTEM 토큰 자식 → `OpenInputDesktop`/`SetThreadDesktop`). 고른 방식: 자식이 상주 전체를 맡는 「감시자 서비스」 — 서비스·자식 사이 통신이 없어 코드가 가장 적다.

## 바닥선
- 권한: 서비스·자식은 SYSTEM. 새 입력 경로 없음(허브 서명 연결·DTLS 채널 그대로). 설치 폴더는 Program Files(관리자만 쓰기) — 사용자가 바꿀 수 있는 Downloads 의 exe 를 SYSTEM 으로 돌리지 않는다.
- 로그: `service.start`·`service.spawn{session}`·`service.child_exit{code}`·`desktop.switch{name}`·`install.*`. 실패는 이유와 함께.
- 오류: 자식 띄우기 실패는 SERVICE_WATCH_SEC 뒤 다시. 설치 실패는 콘솔에 이유 + 종료 코드 1.

## 완료 기준
1. `--install` 뒤 서비스가 자동 시작으로 있고 자식이 허브에 붙어 웹앱 목록 「켜짐」. 사용자 권한 에이전트는 Replaced 로 끝남.
2. 서비스를 다시 시작하거나 자식을 죽이면 SERVICE_WATCH_SEC 안팎에 다시 붙음.
3. 잠금 화면(`LockWorkStation`)에서 폰으로 연 화면에 잠금 화면이 보이고, 입력이 들어간다(로그 `desktop.switch` Winlogon, `input.blocked` 없음). 정답지: SC-004 — 사용자가 실제 폰으로 잠긴 PC 를 풀고 UAC 를 승인(수동 1회).
4. `--uninstall` 뒤 서비스·자식이 없다.
