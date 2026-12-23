# SPEC 06 — 화면 다시 디자인 + 패널 (M)

목표: goals.md 목표 5 · SC-013 · SC-014 · FR-024 · DL-25

## FRAME
- 사용자: 폰으로 집 PC 와 맥을 번갈아 쓰는 본인.
- 문제: 어느 컴퓨터인지 구분이 안 되고, 읽을 글이 많고, 작은 일에도 화면을 열어야 한다.
- 안 할 것: 상태판·AI 사용량·매크로, 단추 사용자 설정, 웹 푸시, 임의 명령 실행.

## 흐름
1. 첫 화면: 기기 칸 → 「화면 열기」 그림(마지막 화면) → 권한 요청 띠(있을 때) → 패널.
2. 패널 단추 → `panel.do` → 허브 → 에이전트 → `panel.done` → 누른 뷰어의 단추 테두리 또는 알림. PANEL_WAIT_SEC 안에 답이 없으면 새 에이전트 설치를 안내.
3. 원격 화면: 위 막대(기기 색·경로·끊기), PC 그림, 터치패드, 보조 키, 아래 네 칸(자판·단축키·패널·더 보기). 판은 무대를 줄이지 않고 덮는다.
4. 권한 요청 「나중에」: 답하지 않고 띠로 접는다. 시간이 지나면 PC 화면에서 묻는다.

## 코드 위치
- `crates/proto` — `PanelDo`·`PanelDone`·`PanelAction`·`PanelError`, 꼴 검사, 상수.
- `crates/hub/src/entry.rs` — 중계만.
- `crates/agent/src/panel.rs`(작업 실·밀림·오래된 요청 버림), `platform/panel.rs`(Windows), `platform/macos/panel.rs`.
- `crates/web/src` — `ui.rs`(아이콘·기기 색·알림), `panel.rs`, `keys.rs`(단축키 판), `shot.rs`(마지막 화면), `list.rs`·`remote.rs`·`ask.rs`.
- 바닥선: 신뢰 경계에서 꼴·길이 검사, 클립보드 글은 로그 금지, 실패마다 이유를 화면에.

## 완료 기준
1. `scripts/verify.ps1` → `VERIFY OK`.
2. `node --test tools/hub.test.mjs`·`tools/agent.test.mjs`·`tools/web.test.mjs` 통과(화면 자동 검사 포함).
3. 폰 세로 3크기·가로·PC 폭에서 단추가 화면 밖·겹침·44px 아래 0건(자판 키 제외).
4. 코드를 모르는 검토자가 그림만 보고 어느 컴퓨터인지·주요 행동을 맞힌다.
5. 새 에이전트를 설치한 PC 에서 단추를 쓴다 — 7개 됨(goals.md SC-013). 나머지는 사용자가 쓰면서 확인. 사용자가 쓰는 PC 에 시험 삼아 누르지 않는다(사용자 2026-12-23 「뭘 이렇게 제어를 막 하는거야 사운드는 켜지마라」).
