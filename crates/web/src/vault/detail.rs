//! 자세히 — 요약, 상태, 적용과 효과, 글로벌 방식과 비교, 연결, 기록, 메모.
use super::effects::{same, step, usage_text};
use super::sheets::Sheet;
use super::{chip, query, thumb, Tab, CATS, STATES, V};
use crate::ui::{ic, icon, os_class, tile, toast, toast_act};
use crate::{api, panel, Load};
use leptos::prelude::*;
use proto::vault::{Gain, Vault, VaultItem};
use proto::PanelAction;
use serde_json::json;

#[component]
pub fn Detail(v: V) -> impl IntoView {
    let back = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if v.shown.get() {
            if let Some(b) = back.get() {
                let _ = b.focus();
            }
        }
    });
    // 고른 것이 바뀔 때만 통째로 다시 그린다 — 적던 메모·효과 칸이 다른 칸을 고칠 때 지워지지 않게.
    let id = Memo::new(move |_| {
        // 저장 못 한 값이 남은 채 목록을 못 받았으면 보이지 않는다.
        let id = v.sel.get().filter(|_| v.load.get() == Load::Ready)?;
        v.item(&id).filter(|i| !i.deleted).map(|i| i.id)
    });
    move || {
        id.get().map(|id| {
            let item = Memo::new(move |_| v.item(&id).unwrap_or_default());
            body(v, item, back)
        })
    }
}

fn body(v: V, item: Memo<VaultItem>, back: NodeRef<leptos::html::Button>) -> impl IntoView {
    let id = item.with_untracked(|i| i.id.clone());
    let sv = StoredValue::new(id.clone());
    let patch = move |p| sv.with_value(|id| v.patch(id, p));
    let cat = Memo::new(move |_| item.with(|i| i.cat));
    let title = move || item.with_untracked(|i| i.title.clone());
    view! {
        <div class="vbar">
            <button class="ico" aria-label="목록으로" node_ref=back on:click=move |_| v.shown.set(false)>{ic(icon::BACK, 24)}</button>
            <button class="btn" on:click=move |_| v.sheet.set(Some(Sheet::Edit(sv.get_value())))>{ic(icon::PEN, 20)}"고치기"</button>
            <button class="btn del" on:click=move |_| v.delete(&item.get_untracked())>{ic(icon::TRASH, 20)}"지우기"</button>
        </div>
        {move || item.with(|i| view! {
            <div class="hd"><div><h2>{i.title.clone()}</h2><p class="m">{i.name.clone()}</p></div>{thumb(i)}</div>
            {(!i.sum.is_empty() || !i.when.is_empty()).then(|| view! {
                <div class="gist">
                    {(!i.sum.is_empty()).then(|| view! { <p>{i.sum.clone()}</p> })}
                    {(!i.when.is_empty()).then(|| view! { <p><span>"이럴 때"</span>" "{i.when.clone()}</p> })}
                </div>
            })}
        })}
        <div class="four" role="group" aria-label="상태 바꾸기">
            {STATES.iter().enumerate().map(|(k, (name, path))| view! {
                <button aria-pressed=move || item.with(|i| i.st as usize == k).to_string() on:click=move |_| {
                    let old = item.with_untracked(|i| i.st);
                    if old as usize != k && patch(json!({ "st": k })) {
                        toast_act(v.st.toast, format!("{}: {name}", title()), "되돌리기", {
                            let id = sv.get_value();
                            move || { v.patch(&id, json!({ "st": old })); }
                        });
                    }
                }>{ic(path, 20)}{*name}</button>
            }).collect_view()}
        </div>
        {effect_box(v, item)}
        {move || item.with(compare)}
        {move || links(v, item.get())}
        {send_box(v, item)}
        <div class="sec"><h3>"기록"</h3><ul class="log">
            {move || item.with(|i| i.ev.iter().map(|(d, p)| view! {
                <li><time datetime=d.clone()>{query::day_text(d, v.today)}</time><span>{p.clone()}"에서 요청"</span></li>
            }).collect_view())}
            {move || item.with(|i| i.ap.as_ref().map(|a| view! {
                <li><time datetime=a.day.clone()>{query::day_text(&a.day, v.today)}</time><span>{a.places.join(", ")}"에 적용"</span></li>
            }))}
            {move || item.with(|i| view! { <li><time datetime=i.found.clone()>{query::day_text(&i.found, v.today)}</time><span>"찾음"</span></li> })}
        </ul></div>
        <div class="sec"><h3><label for="memo">"메모"</label></h3>
            {memo_box(v, item)}</div>
        {move || item.with(|i| (!i.core.is_empty()).then(|| view! { <div class="sec"><h3>"게시물 요점"</h3><p>{i.core.clone()}</p></div> }))}
        <div class="sec"><h3><label for="mc">"카테고리"</label></h3>
            <select id="mc" class="in" on:change=move |e| {
                let k: usize = event_target_value(&e).parse().unwrap_or(1);
                if patch(json!({ "cat": k })) { toast(v.st.toast, false, format!("{}: {}", title(), CATS[k % CATS.len()].0)); }
            }>
                {(1..CATS.len()).map(|k| view! { <option value=k selected=move || cat.get() as usize == k>{CATS[k].0}</option> }).collect_view()}
            </select></div>
        {move || item.with(|i| (!i.url.is_empty()).then(|| {
            let t = if i.url.contains("instagram.com") { "인스타 원본 열기" } else if i.url.contains("youtu") { "유튜브 원본 열기" } else { "원본 열기" };
            view! { <div class="sec"><a class="btn" href=i.url.clone() target="_blank" rel="noopener">{t}</a></div> }
        }))}
    }
}

/// 메모 — PC 도 덧붙인다. 손대지 않은 칸은 새 값을 따라가고, 그 사이 바뀐 메모는 덮지 않고 둘 다 남긴다.
fn memo_box(v: V, item: Memo<VaultItem>) -> impl IntoView {
    let at = NodeRef::<leptos::html::Textarea>::new();
    let id = item.with_untracked(|i| i.id.clone());
    let memo = Memo::new(move |_| item.with(|i| i.memo.clone()));
    let first = memo.get_untracked();
    // 이 칸이 보았거나 보낸 글 — 허브의 메모가 여기 없으면 다른 곳에서 고친 것이다.
    let seen = StoredValue::new(vec![first.clone()]);
    Effect::new(move |_| {
        let new = memo.get();
        let Some(t) = at.get() else { return };
        if seen.with_value(|s| s.last() == Some(&t.value())) {
            t.set_value(&new);
            seen.update_value(|s| s.push(new));
        }
    });
    let save = move |e: leptos::ev::Event| {
        let mine = event_target_value(&e);
        let known = seen.get_value();
        seen.update_value(|s| s.push(mine.clone()));
        let id = id.clone();
        leptos::task::spawn_local(async move {
            let now = match api::get::<Vault>("/api/vault").await {
                Ok(d) => d.items.into_iter().find(|i| i.id == id),
                Err(_) => {
                    let t = "메모를 저장하지 못했습니다. 적은 글은 칸에 남아 있습니다";
                    return toast(v.st.toast, true, t.into());
                }
            };
            let now = now.map(|i| i.memo).unwrap_or_default();
            let both = !known.contains(&now) && now != mine;
            let text = if both { format!("{now}\n{mine}") } else { mine };
            v.save("item", id, json!({ "memo": text }), move |r| match r {
                Ok(()) if both => {
                    let t = "다른 곳에서 고친 메모가 있어 둘 다 남겼습니다";
                    toast(v.st.toast, false, t.into());
                }
                Ok(()) => toast(v.st.toast, false, "메모를 저장했습니다".into()),
                Err(e) => toast(v.st.toast, true, e),
            });
        });
    };
    view! { <textarea id="memo" rows="3" placeholder="써 본 느낌, 안 쓰는 이유" node_ref=at on:change=save>{first}</textarea> }
}

fn effect_box(v: V, item: Memo<VaultItem>) -> impl IntoView {
    let fx = Memo::new(move |_| item.with(|i| i.fx.clone()));
    let id = item.with_untracked(|i| i.id.clone());
    let sv = StoredValue::new(id);
    let patch = move |p| sv.with_value(|id| v.patch(id, p));
    let shown = move |f: Gain| {
        let top = [f.before, Some(f.after), f.max]
            .into_iter()
            .flatten()
            .fold(1.0, f64::max);
        let unit = f.unit.clone();
        let bar = move |l: &'static str, n: f64, on: bool| {
            view! {
                <div class="ba num"><span>{l}</span><span class="trk"><i class:v=on style=format!("width: {:.0}%", n / top * 100.0)></i></span><span>{n}{unit.clone()}</span></div>
            }
        };
        let old = f.clone();
        view! {
            <b>{f.what.clone()}</b>
            {f.before.map(|b| bar("전", b, false))}
            {bar(if f.before.is_some() { "후" } else { "결과" }, f.after, true)}
            {(!f.note.is_empty()).then(|| view! { <p class="m">{f.note.clone()}</p> })}
            <button class="btn up" style="margin-top: 12px" on:click=move |_| {
                let old = old.clone();
                if patch(json!({ "fx": null })) {
                    toast_act(v.st.toast, "잰 효과를 지웠습니다".into(), "되돌리기", {
                            let id = sv.get_value();
                            move || { v.patch(&id, json!({ "fx": old })); }
                        });
                }
            }>"지우고 다시 적기"</button>
        }
        .into_any()
    };
    let form = move || {
        let [what, before, after, unit] = [(); 4].map(|()| RwSignal::new(String::new()));
        let num = |s: RwSignal<String>| {
            s.get_untracked()
                .trim()
                .replace(',', "")
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)
        };
        let say = item.with_untracked(|i| i.say.clone());
        let save = move |_| {
            let (b, a) = (num(before), num(after));
            let blank = before.with_untracked(|s| s.trim().is_empty());
            let Some(a) = a.filter(|_| {
                (blank || b.is_some()) && what.with_untracked(|w| !w.trim().is_empty())
            }) else {
                return toast(v.st.toast, true, "무엇을 쟀는지와 숫자를 적으세요".into());
            };
            let f = Gain {
                what: what.get_untracked().trim().into(),
                before: b,
                after: a,
                max: None,
                unit: unit.get_untracked().trim().into(),
                note: format!("{} 직접 적음", super::today()),
            };
            v.save(
                "item",
                sv.get_value(),
                json!({ "fx": f }),
                move |r| match r {
                    Ok(()) => toast(v.st.toast, false, "효과를 적었습니다".into()),
                    Err(e) => toast(v.st.toast, true, e),
                },
            );
        };
        let field = |l: &'static str,
                     s: RwSignal<String>,
                     hint: &'static str,
                     mode: &'static str| {
            view! {
                <label class="lab">{l}<input class="in" inputmode=mode placeholder=hint on:input=move |e| s.set(event_target_value(&e))/></label>
            }
        };
        view! {
            <b>"잰 효과 없음"</b>
            {(!say.is_empty()).then(|| view! { <p class="m">{say}</p> })}
            <div class="fxf">
                {field("무엇을 쟀나", what, "예: 화면 고친 횟수", "text")}{field("전", before, "", "decimal")}{field("후", after, "", "decimal")}{field("단위", unit, "번", "text")}
                <button class="btn up" on:click=save>"효과 적기"</button>
            </div>
        }
        .into_any()
    };
    view! {
        <div class="sec"><h3>"적용과 효과"</h3>
            <div class="box"><dl>{move || item.with(|i| {
                let used = usage_text(i.usage.as_ref());
                view! {
                    <dt>"적용"</dt><dd>{query::applied(i)}{i.ap.as_ref().map(|a| format!(", {} {}", query::day_text(&a.day, v.today), a.places.join(", ")))}</dd>
                    {(!i.gone.is_empty()).then(|| view! { <dt>"사라진 이유"</dt><dd>{i.gone.clone()}</dd> })}
                    {(!used.is_empty()).then(|| view! { <dt>"최근 한 달"</dt><dd class="num">{used}</dd> })}
                }
            })}</dl></div>
            <div class="box">{move || match fx.get() { Some(f) => shown(f), None => form() }}</div>
            <div class="box"><b>"써 보니 어땠나"</b>
                <div class="feel" role="group" aria-label="체감 점수">
                    {(1..=5u8).map(|k| view! {
                        <button aria-pressed=move || item.with(|i| i.feel == k).to_string() on:click=move |_| {
                            let k = if item.with_untracked(|i| i.feel) == k { 0 } else { k };
                            if patch(json!({ "feel": k })) {
                                toast(v.st.toast, false, if k == 0 { "체감 점수를 지웠습니다".into() } else { format!("체감 {k}점으로 저장했습니다") });
                            }
                        }>{k}</button>
                    }).collect_view()}
                </div>
                <p class="ends"><span>"방해됨"</span><span>"없으면 불편"</span></p></div>
        </div>
    }
}

fn compare(i: &VaultItem) -> impl IntoView {
    let inner = match &i.cmp {
        None => {
            let t = if i.ap.is_some() { "견줄 만한 공개 문서를 아직 찾지 못했습니다." } else { "아직 적용하지 않아 비교하지 않았습니다." };
            view! { <p class="m">{t}</p> }.into_any()
        }
        Some(c) => view! {
            <div class="box"><b>{format!("{}: {}", c.by, c.title)}</b>
                <p class="num">{format!("{}단계 중 {}단계가 같습니다", c.steps.len(), same(c))}</p>
                <div class="meter" aria-hidden="true">{c.steps.iter().map(|s| view! { <i class:c1=s.same == Some(true) class:cn=s.same.is_none()></i> }).collect_view()}</div>
                <ul class="cmp">{c.steps.iter().map(step).collect_view()}</ul>
                {(!c.gap.is_empty()).then(|| view! { <p class="adv"><b>"차이"</b>" "{c.gap.clone()}</p> })}
                {(!c.advice.is_empty()).then(|| view! { <p class="adv"><b>"좁히려면"</b>" "{c.advice.clone()}</p> })}
                <p class="m">"같음과 다름은 Claude의 판단입니다"</p>
                <a href=c.url.clone() target="_blank" rel="noopener">{format!("{} 원문", c.by)}</a></div>
        }
        .into_any(),
    };
    view! { <div class="sec"><h3>"글로벌 기업 방식과 비교"</h3>{inner}</div> }
}

fn links(v: V, i: VaultItem) -> impl IntoView {
    let mut places: Vec<String> = i.ap.iter().flat_map(|a| a.places.clone()).collect();
    for (_, p) in &i.ev {
        if !places.contains(p) {
            places.push(p.clone());
        }
    }
    let near: Vec<(VaultItem, String)> = v.data.with(|d| {
        d.items
            .iter()
            .filter(|o| !o.deleted && o.id != i.id)
            .filter_map(|o| {
                let a = i.near.iter().find(|n| n.0 == o.id);
                let b = o.near.iter().find(|n| n.0 == i.id);
                a.or(b).map(|n| (o.clone(), n.1.clone()))
            })
            .collect()
    });
    let go = move |p: String| {
        let applied = v.data.with_untracked(|d| {
            d.items
                .iter()
                .any(|i| i.ap.as_ref().is_some_and(|a| a.places.contains(&p)))
        });
        v.asked.update(|a| *a = *a || !applied);
        v.query.update(query::Query::clear);
        v.focus.set(Some(p));
        v.tab.set(Tab::Map);
        v.shown.set(false);
    };
    (!places.is_empty() || !near.is_empty()).then(|| view! {
        <div class="sec"><h3>"연결"</h3>
            <div class="chips">{places.into_iter().map(|p| { let t = p.clone(); view! { <button class="chip" on:click=move |_| go(p.clone())>{t}</button> } }).collect_view()}</div>
            {near.into_iter().map(|(o, w)| view! { <div class="chips" style="align-items: center">{chip(v, &o, false)}<span class="m">{w}</span></div> }).collect_view()}
        </div>
    })
}

/// 켜진 컴퓨터의 커서 자리에 한 줄로 붙여넣는다 — 줄바꿈이 있으면 터미널이 실행해 버린다.
fn send_box(v: V, item: Memo<VaultItem>) -> impl IntoView {
    let on = Memo::new(move |_| {
        v.st.devices
            .with(|d| d.iter().filter(|d| d.online).cloned().collect::<Vec<_>>())
    });
    move || {
        let list = on.get();
        (!list.is_empty()).then(|| view! {
            <div class="sec"><h3>"컴퓨터의 커서 자리에 붙여넣기"</h3><div class="send">
                {list.into_iter().map(|d| {
                    let name = d.name.clone();
                    view! { <button class=os_class(d.os, true) on:click=move |_| { panel::send(v.st, &d, PanelAction::Paste, Some(item.with_untracked(one_line))); }>{tile(d.os, true, 32)}<span>{name}</span></button> }
                }).collect_view()}
            </div></div>
        })
    }
}

fn one_line(i: &VaultItem) -> String {
    let t = format!("{} ({}): {} {}", i.name, i.title, i.sum, i.url);
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn pasted_text_has_no_newline() {
        let i = proto::vault::VaultItem {
            name: "x".into(),
            title: "제목".into(),
            sum: "첫 줄\r\n둘째".into(),
            url: "https://a".into(),
            ..Default::default()
        };
        assert_eq!(super::one_line(&i), "x (제목): 첫 줄 둘째 https://a");
    }
}
