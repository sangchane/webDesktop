//! 보관함 찾기·필터·정렬·날짜 말 — 순수 함수(오늘은 인자로).
use proto::vault::{days, VaultItem};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Facet {
    Applied,
    Effect,
    Project,
    Asked,
    Age,
}

pub const FACETS: [(Facet, &str); 5] = [
    (Facet::Applied, "적용 여부"),
    (Facet::Effect, "효과"),
    (Facet::Project, "프로젝트"),
    (Facet::Asked, "Claude에게 요청한 적"),
    (Facet::Age, "찾은 때"),
];

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Sort {
    #[default]
    Work,
    Found,
    Name,
}

impl From<&String> for Sort {
    fn from(s: &String) -> Self {
        match s.as_str() {
            "found" => Self::Found,
            "name" => Self::Name,
            _ => Self::Work,
        }
    }
}

/// 개수를 셀 때 자기 자신은 빼고 거른다.
#[derive(Clone, Copy, PartialEq)]
pub enum Skip {
    None,
    Cat,
    State,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Query {
    pub cat: u8,
    pub st: Option<u8>,
    pub text: String,
    pub sort: Sort,
    pub facets: Vec<(Facet, String)>,
}

pub fn applied(i: &VaultItem) -> &'static str {
    match (&i.ap, i.gone.is_empty()) {
        (None, _) => "적용 안 함",
        (Some(_), true) => "적용함",
        (Some(_), false) => "사라짐",
    }
}

/// 필터에 보일 값 — 프로젝트는 자료에서 모은다.
pub fn choices(f: Facet, items: &[VaultItem]) -> Vec<String> {
    let own = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
    match f {
        Facet::Applied => own(&["적용함", "사라짐", "적용 안 함"]),
        Facet::Effect => own(&["잰 것", "안 잰 것"]),
        Facet::Asked => own(&["요청함", "요청 안 함"]),
        Facet::Age => own(&["최근 7일", "최근 30일", "30일 넘음"]),
        Facet::Project => {
            let mut v: Vec<String> = items
                .iter()
                .flat_map(|i| i.ev.iter().map(|e| e.1.clone()))
                .collect();
            v.sort();
            v.dedup();
            v
        }
    }
}

fn holds(i: &VaultItem, f: Facet, v: &str, today: i64) -> bool {
    match f {
        Facet::Applied => applied(i) == v,
        Facet::Effect => i.fx.is_some() == (v == "잰 것"),
        Facet::Project => i.ev.iter().any(|e| e.1 == v),
        Facet::Asked => i.ev.is_empty() == (v == "요청 안 함"),
        Facet::Age => {
            let n = ago(&i.found, today);
            match v {
                "최근 7일" => n <= 7,
                "최근 30일" => n <= 30,
                _ => n > 30,
            }
        }
    }
}

impl Query {
    pub fn toggle(&mut self, f: Facet, v: &str) {
        let n = self.facets.len();
        self.facets.retain(|(g, w)| !(*g == f && w == v));
        if self.facets.len() == n {
            self.facets.push((f, v.into()));
        }
    }

    pub fn clear(&mut self) {
        *self = Self {
            sort: self.sort,
            ..Self::default()
        };
    }

    pub fn narrowed(&self) -> bool {
        self.cat != 0
            || self.st.is_some()
            || !self.text.trim().is_empty()
            || !self.facets.is_empty()
    }

    fn matches(&self, i: &VaultItem, today: i64, skip: Skip) -> bool {
        let text = || {
            let all = [&i.title, &i.name, &i.sum, &i.when, &i.memo, &i.core]
                .map(|s| s.to_lowercase())
                .join("\n");
            self.text
                .to_lowercase()
                .split_whitespace()
                .all(|w| all.contains(w))
        };
        (skip == Skip::Cat || self.cat == 0 || i.cat == self.cat)
            && (skip == Skip::State || self.st.is_none_or(|s| i.st == s))
            // 한 묶음 안에서는 하나라도, 묶음끼리는 모두.
            && FACETS.iter().all(|(f, _)| {
                let mut own = self.facets.iter().filter(|(g, _)| g == f).peekable();
                own.peek().is_none() || own.any(|(_, v)| holds(i, *f, v, today))
            })
            && text()
    }

    pub fn run(&self, items: &[VaultItem], today: i64, skip: Skip) -> Vec<VaultItem> {
        let mut v: Vec<VaultItem> = items
            .iter()
            .filter(|i| self.matches(i, today, skip))
            .cloned()
            .collect();
        let last = |i: &VaultItem| i.ev.first().map(|e| e.0.clone());
        match self.sort {
            Sort::Work => {
                v.sort_by(|a, b| (last(b), &b.found, &a.title).cmp(&(last(a), &a.found, &b.title)))
            }
            Sort::Found => v.sort_by(|a, b| (&b.found, &a.title).cmp(&(&a.found, &b.title))),
            Sort::Name => v.sort_by(|a, b| a.title.cmp(&b.title)),
        }
        v
    }
}

/// 찾는 말의 바이트 자리 — 소문자로 바꾸면 길이가 달라지는 글자는 칠하지 않는다.
pub fn find(s: &str, q: &str) -> Option<(usize, usize)> {
    let q = q.trim().to_lowercase();
    let low = s.to_lowercase();
    if q.is_empty() || low.len() != s.len() {
        return None;
    }
    let a = low.find(&q)?;
    let b = a + q.len();
    (s.is_char_boundary(a) && s.is_char_boundary(b)).then_some((a, b))
}

pub fn ago(day: &str, today: i64) -> i64 {
    days(day).map_or(0, |d| today - d)
}

/// 「오늘」「어제」「11월 3일」, 한 해가 다르면 해까지.
pub fn day_text(day: &str, today: i64) -> String {
    match ago(day, today) {
        0 => return "오늘".into(),
        1 => return "어제".into(),
        _ => {}
    }
    let p: Vec<u32> = day.split('-').filter_map(|p| p.parse().ok()).collect();
    let [y, m, d] = p[..] else {
        return day.into();
    };
    if ago(&format!("{y:04}-01-01"), today) > 366 {
        format!("{y}년 {m}월 {d}일")
    } else {
        format!("{m}월 {d}일")
    }
}

pub fn weekday(day: &str) -> &'static str {
    const W: [&str; 7] = [
        "일요일",
        "월요일",
        "화요일",
        "수요일",
        "목요일",
        "금요일",
        "토요일",
    ];
    days(day).map_or("", |d| W[(d + 4).rem_euclid(7) as usize])
}

type Places = Vec<(String, Vec<usize>)>;

/// 날(새것부터) → 프로젝트 → 기능 차례.
pub fn by_day(items: &[VaultItem]) -> Vec<(String, Places)> {
    let mut m: BTreeMap<&str, BTreeMap<&str, Vec<usize>>> = BTreeMap::new();
    for (k, i) in items.iter().enumerate() {
        for (d, p) in &i.ev {
            m.entry(d).or_default().entry(p).or_default().push(k);
        }
    }
    m.into_iter()
        .rev()
        .map(|(d, p)| {
            (
                d.into(),
                p.into_iter().map(|(p, v)| (p.into(), v)).collect(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proto::vault::Applied;

    fn it(id: &str, cat: u8, found: &str, ev: &[(&str, &str)]) -> VaultItem {
        VaultItem {
            id: id.into(),
            title: format!("{id} 제목"),
            name: id.into(),
            cat,
            found: found.into(),
            ev: ev.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect(),
            ..VaultItem::default()
        }
    }

    #[test]
    fn filters_or_inside_and_across() {
        let today = days("2026-12-24").unwrap();
        let mut a = it("Archify", 3, "2026-12-20", &[("2026-12-22", "WebDesktop")]);
        a.ap = Some(Applied {
            day: "2026-12-21".into(),
            places: vec!["WebDesktop".into()],
        });
        let mut b = it("beta", 1, "2026-10-01", &[("2026-12-23", "dev")]);
        b.memo = "ARCHIFY 비슷".into();
        let v = vec![a, b, it("gamma", 1, "2026-12-24", &[])];
        let ids = |q: &Query, s| {
            q.run(&v, today, s)
                .into_iter()
                .map(|i| i.id)
                .collect::<Vec<_>>()
        };
        let mut q = Query::default();
        assert_eq!(
            ids(&q, Skip::None),
            ["beta", "Archify", "gamma"],
            "최근 요청순"
        );
        q.text = "archify".into();
        assert_eq!(
            ids(&q, Skip::None),
            ["beta", "Archify"],
            "메모까지, 대소문자 없이"
        );
        q.toggle(Facet::Applied, "적용함");
        assert_eq!(ids(&q, Skip::None), ["Archify"]);
        q.toggle(Facet::Applied, "적용 안 함");
        assert_eq!(ids(&q, Skip::None).len(), 2, "한 묶음은 하나라도");
        q.toggle(Facet::Age, "30일 넘음");
        assert_eq!(ids(&q, Skip::None), ["beta"], "묶음끼리는 모두");
        q.cat = 3;
        assert!(ids(&q, Skip::None).is_empty());
        assert_eq!(ids(&q, Skip::Cat), ["beta"]);
        q.clear();
        assert!(!q.narrowed());
    }

    #[test]
    fn day_words() {
        let t = days("2026-12-24").unwrap();
        assert_eq!(day_text("2026-12-24", t), "오늘");
        assert_eq!(day_text("2026-12-23", t), "어제");
        assert_eq!(day_text("2026-09-04", t), "9월 4일");
        assert_eq!(day_text("2025-09-04", t), "2025년 9월 4일");
        assert_eq!(
            day_text("2026-12-30", days("2027-01-02").unwrap()),
            "12월 30일"
        );
        assert_eq!(weekday("2026-12-24"), "목요일");
        assert_eq!(find("구조 Archify", "archify"), Some((7, 14)));
        assert_eq!(find("İx", "x"), None);
    }

    #[test]
    fn groups_by_day_then_place() {
        let v = vec![
            it(
                "a",
                1,
                "2026-12-01",
                &[("2026-12-02", "x"), ("2026-12-01", "x")],
            ),
            it("b", 1, "2026-12-01", &[("2026-12-02", "x")]),
        ];
        let g = by_day(&v);
        assert_eq!(g[0], ("2026-12-02".into(), vec![("x".into(), vec![0, 1])]));
        assert_eq!(g.len(), 2);
    }
}
