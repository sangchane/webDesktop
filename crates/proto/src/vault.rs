//! 보관함(FR-025, 목표 6) — 찾은 기능 목록. 허브는 JSON 한 덩이로 저장하고 여기 꼴 검사만 믿는다.
use crate::{check, id_ok, ErrorType, Validate};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

/// 03 상수 표 — 사진 한 장, 받은 것 하나의 사진 수, 지운 것을 되돌릴 수 있는 날.
pub const VAULT_PIC_MAX: usize = 10 * 1024 * 1024;
pub const VAULT_PICS_MAX: u8 = 10;
pub const VAULT_KEEP_DAYS: i64 = 30;
/// 끝났다는 말이 이만큼 없으면 정리가 도중에 멈춘 것으로 본다(분).
pub const VAULT_RUN_STALE_MIN: i64 = 60;
pub const VAULT_CATS: u8 = 7;
pub const VAULT_STATES: u8 = 4;
const LINE_MAX: usize = 200;
const TEXT_MAX: usize = 4000;
const LIST_MAX: usize = 400;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Applied {
    pub day: String,
    pub places: Vec<String>,
}

/// 최근 한 달에 쓴 횟수 — `n` 이 없으면 `by` 가 그 이유(「세션마다 자동」).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub n: Option<u32>,
    #[serde(default)]
    pub by: String,
}

/// 잰 효과 — `before` 가 없으면 결과만(`max` 중 `after`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Gain {
    pub what: String,
    pub before: Option<f64>,
    pub after: f64,
    pub max: Option<f64>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    /// 같음 / 다름 / 확인 못 함(None).
    pub same: Option<bool>,
    #[serde(default)]
    pub why: String,
}

/// 회사 공개 문서와의 비교.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Compare {
    pub by: String,
    pub title: String,
    pub url: String,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub gap: String,
    #[serde(default)]
    pub advice: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VaultItem {
    #[serde(default)]
    pub id: String,
    /// 쉬운 제목 / 그림에 쓰는 짧은 이름 / 기술 이름(다른 이름은 ` · ` 로).
    pub title: String,
    #[serde(default)]
    pub short: String,
    pub name: String,
    #[serde(default)]
    pub sum: String,
    #[serde(default)]
    pub when: String,
    #[serde(default)]
    pub core: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub url: String,
    pub cat: u8,
    /// 0 하는 중, 1 볼 것, 2 쓰는 중, 3 안 씀.
    pub st: u8,
    /// YYYY-MM-DD.
    pub found: String,
    /// (날, 프로젝트) — Claude 에게 이름을 말한 날. PC 가 채운다. 새것부터.
    #[serde(default)]
    pub ev: Vec<(String, String)>,
    #[serde(default)]
    pub ap: Option<Applied>,
    /// 적용했다가 사라졌으면 그 이유.
    #[serde(default)]
    pub gone: String,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub fx: Option<Gain>,
    /// 만든 사람이 말한 효과(내가 잰 값이 아님).
    #[serde(default)]
    pub say: String,
    /// 체감 1~5, 0 = 안 매김.
    #[serde(default)]
    pub feel: u8,
    #[serde(default)]
    pub cmp: Option<Compare>,
    /// (비슷한 기능 id, 이유).
    #[serde(default)]
    pub near: Vec<(String, String)>,
    /// 사진을 바꾼 시각(ms) — 0 이면 사진 없음. 허브가 쓴다.
    #[serde(default)]
    pub pic: i64,
    #[serde(default)]
    pub deleted: bool,
}

/// 받은 것 — 아직 분석하지 않은 링크·글·캡처.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VaultInbox {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    /// 넣은 시각(ms).
    pub at: i64,
    #[serde(default)]
    pub pics: u8,
    /// 정리하지 못한 까닭 — PC 가 적고, 글을 고치면 지운다.
    #[serde(default)]
    pub err: String,
    #[serde(default)]
    pub deleted: bool,
}

/// 가장 최근의 정리 — PC 가 적는다. 시각은 ms.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub start: i64,
    /// 마지막으로 하나를 마치거나 실패한 때 — 오래 걸리는 정리를 멈춘 것으로 보지 않게.
    pub last: i64,
    /// 0 이면 아직 안 끝남.
    #[serde(default)]
    pub end: i64,
    /// 받은 것에서 정리해 뺀 수.
    #[serde(default)]
    pub done: u32,
}

impl Run {
    /// 끝나지 않은 채 VAULT_RUN_STALE_MIN 동안 나아간 것이 없나.
    pub fn stuck(&self, now_ms: i64) -> bool {
        self.end == 0 && now_ms - self.last >= VAULT_RUN_STALE_MIN * 60_000
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Vault {
    pub items: Vec<VaultItem>,
    pub inbox: Vec<VaultInbox>,
    /// 새 기술을 고르는 방법 전체의 비교.
    #[serde(default)]
    pub all: Option<Compare>,
    #[serde(default)]
    pub run: Option<Run>,
}

fn line(s: &str) -> bool {
    s.chars().count() <= LINE_MAX && !s.chars().any(char::is_control)
}

fn text(s: &str) -> bool {
    s.chars().count() <= TEXT_MAX && !s.chars().any(|c| c.is_control() && !"\n\r\t".contains(c))
}

/// 화면이 href 에 그대로 쓴다 — http(s) 만.
fn url(s: &str) -> bool {
    line(s) && (s.is_empty() || s.starts_with("https://") || s.starts_with("http://"))
}

fn num(s: &str, from: usize, to: usize) -> Option<u32> {
    let p = s.get(from..to)?;
    p.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| p.parse().ok())?
}

/// 「2026-12-24」 → 1970-01-01 부터의 날 수. 없는 날짜면 None.
pub fn days(s: &str) -> Option<i64> {
    let (y, m, d) = (num(s, 0, 4)?, num(s, 5, 7)?, num(s, 8, 10)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    let b = s.as_bytes();
    if s.len() != 10 || b[4] != b'-' || b[7] != b'-' || d == 0 || d > last || y == 0 {
        return None;
    }
    // Howard Hinnant days_from_civil — 3월을 해의 첫 달로 센다.
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * ((i64::from(m) + 9) % 12) + 2) / 5 + i64::from(d) - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

impl Validate for Compare {
    fn validate(&self) -> Result<(), ErrorType> {
        check(
            line(&self.by)
                && line(&self.title)
                && url(&self.url)
                && self.steps.len() <= 20
                && self.steps.iter().all(|s| line(&s.text) && line(&s.why))
                && text(&self.gap)
                && text(&self.advice),
        )
    }
}

impl Validate for VaultItem {
    fn validate(&self) -> Result<(), ErrorType> {
        let fx = self.fx.as_ref().is_none_or(|f| {
            line(&f.what)
                && line(&f.unit)
                && text(&f.note)
                && [Some(f.after), f.before, f.max]
                    .iter()
                    .flatten()
                    .all(|v| v.is_finite() && *v >= 0.0)
        });
        check(
            id_ok(&self.id)
                && [&self.title, &self.name]
                    .iter()
                    .all(|s| line(s) && !s.trim().is_empty())
                && line(&self.short)
                && [
                    &self.sum, &self.when, &self.core, &self.memo, &self.say, &self.gone,
                ]
                .iter()
                .all(|s| text(s))
                && url(&self.url)
                && (1..=VAULT_CATS).contains(&self.cat)
                && self.st < VAULT_STATES
                && days(&self.found).is_some()
                && self.ev.len() <= LIST_MAX
                && self.ev.iter().all(|(d, p)| days(d).is_some() && line(p))
                && self.ap.as_ref().is_none_or(|a| {
                    days(&a.day).is_some()
                        && (1..=20).contains(&a.places.len())
                        && a.places.iter().all(|p| line(p) && !p.is_empty())
                })
                && self.usage.as_ref().is_none_or(|u| line(&u.by))
                && fx
                && self.feel <= 5
                && self.near.len() <= LIST_MAX
                && self.near.iter().all(|(i, w)| id_ok(i) && line(w)),
        )?;
        self.cmp.as_ref().map_or(Ok(()), Validate::validate)
    }
}

impl Validate for VaultInbox {
    fn validate(&self) -> Result<(), ErrorType> {
        check(
            id_ok(&self.id)
                && text(&self.text)
                && text(&self.err)
                && (!self.text.trim().is_empty() || self.pics > 0)
                && self.pics <= VAULT_PICS_MAX,
        )
    }
}

impl Validate for Run {
    fn validate(&self) -> Result<(), ErrorType> {
        check(
            self.start > 0 && self.last >= self.start && (self.end == 0 || self.end >= self.start),
        )
    }
}

/// 바뀐 칸만 덮는다 — 폰이 상태를, PC 가 횟수를 동시에 고쳐도 서로 지우지 않게.
pub fn merge<T: DeserializeOwned + Validate>(old: Value, patch: Value) -> Result<T, ErrorType> {
    let (Value::Object(mut o), Value::Object(p)) = (old, patch) else {
        return Err(ErrorType::BadRequest);
    };
    o.extend(p);
    let v: T = serde_json::from_value(Value::Object(o)).map_err(|_| ErrorType::BadRequest)?;
    v.validate()?;
    Ok(v)
}

/// 앞 바이트로 본 그림 종류 — 이 밖의 파일은 받지 않는다(SVG·HTML 이 같은 주소에서 열리지 않게).
pub fn image_type(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item() -> Value {
        json!({ "id": "im-not-ai", "title": "한국어 다듬기", "name": "im-not-ai", "cat": 5, "st": 1, "found": "2026-12-23" })
    }

    #[test]
    fn merge_keeps_other_fields_and_rejects_bad_values() {
        let a: VaultItem = merge(item(), json!({ "memo": "좋음\n둘째 줄", "feel": 4 })).unwrap();
        let b: VaultItem = merge(serde_json::to_value(&a).unwrap(), json!({ "st": 2 })).unwrap();
        assert_eq!((b.st, b.feel, b.memo.as_str()), (2, 4, "좋음\n둘째 줄"));
        for bad in [
            json!({ "url": "javascript:alert(1)" }),
            json!({ "cat": 8 }),
            json!({ "st": 4 }),
            json!({ "feel": 6 }),
            json!({ "title": " " }),
            json!({ "found": "2026-02-29" }),
            json!({ "ap": { "day": "2026-12-01", "places": [] } }),
            json!({ "id": "../x" }),
            json!([1]),
        ] {
            assert!(merge::<VaultItem>(item(), bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn days_match_calendar() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(days("2000-03-01"), Some(11_017));
        assert_eq!(days("2026-12-24"), Some(20_811));
        assert_eq!(days("2028-02-29").unwrap() + 1, days("2028-03-01").unwrap());
        for bad in [
            "2026-13-01",
            "2026-1-01",
            "2026-00-10",
            "가나다",
            "2026/12/24",
        ] {
            assert_eq!(days(bad), None, "{bad}");
        }
    }

    #[test]
    fn run_ends_after_start_and_gets_stuck() {
        let run: Run = merge(json!({}), json!({ "start": 500, "last": 1000 })).unwrap();
        let late = 1000 + VAULT_RUN_STALE_MIN * 60_000;
        assert!(!run.stuck(late - 1) && run.stuck(late));
        let old = serde_json::to_value(&run).unwrap();
        let end: Run = merge(old.clone(), json!({ "end": 2000, "done": 3 })).unwrap();
        assert!(!end.stuck(late) && end.done == 3);
        for bad in [
            json!({ "end": 499 }),
            json!({ "done": -1 }),
            json!({ "start": 0 }),
        ] {
            assert!(merge::<Run>(old.clone(), bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn inbox_needs_text_or_picture() {
        let m = |v| merge::<VaultInbox>(json!({ "id": "a", "at": 1 }), v);
        assert!(m(json!({})).is_err());
        assert!(m(json!({ "pics": 2 })).is_ok());
        assert!(m(json!({ "text": "https://x" })).is_ok());
        assert_eq!(image_type(b"<svg xmlns"), None);
    }
}
