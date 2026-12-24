//! 보관함의 창 — 필터, 넣기, 고치기. 브라우저 <dialog> 라 초점 가두기·Esc·뒤 막기는 브라우저가 한다.
use super::query::{self, Skip, FACETS};
use super::{why, V};
use crate::api;
use crate::ui::{ic, icon};
use leptos::prelude::*;
use leptos::task::spawn_local;
use proto::vault::{days, VaultItem, VAULT_PICS_MAX, VAULT_PIC_MAX};
use serde_json::{json, Value};
use web_sys::{File, HtmlInputElement};

#[derive(Clone, PartialEq)]
pub enum Sheet {
    Filter,
    Add,
    Edit(String),
    Inbox(String),
}

#[component]
pub fn Sheets(v: V, live: Memo<Vec<VaultItem>>) -> impl IntoView {
    move || {
        v.sheet.get().map(|s| {
            let at = NodeRef::<leptos::html::Dialog>::new();
            Effect::new(move |_| {
                if let Some(d) = at.get() {
                    // 문서에 붙은 뒤에만 열 수 있다.
                    request_animation_frame(move || {
                        let _ = d.show_modal();
                    });
                }
            });
            let (label, body) = match s {
                Sheet::Filter => ("필터", filter(v, live).into_any()),
                Sheet::Add => ("보관함에 넣기", add(v).into_any()),
                Sheet::Edit(id) => ("고치기", untrack(|| v.item(&id)).map(|i| edit(v, i)).into_any()),
                Sheet::Inbox(id) => ("받은 것 고치기", edit_inbox(v, id).into_any()),
            };
            view! { <dialog node_ref=at aria-label=label on:close=move |_| v.sheet.set(None)><h2>{label}</h2>{body}</dialog> }
        })
    }
}

fn close(v: V) -> impl IntoView {
    view! { <button class="btn" type="button" on:click=move |_| v.sheet.set(None)>"닫기"</button> }
}

fn filter(v: V, live: Memo<Vec<VaultItem>>) -> impl IntoView {
    let n = move || {
        v.query
            .with(|q| live.with(|l| q.run(l, v.today, Skip::None).len()))
    };
    view! {
        <div class="form">
            {FACETS.iter().map(|&(f, name)| {
                let vals = live.with_untracked(|l| query::choices(f, l));
                (!vals.is_empty()).then(|| view! {
                    <fieldset><legend>{name}</legend><div class="pick">
                        {vals.into_iter().map(|val| {
                            let (a, t) = (val.clone(), val.clone());
                            view! { <button aria-pressed=move || v.query.with(|q| q.facets.iter().any(|(g, w)| *g == f && *w == a)).to_string()
                                on:click=move |_| v.query.update(|q| q.toggle(f, &val))>{t}</button> }
                        }).collect_view()}
                    </div></fieldset>
                })
            }).collect_view()}
        </div>
        <div class="acts">
            <button class="btn" on:click=move |_| v.query.update(query::Query::clear)>"모두 지우기"</button>
            <button class="go" on:click=move |_| v.sheet.set(None)>{move || format!("{}개 보기", n())}</button>
        </div>
    }
}

fn add(v: V) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let files = StoredValue::new_local(Vec::<File>::new());
    let picked = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let err = RwSignal::new(None::<String>);
    let put = move |_| {
        let t = text.get_untracked().trim().to_owned();
        let list = files.get_value();
        if t.is_empty() && list.is_empty() {
            return err.set(Some("링크, 글, 캡처 중 하나를 넣으세요".into()));
        }
        busy.set(true);
        err.set(None);
        spawn_local(async move {
            let id = api::window().crypto().expect("crypto").random_uuid();
            let r: Result<Value, _> = async {
                // 사진을 먼저 — 다 올라간 뒤에만 목록에 보인다.
                for (n, f) in list.iter().enumerate() {
                    api::put_file::<Value>(&format!("/api/vault/pic/inbox/{id}/{n}"), f).await?;
                }
                let body =
                    json!({ "text": t, "at": js_sys::Date::now() as i64, "pics": list.len() });
                api::patch(&format!("/api/vault/inbox/{id}"), &body).await
            }
            .await;
            busy.set(false);
            if r.is_ok() {
                v.reload();
            }
            let r = r
                .map(drop)
                .map_err(|f| format!("넣지 못했습니다. {}", why(f)));
            v.finish(&Sheet::Add, err, "받은 것에 넣었습니다", r);
        });
    };
    let choose = move |e: leptos::ev::Event| {
        let l = event_target::<HtmlInputElement>(&e).files();
        let all: Vec<File> = l
            .iter()
            .flat_map(|l| (0..l.length()).filter_map(|k| l.get(k)))
            .collect();
        let bad = if all.len() > usize::from(VAULT_PICS_MAX) {
            Some(format!("캡처는 한 번에 {VAULT_PICS_MAX}장까지 넣습니다"))
        } else if all.iter().any(|f| f.size() > VAULT_PIC_MAX as f64) {
            Some("10MB보다 큰 사진이 있습니다".into())
        } else {
            None
        };
        let all = if bad.is_some() { vec![] } else { all };
        err.set(bad);
        picked.set(all.len());
        files.set_value(all);
    };
    view! {
        <div class="form">
            <textarea rows="3" placeholder="링크를 붙여넣거나 찾는 기능을 적으세요" aria-label="링크나 글" on:input=move |e| text.set(event_target_value(&e))></textarea>
            <label class="drop"><input type="file" accept="image/png,image/jpeg,image/webp" multiple on:change=choose/>{ic(icon::IMG, 20)}
                <span>{move || match picked.get() { 0 => "캡처 고르기".into(), n => format!("캡처 {n}장 고름") }}</span></label>
            <p class="m">"PC에서 Claude에게 「받은 것 정리해」라고 하면 분석해서 목록에 넣습니다"</p>
            {move || err.get().map(|e| view! { <p class="err" role="alert">{e}</p> })}
        </div>
        <div class="acts">{close(v)}<button class="go" disabled=move || busy.get() on:click=put>{move || if busy.get() { "넣는 중…" } else { "넣기" }}</button></div>
    }
}

fn field(label: &'static str, s: RwSignal<String>, kind: &'static str) -> impl IntoView {
    let first = s.get_untracked();
    let input = if kind == "area" {
        view! { <textarea rows="3" on:input=move |e| s.set(event_target_value(&e))>{first}</textarea> }.into_any()
    } else {
        view! { <input class="in" type=kind value=first on:input=move |e| s.set(event_target_value(&e))/> }.into_any()
    };
    view! { <label class="lab">{label}{input}</label> }
}

fn edit(v: V, i: VaultItem) -> impl IntoView {
    let s = |t: &str| RwSignal::new(t.to_owned());
    let (title, name, sum, when) = (s(&i.title), s(&i.name), s(&i.sum), s(&i.when));
    let (short, url, core, found) = (s(&i.short), s(&i.url), s(&i.core), s(&i.found));
    let ap = i.ap.clone().unwrap_or_default();
    let (places, day, gone) = (s(&ap.places.join(", ")), s(&ap.day), s(&i.gone));
    let err = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let t = |s: RwSignal<String>| s.get_untracked().trim().to_owned();
    let whole = move || {
        let list: Vec<String> = t(places)
            .split(',')
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .collect();
        let gone = if list.is_empty() {
            String::new()
        } else {
            t(gone)
        };
        let ap = (!list.is_empty()).then(|| json!({ "day": t(day), "places": list }));
        json!({ "title": t(title), "name": t(name), "short": t(short), "sum": t(sum), "when": t(when),
            "url": t(url), "core": t(core), "found": t(found), "ap": ap, "gone": gone })
    };
    let first = whole();
    let id = i.id.clone();
    let save = move |_| {
        let (u, now) = (t(url), whole());
        let bad = if t(title).is_empty() || t(name).is_empty() {
            Some("제목과 기술 이름을 적으세요")
        } else if days(&t(found)).is_none() {
            Some("찾은 날을 고르세요")
        } else if now["ap"].is_null() != t(day).is_empty() {
            Some("적용한 곳과 적용한 날을 함께 적으세요")
        } else if !u.is_empty() && !u.starts_with("https://") && !u.starts_with("http://") {
            Some("원본 주소는 https:// 로 시작해야 합니다")
        } else {
            None
        };
        if let Some(b) = bad {
            return err.set(Some(b.into()));
        }
        // 손댄 칸만 — 창을 연 뒤 PC 가 고친 다른 칸을 옛값으로 덮지 않게.
        let mut p = now;
        if let Some(o) = p.as_object_mut() {
            o.retain(|k, v| first[k.as_str()] != *v);
            if o.is_empty() {
                return v.sheet.set(None);
            }
        }
        err.set(None);
        busy.set(true);
        let at = Sheet::Edit(id.clone());
        v.save("item", id.clone(), p, move |r| {
            busy.set(false);
            v.finish(&at, err, "고쳤습니다", r);
        });
    };
    view! {
        <div class="form">
            {field("쉬운 제목", title, "text")}{field("기술 이름", name, "text")}{field("요약", sum, "area")}{field("이럴 때 쓴다", when, "area")}
            {field("적용한 곳 (여러 곳은 쉼표로)", places, "text")}{field("적용한 날", day, "date")}{field("사라졌으면 그 이유", gone, "text")}
            {field("그림에 쓰는 짧은 이름", short, "text")}{field("찾은 날", found, "date")}{field("원본 주소", url, "url")}{field("게시물 요점", core, "area")}
            {move || err.get().map(|e| view! { <p class="err" role="alert">{e}</p> })}
        </div>
        <div class="acts">{close(v)}<button class="go" disabled=move || busy.get() on:click=save>"변경 저장"</button></div>
    }
}

fn edit_inbox(v: V, id: String) -> impl IntoView {
    let old = v
        .data
        .with_untracked(|d| d.inbox.iter().find(|i| i.id == id).map(|i| i.text.clone()));
    let text = RwSignal::new(old.unwrap_or_default());
    let err = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let save = move |_| {
        err.set(None);
        busy.set(true);
        let at = Sheet::Inbox(id.clone());
        let p = json!({ "text": text.get_untracked().trim(), "err": "" });
        v.save("inbox", id.clone(), p, move |r| {
            busy.set(false);
            v.finish(&at, err, "고쳤습니다", r);
        });
    };
    view! {
        <div class="form">{field("링크나 글", text, "area")}
            {move || err.get().map(|e| view! { <p class="err" role="alert">{e}</p> })}</div>
        <div class="acts">{close(v)}<button class="go" disabled=move || busy.get() on:click=save>"변경 저장"</button></div>
    }
}
