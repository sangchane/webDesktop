# SPEC 08 — 마우스·키보드 함께 쓰기 (M)

목표: goals.md 목표 7 · SC-016 · FR-026 · DL-30

## FRAME
- 사용자: 책상에 Windows PC 와 맥을 나란히 놓고 쓰는 본인.
- 문제: 컴퓨터를 바꿀 때마다 마우스·키보드를 바꿔 잡는다.
- 안 할 것: iPhone·Android 로 넘어가기, 클립보드·파일 넘기기, 세 대 이상, 단축키 바꿔 주기(Ctrl↔Cmd), 서로 다른 망.

## 흐름
1. 첫 화면에서 옆 컴퓨터가 놓인 쪽을 고른다(기본 꺼짐) → 허브가 두 에이전트에 `kvm.link`.
2. 왼쪽 기기가 offer 를 내고 허브가 건넨다(`kvm.signal`). 그 뒤 입력은 두 에이전트 사이 WebRTC 데이터 채널로만 — 허브를 지나지 않는다.
3. 커서를 그쪽 화면 끝에서 KVM_PUSH_PX 더 밀면 넘어간다. 들어온 끝을 밀면 돌아온다. 끌고 있는 동안은 넘어가지 않는다.
4. 넘어간 동안 이 컴퓨터는 입력을 삼키고, 옆 컴퓨터의 기본 모니터에 넣는다. 서로 몰면 나중에 넘어간 쪽이 이긴다.

## 비상 해제 (입력이 갇히지 않게)
- Ctrl+Alt+Esc(맥 Ctrl+Option+Esc): 커서를 거두고 멈춘다. 다시 누르면 풀린다. 어느 쪽에서 눌러도 된다.
- 상대가 KVM_SILENT_MS 조용함: 훅이 다음 입력부터 바로 돌려준다(연결 실이 멈춰도).
- 화면 잠금·UAC, 끄기, 연결 끊김, panic: 커서를 거두고 상대에 눌린 키·단추를 놓는다.
- 에이전트가 죽으면 OS 가 훅·탭을 거둔다. 맥이 탭을 끄면(콜백 지연) 커서를 거두고 다시 켠다.

## 코드 위치
- `crates/proto` — `Kvm*` 메시지·꼴 검사·공유 상수.
- `crates/hub` — `migrations/0003_kvm.sql`, `store.rs` `kvm_*`, `entry.rs` 「함께 쓰기」(배치 저장·신호 건네기).
- `crates/agent/src/kvm/core.rs` — 규칙(순수), `kvm/mod.rs` — 연결·다시 잇기. OS 는 `Os` trait 뒤에.
- `crates/agent/src/platform/hook.rs`(Windows 저수준 훅), `platform/macos/hook.rs`(CGEventTap).
- `crates/web/src/kvm.rs` — 설정.

## 참고 구현
- TwinDesk(GPL-3.0) — 구조만 보고 코드는 가져오지 않음. 같은 점: 화면 끝 넘기기·절대 좌표. 다른 점: 우리는 이미 있는 허브 신호와 str0m 을 써서 기기 찾기·짝짓기가 따로 없다.

## 완료 기준
1. `scripts/verify.ps1` → `VERIFY OK` (`kvm::` 시험은 진짜 DTLS·데이터 채널로 두 끝을 잇고 OS 입력만 가짜).
2. `tools/hub.test.mjs`·`vault`·`agent`·`web` 통과.
3. 맥에서 빌드해 실제로 넘어갔다 돌아온다, 비상 단축키가 양쪽에서 듣는다 — 사용자가 쓰는 두 컴퓨터에서.
- 시험은 사용자가 쓰는 PC 에 훅을 걸지 않는다(AGENTS.md).
