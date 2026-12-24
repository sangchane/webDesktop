//! 보관함(FR-025, 목표 6) — 찾은 기능을 카테고리·상태로 정리하고, 적용과 효과를 본다. 자료는 허브(/api/vault), 분석은 PC 가 한다.
mod detail;
mod effects;
mod graph;
mod query;
mod sheets;

use crate::errors::{self, Fail};
use crate::ui::{ic, icon, toast, toast_act};
use crate::{api, AppState, Load, Screen};
use leptos::prelude::*;
use leptos::task::spawn_local;
use proto::vault::{merge, Run, Vault, VaultInbox, VaultItem, VAULT_KEEP_DAYS};
use proto::{ErrorType, Validate};
use query::{Query, Skip};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use sheets::Sheet;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::JsCast;

pub const CATS: [(&str, &str); 8] = [
    ("전체", icon::GRID),
    ("화면 디자인", icon::PEN),
    ("개발", icon::CODE),
    ("그림·설명", icon::NODES),
    ("문서·영상", icon::DOC),
    ("글쓰기·조사", icon::CHAT),
    ("원격·자동화", icon::PHONE),
    ("생활·공부", icon::HOME),
];
pub const STATES: [(&str, &str); 4] = [
    ("하는 중", icon::HALF),
    ("볼 것", icon::RING),
    ("쓰는 중", icon::RING_OK),
    ("안 씀", icon::RING_NO),
];

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    List,
    Day,
    Map,
    Effects,
}

const TABS: [(Tab, &str, &str); 4] = [
    (Tab::List, "목록", "#vault"),
    (Tab::Day, "날짜별", "#vault-day"),
    (Tab::Map, "연결", "#vault-map"),
    (Tab::Effects, "효과", "#vault-fx"),
];

/// 화면 상태 한 벌 — 모두 신호라 그냥 복사해 넘긴다.
#[derive(Clone, Copy)]
struct V {
    st: AppState,
    data: RwSignal<Vault>,
    load: RwSignal<Load>,
    tab: RwSignal<Tab>,
    query: RwSignal<Query>,
    sel: RwSignal<Option<String>>,
    /// 폰에서 자세히 화면이 떠 있나(넓은 화면은 늘 옆에 있다).
    shown: RwSignal<bool>,
    focus: RwSignal<Option<String>>,
    asked: RwSignal<bool>,
    sheet: RwSignal<Option<Sheet>>,
    today: i64,
}

fn hash() -> String {
    api::window().location().hash().unwrap_or_default()
}

/// 주소에 보관함이 적혀 있으면 새로 고쳐도 보관함으로 연다.
pub fn from_hash() -> bool {
    hash().starts_with("#vault")
}

fn set_hash(h: &str) {
    if let Ok(x) = api::window().history() {
        let url = if h.is_empty() { "/" } else { h };
        let _ = x.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(url));
    }
}

fn wide() -> bool {
    api::window()
        .match_media("(min-width: 1000px)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

fn today() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    )
}

fn why(f: Fail) -> &'static str {
    match f {
        Fail::Hub(ErrorType::NotFound) => "이미 없어진 것입니다. 새로 고치세요",
        Fail::Hub(ErrorType::BadRequest) => "넣은 값을 확인하세요",
        f => errors::text(f),
    }
}

type Done = Box<dyn FnOnce(Result<(), Fail>)>;

struct Job {
    path: String,
    body: Value,
    done: Done,
}

// 저장은 한 줄로 차례차례 — 지우기와 되돌리기가 뒤바뀌어 닿지 않게. 화면을 떠나도 끝까지 보낸다.
thread_local! {
    static JOBS: RefCell<VecDeque<Job>> = const { RefCell::new(VecDeque::new()) };
    static SENDING: Cell<bool> = const { Cell::new(false) };
    /// 보낸 저장의 수 — 받는 동안 바뀌었으면 받은 목록은 옛것이다.
    static EDITS: Cell<u32> = const { Cell::new(0) };
    static STALE: Cell<bool> = const { Cell::new(false) };
    /// 화면에 먼저 반영했지만 저장하지 못한 값이 남아 있다.
    static LOST: Cell<bool> = const { Cell::new(false) };
}

fn merged<T: Serialize + DeserializeOwned + Validate>(old: &T, p: &Value) -> Option<T> {
    merge(serde_json::to_value(old).ok()?, p.clone()).ok()
}

impl V {
    fn reload(self) {
        if SENDING.get() {
            return STALE.set(true);
        }
        let edits = EDITS.get();
        spawn_local(async move {
            let r = api::get::<Vault>("/api/vault").await;
            if EDITS.get() != edits {
                return self.reload();
            }
            match r {
                Ok(d) => {
                    LOST.set(false);
                    self.data.set(d);
                    self.load.set(Load::Ready);
                }
                // 이미 보이는 목록은 두고 알리기만 한다. 저장 못 한 값이 섞였으면 보이지 않는다.
                Err(f) if !LOST.get() && self.load.try_get_untracked() == Some(Load::Ready) => {
                    toast(
                        self.st.toast,
                        true,
                        format!("새 목록을 받지 못했습니다. {}", why(f)),
                    );
                }
                Err(f) => self.load.set(Load::Failed(f)),
            }
        });
    }

    /// 화면의 값에 `p` 를 덮는다. `commit` 이 아니면 맞는 값인지만 본다.
    fn apply(self, kind: &str, id: &str, p: &Value, commit: bool) -> bool {
        self.data
            .try_maybe_update(|d| {
                let ok = if kind == "item" {
                    let i = d.items.iter_mut().find(|i| i.id == id);
                    i.and_then(|i| {
                        let n = merged(i, p)?;
                        commit.then(|| *i = n);
                        Some(())
                    })
                } else {
                    let i = d.inbox.iter_mut().find(|i| i.id == id);
                    i.and_then(|i| {
                        let n = merged(i, p)?;
                        commit.then(|| *i = n);
                        Some(())
                    })
                }
                .is_some();
                (commit && ok, ok)
            })
            .unwrap_or(false)
    }

    /// 단추 한 번짜리 — 화면에 먼저 반영하고 보낸다. 실패하면 허브의 값으로 되돌린다. 값이 틀리면 false.
    fn change(self, kind: &str, id: &str, p: Value) -> bool {
        if !self.apply(kind, id, &p, true) {
            toast(self.st.toast, true, "넣은 값을 확인하세요".into());
            return false;
        }
        let done = move |r: Result<(), Fail>| {
            if let Err(f) = r {
                LOST.set(true);
                STALE.set(true);
                let t = format!("저장하지 못했습니다. {}", why(f));
                toast(self.st.toast, true, t);
            }
        };
        self.send(kind, id, p, Box::new(done));
        true
    }

    fn patch(self, id: &str, p: Value) -> bool {
        self.change("item", id, p)
    }

    /// 손으로 적은 글 — 허브가 받은 뒤에만 화면에 반영한다. 실패하면 적은 칸이 그대로 남아야 한다.
    fn save(
        self,
        kind: &'static str,
        id: String,
        p: Value,
        done: impl FnOnce(Result<(), String>) + 'static,
    ) {
        if !self.apply(kind, &id, &p, false) {
            return done(Err("너무 길거나 쓸 수 없는 값이 있습니다".into()));
        }
        let (to, body) = (id.clone(), p.clone());
        let after = move |r: Result<(), Fail>| {
            if r.is_ok() {
                self.apply(kind, &id, &p, true);
            }
            done(r.map_err(|f| format!("저장하지 못했습니다. {}", why(f))));
        };
        self.send(kind, &to, body, Box::new(after));
    }

    fn send(self, kind: &str, id: &str, body: Value, done: Done) {
        EDITS.set(EDITS.get() + 1);
        let path = format!("/api/vault/{kind}/{id}");
        JOBS.with_borrow_mut(|q| q.push_back(Job { path, body, done }));
        if SENDING.replace(true) {
            return;
        }
        spawn_local(async move {
            while let Some(j) = JOBS.with_borrow_mut(VecDeque::pop_front) {
                let r = api::patch::<Value>(&j.path, &j.body).await;
                (j.done)(r.map(drop));
            }
            SENDING.set(false);
            if STALE.take() {
                self.reload();
            }
        });
    }

    /// 창의 저장이 끝났다 — 그 창이 아직 떠 있을 때만 닫고, 이미 닫았으면 실패를 알림으로 말한다.
    fn finish(self, at: &Sheet, err: RwSignal<Option<String>>, ok: &str, r: Result<(), String>) {
        let here = self.sheet.try_with_untracked(|s| s.as_ref() == Some(at)) == Some(true);
        match r {
            Ok(()) => {
                if here {
                    self.sheet.set(None);
                }
                toast(self.st.toast, false, ok.into());
            }
            Err(e) if here => err.set(Some(e)),
            Err(e) => toast(self.st.toast, true, e),
        }
    }

    fn item(self, id: &str) -> Option<VaultItem> {
        self.data
            .with(|d| d.items.iter().find(|i| i.id == id).cloned())
    }

    fn open(self, id: &str) {
        self.sel.set(Some(id.into()));
        self.shown.set(true);
        self.st.toast.set(None);
    }

    fn delete(self, i: &VaultItem) {
        let id = i.id.clone();
        if self.patch(&id, json!({ "deleted": true })) {
            self.shown.set(false);
            self.sel.set(None);
            toast_act(
                self.st.toast,
                format!("{}: 지웠습니다", i.title),
                "되돌리기",
                move || {
                    self.patch(&id, json!({ "deleted": false }));
                },
            );
        }
    }

    fn delete_inbox(self, id: String) {
        if self.change("inbox", &id, json!({ "deleted": true })) {
            toast_act(
                self.st.toast,
                "받은 것에서 지웠습니다".into(),
                "되돌리기",
                move || {
                    self.change("inbox", &id, json!({ "deleted": false }));
                },
            );
        }
    }
}

/// 사진 — 없으면 카테고리 그림.
fn thumb(i: &VaultItem) -> AnyView {
    if i.pic > 0 {
        let src = format!("/api/vault/pic/item/{}/0?v={}", i.id, i.pic);
        view! { <img class="th" src=src alt="" loading="lazy"/> }.into_any()
    } else {
        view! { <span class="th">{ic(CATS[i.cat as usize % CATS.len()].1, 20)}</span> }.into_any()
    }
}

/// 찾는 말을 칠한다.
fn mark(s: &str, q: &str) -> AnyView {
    match query::find(s, q) {
        Some((a, b)) => {
            view! { {s[..a].to_owned()}<mark>{s[a..b].to_owned()}</mark>{s[b..].to_owned()} }
                .into_any()
        }
        None => s.to_owned().into_any(),
    }
}

fn row(v: V, i: VaultItem) -> impl IntoView {
    let id = i.id.clone();
    let cur = {
        let id = i.id.clone();
        move || (v.sel.get().as_deref() == Some(id.as_str())).to_string()
    };
    let q = v.query.with_untracked(|q| q.text.clone());
    let place = i.ap.as_ref().map(|a| a.places.join(", "));
    let mut note = match (&place, i.ev.first()) {
        (Some(p), _) if !i.gone.is_empty() => format!("{p}에서 사라짐"),
        (Some(p), _) => format!("{p}에 적용함"),
        (None, Some((d, p))) => format!("{} {p}에서 요청", query::day_text(d, v.today)),
        _ => format!("{} 찾음", query::day_text(&i.found, v.today)),
    };
    if i.fx.is_some() {
        note += ", 효과 잼";
    }
    let (st, icon) = STATES[i.st as usize % STATES.len()];
    view! {
        <button class="row" class:no=i.st == 3 data-item=i.id.clone() aria-current=cur on:click=move |_| v.open(&id)>
            {thumb(&i)}
            <b>{mark(&i.title, &q)}</b>
            <span class=format!("tag s{}", i.st)>{ic(icon, 16)}{st}</span>
            <small>{mark(&i.name, &q)}", "{note}</small>
        </button>
    }
}

fn nothing(v: V, text: &'static str) -> AnyView {
    view! {
        <div class="none"><p>{text}</p>
            {v.query.with_untracked(Query::narrowed).then(|| view! {
                <button class="btn" on:click=move |_| v.query.update(Query::clear)>"조건 모두 지우기"</button>
            })}
        </div>
    }
    .into_any()
}

fn list(v: V, items: Vec<VaultItem>) -> AnyView {
    if v.data.with(|d| d.items.iter().all(|i| i.deleted)) {
        return nothing(
            v,
            "아직 아무것도 없습니다. 「넣기」로 링크나 캡처를 넣으세요",
        );
    }
    if items.is_empty() {
        return nothing(v, "조건에 맞는 것이 없습니다");
    }
    if v.query.with_untracked(|q| q.cat != 0) {
        return view! { <div class="grp">{items.into_iter().map(|i| row(v, i)).collect_view()}</div> }.into_any();
    }
    (1..CATS.len())
        .filter_map(|k| {
            let own: Vec<_> = items.iter().filter(|i| i.cat as usize == k).cloned().collect();
            (!own.is_empty()).then(|| {
                view! {
                    <div class="grp">
                        <h2>{ic(CATS[k].1, 20)}{CATS[k].0}<span class="m num">{own.len()}</span></h2>
                        {own.into_iter().map(|i| row(v, i)).collect_view()}
                    </div>
                }
            })
        })
        .collect_view()
        .into_any()
}

fn chip(v: V, i: &VaultItem, pic: bool) -> impl IntoView {
    let id = i.id.clone();
    view! {
        <button class="chip" data-item=i.id.clone() on:click=move |_| v.open(&id)>
            {pic.then(|| thumb(i))}<span>{i.title.clone()}</span>
        </button>
    }
}

fn day_list(v: V, items: Vec<VaultItem>) -> AnyView {
    let days = query::by_day(&items);
    if days.is_empty() {
        return nothing(v, "이 조건에서는 요청한 날이 없습니다");
    }
    days.into_iter()
        .map(|(d, places)| {
            view! {
                <div class="day">
                    <time datetime=d.clone()>{query::day_text(&d, v.today)}<small>{query::weekday(&d)}</small></time>
                    <section>
                        {places.into_iter().map(|(p, ks)| view! {
                            <div><h3>{p}</h3><div class="chips">{ks.into_iter().map(|k| chip(v, &items[k], true)).collect_view()}</div></div>
                        }).collect_view()}
                    </section>
                </div>
            }
        })
        .collect_view()
        .into_any()
}

/// 연결 그림. 폭은 놓인 자리의 실제 폭.
#[component]
fn Map(v: V, #[prop(into)] items: Signal<Vec<VaultItem>>) -> impl IntoView {
    let at = NodeRef::<leptos::html::Div>::new();
    let width = RwSignal::new(0.0);
    let measure = move || {
        if let Some(e) = at.get_untracked() {
            let w = f64::from(e.client_width());
            if w > 0.0 && w != width.get_untracked() {
                width.set(w);
            }
        }
    };
    Effect::new(move |_| {
        at.track();
        measure();
    });
    let h = window_event_listener(leptos::ev::resize, move |_| measure());
    on_cleanup(move || h.remove());
    let g = Memo::new(move |_| {
        let w = width.get();
        (w > 0.0).then(|| items.with(|i| graph::layout(i, w, v.asked.get())))
    });
    let pick = move |key: String, item: Option<String>| {
        let off = v.focus.with_untracked(|f| f.as_ref() == Some(&key));
        v.focus.set((!off).then_some(key));
        let Some(id) = item.filter(|_| !off) else {
            return;
        };
        if wide() {
            v.sel.set(Some(id));
        } else if let Some(i) = untrack(|| v.item(&id)) {
            toast_act(v.st.toast, i.title, "자세히", move || v.open(&id));
        }
    };
    let svg = move || {
        let g = g.get()?;
        let items = items.get_untracked();
        let lone: Vec<_> = g.lone.iter().map(|k| items[*k].clone()).collect();
        let g = StoredValue::new(g);
        let lit = move || {
            v.focus
                .with(|f| g.with_value(|g| g.nodes.iter().position(|n| Some(&n.key) == f.as_ref())))
        };
        let lines = g.with_value(|g| {
            g.edges
                .iter()
                .map(|&(a, b, kind)| {
                    let (p, q) = (&g.nodes[a], &g.nodes[b]);
                    let y = |n: &graph::Node| if n.item.is_some() { n.y - 10.0 } else { n.y };
                    let base = match kind {
                        graph::Link::Applied => "ap",
                        graph::Link::Similar => "sim",
                        graph::Link::Asked => "",
                    };
                    let cls = move || match lit() {
                        None => base.to_owned(),
                        Some(f) if f == a || f == b => format!("{base} lit"),
                        Some(_) => format!("{base} fade"),
                    };
                    view! { <line class=cls x1=p.x y1=y(p) x2=q.x y2=y(q)></line> }
                })
                .collect_view()
        });
        let nodes = g.with_value(|g_| {
            g_.nodes.iter().enumerate().map(|(k, n)| {
                let item = n.item.map(|x| items[x].clone());
                let base = match &item {
                    None if items.iter().any(|i| i.ap.as_ref().is_some_and(|a| a.places.contains(&n.key))) => "n place sk",
                    None => "n place",
                    Some(i) if !i.gone.is_empty() => "n z",
                    Some(i) if i.ap.is_some() => "n y",
                    Some(_) => "n",
                };
                let cls = move || match lit() {
                    Some(f) if f != k && !g.with_value(|g| g.touches(f, k)) => format!("{base} fade"),
                    _ => base.to_owned(),
                };
                let id = item.as_ref().map(|i| i.id.clone());
                let (key, key2, id2) = (n.key.clone(), n.key.clone(), id.clone());
                let shape = match &item {
                    None => view! {
                        <rect x=n.x - n.w / 2.0 y=n.y - 17.0 width=n.w height="34" rx="10"></rect>
                        <text x=n.x y=n.y + 4.0>{n.text.clone()}</text>
                    }.into_any(),
                    Some(i) => view! {
                        <circle class="rim" cx=n.x cy=n.y - 10.0 r=n.r></circle>
                        <g class="ci" transform=format!("translate({:.1} {:.1}) scale(.92)", n.x - 11.0, n.y - 21.0) inner_html=CATS[i.cat as usize % CATS.len()].1></g>
                        <text x=n.x y=n.y + n.r + 7.0>{n.text.clone()}</text>
                    }.into_any(),
                };
                view! {
                    <g class=cls data-node=n.key.clone() tabindex="0" role="button" aria-label=n.text.clone()
                        on:click=move |_| pick(key.clone(), id.clone())
                        on:keydown=move |e| if matches!(e.key().as_str(), "Enter" | " ") { e.prevent_default(); pick(key2.clone(), id2.clone()) }>
                        {shape}
                    </g>
                }
            }).collect_view()
        });
        let (w, h, some) = g.with_value(|g| (g.w, g.h, !g.nodes.is_empty()));
        Some(view! {
            {some.then(|| view! {
                <svg class="g" viewBox=format!("0 0 {w:.0} {h:.0}") role="group" aria-label="기능과 적용한 곳의 연결">{lines}{nodes}</svg>
            })}
            {(!lone.is_empty()).then(|| view! {
                <div class="lone"><p class="m">{format!("아직 연결이 없는 {}개", lone.len())}</p>
                    <div class="chips">{lone.iter().map(|i| chip(v, i, false)).collect_view()}</div></div>
            })}
        })
    };
    view! {
        <div class="legend">
            <span><i class="k1"></i>"적용함"</span>
            {move || v.asked.get().then(|| view! { <span><i></i>"요청함"</span> })}
            <span><i class="k2"></i>"비슷한 기능"</span><span><i class="k3"></i>"사라짐"</span>
            <span>"큰 원: 한 달에 20번 넘게 씀"</span>
        </div>
        <button class="btn" aria-pressed=move || v.asked.get().to_string() on:click=move |_| { v.focus.set(None); v.asked.update(|a| *a = !*a) }>
            {move || if v.asked.get() { "요청한 프로젝트 숨기기" } else { "요청한 프로젝트도 보기" }}
        </button>
        <div node_ref=at style="margin-top: 8px">{svg}</div>
    }
}

/// 마지막 정리를 한 줄로 — (걱정할 일인가, 글).
fn run_text(run: &Run, failed: usize, now_ms: f64) -> (bool, String) {
    let ago = |at: i64| crate::list::ago(now_ms - at as f64);
    let mut t = if run.stuck(now_ms as i64) {
        format!("{}에 시작한 정리가 끝나지 않았습니다", ago(run.start))
    } else if run.end == 0 {
        format!("정리하는 중, {}개 마침", run.done)
    } else if run.done == 0 && failed == 0 {
        format!("마지막 정리 {}, 새로 정리한 것 없음", ago(run.end))
    } else {
        format!("마지막 정리 {}, {}개 정리함", ago(run.end), run.done)
    };
    if failed > 0 {
        t += &format!(", {failed}개 실패");
    }
    (failed > 0 || run.stuck(now_ms as i64), t)
}

fn status(v: V) -> impl IntoView {
    move || {
        let failed = v.data.with(|d| {
            let bad = d.inbox.iter().filter(|i| !i.deleted && !i.err.is_empty());
            bad.count()
        });
        let run = v.data.with(|d| d.run.clone())?;
        let (warn, text) = run_text(&run, failed, js_sys::Date::now());
        let pic = if warn { icon::WARN } else { icon::CLOCK };
        (v.tab.get() == Tab::List).then(|| {
            view! { <p class="run" class:warn=warn id="run">{ic(pic, 20)}<span>{text}</span></p> }
        })
    }
}

fn inbox(v: V) -> impl IntoView {
    let rows = Memo::new(move |_| {
        v.data.with(|d| {
            let mut r: Vec<_> = d.inbox.iter().filter(|i| !i.deleted).cloned().collect();
            r.sort_by_key(|i| std::cmp::Reverse(i.at));
            r
        })
    });
    // 넣고 지워도 펼친 채로 두게 목록만 다시 그린다.
    let some = Memo::new(move |_| !rows.with(Vec::is_empty) && v.tab.get() == Tab::List);
    let one = move |i: VaultInbox| {
        let (id, id2) = (i.id.clone(), i.id.clone());
        let what = match (i.text.trim(), i.pics) {
            ("", n) => format!("캡처 {n}장"),
            (t, 0) => t.to_owned(),
            (t, n) => format!("{t} (캡처 {n}장)"),
        };
        let link = i.text.trim();
        let link = (link.starts_with("https://") && !link.contains(char::is_whitespace))
            .then(|| link.to_owned());
        let ago = crate::list::ago(js_sys::Date::now() - i.at as f64);
        view! {
            <li>
                {(i.pics > 0).then(|| view! { <img class="th" src=format!("/api/vault/pic/inbox/{}/0", i.id) alt="" loading="lazy"/> })}
                <div>
                    <p>{match link { Some(l) => view! { <a href=l target="_blank" rel="noopener">{what}</a> }.into_any(), None => what.into_any() }}</p>
                    {(!i.err.is_empty()).then(|| view! { <p class="why">{format!("정리 못 함: {}", i.err)}</p> })}
                    <span class="m">{ago}</span>
                </div>
                <button class="ico" aria-label="고치기" on:click=move |_| v.sheet.set(Some(Sheet::Inbox(id.clone())))>{ic(icon::PEN, 20)}</button>
                <button class="ico" aria-label="지우기" on:click=move |_| v.delete_inbox(id2.clone())>{ic(icon::TRASH, 20)}</button>
            </li>
        }
    };
    move || {
        some.get().then(|| view! {
            <details class="fold" id="inbox">
                <summary>{ic(icon::INBOX, 20)}<b>{move || format!("받은 것 {}개", rows.with(Vec::len))}</b><span class="m">"정리 기다림"</span>{ic(icon::CHEV, 20)}</summary>
                <p class="how">"PC의 WebDesktop 폴더에서 Claude에게 「받은 것 정리해」라고 하면 목록으로 옮깁니다."</p>
                <ul>{move || rows.get().into_iter().map(one).collect_view()}</ul>
            </details>
        })
    }
}

/// 지운 것 — VAULT_KEEP_DAYS 안에는 되돌린다.
fn trash(v: V) -> impl IntoView {
    let rows = Memo::new(move |_| {
        v.data.with(|d| {
            let a = d
                .items
                .iter()
                .filter(|i| i.deleted)
                .map(|i| (true, i.id.clone(), i.title.clone()));
            let b = d.inbox.iter().filter(|i| i.deleted).map(|i| {
                let t = if i.text.is_empty() {
                    format!("캡처 {}장", i.pics)
                } else {
                    i.text.clone()
                };
                (false, i.id.clone(), t)
            });
            a.chain(b).collect::<Vec<_>>()
        })
    });
    move || {
        (v.tab.get() == Tab::List && !rows.with(Vec::is_empty)).then(|| view! {
            <details class="fold gone" id="trash">
                <summary>{ic(icon::TRASH, 20)}<b>{format!("지운 것 {}개", rows.with(Vec::len))}</b><span class="m">{format!("{VAULT_KEEP_DAYS}일 뒤 없어짐")}</span>{ic(icon::CHEV, 20)}</summary>
                <ul>{rows.get().into_iter().map(|(item, id, t)| view! {
                    <li><div><p>{t}</p></div><button class="btn up" on:click=move |_| {
                        let p = json!({ "deleted": false });
                        if item { v.patch(&id, p); } else { v.change("inbox", &id, p); }
                    }>"되돌리기"</button></li>
                }).collect_view()}</ul>
            </details>
        })
    }
}

#[component]
pub fn VaultScreen() -> impl IntoView {
    let day = today();
    let h = hash();
    let v = V {
        st: expect_context::<AppState>(),
        data: RwSignal::new(Vault::default()),
        load: RwSignal::new(Load::Loading),
        tab: RwSignal::new(TABS.iter().find(|t| t.2 == h).map_or(Tab::List, |t| t.0)),
        query: RwSignal::new(Query::default()),
        sel: RwSignal::new(None),
        shown: RwSignal::new(false),
        focus: RwSignal::new(None),
        asked: RwSignal::new(false),
        sheet: RwSignal::new(None),
        today: proto::vault::days(&day).unwrap_or(0),
    };
    v.reload();
    // 폰에서 다른 앱에 갔다 오거나 PC 가 정리를 마친 뒤 돌아오면 새 값을 받는다.
    let doc = api::window().document().expect("문서");
    let back = Closure::<dyn Fn()>::new(move || {
        let on = api::window().document().is_some_and(|d| !d.hidden());
        if on && v.sheet.with_untracked(Option::is_none) {
            v.reload();
        }
    });
    let _ = doc.add_event_listener_with_callback("visibilitychange", back.as_ref().unchecked_ref());
    let back = StoredValue::new_local(back);
    on_cleanup(move || {
        back.with_value(|b| {
            let _ = doc.remove_event_listener_with_callback(
                "visibilitychange",
                b.as_ref().unchecked_ref(),
            );
        });
    });
    let live = Memo::new(move |_| {
        v.data.with(|d| {
            d.items
                .iter()
                .filter(|i| !i.deleted)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let hits = Memo::new(move |_| {
        v.query
            .with(|q| live.with(|l| q.run(l, v.today, Skip::None)))
    });
    let count = move |skip: Skip, f: fn(&VaultItem) -> usize, k: Option<usize>| {
        v.query.with(|q| {
            live.with(|l| {
                q.run(l, v.today, skip)
                    .iter()
                    .filter(|i| k.is_none_or(|k| f(i) == k))
                    .count()
            })
        })
    };
    // 넓은 화면은 옆 칸이 비지 않게 첫 줄을 고른다.
    Effect::new(move |_| {
        if wide() && v.sel.with(Option::is_none) {
            if let Some(i) = hits.with(|h| h.first().map(|i| i.id.clone())) {
                v.sel.set(Some(i));
            }
        }
    });
    let not_fx = move || v.tab.get() != Tab::Effects;
    let body = move || {
        match v.load.get() {
        Load::Loading => view! { <p class="m" aria-busy="true" style="padding: 24px 0">"불러오는 중…"</p> }.into_any(),
        Load::Failed(f) => view! {
            <div class="none"><p>{errors::text(f)}</p><button class="btn" on:click=move |_| { v.load.set(Load::Loading); v.reload() }>"다시 시도"</button></div>
        }.into_any(),
        Load::Ready => match v.tab.get() {
            Tab::List => (move || list(v, hits.get())).into_any(),
            Tab::Day => (move || day_list(v, hits.get())).into_any(),
            Tab::Map => view! { <Map v items=hits/> }.into_any(),
            Tab::Effects => (move || effects::view(v, live.get())).into_any(),
        },
    }
    };
    view! {
        <main class="vault">
            <header class="vtop">
                <h1>"보관함"</h1>
                <div class="find" hidden=move || !not_fx()>
                    <label>{ic(icon::FIND, 20)}<input type="search" placeholder="이름, 쓸모, 메모 찾기" autocomplete="off" aria-label="찾기"
                        prop:value=move || v.query.with(|q| q.text.clone()) on:input=move |e| { let t = event_target_value(&e); v.query.update(|q| q.text = t) }/></label>
                    <button class="btn" on:click=move |_| v.sheet.set(Some(Sheet::Filter))>{ic(icon::FILTER, 20)}"필터"
                        {move || Some(v.query.with(|q| q.facets.len())).filter(|n| *n > 0).map(|n| view! { <span class="cnt">{n}</span> })}</button>
                </div>
                <div class="seg" role="group" aria-label="보기">
                    {TABS.map(|(t, name, h)| view! {
                        <button aria-pressed=move || (v.tab.get() == t).to_string() on:click=move |_| { v.tab.set(t); v.shown.set(false); set_hash(h) }>{name}</button>
                    }).collect_view()}
                </div>
                <button class="vadd" aria-label="넣기" on:click=move |_| v.sheet.set(Some(Sheet::Add))>{ic(icon::PLUS, 20)}<span>"넣기"</span></button>
            </header>
            <nav class="cats" aria-label="카테고리"><div class="strip" hidden=move || !not_fx()>
                {CATS.iter().enumerate().map(|(k, (name, path))| view! {
                    <button class="cat" data-cat=k aria-pressed=move || v.query.with(|q| q.cat as usize == k).to_string() on:click=move |_| v.query.update(|q| q.cat = k as u8)>
                        {ic(path, 20)}<span class="l">{*name}</span><span class="num">{move || count(Skip::Cat, |i| i.cat as usize, (k > 0).then_some(k))}</span>
                    </button>
                }).collect_view()}
            </div></nav>
            <section class="main">
                <div class="sts" role="group" aria-label="상태" hidden=move || !not_fx()>
                    {std::iter::once(("전체", None)).chain(STATES.iter().enumerate().map(|(k, s)| (s.0, Some(k)))).map(|(name, k)| view! {
                        <button aria-pressed=move || v.query.with(|q| q.st.map(usize::from) == k).to_string() on:click=move |_| v.query.update(|q| q.st = k.map(|k| k as u8))>
                            {name}" "<span class="num">{move || count(Skip::State, |i| i.st as usize, k)}</span>
                        </button>
                    }).collect_view()}
                </div>
                {move || (not_fx() && v.query.with(|q| !q.facets.is_empty())).then(|| view! {
                    <div class="conds">
                        {v.query.with(|q| q.facets.clone()).into_iter().map(|(f, val)| {
                            let (l, t) = (format!("{val} 조건 빼기"), val.clone());
                            view! { <button aria-label=l on:click=move |_| v.query.update(|q| q.toggle(f, &val))>{t}{ic(icon::X, 16)}</button> }
                        }).collect_view()}
                        <button class="clr" on:click=move |_| v.query.update(Query::clear)>"모두 지우기"</button>
                    </div>
                })}
                {status(v)}
                {inbox(v)}
                <div class="res" hidden=move || !not_fx()>
                    <p class="m num" role="status">{move || match v.tab.get() {
                        Tab::Day => "Claude에게 이름을 말한 날".to_owned(),
                        Tab::Map => "보라색 이름표는 적용한 곳입니다".to_owned(),
                        _ => format!("{}개", hits.with(Vec::len)),
                    }}</p>
                    <select aria-label="정렬" hidden=move || v.tab.get() != Tab::List on:change=move |e| { let s = event_target_value(&e); v.query.update(|q| q.sort = query::Sort::from(&s)) }>
                        <option value="work">"최근 요청순"</option><option value="found">"최근 찾은순"</option><option value="name">"이름순"</option>
                    </select>
                </div>
                {body}
                {trash(v)}
            </section>
            <aside class="det" class:shown=move || v.shown.get() aria-label="자세히" on:keydown=move |e| if e.key() == "Escape" { v.shown.set(false) }>
                <detail::Detail v/>
            </aside>
            <sheets::Sheets v live=live/>
        </main>
        <Nav vault=true/>
    }
}

/// 아래 두 칸 — 컴퓨터와 보관함 사이.
#[component]
pub fn Nav(vault: bool) -> impl IntoView {
    let st = expect_context::<AppState>();
    let go = move |s: Screen, h: &str| {
        st.toast.set(None);
        set_hash(h);
        st.screen.set(s);
    };
    view! {
        <nav class="vnav" class:v=vault aria-label="화면">
            <button aria-current=(!vault).then_some("page") on:click=move |_| if vault { go(Screen::List, "") }>{ic(icon::DESK, 24)}"컴퓨터"</button>
            <button aria-current=vault.then_some("page") on:click=move |_| if !vault { go(Screen::Vault, "#vault") }>{ic(icon::BOX, 24)}"보관함"</button>
        </nav>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_text_says_what_happened() {
        let h = 3_600_000;
        let run = |end, done| Run {
            start: h,
            last: h,
            end,
            done,
        };
        let now = (4 * h) as f64;
        for (r, failed, want) in [
            (
                run(2 * h, 3),
                0,
                (false, "마지막 정리 2시간 전, 3개 정리함"),
            ),
            (
                run(2 * h, 0),
                0,
                (false, "마지막 정리 2시간 전, 새로 정리한 것 없음"),
            ),
            (
                run(2 * h, 0),
                1,
                (true, "마지막 정리 2시간 전, 0개 정리함, 1개 실패"),
            ),
            (
                run(0, 1),
                0,
                (true, "3시간 전에 시작한 정리가 끝나지 않았습니다"),
            ),
        ] {
            assert_eq!(run_text(&r, failed, now), (want.0, want.1.to_owned()));
        }
        assert_eq!(
            run_text(&run(0, 1), 0, (h + 1) as f64).1,
            "정리하는 중, 1개 마침"
        );
    }
}
