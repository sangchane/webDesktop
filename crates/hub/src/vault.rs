//! 보관함(FR-025) 입구 — 목록·부분 고치기·사진. 웹앱은 /api/vault(Access), PC 의 정리 도구는 /agent/vault(열쇠)로 같은 길을 쓴다.
use crate::entry::{internal, log, Hub};
use proto::vault::{
    image_type, merge, Compare, Run, Vault, VaultInbox, VaultItem, VAULT_KEEP_DAYS, VAULT_PICS_MAX,
    VAULT_PIC_MAX,
};
use proto::{id_ok, ErrorType, WS_MSG_MAX_BYTES};
use serde_json::{json, Value};
use worker::*;

type Res<T> = std::result::Result<T, ErrorType>;

/// 줄 하나를 고친다 — (저장할 JSON, 지운 줄인가).
fn apply(kind: &str, id: &str, old: Option<&str>, patch: &str) -> Res<(Value, bool)> {
    let old = match old {
        Some(s) => serde_json::from_str(s).map_err(|_| ErrorType::Internal)?,
        None => json!({}),
    };
    let mut patch: Value = serde_json::from_str(patch).map_err(|_| ErrorType::BadRequest)?;
    let p = patch.as_object_mut().ok_or(ErrorType::BadRequest)?;
    // 지운 줄에 모르고 덮으면 200 을 받고도 안 보이다 30일 뒤 없어진다 — 되살리겠다고 밝힐 때만.
    if old["deleted"] == true && !p.contains_key("deleted") {
        return Err(ErrorType::NotFound);
    }
    // 사진 시각은 사진을 받은 허브만 쓴다.
    p.remove("pic");
    if kind != "meta" {
        p.insert("id".into(), id.into());
    }
    let (v, deleted) = match kind {
        "item" => {
            let v: VaultItem = merge(old, patch)?;
            (serde_json::to_value(&v), v.deleted)
        }
        "inbox" => {
            let v: VaultInbox = merge(old, patch)?;
            (serde_json::to_value(&v), v.deleted)
        }
        "meta" if id == "all" => {
            let v: Compare = merge(old, patch)?;
            (serde_json::to_value(&v), false)
        }
        "meta" if id == "run" => {
            let v: Run = merge(old, patch)?;
            (serde_json::to_value(&v), false)
        }
        _ => return Err(ErrorType::NotFound),
    };
    Ok((v.map_err(|_| ErrorType::Internal)?, deleted))
}

/// 사진 자리 — 목록은 한 장(0), 받은 것은 VAULT_PICS_MAX 장까지.
fn pic_key(kind: &str, id: &str, n: &str) -> Res<String> {
    let n: u8 = n.parse().map_err(|_| ErrorType::NotFound)?;
    let max = match kind {
        "item" => 1,
        "inbox" => VAULT_PICS_MAX,
        _ => 0,
    };
    if n >= max || !id_ok(id) {
        return Err(ErrorType::NotFound);
    }
    Ok(format!("{kind}/{id}/{n}"))
}

fn length(req: &Request, max: usize) -> Res<()> {
    let len = req.headers().get("content-length").ok().flatten();
    match len.and_then(|v| v.parse::<usize>().ok()) {
        None => Err(ErrorType::BadRequest),
        Some(n) if n > max => Err(ErrorType::TooLarge),
        Some(_) => Ok(()),
    }
}

impl Hub {
    /// `path` 는 `/api/vault`·`/agent/vault` 를 뗀 나머지. 로그인 확인은 route 가 끝냈다.
    pub(crate) async fn vault(&self, mut req: Request, path: &str, now_ms: i64) -> Res<Response> {
        let parts: Vec<&str> = path.split('/').skip(1).collect();
        match (req.method(), parts.as_slice()) {
            (Method::Get, []) => {
                // 치우기가 실패해도 목록은 준다 — 남은 줄은 다음에 다시.
                if self.vault_purge(now_ms).await.is_err() {
                    log("error", "vault.purge_failed", json!({}));
                }
                self.vault_list()
            }
            (Method::Patch, [kind, id]) if id_ok(id) => {
                length(&req, WS_MSG_MAX_BYTES)?;
                let body = req.text().await.map_err(|_| ErrorType::BadRequest)?;
                let old = self.store.vault_get(kind, id).map_err(internal)?;
                let (v, deleted) = apply(kind, id, old.as_ref().map(|r| r.data.as_str()), &body)?;
                let at = match (deleted, old.and_then(|r| r.deleted_at)) {
                    (false, _) => None,
                    (true, was) => Some(was.unwrap_or(now_ms)),
                };
                self.store
                    .vault_put(kind, id, &v.to_string(), now_ms, at)
                    .map_err(internal)?;
                Response::from_json(&v).map_err(internal)
            }
            (Method::Put, ["pic", kind, id, n]) => {
                let key = pic_key(kind, id, n)?;
                length(&req, VAULT_PIC_MAX)?;
                let item = *kind == "item";
                if item && self.store.vault_get(kind, id).map_err(internal)?.is_none() {
                    return Err(ErrorType::NotFound);
                }
                let bytes = req.bytes().await.map_err(|_| ErrorType::BadRequest)?;
                if bytes.len() > VAULT_PIC_MAX {
                    return Err(ErrorType::TooLarge);
                }
                image_type(&bytes).ok_or(ErrorType::BadRequest)?;
                self.bucket()?
                    .put(&key, bytes)
                    .execute()
                    .await
                    .map_err(internal)?;
                if item {
                    self.store.vault_pic(id, now_ms).map_err(internal)?;
                }
                Response::from_json(&json!({ "pic": now_ms })).map_err(internal)
            }
            (Method::Get, ["pic", kind, id, n]) => {
                let key = pic_key(kind, id, n)?;
                let obj = self.bucket()?.get(&key).execute().await.map_err(internal)?;
                let body = obj
                    .as_ref()
                    .and_then(Object::body)
                    .ok_or(ErrorType::NotFound)?;
                let bytes = body.bytes().await.map_err(internal)?;
                let kind = image_type(&bytes).ok_or(ErrorType::NotFound)?;
                let mut res = Response::from_bytes(bytes).map_err(internal)?;
                let h = res.headers_mut();
                for (k, v) in [
                    ("content-type", kind),
                    ("x-content-type-options", "nosniff"),
                    // 주소에 사진 시각(?v=)이 붙으므로 오래 둔다. 본인 브라우저에만.
                    ("cache-control", "private, max-age=31536000, immutable"),
                ] {
                    h.set(k, v).map_err(internal)?;
                }
                Ok(res)
            }
            _ => Err(ErrorType::NotFound),
        }
    }

    fn bucket(&self) -> Res<Bucket> {
        self.env.bucket("VAULT").map_err(internal)
    }

    // shortcut: 전부 한 번에 준다(한 줄 약 3KB), 1천 개를 넘으면 나눠 받기.
    fn vault_list(&self) -> Res<Response> {
        let mut out = Vault::default();
        for r in self.store.vault_all().map_err(internal)? {
            let bad = |e: serde_json::Error| internal(e.to_string().into());
            match (r.kind.as_str(), r.id.as_str()) {
                ("item", _) => out.items.push(serde_json::from_str(&r.data).map_err(bad)?),
                ("inbox", _) => out.inbox.push(serde_json::from_str(&r.data).map_err(bad)?),
                (_, "run") => out.run = Some(serde_json::from_str(&r.data).map_err(bad)?),
                _ => out.all = Some(serde_json::from_str(&r.data).map_err(bad)?),
            }
        }
        let mut res = Response::from_json(&out).map_err(internal)?;
        res.headers_mut()
            .set("cache-control", "no-store")
            .map_err(internal)?;
        Ok(res)
    }

    /// 지운 지 VAULT_KEEP_DAYS 지난 줄과 사진을 없앤다. 줄을 조건부로 먼저 — 그 사이 되돌린 것의 사진을 지우지 않게.
    async fn vault_purge(&self, now_ms: i64) -> Res<()> {
        let before = now_ms - VAULT_KEEP_DAYS * 86_400_000;
        for r in self.store.vault_expired(before).map_err(internal)? {
            if !self
                .store
                .vault_drop(&r.kind, &r.id, before)
                .map_err(internal)?
            {
                continue;
            }
            let n = if r.kind == "inbox" { VAULT_PICS_MAX } else { 1 };
            for i in 0..n {
                let key = format!("{}/{}/{i}", r.kind, r.id);
                self.bucket()?.delete(key).await.map_err(internal)?;
            }
            log("info", "vault.purged", json!({ "kind": r.kind }));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_creates_then_changes_only_given_fields() {
        let new = r#"{"title":"제목","name":"x","cat":1,"st":1,"found":"2026-12-24","pic":5}"#;
        let (v, del) = apply("item", "x", None, new).unwrap();
        assert_eq!(
            (v["id"].as_str(), v["pic"].as_i64(), del),
            (Some("x"), Some(0), false)
        );
        let (v, del) = apply(
            "item",
            "x",
            Some(&v.to_string()),
            r#"{"deleted":true,"id":"y"}"#,
        )
        .unwrap();
        assert_eq!(
            (v["id"].as_str(), v["title"].as_str(), del),
            (Some("x"), Some("제목"), true)
        );
        let gone = v.to_string();
        assert_eq!(
            apply("item", "x", Some(&gone), r#"{"st":2}"#),
            Err(ErrorType::NotFound),
            "지운 줄에 모르고 덮지 않는다"
        );
        assert!(
            !apply("item", "x", Some(&gone), r#"{"st":2,"deleted":false}"#)
                .unwrap()
                .1
        );
        assert_eq!(
            apply("item", "z", None, r#"{"st":2}"#),
            Err(ErrorType::BadRequest)
        );
        assert_eq!(apply("other", "z", None, "{}"), Err(ErrorType::NotFound));
    }

    #[test]
    fn pic_keys_stay_in_their_place() {
        assert_eq!(pic_key("inbox", "a", "9").unwrap(), "inbox/a/9");
        for (k, i, n) in [
            ("item", "a", "1"),
            ("inbox", "a", "10"),
            ("meta", "a", "0"),
            ("item", "..", "0"),
        ] {
            assert!(pic_key(k, i, n).is_err());
        }
    }
}
