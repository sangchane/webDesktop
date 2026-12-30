//! 저장소 계층 — DO SQLite 쿼리·마이그레이션 (05 「저장소 설계」). 규칙은 service 에.
//! 한 요청 안에서 await 없이 이어 부른 쓰기는 DO 가 한 번에 커밋한다 — transactionSync 대신(SPEC 바닥선 6).
use crate::service::CodeRow;
use serde::Deserialize;
use worker::{SqlStorage, SqlStorageValue as V};

/// (판, SQL) — 순서대로. 적용한 파일은 고치지 않는다.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_vault.sql")),
    (3, include_str!("../migrations/0003_kvm.sql")),
];

/// 아직 적용하지 않은 마이그레이션만 (두 번째 실행은 0개).
pub fn pending(current: i64) -> impl Iterator<Item = &'static (i64, &'static str)> {
    MIGRATIONS.iter().filter(move |(v, _)| *v > current)
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceRow {
    pub id: String,
    pub name: String,
    pub os: String,
    pub pubkey: String,
    pub perm: String,
    pub created_at: i64,
    pub last_seen_at: Option<i64>,
    pub revoked_at: Option<i64>,
}

pub struct NewDevice<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub os: &'a str,
    pub pubkey: &'a str,
    pub agent_version: &'a str,
    pub now: i64,
}

/// 세션 행 중 신호 중계·이어받기에 쓰는 칸.
#[derive(Debug, Clone, Deserialize)]
pub struct SessionRow {
    pub id: String,
    pub device_id: String,
    pub viewer_id: String,
    pub ended_at: Option<i64>,
}

/// E-09 한 줄 — 칸 이름·값은 session 표 그대로.
#[derive(Debug, Clone, Deserialize)]
pub struct LogRow {
    pub id: String,
    pub device_id: String,
    pub viewer_id: String,
    pub viewer_ua: Option<String>,
    pub path: Option<proto::NetPath>,
    pub click_to_first_frame_ms: Option<u32>,
    pub latency_p50_ms: Option<u32>,
    pub reconnect_count: u32,
    pub reconnect_ms_max: Option<u32>,
    pub reconnect_ms_json: Option<String>,
    pub restarts: u32,
    pub new_session_used: i64,
    pub encoder: Option<String>,
    pub end_reason: Option<proto::EndReason>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}

/// M-10 저장 값 (reconnect_ms 는 JSON 글로).
pub struct Stats<'a> {
    pub path: Option<&'a str>,
    pub click_to_first_frame_ms: Option<u32>,
    pub latency_p50_ms: Option<u32>,
    pub reconnect_ms: &'a [u32],
    pub restarts: u32,
    pub new_session_used: bool,
}

pub struct Store(pub SqlStorage);

#[derive(Deserialize)]
struct Version {
    v: i64,
}

const DEVICE_COLS: &str = "id, name, os, pubkey, perm, created_at, last_seen_at, revoked_at";

impl Store {
    /// 적용한 마이그레이션 수를 돌려준다.
    pub fn migrate(&self) -> worker::Result<usize> {
        self.0.exec(
            "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER PRIMARY KEY)",
            None,
        )?;
        let cur = self
            .0
            .exec(
                "SELECT COALESCE(MAX(version), 0) AS v FROM schema_version",
                None,
            )?
            .one::<Version>()?
            .v;
        let mut n = 0;
        for (v, sql) in pending(cur) {
            self.0.exec(sql, None)?;
            self.0.exec(
                "INSERT INTO schema_version (version) VALUES (?)",
                vec![V::Integer(*v)],
            )?;
            n += 1;
        }
        Ok(n)
    }

    pub fn code_get(&self) -> worker::Result<Option<CodeRow>> {
        Ok(self
            .0
            .exec(
                "SELECT code_hash, install_token_hash, expires_at, tries FROM enroll_code WHERE id = 1",
                None,
            )?
            .to_array::<CodeRow>()?
            .pop())
    }

    /// 코드 만들기 = {기존 행 삭제 + 새 행}.
    pub fn code_replace(
        &self,
        code_hash: &str,
        install_hash: &str,
        expires_at: i64,
    ) -> worker::Result<()> {
        self.code_delete()?;
        self.0.exec(
            "INSERT INTO enroll_code (id, code_hash, install_token_hash, expires_at, tries) VALUES (1, ?, ?, ?, 0)",
            vec![code_hash.into(), install_hash.into(), expires_at.into()],
        )?;
        Ok(())
    }

    pub fn code_delete(&self) -> worker::Result<()> {
        self.0.exec("DELETE FROM enroll_code WHERE id = 1", None)?;
        Ok(())
    }

    pub fn code_set_tries(&self, tries: u32) -> worker::Result<()> {
        self.0.exec(
            "UPDATE enroll_code SET tries = ? WHERE id = 1",
            vec![V::Integer(tries.into())],
        )?;
        Ok(())
    }

    pub fn pubkey_taken(&self, pubkey: &str) -> worker::Result<bool> {
        Ok(!self
            .0
            .exec(
                "SELECT id FROM device WHERE pubkey = ?",
                vec![pubkey.into()],
            )?
            .to_array::<serde_json::Value>()?
            .is_empty())
    }

    pub fn device_insert(&self, d: &NewDevice) -> worker::Result<()> {
        self.0.exec(
            "INSERT INTO device (id, name, os, pubkey, agent_version, created_at) VALUES (?, ?, ?, ?, ?, ?)",
            vec![
                d.id.into(),
                d.name.into(),
                d.os.into(),
                d.pubkey.into(),
                d.agent_version.into(),
                d.now.into(),
            ],
        )?;
        Ok(())
    }

    pub fn device_get(&self, id: &str) -> worker::Result<Option<DeviceRow>> {
        Ok(self
            .0
            .exec(
                &format!("SELECT {DEVICE_COLS} FROM device WHERE id = ?"),
                vec![id.into()],
            )?
            .to_array::<DeviceRow>()?
            .pop())
    }

    /// E-02 — 사용 중 기기, 이름 순.
    pub fn devices(&self) -> worker::Result<Vec<DeviceRow>> {
        self.0
            .exec(
                &format!("SELECT {DEVICE_COLS} FROM device WHERE revoked_at IS NULL ORDER BY name"),
                None,
            )?
            .to_array()
    }

    /// last_seen_at 을 앞으로만 옮긴다.
    pub fn device_seen(&self, id: &str, at: i64) -> worker::Result<()> {
        self.0.exec(
            "UPDATE device SET last_seen_at = ? WHERE id = ? AND (last_seen_at IS NULL OR last_seen_at < ?)",
            vec![at.into(), id.into(), at.into()],
        )?;
        Ok(())
    }
}

const SESSION_COLS: &str = "id, device_id, viewer_id, ended_at";

impl Store {
    /// E-07 이어받기 — `idx_session_open`.
    pub fn session_open(&self, device_id: &str) -> worker::Result<Option<SessionRow>> {
        Ok(self
            .0
            .exec(
                &format!(
                    "SELECT {SESSION_COLS} FROM session WHERE device_id = ? AND ended_at IS NULL"
                ),
                vec![device_id.into()],
            )?
            .to_array::<SessionRow>()?
            .pop())
    }

    pub fn session_get(&self, id: &str) -> worker::Result<Option<SessionRow>> {
        Ok(self
            .0
            .exec(
                &format!("SELECT {SESSION_COLS} FROM session WHERE id = ?"),
                vec![id.into()],
            )?
            .to_array::<SessionRow>()?
            .pop())
    }

    pub fn session_insert(
        &self,
        id: &str,
        device_id: &str,
        viewer_id: &str,
        viewer_ua: Option<&str>,
        now: i64,
    ) -> worker::Result<()> {
        self.0.exec(
            "INSERT INTO session (id, device_id, viewer_id, viewer_ua, started_at) VALUES (?, ?, ?, ?, ?)",
            vec![id.into(), device_id.into(), viewer_id.into(), viewer_ua.into(), now.into()],
        )?;
        Ok(())
    }

    /// 열린 세션만 닫는다 — 두 번 닫아도 처음 사유가 남는다.
    pub fn session_end(&self, id: &str, reason: &str, now: i64) -> worker::Result<()> {
        self.0.exec(
            "UPDATE session SET ended_at = ?, end_reason = ? WHERE id = ? AND ended_at IS NULL",
            vec![now.into(), reason.into(), id.into()],
        )?;
        Ok(())
    }

    /// E-09 — `idx_session_started`, 새것부터. 커서는 (started_at, id) 보다 앞선 줄.
    pub fn access_log(
        &self,
        since: i64,
        before: (i64, &str),
        limit: usize,
    ) -> worker::Result<Vec<LogRow>> {
        self.0
            .exec(
                "SELECT id, device_id, viewer_id, viewer_ua, path, click_to_first_frame_ms, latency_p50_ms,              reconnect_count, reconnect_ms_max, reconnect_ms_json, restarts, new_session_used, encoder,              end_reason, started_at, ended_at FROM session              WHERE started_at >= ? AND (started_at, id) < (?, ?) ORDER BY started_at DESC, id DESC LIMIT ?",
                vec![
                    since.into(),
                    before.0.into(),
                    before.1.into(),
                    (limit as i64).into(),
                ],
            )?
            .to_array()
    }

    /// M-10 — 마지막으로 받은 값으로 덮는다.
    pub fn session_stats(&self, id: &str, s: &Stats) -> worker::Result<()> {
        let json = serde_json::to_string(s.reconnect_ms)
            .map_err(|e| worker::Error::RustError(e.to_string()))?;
        self.0.exec(
            "UPDATE session SET path = ?, click_to_first_frame_ms = ?, latency_p50_ms = ?, reconnect_count = ?,              reconnect_ms_max = ?, reconnect_ms_json = ?, restarts = ?, new_session_used = ? WHERE id = ?",
            vec![
                s.path.into(),
                s.click_to_first_frame_ms.map(i64::from).into(),
                s.latency_p50_ms.map(i64::from).into(),
                (s.reconnect_ms.len() as i64).into(),
                s.reconnect_ms.iter().max().map(|m| i64::from(*m)).into(),
                json.into(),
                i64::from(s.restarts).into(),
                i64::from(s.new_session_used).into(),
                id.into(),
            ],
        )?;
        Ok(())
    }
}

/// 함께 쓰기 배치(FR-026) 한 줄. 두 기기 칸이 비면 꺼짐.
#[derive(Debug, Clone, Deserialize)]
pub struct KvmRow {
    pub link_id: String,
    pub left_id: Option<String>,
    pub right_id: Option<String>,
    pub up: i64,
}

impl KvmRow {
    pub fn layout(&self) -> Option<proto::KvmLayout> {
        Some(proto::KvmLayout {
            left: self.left_id.clone()?,
            right: self.right_id.clone()?,
        })
    }
}

impl Store {
    pub fn kvm_get(&self) -> worker::Result<Option<KvmRow>> {
        Ok(self
            .0
            .exec(
                "SELECT link_id, left_id, right_id, up FROM kvm WHERE id = 1",
                None,
            )?
            .to_array::<KvmRow>()?
            .pop())
    }

    pub fn kvm_put(&self, link_id: &str, l: Option<&proto::KvmLayout>) -> worker::Result<()> {
        self.0.exec(
            "INSERT OR REPLACE INTO kvm (id, link_id, left_id, right_id, up) VALUES (1, ?, ?, ?, 0)",
            vec![
                link_id.into(),
                l.map(|l| l.left.as_str()).into(),
                l.map(|l| l.right.as_str()).into(),
            ],
        )?;
        Ok(())
    }

    pub fn kvm_up(&self, up: bool) -> worker::Result<()> {
        self.0.exec(
            "UPDATE kvm SET up = ? WHERE id = 1",
            vec![i64::from(up).into()],
        )?;
        Ok(())
    }
}

/// 보관함 한 줄 — `data` 는 proto::vault JSON.
#[derive(Debug, Clone, Deserialize)]
pub struct VaultRow {
    pub kind: String,
    pub id: String,
    pub data: String,
    pub deleted_at: Option<i64>,
}

const VAULT_COLS: &str = "kind, id, data, deleted_at";

impl Store {
    pub fn vault_all(&self) -> worker::Result<Vec<VaultRow>> {
        self.0
            .exec(
                &format!("SELECT {VAULT_COLS} FROM vault ORDER BY updated_at DESC"),
                None,
            )?
            .to_array()
    }

    pub fn vault_get(&self, kind: &str, id: &str) -> worker::Result<Option<VaultRow>> {
        Ok(self
            .0
            .exec(
                &format!("SELECT {VAULT_COLS} FROM vault WHERE kind = ? AND id = ?"),
                vec![kind.into(), id.into()],
            )?
            .to_array::<VaultRow>()?
            .pop())
    }

    pub fn vault_put(
        &self,
        kind: &str,
        id: &str,
        data: &str,
        now: i64,
        deleted_at: Option<i64>,
    ) -> worker::Result<()> {
        self.0.exec(
            "INSERT INTO vault (kind, id, data, updated_at, deleted_at) VALUES (?, ?, ?, ?, ?) ON CONFLICT (kind, id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at, deleted_at = excluded.deleted_at",
            vec![kind.into(), id.into(), data.into(), now.into(), deleted_at.into()],
        )?;
        Ok(())
    }

    /// 사진 시각만 — 사진을 받는 동안 바뀐 다른 칸을 덮지 않게.
    pub fn vault_pic(&self, id: &str, now: i64) -> worker::Result<()> {
        self.0.exec(
            "UPDATE vault SET data = json_set(data, '$.pic', CAST(? AS INTEGER)), updated_at = ? WHERE kind = 'item' AND id = ?",
            vec![now.into(), now.into(), id.into()],
        )?;
        Ok(())
    }

    pub fn vault_expired(&self, before: i64) -> worker::Result<Vec<VaultRow>> {
        self.0
            .exec(
                &format!("SELECT {VAULT_COLS} FROM vault WHERE deleted_at < ?"),
                vec![before.into()],
            )?
            .to_array()
    }

    /// 아직 `before` 보다 먼저 지운 줄일 때만 없앤다. 없앴으면 true.
    pub fn vault_drop(&self, kind: &str, id: &str, before: i64) -> worker::Result<bool> {
        let gone = self
            .0
            .exec(
                &format!("DELETE FROM vault WHERE kind = ? AND id = ? AND deleted_at < ? RETURNING {VAULT_COLS}"),
                vec![kind.into(), id.into(), before.into()],
            )?
            .to_array::<VaultRow>()?;
        Ok(!gone.is_empty())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn second_run_applies_nothing() {
        assert_eq!(super::pending(0).count(), super::MIGRATIONS.len());
        let last = super::MIGRATIONS.last().unwrap().0;
        assert_eq!(super::pending(last).count(), 0);
    }
}
