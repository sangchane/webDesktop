//! 첫 화면(E-02·M-01 — 기기 고르기·마지막 화면·패널)과 기기 추가(E-03) 화면 — 03 「화면 스케치」.
use crate::api;
use crate::errors::{self, Fail};
use crate::panel::Panel;
use crate::shot;
use crate::ui::{ic, icon, os_class, os_name, tile, toast};
use crate::{ask, AppState, Load, Screen};
use leptos::leptos_dom::helpers::set_interval_with_handle;
use leptos::prelude::*;
use leptos::task::spawn_local;
use proto::{Device, EnrollCode, Os, Perm};
use std::time::Duration;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// 지난 시간 → 「3일 전」.
pub fn ago(ms: f64) -> String {
    let m = (ms / 60_000.0).floor().max(0.0) as u64;
    match m {
        0 => "방금".into(),
        1..=59 => format!("{m}분 전"),
        60..=1439 => format!("{}시간 전", m / 60),
        _ => format!("{}일 전", m / 1440),
    }
}

fn perm_need(p: Perm) -> Option<&'static str> {
    match p {
        Perm::Ok => None,
        Perm::NeedScreen => Some("화면 기록"),
        Perm::NeedAccess => Some("손쉬운 사용"),
        Perm::NeedLocalnet => Some("로컬 네트워크"),
        Perm::NeedMulti => Some("여러 권한"),
    }
}

fn seen_ago(d: &Device) -> Option<String> {
    let t = js_sys::Date::parse(d.last_seen_at.as_deref()?);
    (!t.is_nan()).then(|| ago(js_sys::Date::now() - t))
}

const SEL_KEY: &str = "webdesktop.device";

/// 지난번에 고른 기기.
pub fn saved() -> Option<String> {
    let s = api::window().local_storage().ok().flatten()?;
    s.get_item(SEL_KEY).ok().flatten()
}

pub fn select(st: AppState, id: String) {
    if let Ok(Some(s)) = api::window().local_storage() {
        let _ = s.set_item(SEL_KEY, &id);
    }
    st.toast.set(None);
    st.sel.set(Some(id));
}

/// 고른 기기가 없으면 지금 보이는 기기로 굳힌다 — 그 기기가 잠깐 끊겨도 패널이 다른 컴퓨터로 바뀌지 않게.
pub fn pin(st: AppState) {
    let sel = st.sel.get_untracked();
    let id = st.devices.with_untracked(|v| {
        let v = ordered(v.clone());
        pick(&v, sel.as_deref())
            .filter(|d| d.connectable)
            .map(|d| d.id.clone())
    });
    if id.is_some() && id != sel {
        st.sel.set(id);
    }
}

/// 켜진 기기 먼저, 그 안에서는 허브가 준 이름 차례.
fn ordered(mut v: Vec<Device>) -> Vec<Device> {
    v.sort_by_key(|d| !d.online);
    v
}

/// 보일 기기 — 고른 것이 있으면 그것, 없으면 지금 열 수 있는 첫 기기.
fn pick<'a>(v: &'a [Device], sel: Option<&str>) -> Option<&'a Device> {
    v.iter()
        .find(|d| Some(d.id.as_str()) == sel)
        .or_else(|| v.iter().find(|d| d.connectable))
        .or_else(|| v.iter().find(|d| d.online))
        .or(v.first())
}

/// 큰 단추에 쓸 말 — (제목, 둘째 줄). 열 수 있으면 둘째 줄이 없다.
fn headline(d: &Device, seen_ago: Option<&str>) -> (String, Option<String>) {
    if d.online && d.connectable {
        return (format!("{} 화면 열기", d.name), None);
    }
    let sub = match (d.online, perm_need(d.perm)) {
        (true, Some(p)) => format!("{p} 권한을 허용하세요"),
        (true, None) => "준비 중입니다. 잠시 뒤 켜집니다".into(),
        (false, _) => {
            let seen = seen_ago.map_or("접속한 적 없음".into(), |a| {
                format!("마지막 접속 {a}")
            });
            if d.offline_long {
                format!("하루 넘게 꺼짐, {seen}")
            } else {
                format!("꺼짐, {seen}")
            }
        }
    };
    (d.name.clone(), Some(sub))
}

pub fn open(st: AppState, d: Device) {
    st.toast.set(None);
    st.screen.set(Screen::Remote {
        device: d,
        t0: api::now_ms(),
    });
}

/// 화면 그림이 없을 때 — OS 마다 다른 책상 그림(Windows 는 아래 작업 표시줄, Mac 은 위 막대와 독).
fn art(os: Os) -> &'static str {
    match os {
        Os::Windows => {
            r##"<svg viewBox="0 0 390 219" preserveAspectRatio="xMidYMid slice"><rect width="390" height="219" fill="#0E3A86"/><circle cx="340" cy="90" r="130" fill="#1C5BC4"/><rect x="38" y="26" width="226" height="147" rx="6" fill="#14181F"/><path d="M52 56h92" stroke="#8FD3A6" stroke-width="4"/><path d="M52 69h150M52 82h118" stroke="#C9CED6" stroke-width="4"/><path d="M52 95h70" stroke="#F5B544" stroke-width="4"/><rect y="199" width="390" height="20" fill="#0B1526"/><path d="M152 209h10M170 209h10M188 209h10M206 209h10" stroke="#6F86AB" stroke-width="10"/></svg>"##
        }
        Os::Macos => {
            r##"<svg viewBox="0 0 390 219" preserveAspectRatio="xMidYMid slice"><rect width="390" height="219" fill="#5C5870"/><circle cx="90" cy="230" r="150" fill="#7C748F"/><rect width="390" height="12" fill="#23222B"/><rect x="60" y="30" width="250" height="140" rx="9" fill="#1B1C22"/><circle cx="72" cy="40" r="3" fill="#FF7A70"/><circle cx="83" cy="40" r="3" fill="#F5B544"/><circle cx="94" cy="40" r="3" fill="#62C46B"/><path d="M76 62h92" stroke="#8FD3A6" stroke-width="4"/><path d="M76 75h150M76 88h118" stroke="#C9CED6" stroke-width="4"/><rect x="105" y="185" width="180" height="26" rx="8" fill="#39364A"/><path d="M116 198h14M144 198h14M172 198h14M200 198h14M228 198h14M256 198h14" stroke="#C6C3D1" stroke-width="14"/></svg>"##
        }
    }
}

fn hero(st: AppState, d: Device) -> impl IntoView {
    let go = d.online && d.connectable;
    let (title, sub) = headline(&d, seen_ago(&d).as_deref());
    let warn = d.online && !go;
    let cls = format!("open {}", os_class(d.os, go));
    let pic = match shot::load(&d.id) {
        Some((t, url)) => view! {
            <img src=url alt=format!("{} 마지막 화면", d.name)/>
            <span class="when">{ago(js_sys::Date::now() - t)}</span>
        }
        .into_any(),
        None => {
            view! { <span class="art" aria-hidden="true" inner_html=art(d.os)></span> }.into_any()
        }
    };
    view! {
        <button class=cls class:warn=warn disabled=!go data-open=d.id.clone() on:click=move |_| open(st, d.clone())>
            <span class="pic">{pic}</span>
            <span class="foot">
                <span class="t"><b>{title}</b>{sub.map(|s| view! { <span class="s">{s}</span> })}</span>
                {go.then(|| ic(icon::RIGHT, 24))}
                {warn.then(|| ic(icon::WARN, 24))}
            </span>
        </button>
    }
}

#[component]
pub fn List() -> impl IntoView {
    let st = expect_context::<AppState>();
    let current = Memo::new(move |_| {
        let sel = st.sel.get();
        st.devices
            .with(|v| pick(&ordered(v.clone()), sel.as_deref()).cloned())
    });
    // 단추를 누르는 중에 상태가 바뀌어도 패널을 다시 그리지 않게 기기 하나당 한 번만.
    let panel_of = Memo::new(move |_| {
        current
            .get()
            .map(|d| (d.id.clone(), d.name.clone(), d.online))
    });
    let chip = move |d: Device| {
        let id = d.id.clone();
        let on = {
            let id = d.id.clone();
            move || current.with(|c| c.as_ref().is_some_and(|c| c.id == id))
        };
        let on2 = on.clone();
        let warn = d.online && !d.connectable;
        let sub = match (d.online, warn) {
            (false, _) => "꺼짐",
            (true, true) => "확인 필요",
            _ => os_name(d.os),
        };
        view! {
            <li><button class=format!("dev {}", os_class(d.os, d.online)) class:on=on aria-pressed=move || on2().to_string()
                data-device=d.id.clone() on:click=move |_| select(st, id.clone())>
                {tile(d.os, d.online, 36)}
                <span class="nm"><b>{d.name.clone()}</b><span class="s" class:warn=warn>{sub}</span></span>
            </button></li>
        }
    };
    let body = move || {
        match st.load.get() {
        Load::Loading => view! {
            <div class="hero" aria-busy="true"><div class="skeleton"></div></div>
        }
        .into_any(),
        Load::Failed(f) => view! {
            <div class="hero empty">
                <p>{errors::text(f)}</p>
                <button class="primary" on:click=|_| { let _ = api::window().location().reload(); }>"다시 시도"</button>
            </div>
        }
        .into_any(),
        Load::Ready if st.devices.with(Vec::is_empty) => view! {
            <div class="hero empty">
                <p>"아직 기기가 없습니다"</p>
                <button class="primary" on:click=move |_| st.screen.set(Screen::Add)>"첫 PC 추가"</button>
            </div>
        }
        .into_any(),
        Load::Ready => view! {
            <div class="hero">{move || current.get().map(|d| hero(st, d))}</div>
            <div class="side">
                <ask::Band/>
                {move || panel_of.get().and_then(|_| current.get_untracked()).map(|device| {
                    if !device.online {
                        return view! { <p class="muted">"컴퓨터를 켜면 저절로 연결됩니다. 켜져 있다면 잠자기와 인터넷을 확인하세요"</p> }.into_any();
                    }
                    let cls = os_class(device.os, true);
                    view! { <div class=cls><Panel device/></div> }.into_any()
                })}
                {move || panel_of.get().and_then(|_| current.get_untracked()).map(|device| view! { <crate::kvm::Share device/> })}
            </div>
        }
        .into_any(),
    }
    };
    view! {
        <main class="home">
            <header class="devs">
                <h1>"내 기기"</h1>
                <ul>{move || ordered(st.devices.get()).into_iter().map(chip).collect_view()}</ul>
                <button class="add" aria-label="기기 추가" on:click=move |_| { st.toast.set(None); st.screen.set(Screen::Add) }>{ic(icon::PLUS, 24)}</button>
                {move || st.hub.get().and_then(Result::err).map(|f| view! {
                    <p class="stale" role="status">{errors::text(f)}". 상태가 늦을 수 있습니다"</p>
                })}
            </header>
            {body}
        </main>
        <crate::vault::Nav vault=false/>
    }
}

/// 「ABCD2345」 → 「ABCD 2345」.
fn spaced(code: &str) -> String {
    let (a, b) = code.split_at(code.len() / 2);
    format!("{a} {b}")
}

/// 이 브라우저가 공유 창을 띄울 수 있나(폰·태블릿만 — PC 에서는 링크 복사가 더 빠르다).
fn can_share() -> bool {
    let n = api::window().navigator();
    n.max_touch_points() > 0 && js_sys::Reflect::has(&n, &"share".into()).unwrap_or(false)
}

fn send_link(st: AppState, url: String) {
    let n = api::window().navigator();
    if can_share() {
        let data = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&data, &"url".into(), &url.into());
        // 공유 창을 닫은 것도 실패로 온다 — 알리지 않는다.
        if let Some(f) = js_sys::Reflect::get(&n, &"share".into())
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            if let Ok(p) = f.call1(&n, &data) {
                let p: js_sys::Promise = p.unchecked_into();
                spawn_local(async move {
                    let _ = JsFuture::from(p).await;
                });
            }
        }
        return;
    }
    let p = n.clipboard().write_text(&url);
    spawn_local(async move {
        match JsFuture::from(p).await {
            Ok(_) => toast(st.toast, false, "링크를 복사했습니다".into()),
            Err(_) => toast(
                st.toast,
                true,
                "복사가 막혔습니다. 아래 링크를 직접 복사하세요".into(),
            ),
        }
    });
}

#[component]
pub fn Add() -> impl IntoView {
    let st = expect_context::<AppState>();
    let code = RwSignal::new(None::<Result<EnrollCode, Fail>>);
    let now = RwSignal::new(js_sys::Date::now());
    let fetch = move || {
        code.set(None);
        spawn_local(async move {
            code.set(Some(
                api::post::<EnrollCode>("/api/enroll-codes", &()).await,
            ));
        });
    };
    fetch();
    if let Ok(h) =
        set_interval_with_handle(move || now.set(js_sys::Date::now()), Duration::from_secs(1))
    {
        on_cleanup(move || h.clear());
    }
    // 허브와 폰 시계가 조금 달라도 수명보다 길게 보이지 않게.
    let left = move |expires_at: &str| {
        let ms = js_sys::Date::parse(expires_at) - now.get();
        if ms.is_nan() || ms < 1000.0 {
            0
        } else {
            ((ms / 1000.0) as u64).min(proto::REG_CODE_TTL_MIN * 60)
        }
    };
    let body = move || match code.get() {
        None => view! { <p class="muted" aria-busy="true">"코드를 받는 중…"</p> }.into_any(),
        Some(Err(f)) => view! {
            <div class="empty">
                <p>{errors::text(f)}</p>
                <button class="primary" on:click=move |_| fetch()>"다시 받기"</button>
            </div>
        }
        .into_any(),
        Some(Ok(c)) => {
            let link = c.install_links.windows.clone();
            let (l2, exp, exp2) = (link.clone(), c.expires_at.clone(), c.expires_at.clone());
            let (share_ic, share) = if can_share() {
                (icon::UP, "링크 보내기")
            } else {
                (icon::COPY, "링크 복사")
            };
            view! {
                <section class="step">
                    <p>"추가할 PC 에서 이 링크를 열고 설치하세요"</p>
                    <div class="two">
                        <button class="primary" on:click=move |_| send_link(st, l2.clone())>{ic(share_ic, 20)}{share}</button>
                        <a class="secondary" href=link.clone()>{ic(icon::DOWN, 20)}"여기서 받기"</a>
                    </div>
                    <code class="link-text">{link}</code>
                </section>
                <section class="step">
                    <p>"설치 창에 이 코드를 넣으세요"</p>
                    <div class="codebox">
                        <p class="code" data-code=c.code.clone()>{spaced(&c.code)}</p>
                        <div class="left"><span class="fill" style=move || format!(
                            "transform: scaleX({:.3})", left(&exp) as f64 / (proto::REG_CODE_TTL_MIN * 60) as f64
                        )></span></div>
                        <p class="codefoot">
                            <span class="muted">{move || match left(&exp2) {
                                0 => "만료됨. 새 코드를 받으세요".to_string(),
                                s => format!("{}분 {}초 남음", s / 60, s % 60),
                            }}</span>
                            <button class="link strong" on:click=move |_| fetch()>"새 코드"</button>
                        </p>
                    </div>
                </section>
                <p class="muted">"PC 가 붙으면 저절로 첫 화면으로 돌아갑니다"</p>
            }
            .into_any()
        }
    };
    view! {
        <main class="page win">
            <header class="bar">
                <button class="icon" aria-label="목록으로" on:click=move |_| st.screen.set(Screen::List)>{ic(icon::BACK, 24)}</button>
                <h1>"기기 추가"</h1>
            </header>
            <div class="two">
                <div class="os-pick on">{tile(Os::Windows, true, 56)}<b>"Windows"</b><span class="muted">"설치 파일 있음"</span></div>
                <div class="os-pick" aria-disabled="true">{tile(Os::Macos, false, 56)}<b>"Mac"</b><span class="muted">"아직 설치할 수 없음"</span></div>
            </div>
            {body}
        </main>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(online: bool, perm: Perm, connectable: bool, offline_long: bool) -> Device {
        Device {
            id: "d1".into(),
            name: "집 PC".into(),
            os: Os::Windows,
            online,
            last_seen_at: None,
            perm,
            connectable,
            offline_long,
        }
    }

    #[test]
    fn ago_steps() {
        assert_eq!(ago(30_000.0), "방금");
        assert_eq!(ago(5.0 * 60_000.0), "5분 전");
        assert_eq!(ago(3.0 * 3_600_000.0), "3시간 전");
        assert_eq!(ago(3.0 * 86_400_000.0), "3일 전");
        assert_eq!(ago(-5.0), "방금");
    }

    #[test]
    fn headline_says_what_a_tap_does() {
        assert_eq!(
            headline(&dev(true, Perm::Ok, true, false), None),
            ("집 PC 화면 열기".into(), None)
        );
        let sub = |d: &Device, a| headline(d, a).1.unwrap();
        assert_eq!(
            sub(&dev(true, Perm::NeedScreen, false, false), None),
            "화면 기록 권한을 허용하세요"
        );
        assert!(sub(&dev(true, Perm::Ok, false, false), None).starts_with("준비 중"));
        assert_eq!(
            sub(&dev(false, Perm::Ok, false, false), Some("3시간 전")),
            "꺼짐, 마지막 접속 3시간 전"
        );
        assert_eq!(
            sub(&dev(false, Perm::Ok, false, true), Some("3일 전")),
            "하루 넘게 꺼짐, 마지막 접속 3일 전"
        );
    }

    #[test]
    fn pick_prefers_choice_then_connectable() {
        let mut v = vec![
            dev(false, Perm::Ok, false, false),
            dev(true, Perm::Ok, true, false),
        ];
        v[0].id = "off".into();
        v[1].id = "on".into();
        assert_eq!(pick(&v, None).unwrap().id, "on");
        assert_eq!(pick(&v, Some("off")).unwrap().id, "off");
        assert_eq!(pick(&v, Some("지운 기기")).unwrap().id, "on");
        assert_eq!(ordered(v)[0].id, "on");
        assert!(pick(&[], None).is_none());
    }

    #[test]
    fn code_is_split_in_half() {
        assert_eq!(spaced("ABCD2345"), "ABCD 2345");
    }
}
