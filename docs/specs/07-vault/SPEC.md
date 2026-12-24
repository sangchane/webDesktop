# SPEC 07 — 보관함 (M)

목표: goals.md 목표 6 · SC-015 · FR-025 · DL-26

## FRAME
- 사용자: 인스타·유튜브에서 찾은 AI 기능을 카카오톡에 쌓아 두고 관리하지 못하는 본인.
- 문제: 어느 날 어떤 기능을 작업했는지, 적용했는지, 효과가 있는지 모른다.
- 안 할 것: 허브에서 AI 분석(분석은 PC 의 Claude Code), 인스타 로그인, 여러 사람 공유, 분석 자동 실행.

## 흐름
1. 폰·PC 웹앱 「보관함」 → 「넣기」로 링크·글·캡처 → 「받은 것」.
2. PC 의 Claude Code 가 받은 것을 꺼내(`/agent/vault`) 분석하고 목록에 넣는다. 요청한 날·쓴 횟수도 PC 가 채운다.
3. 보기 넷: 목록 · 날짜별 · 연결 · 효과. 찾기, 필터 다섯, 상태 넷, 카테고리 일곱.
4. 글로 적는 칸·상태·카테고리·적용·잰 효과·체감·메모는 웹앱에서 고친다. 대표 사진·횟수·비슷한 기능·회사 비교·만든 사람이 말한 효과는 PC 의 Claude 에게 시켜 고친다. 지우면 VAULT_KEEP_DAYS 동안 「지운 것」에서 되돌리고, 그 뒤 사진까지 없앤다.

## 코드 위치
- `crates/proto/src/vault.rs` — 꼴·검사·부분 고치기(`merge`)·날짜 셈.
- `crates/hub/src/vault.rs`(입구) · `store.rs`(표 `vault`) · `migrations/0002_vault.sql`. 사진은 R2 `webdesktop-vault`.
- `crates/web/src/vault/` — `mod.rs`(화면·상태) `query.rs`(찾기·날짜 말) `graph.rs`(자리 잡기) `detail.rs` `effects.rs` `sheets.rs`, `vault.css`.
- 바닥선: 신뢰 경계 꼴 검사(주소는 http(s) 만, 그림은 앞 바이트로), 동시에 고침(칸 단위 덮기, 읽고 쓰는 사이 await 없음, 웹앱은 저장을 차례로 보내고 손댄 칸만 보냄, 메모가 겹치면 둘 다 남김), 적던 글은 저장이 끝난 뒤에만 닫음, 실패하면 화면에 이유와 허브 값, 내용은 로그 금지.

## 완료 기준
1. `scripts/verify.ps1` → `VERIFY OK`.
2. `node --test tools/hub.test.mjs`, `tools/vault.test.mjs`, `tools/web.test.mjs` 통과.
3. 배포 뒤 `node tools/check-access.mjs` → `ACCESS OK`(`/agent/vault` 는 열쇠 없이 401).
4. 실제 목록 28개가 보관함에 있고 PC 동기화가 요청한 날을 채운다.
