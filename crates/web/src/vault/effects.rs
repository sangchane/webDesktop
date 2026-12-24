//! 효과 보기 — 찾은 것 중 얼마나 적용했고, 효과를 쟀고, 무엇을 손볼지.
use super::{query, thumb, V};
use crate::ui::{ic, icon};
use leptos::prelude::*;
use proto::vault::{Compare, Gain, Step, Usage, VaultItem};

/// 「볼 것」으로 이만큼 묵으면 손볼 것에 올린다.
const STALE_DAYS: i64 = 30;
const STALE_SHOW: usize = 3;
const MONTHS: usize = 6;

pub fn usage_text(u: Option<&Usage>) -> String {
    match u {
        None => String::new(),
        Some(Usage { n: None, by }) => by.clone(),
        Some(Usage { n: Some(n), by }) if by.is_empty() => format!("{n}번"),
        Some(Usage { n: Some(n), by }) => format!("{by} {n}번"),
    }
}

pub fn effect_text(f: &Gain) -> String {
    let u = &f.unit;
    match (f.before, f.max) {
        (Some(a), _) => format!("{a} → {}{u}", f.after),
        (None, Some(m)) => format!("{m}{u} 중 {}{u}", f.after),
        (None, None) => format!("{}{u}", f.after),
    }
}

pub fn same(c: &Compare) -> usize {
    c.steps.iter().filter(|s| s.same == Some(true)).count()
}

pub fn step(s: &Step) -> impl IntoView {
    let (path, word) = match s.same {
        Some(true) => (icon::RING_OK, "같음"),
        Some(false) => (icon::RING_NO, "다름"),
        None => (icon::RING, "확인 못 함"),
    };
    view! {
        <li class:c1=s.same == Some(true)>{ic(path, 20)}
            <span>{s.text.clone()}{(!s.why.is_empty()).then(|| view! { <small>{s.why.clone()}</small> })}</span><span>{word}</span></li>
    }
}

/// 이번 달까지 이어진 여섯 달의 (달, 적용한 수).
fn months(items: &[VaultItem], today: &str) -> Vec<(u32, usize)> {
    let n = |s: &str| -> Option<i64> {
        Some(s.get(..4)?.parse::<i64>().ok()? * 12 + s.get(5..7)?.parse::<i64>().ok()? - 1)
    };
    let Some(now) = n(today) else { return vec![] };
    (0..MONTHS as i64)
        .rev()
        .map(|k| now - k)
        .map(|m| {
            let c = items
                .iter()
                .filter(|i| i.ap.as_ref().and_then(|a| n(&a.day)) == Some(m))
                .count();
            (m.rem_euclid(12) as u32 + 1, c)
        })
        .collect()
}

fn headline(n: usize, now: usize, fx: usize) -> String {
    match (n, now) {
        (0, _) => "아직 찾은 것이 없습니다.".into(),
        (_, 0) => format!("찾은 {n}개 중 지금 쓰는 것이 없습니다."),
        _ if fx == 0 => format!("찾은 {n}개 중 {now}개를 쓰고 있습니다. 효과를 잰 것은 없습니다."),
        _ if fx < now => format!("찾은 {n}개 중 {now}개를 쓰고 있습니다. 효과를 잰 것은 {fx}개뿐이라, 나머지는 도움이 되는지 아직 모릅니다."),
        _ => format!("찾은 {n}개 중 {now}개를 쓰고 있습니다. 효과를 {fx}개 쟀습니다."),
    }
}

fn todo(v: V, i: &VaultItem, tag: String, why: String) -> impl IntoView {
    let id = i.id.clone();
    view! {
        <li><button data-item=i.id.clone() on:click=move |_| v.open(&id)>{thumb(i)}
            <span class="t"><b>{i.title.clone()}</b><small>{why}</small></span><span class="m">{tag}</span></button></li>
    }
}

pub fn view(v: V, items: Vec<VaultItem>) -> AnyView {
    let mut ap: Vec<_> = items.iter().filter(|i| i.ap.is_some()).cloned().collect();
    let now = ap.iter().filter(|i| i.gone.is_empty()).count();
    let fx = items.iter().filter(|i| i.fx.is_some()).count();
    let feel = items.iter().filter(|i| i.feel > 0).count();
    let n = items.len();
    let bar = |t: &'static str, c: usize, on: bool| {
        view! {
            <li><span>{t}</span><span class="trk"><i class:v=on style=format!("width: {:.0}%", c as f64 / n.max(1) as f64 * 100.0)></i></span><span class="num">{c}"개"</span></li>
        }
    };
    let gone: Vec<_> = ap
        .iter()
        .filter(|i| !i.gone.is_empty())
        .map(|i| todo(v, i, "사라짐".into(), i.gone.clone()))
        .collect();
    let idle: Vec<_> = ap
        .iter()
        .filter(|i| i.gone.is_empty() && i.usage.as_ref().is_some_and(|u| u.n == Some(0)))
        .map(|i| {
            todo(
                v,
                i,
                "안 씀".into(),
                "적용했지만 최근 한 달 동안 0번 썼습니다".into(),
            )
        })
        .collect();
    let mut wait: Vec<_> = items
        .iter()
        .filter(|i| i.st == 1 && query::ago(&i.found, v.today) >= STALE_DAYS)
        .collect();
    wait.sort_by(|a, b| a.found.cmp(&b.found));
    let wait: Vec<_> = wait
        .into_iter()
        .take(STALE_SHOW)
        .map(|i| {
            todo(
                v,
                i,
                format!("{}일째", query::ago(&i.found, v.today)),
                "찾아 두고 아직 정하지 않았습니다".into(),
            )
        })
        .collect();
    let any = !(gone.is_empty() && idle.is_empty() && wait.is_empty());
    let ms = months(&items, &super::today());
    let top = ms.iter().map(|m| m.1).max().unwrap_or(0).max(1) as f64;
    ap.sort_by_key(|i| {
        let used = i.usage.as_ref().and_then(|u| u.n).map_or(-1, i64::from);
        (i.fx.is_none(), std::cmp::Reverse(used))
    });
    let q = |t: &'static str| view! { <span class="q">{t}</span> }.into_any();
    let rows = ap
        .iter()
        .map(|i| {
            let id = i.id.clone();
            let a = i.ap.clone().unwrap_or_default();
            let used = usage_text(i.usage.as_ref());
            view! {
                <tr>
                    <td><button data-item=i.id.clone() on:click=move |_| v.open(&id)>{i.title.clone()}</button><small>{format!("{}, {} 적용", i.name, query::day_text(&a.day, v.today))}</small></td>
                    <td data-l="적용한 곳">{a.places.join(", ")}{(!i.gone.is_empty()).then(|| view! { <small>"지금은 사라짐"</small> })}</td>
                    <td data-l="최근 한 달" class="num">{if used.is_empty() { q("없음") } else { used.into_any() }}</td>
                    <td data-l="잰 효과" class="num">{match &i.fx { Some(f) => view! { {effect_text(f)}<small>{f.what.clone()}</small> }.into_any(), None => q("아직 안 잼") }}</td>
                    <td data-l="체감" class="num">{if i.feel > 0 { format!("{} / 5", i.feel).into_any() } else { q("안 매김") }}</td>
                    <td data-l="글로벌 방식" class="num">{match &i.cmp { Some(c) => view! { {format!("{}개 중 {}개 같음", c.steps.len(), same(c))}<small>{c.by.clone()}</small> }.into_any(), None => q("못 찾음") }}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <p class="sum">{headline(n, now, fx)}</p>
        <ul class="bars">{bar("찾음", n, false)}{bar("적용해 봄", ap.len(), false)}{bar("지금 적용됨", now, true)}{bar("효과를 잼", fx, true)}{bar("체감 점수", feel, true)}</ul>
        {any.then(|| view! { <section class="blk"><h2>"손볼 것"</h2><ul class="todo">{gone}{idle}{wait}</ul></section> })}
        {(!ap.is_empty()).then(|| view! {
            <section class="blk"><h2>"달마다 적용한 수"</h2><div class="mon">
                {ms.into_iter().map(|(m, c)| view! { <div><b class="num">{c}"개"</b><i style=format!("height: {:.0}px", c as f64 / top * 88.0 + 4.0)></i><span class="m">{m}"월"</span></div> }).collect_view()}
            </div></section>
            <section class="blk"><h2>"적용한 것의 효과"</h2><table class="eff">
                <thead><tr><th>"기능"</th><th>"적용한 곳"</th><th>"최근 한 달"</th><th>"잰 효과"</th><th>"체감"</th><th>"글로벌 방식"</th></tr></thead>
                <tbody>{rows}</tbody></table></section>
        })}
        {v.data.with(|d| d.all.clone()).map(|c| view! {
            <section class="blk"><h2>"글로벌 기업은 새 기술을 이렇게 고릅니다"</h2>
                <p class="m">{format!("{} {}. {}가지 중 {}가지가 같습니다. 같음과 다름은 Claude의 판단입니다.", c.by, c.title, c.steps.len(), same(&c))}</p>
                <div class="box" style="margin-top: 12px"><ul class="cmp">{c.steps.iter().map(step).collect_view()}</ul>
                    <a href=c.url.clone() target="_blank" rel="noopener">{format!("{} 원문", c.by)}</a></div></section>
        })}
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proto::vault::Applied;

    #[test]
    fn six_months_across_new_year() {
        let i = |d: &str| VaultItem {
            ap: Some(Applied {
                day: d.into(),
                places: vec![],
            }),
            ..VaultItem::default()
        };
        let m = months(
            &[i("2026-12-31"), i("2027-01-01"), i("2026-07-31")],
            "2027-01-05",
        );
        assert_eq!(m, [(8, 0), (9, 0), (10, 0), (11, 0), (12, 1), (1, 1)]);
    }

    #[test]
    fn words() {
        let f = Gain {
            what: "x".into(),
            before: Some(13.0),
            after: 20.0,
            max: Some(20.0),
            unit: "개".into(),
            note: String::new(),
        };
        assert_eq!(effect_text(&f), "13 → 20개");
        assert_eq!(effect_text(&Gain { before: None, ..f }), "20개 중 20개");
        assert!(headline(28, 10, 3).contains("3개뿐"));
    }
}
