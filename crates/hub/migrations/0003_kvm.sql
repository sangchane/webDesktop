-- 0003 — 마우스·키보드 함께 쓰기 배치(FR-026). 끄면 줄은 남기고 두 칸을 비운다 — 꺼져 있던 기기가 붙을 때 kvm.off 를 보내려고.
CREATE TABLE kvm (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  link_id TEXT NOT NULL,
  left_id TEXT,
  right_id TEXT,
  up INTEGER NOT NULL DEFAULT 0 CHECK (up IN (0, 1))
);
