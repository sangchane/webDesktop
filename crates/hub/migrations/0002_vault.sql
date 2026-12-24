-- 0002 — 보관함(FR-025). 한 줄 = JSON 한 덩이(꼴은 proto::vault). 지운 줄은 VAULT_KEEP_DAYS 뒤 없앤다.
CREATE TABLE vault (
  kind TEXT NOT NULL CHECK (kind IN ('item', 'inbox', 'meta')),
  id TEXT NOT NULL,
  data TEXT NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER,
  PRIMARY KEY (kind, id)
);
