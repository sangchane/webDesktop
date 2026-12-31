# 첫 작업 3 — macOS 에이전트 시작점 (2026-11-24, Windows 세션이 남김)

사용자 2026-11-24 「git hub 링크 통해서 소스 받아서 맥에서 작업할게」. 맥에서 이 저장소를 받아 macOS 호스트(에이전트)를 만든다.
목표·범위: `autopilot/webdesktop/08-readiness-report.md` 첫 작업 3(macOS 최소 화면 + 권한 유지 + 로그인 창, 가정 B12·M1, MAC_OS_PROMPTS 실측), 설계 `04-architecture.md` 「macOS 캡처」「인코딩」「입력 전달」 줄.

## 같이 쓰는 것 (고치지 않음)
허브(`crates/hub`)·웹앱(`crates/web`, `crates/app`)·계약(`crates/proto`)·에이전트 상주(`resident.rs` 등록·재접속)·세션 고리(`helper/mod.rs` str0m·STUN·D-08). 웹앱 목록에 Windows PC 와 맥이 같이 뜬다.

## 맥에서 지금 막히는 곳 (Windows 에서 확인한 것 — 맥에서 빌드해 본 것은 아님)
1. `crates/agent/Cargo.toml` 의 str0m 이 `features = ["wincrypto"]`(Windows 전용). 맥은 `apple-crypto` 기능이 있다(str0m 0.26) → 대상별 의존으로 나눈다.
2. `crates/agent/src/platform/mod.rs` 가 `#[cfg(windows)]` 만 있다. 맥 구현이 채울 것(같은 이름):
   - `capture::Capturer::{new, next}` → ScreenCaptureKit (BGRA 한 장, 바뀐 장만 Some)
   - `inject::Injector` → CGEvent (HID 사용 코드 → 맥 키 코드 표, 글자는 `CGEventKeyboardSetUnicodeString`, Drop 때 눌린 키 놓기)
   - `protect`/`unprotect`/`write_private`/`create_private_dir` → 키체인(root) 또는 0600 파일 (04 B2-S·B4)
3. 인코딩은 VideoToolbox(하드웨어)가 설계 기본, 실패 시 openh264(`helper/video.rs`). Windows 는 아직 openh264 뿐이고 지연 대부분이 인코딩(DL-23).
4. `scripts/verify.ps1` 은 PowerShell — 맥은 `brew install powershell` 후 `pwsh scripts/verify.ps1`, 또는 안의 cargo 명령을 그대로.
5. 시험 `tools/agent.test.mjs` 는 실제 에이전트를 띄워 실제 화면을 받는다 — 맥에서는 화면 기록 권한을 먼저 준다.

## 11-24 뒤 Windows 에이전트에 더해진 것 (2026-11-30, 커밋 fd4a7b6 기준 — 맥도 같은 이름으로 맞춘다)
6. **하드웨어 인코딩**(374687c·2fc6937, DL-23): `platform/encode.rs` `HwH264::{new, is_gpu, encode(nv12), encode_texture}` = Media Foundation, `i420_to_nv12`. GPU 길은 캡처 텍스처(`Capturer::device()`·`Capturer::read`)를 그래픽카드 안에서 바로 넘긴다. `helper/video.rs` 의 `hw`·`device`·`tex` 필드와 그 줄들이 `#[cfg(windows)]` — 맥은 같은 자리에 VideoToolbox(`CVPixelBuffer`/`IOSurface` 를 바로 받는 길)를 넣거나, 처음엔 `#[cfg(windows)]` 를 그대로 두고 openh264 CPU 길만으로 시작한다(`gpu_ok=false`).
   - 맥 `Capturer` 는 `device()` 가 없다 — `helper/mod.rs:279` `video.set_device(c.device())` 가 Windows 전용이 되게 cfg 로 묶는다.
7. **입력 지연 상수**(e6cb4a8): `INPUT_SETTLE_MS`(입력 20ms 뒤 바로 찍기)는 `helper` 공통 — 맥 캡처도 「바뀐 장만 Some」 규칙을 지키면 그대로 쓴다.
8. **Claude Code 권한 요청**(6780960, FR-023·DL-24): `ask.rs` 는 OS 공통(127.0.0.1 포트 + `curl` 훅). 맥에서 고칠 것 하나 — `ask.rs:336` `install_hook` 이 사용자 폴더를 `USERPROFILE` 로만 찾는다. 맥은 `HOME` 을 더한다. 훅 명령의 `curl` 은 맥 기본 설치에 있다.
9. **QA 고침**(fd4a7b6): 막힌 키 놓기 재시도가 `inject.rs` `Injector::release_all` 에 있다 — 맥 `Injector` 도 `apply`·`release_all`·`Drop` 세 개를 같은 뜻으로 둔다.
10. **설정 폴더**: `resident.rs:32` `Home::from_env` 가 `ProgramData` 아래(`C:\ProgramData\WebDesktop`). 맥은 `WEBDESKTOP_HOME` 이 없으면 `/Library/Application Support/WebDesktop`(root) 또는 `~/Library/Application Support/WebDesktop`(사용자 실행)으로.
11. **크립토 설치**: `main.rs` 가 `str0m::crypto::from_feature_flags()` — 1번에서 `apple-crypto` 를 켜면 코드 그대로 된다.
12. **알려진 함정**: 에이전트 실행 파일은 모르는 인자(`--help` 포함)를 받아도 상주 에이전트로 켜진다. 같은 기기 키로 둘을 켜면 먼저 켠 쪽이 「Replaced」로 끝난다. 맥은 맥용으로 새로 등록해 다른 기기로 뜬다.
13. **자동 시작**(3bfca11): Windows 에이전트는 등록한 뒤 HKCU Run 에 `--autostart` 로 들어가고, 로그인 때 창 없는 자신을 다시 띄운다(`platform/windows.rs` `set_autostart`·`respawn_hidden`, `main.rs`). 맥은 같은 이름 두 함수를 LaunchAgent(`~/Library/LaunchAgents`)로 채우거나 빈 함수로 두고, 로그인 창 접속(FR-014)은 LaunchDaemon 으로.
14. **수정키 놓기**(3bfca11): `inject::release_stuck_mods` 가 세션 시작·끝에 OS 가 눌렸다고 보는 수정키를 놓는다. 맥은 `CGEventSourceFlagsState` 로 같은 일을 한다.
15. **가상 키보드 AI 층**(3bfca11): 웹앱 쪽이라 맥도 그대로 쓴다. Claude Code·Codex 단축키는 맥 터미널에서도 Cmd 가 아니라 Ctrl 이다.

## 맥에서 처음 할 일
1. `rustup`·`node`·`npm i`(playwright) 설치, `cargo build -p agent` 로 위 1·2 오류부터 본다.
2. 운영 허브에 붙이려면 등록 코드가 필요 — 웹앱 「기기 추가」(사용자 카카오 로그인). Cloudflare 배포가 필요하면 맥에서 `npx wrangler login`(같은 계정, AGENTS.md — 값은 옮겨 적지 않는다).
3. 두 PC 가 같은 `main` 에 올린다 — 시작 전 `git pull --rebase`, 커밋마다 `git push`. NEXT.md 는 양쪽이 쓰므로 맥 진행은 이 파일 아래 「진행」에 적고 NEXT.md 는 한 줄만 고친다.

## 진행
(맥 세션이 여기에 적는다)

### 2026-12-01 — SPEC 03 최소판 (맥 세션)
- 됨: `platform/macos/` — 캡처 ScreenCaptureKit(objc2 바인딩, 점 크기·커서 없음·바뀐 장만), 입력 CGEvent(HID → kVK 표, 수정키 플래그, 끌기·두 번 누르기, 유니코드 글자), 키 0600 파일·폴더 0700, LaunchAgent 자동 시작, 화면 기록·손쉬운 사용 권한 요청. str0m `apple-crypto`. `ask.rs` HOME, 기기 이름 `scutil --get ComputerName`, `os = macos`.
- 확인: 맥에서 fmt·clippy(native·wasm)·test·deny 통과. `node --test tools/agent.test.mjs` 6/6 — 실제 맥 화면 1470×956 이 H.264 로 뷰어에 옴. 실제 커서 이동·Ctrl 놓기 시험 통과.
- 버린 것: screencapturekit-rs — Swift 다리 빌드가 명령줄 도구(SDK 14.4)에서 실패.
- 맥에서 시험 준비: `npm i`, `npx playwright install chromium`, `brew install trunk` 후 `crates/web` 에서 `trunk build --release`(로컬 허브가 `crates/web/dist` 를 요구).
- 2026-12-01 잠긴 맥: 폰 접속이 안 열린 원인은 화면 잠자기(켜진 모니터 0개 → 캡처 「기본 모니터를 찾지 못함」). 잠금 화면은 화면 유지 요청(PreventUserIdleDisplaySleep)을 무시하고 곧 화면을 끈다. 고침: `desktop::follow_input`(맥)이 세션 동안 5초마다 `IOPMAssertionDeclareUserActivity` 로 화면을 깨운다. 실측: 잠기고 꺼진 맥에서 배포판 agent.test 6/6, 잠금 화면 1470×956 전송. 잠금 화면은 사용자 세션의 ScreenCaptureKit 으로 찍히고(약 27장/초로 계속 바뀜), CGEvent 글자가 암호 칸에 들어가고 지워진다 — 관리자 서비스는 재부팅 뒤 로그인 창에만 필요.
- 주의: debug 빌드는 잠금 화면처럼 계속 바뀌는 화면에서 색 변환이 느려 세션이 멈춘다 — 잠긴 상태 확인은 `AGENT_PROFILE=release`.
- 2026-12-13 맥 화면 안 옴: 12-04 재부팅 뒤 LaunchAgent 로 켜진 에이전트는 `macos.permissions screen:false` — 12-01 시험은 터미널에서 켜 터미널 권한을 썼다. 자동 시작판은 실행 파일 자체(`target/release/webdesktop-agent`)에 화면 기록·손쉬운 사용을 켜야 한다(맥 암호 필요, 사용자가 켬). 다시 빌드하면 ad-hoc 서명이 바뀌어 다시 켜야 할 수 있다. 권한이 없어도 뷰어에는 이유가 안 뜬다(빈 화면).
- 남은 일: ① Windows PC 에서 `scripts/verify.ps1` 로 cfg 변경 회귀 확인(맥에서 Windows 교차 빌드 불가 — openh264 C 빌드). ② 맥 설치 파일 배포 — 브라우저로 받은 맨 실행 파일은 실행 권한이 빠진다 → zip 또는 .pkg, 서명·공증, 웹앱 「기기 추가」에 Mac 단추(지금 문구 「Mac 설치 파일은 아직 없습니다」). ③ VideoToolbox 하드웨어 인코딩. ④ 재부팅 뒤 로그인 창(LaunchDaemon, 키를 키체인으로). ⑤ 실기기 MAC_OS_PROMPTS 세기(목표 1).

### 2026-12-24 — 맥에서 이어서 할 일: 화질 (Windows 세션이 남김, 맥에서 빌드·확인한 것 아님)
사용자 2026-12-24 「피시에서 원격 피시 화면 보니까 화질이 너무 낮은데?」. Windows 는 끝(커밋 2246b59, DL-28). 근거와 버린 방법은 `autopilot/webdesktop/decision-log.md` DL-28, 상수는 `03-prd.md` 상수 표.

**이미 들어간 것 — 맥은 새로 빌드만 하면 되는 부분**
- 비트레이트가 4Mbps 고정에서 망에 따라 0.3~20Mbps 로(`helper/video.rs` `next_bps`, `helper/mod.rs` `Event::MediaEgressStats`). OS 공통. openh264 는 도는 중에 못 바꿔 1.5배 넘게 달라질 때 인코더를 새로 만든다(키프레임이 하나 나간다).
- 하지 말 것: str0m `enable_bwe` — 켜 보니 같은 PC 안에서도 0.4Mbps 로 떨어졌다.

**Windows 에만 있는 것**
- 멈추면 다시 선명하게(`Video::sharpen`, `VIDEO_SHARPEN_MS`)는 하드웨어 인코더에서만 돈다. NVIDIA 인코더가 화면이 멈춰도 흐린 글자를 고치지 않아서 넣었다. openh264 는 다시 보낼 때마다 스스로 나아져 맥은 지금 필요 없다. VideoToolbox 를 넣으면 같은 문제가 있는지 재고, 있으면 이 함수의 cfg 를 넓힌다.

**맥에서 고칠 것 — 레티나 글자가 거칠다**
- 원인: `platform/macos/capture.rs` `Capturer::new` 가 점 크기로 받는다(`cfg.setWidth(display.width())`). 내장 화면이 1470×956 으로만 나간다.
- 함정: 픽셀 크기(2940×1912)로만 바꾸면 소용없다. `out_size` 가 `VIDEO_MAX_EDGE`(2560)를 넘으면 정수배로 줄여 다시 1470×956 이 되고, 점을 건너뛰며 골라 더 거칠어진다. SCK 가 줄이게 긴 변을 2560 이하로 맞춰 `setWidth`/`setHeight` 에 준다(내장 화면이면 2560×1664, 짝수로). 픽셀 크기는 `CGDisplayCopyDisplayMode` → `CGDisplayModeGetPixelWidth/Height`. 점 크기보다 작아지지 않게, 레티나가 아니면 지금과 같게.
- 입력 좌표는 0~1 이라 영향이 없을 것이다 — 가장자리 클릭으로 확인.
- 화면이 바뀐 것을 아는 `display` 비교는 점 크기라, 점은 같고 배율만 바뀌는 때를 놓친다. 픽셀 크기도 넣는다.
- 속도: 점 수가 약 3배다. 지금 맥은 openh264(CPU)뿐이고, Windows PC(CPU 는 다름)에서 1080p 한 장이 스크롤 중 약 22ms, 크게 바뀐 장은 약 80ms 였다. 30장/초는 33ms 안이어야 한다. 배포판에서 재고, 넘으면 VideoToolbox 하드웨어 인코딩(남은 일 ③)을 먼저 하거나 크기를 낮춘다.

**순서**
1. `git pull --rebase` → `cargo build -p agent --release`. 빌드가 되는지, 경고가 없는지부터(`cargo clippy -p agent --all-targets -- -D warnings`).
2. 상주 에이전트를 새 판으로: `launchctl kickstart -k gui/$(id -u)/com.webdesktop.agent`. 다시 빌드하면 서명이 바뀌어 화면 기록·손쉬운 사용을 다시 켜야 할 수 있다(사용자 손, 위 2026-12-13 줄).
   여기까지로 비트레이트와, 12-23 에 더한 패널(FR-024, 맥에서 빌드된 적 없음)이 맥에 들어간다.
3. 고치기 전에 `AGENT_PROFILE=release node --test tools/agent.test.mjs`(7개 — 비트레이트가 4000 위로 오르는지도 본다). 화면이 거의 안 바뀌면 비트레이트가 안 올라 그 줄에서 기다림 초과가 날 수 있다(보낸 양이 있어야 올린다).
4. 레티나 캡처를 고치고 3번을 다시 — 「실제 화면」 줄의 크기가 1470×956 에서 2560×… 로 바뀌고 `input.applied` 가 전보다 크게 늘지 않아야 한다.
5. fmt·clippy·test·deny 뒤 커밋·푸시. 맥 설치 파일은 없으므로 R2 에 올릴 것은 없다.
- 시험은 사용자가 쓰는 화면·소리를 건드리지 않는다(AGENTS.md). `agent.test` 는 효과 없는 키만 보낸다.

**2026-12-24 맥에서 한 것(DL-29)**
- 1번 됨. 4번 됨 — 다만 2560 은 CPU 인코딩으로 33ms 를 넘어 긴 변 1920 으로(`MAC_RETINA_MAX_EDGE`). 캡처는 시험 실행 파일로 실제 화면에서 확인.
- 2·3번은 사용자 손을 기다린다: 다시 빌드한 에이전트를 macOS 가 막는다(`capture.open_failed` … `The user declined TCCs`). 이때 `macos.permissions` 는 `screen:true` 로 찍히니 믿지 않는다. 시스템 설정 → 개인정보 보호 및 보안 → 화면 및 시스템 오디오 녹음·손쉬운 사용에서 `webdesktop-agent` 를 빼고 다시 넣은 뒤 2번, 3번. **그 전에 에이전트를 다시 켜거나 재부팅하면 맥 화면이 안 온다**(도는 것은 옛 판).
- 단위 시험 `mouse_move_reaches_macos` 는 진짜 포인터를 움직인다 — 사용자가 쓰는 맥에서는 `-- --skip mouse_move_reaches_macos`.
- 권한이 없어 「실제 화면」 시험을 건너뛰면 뷰어 연결이 남아 뒤의 「권한 요청」 시험이 110초 기다린 뒤 실패한다(따라오는 실패).
- 다시 빌드한 뒤 `launchctl kickstart -k` 는 안 된다: launchd 가 옛 서명을 기억해 `OS_REASON_CODESIGNING` 으로 끈다(`needs LWCR update`). `launchctl bootout gui/$(id -u)/com.webdesktop.agent` → `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.webdesktop.agent.plist`. 2026-12-24 새 판을 이렇게 켰다 — 허브에는 붙었고, `macos.permissions` 가 `screen:false input:false` 라 사용자가 두 권한을 켜면 같은 두 명령으로 다시 켠다.

**2026-12-24 고정 인증서 서명 검토**
- 결론: 쓴다(사용자 2026-12-24 「다시 켜」). 지금 서명(ad-hoc)은 신원이 파일 해시라 빌드마다 바뀐다. 이 맥에 있는 「Apple Development」 인증서(2027-06-19 만료)로 서명하면 신원이 「식별자 + 인증서 이름」이 된다. 서로 다른 빌드 둘(release·debug)의 사본을 서명해 같은 신원임을 `codesign -v -R` 로 확인했다.
- 도는 에이전트에 적용했다. 처음 한 번은 두 권한을 다시 켰고, 그 뒤 새로 빌드해 같은 인증서로 서명하니 화면 기록 권한이 그대로 남았다(2026-12-25).
- 순서: `cargo build -p agent --release` → `codesign --force --sign "Apple Development" --identifier com.webdesktop.agent target/release/webdesktop-agent` → 위의 `launchctl bootout`·`bootstrap` → 시스템 설정에서 두 권한을 뺐다가 다시 넣기 → 다시 `bootout`·`bootstrap`.
- 인증서 이름에 사용자 메일이 들어 있어 서명한 파일은 남에게 주지 않는다(배포는 Developer ID + 공증, 위 남은 일 ②).
- `agent.test` 는 `AGENT_TARGET_DIR` 로 다른 폴더에 빌드한다 — 그냥 `AGENT_PROFILE=release` 로 돌리면 상주 에이전트 파일을 덮어쓴다.

**2026-12-25 바쁜 맥에서 접속이 끊김 — 고침**
- 증상: 연결됨 뒤 화면이 안 나오고 15~30초 뒤 뷰어가 실패로 끝내거나, 에이전트가 `session.failed … Consecutive calls to write()` 로 끝난다.
- 원인: 한 장 압축이 33ms 를 넘으면 `helper/mod.rs` 고리가 다음 장으로 바로 넘어가 str0m 에 시각을 넣는 일과 UDP 받기를 건너뛰었다. 장은 512개까지 쌓이고 뷰어의 연결 확인에 답을 못 한다.
- 확인: 압축을 일부러 50ms 늦추면 옛 코드는 30초 동안 화면 0장, 고친 코드는 화면이 나오고 입력 반영 0.8~1.2초.

### 2026-12-30 — 맥에서 이어서 할 일: 마우스·키보드 함께 쓰기 (Windows 세션이 남김)
목표 7, `docs/specs/08-share-input/SPEC.md`, DL-30. 맥 코드(`platform/macos/hook.rs`, `inject.rs` 숫자패드·한/영)는 Windows 에서 형 검사(`cargo check --target aarch64-apple-darwin`)만 했다. 맥에서 빌드하거나 돌린 적이 없다.

**순서**
1. `git pull --rebase` → `cargo build -p agent --release` → `cargo clippy -p agent --all-targets -- -D warnings` → `cargo test -p agent -- --skip mouse_move_reaches_macos`(`kvm` 시험은 마우스를 건드리지 않는다).
2. 같은 인증서로 서명한 뒤 launchd 에 다시 등록한다(위 「고정 인증서 서명」 — `kickstart -k` 는 안 된다): `codesign --force --sign "Apple Development" --identifier com.webdesktop.agent target/release/webdesktop-agent` → `launchctl bootout gui/$(id -u)/com.webdesktop.agent` → `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.webdesktop.agent.plist`. 화면 기록 권한은 남는다(2026-12-25 확인). 손쉬운 사용이 빠졌으면 사용자가 다시 켠다.
3. 웹앱 첫 화면 「마우스·키보드 함께 쓰기」에서 쪽을 고른다 → 「이어졌습니다」. 안 되면 맥 로그의 `kvm.*`: `kvm.hook_failed` 는 손쉬운 사용 권한, `kvm.failed` 는 이유 그대로, 신호는 오가는데 이어지지 않으면 로컬 네트워크 권한(시스템 설정)이나 방화벽(UDP).

**실제 두 컴퓨터에서 볼 것(SC-016 — 사용자가 쓰면서)**
- 비상 단축키부터: 넘어간 뒤 Ctrl+Option+Esc 로 돌아오는가, 양쪽 자판에서.
- 맥 커서: 넘어간 동안 멈춰 있고, 돌아오면 끝에서 다시 움직이는가(`CGAssociateMouseAndMouseCursorPosition`).
- 한/영: Windows 자판의 한/영 → 맥 Ctrl+Space(「이전 입력 소스」 단축키가 켜져 있어야), 맥 Caps Lock → Windows 한/영.
- 휠 방향·속도, 끌기, 두 번 누르기.

### 2026-12-31 — 맥 에이전트를 바꾸는 법이 바뀌었다(DL-32, `docs/specs/09-live-update/SPEC.md`)
- **`scripts/update-mac.sh` 하나로 한다.** 빌드 → 같은 인증서로 서명 → 새 판을 옛 판 옆에 켠다. 열린 원격 화면은 끊기지 않는다. 위에 적힌 `launchctl bootout`·`bootstrap` 순서는 끊기므로 쓰지 않는다.
- 새 판은 허브에 붙기 전에 손쉬운 사용·화면 기록 권한을 보고 화면 목록을 받아 본다. 안 되면 물러나고 옛 판이 그대로 일한다. 까닭은 `~/Library/Application Support/WebDesktop/logs/fatal.log`.
- 바꾼 뒤 launchd 이름은 `com.webdesktop.agent.<숫자>` 다. 다시 로그인하면 원래 이름으로 켜진다.
- 이 기능이 없는 판에서 처음 바꿀 때 한 번은 끊긴다.
