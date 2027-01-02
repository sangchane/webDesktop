#!/bin/bash
# 맥 에이전트를 새 판으로 — 열린 원격 화면을 끊지 않는다(DL-32). bootout·kickstart 로 바꾸면 끊긴다.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
EXE=target/release/webdesktop-agent
# 로그인 때 켜지는 파일이 바로 이것이다 — 어디서든 실패하면 쓰던 판으로 되돌린다.
[ -f "$EXE" ] && cp -p "$EXE" "$EXE.prev"
trap '[ -f "$EXE.prev" ] && mv -f "$EXE.prev" "$EXE"; echo "바꾸지 못했습니다. 쓰던 판으로 되돌렸습니다." >&2' ERR
cargo build -q -p agent --release
# 늘 같은 인증서로 — 서명이 바뀌면 화면 기록·손쉬운 사용 권한이 끊긴다.
codesign --force --sign "Apple Development" --identifier com.webdesktop.agent "$EXE"
# 쓰던 판과 같은 신원이 아니면 권한이 따라오지 않는다 — 바꾸기 전에 멈춘다.
if [ -f "$EXE.prev" ]; then
  codesign -v -R="$(codesign -d -r- "$EXE.prev" 2>/dev/null | sed -n 's/^designated => //p')" "$EXE"
fi
"$EXE" --update
rm -f "$EXE.prev"
