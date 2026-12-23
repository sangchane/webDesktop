//! Claude Code 권한 요청 카드(FR-023) — 어느 화면에서든 아래에 뜬다. 허용·거부를 허브로 보낸다.
use crate::ui::{ic, icon, os_word, tile, toast};
use crate::{api, hub, AppState};
use leptos::leptos_dom::helpers::{set_interval_with_handle, set_timeout};
use leptos::prelude::*;
use proto::{Os, WsMsg};
use std::time::Duration;

/// 03 ASK_ARM_MS — 카드가 바뀐 뒤 단추를 잠그는 시간. 두 번 누르기의 두 번째 탭이 새로 올라온 다른 요청을 허용하지 않게.
const ARM_MS: u64 = 700;

#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub id: String,
    pub device_id: String,
    pub project: String,
    pub tool: String,
    pub detail: String,
    /// 명령이 잘렸다 — 다 못 봤으니 허용 단추를 막는다.
    pub truncated: bool,
    /// 에이전트가 기다리는 끝 시각(이 브라우저 시계).
    pub until_ms: f64,
    /// 「나중에」를 눌러 카드 대신 노란 띠로 남겼다 — 거부가 아니다.
    pub later: bool,
}

/// 허브 글 중 권한 요청이면 목록에 반영하고 true.
pub fn on_hub(st: AppState, m: &WsMsg) -> bool {
    match m {
        WsMsg::AskNew {
            ask_id,
            device_id,
            project,
            tool,
            detail,
            truncated,
            wait_sec,
        } => {
            let a = Ask {
                id: ask_id.clone(),
                device_id: device_id.clone(),
                project: project.clone(),
                tool: tool.clone(),
                detail: detail.clone(),
                truncated: *truncated,
                until_ms: api::now_ms() + *wait_sec as f64 * 1000.0,
                later: false,
            };
            // ask.sync·재접속으로 같은 요청이 또 온다 — 하나만.
            st.asks.update(|v| {
                if !v.iter().any(|x| x.id == a.id) {
                    v.push(a)
                }
            });
            true
        }
        WsMsg::AskDone { ask_id, .. } => {
            st.asks.update(|v| v.retain(|x| &x.id != ask_id));
            true
        }
        _ => false,
    }
}

fn answer(st: AppState, a: &Ask, allow: bool) {
    let sent = hub::send(&WsMsg::AskAnswer {
        ask_id: a.id.clone(),
        device_id: a.device_id.clone(),
        allow,
    });
    if sent {
        st.asks.update(|v| v.retain(|x| x.id != a.id));
    } else {
        toast(
            st.toast,
            true,
            "허브와 끊겨 답을 보내지 못했습니다. 잠시 뒤 다시 누르세요".into(),
        );
    }
}

/// 도구마다 다른 물음 — 도구 이름은 카드 머리에 따로 늘 보인다.
fn question(tool: &str) -> &'static str {
    match tool {
        "Bash" | "PowerShell" => "이 명령을 실행할까요?",
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => "이 파일을 고칠까요?",
        _ => "이 작업을 허용할까요?",
    }
}

/// 요청한 기기 — (이름, OS). 목록에 아직 없으면 Windows 로 본다.
fn device_of(st: AppState, id: &str) -> (String, Os) {
    st.devices
        .with(|v| {
            v.iter()
                .find(|d| d.id == id)
                .map(|d| (d.name.clone(), d.os))
        })
        .unwrap_or_else(|| ("PC".into(), Os::Windows))
}

fn left_sec(until_ms: f64, now: RwSignal<f64>) -> u32 {
    // 1초 시계는 카드보다 먼저 찍혔을 수 있다 — 지금 시각과 큰 쪽으로.
    ((until_ms - now.get().max(api::now_ms())) / 1000.0)
        .ceil()
        .max(0.0) as u32
}

/// 1초 시계. 부른 화면이 사라지면 멈춘다.
fn clock() -> RwSignal<f64> {
    let now = RwSignal::new(api::now_ms());
    if let Ok(h) = set_interval_with_handle(move || now.set(api::now_ms()), Duration::from_secs(1))
    {
        on_cleanup(move || h.clear());
    }
    now
}

/// 「나중에」로 미룬 요청 — 어느 기기를 보고 있든 남는 노란 띠. 누르면 카드가 다시 뜬다.
#[component]
pub fn Band() -> impl IntoView {
    let st = expect_context::<AppState>();
    let now = clock();
    let first = Memo::new(move |_| st.asks.with(|v| v.iter().find(|a| a.later).cloned()));
    move || {
        first.get().map(|a| {
            let (id, until) = (a.id.clone(), a.until_ms);
            let (name, _) = device_of(st, &a.device_id);
            view! {
                <button class="band" on:click=move |_| st.asks.update(|v| {
                    v.iter_mut().filter(|x| x.id == id).for_each(|x| x.later = false)
                })>
                    {ic(icon::WARN, 24)}
                    <span class="t">{name}" 명령, 허용할까요?"</span>
                    <span class="n">{move || left_sec(until, now)}"초"</span>
                    {ic(icon::RIGHT, 20)}
                </button>
            }
        })
    }
}

#[component]
pub fn Asks() -> impl IntoView {
    let st = expect_context::<AppState>();
    let now = clock();
    // 지난 카드 치우기 — 에이전트가 시간 초과면 ask.done 을 보내지만 끊긴 동안은 못 받는다.
    Effect::new(move |_| {
        let t = now.get();
        if st
            .asks
            .with_untracked(|v| v.iter().any(|a| a.until_ms <= t))
        {
            st.asks.update(|v| v.retain(|a| a.until_ms > t));
        }
    });
    // 맨 앞 카드가 바뀔 때만 다시 그린다 — 뒤에 요청이 붙거나 기기 상태가 와도 보고 있는 카드(스크롤·잠금)는 그대로.
    let first = Memo::new(move |_| st.asks.with(|v| v.iter().find(|a| !a.later).cloned()));
    let more = move || {
        st.asks
            .with(|v| v.iter().filter(|a| !a.later).count().saturating_sub(1))
    };
    // 카드 뒤는 막아 둔다. 카드가 사라진 뒤에도 ARM_MS 동안 — 두 번 누르기의 두 번째 탭이 뒤의 「잠그기」에 닿지 않게.
    let shield = RwSignal::new(false);
    Effect::new(move |_| {
        if first.with(Option::is_some) {
            shield.set(true);
        } else if shield.get_untracked() {
            set_timeout(
                move || shield.set(first.with_untracked(Option::is_some)),
                Duration::from_millis(ARM_MS),
            );
        }
    });
    view! {
        {move || shield.get().then(|| view! { <div class="shield"></div> })}
        {move || first.get().map(|a| card(st, a, now, more))}
    }
}

fn card(
    st: AppState,
    a: Ask,
    now: RwSignal<f64>,
    more: impl Fn() -> usize + Send + Sync + 'static,
) -> impl IntoView {
    let armed = RwSignal::new(false);
    set_timeout(
        move || {
            let _ = armed.try_set(true);
        },
        Duration::from_millis(ARM_MS),
    );
    let (name, os) = untrack(|| device_of(st, &a.device_id));
    let until = a.until_ms;
    let left = move || left_sec(until, now);
    let bar = move || {
        let pct = left() as f64 * 100.0 / proto::ASK_WAIT_SEC as f64;
        format!("transform: scaleX({:.3})", (pct / 100.0).min(1.0))
    };
    let truncated = a.truncated;
    let (deny, allow, later) = (a.clone(), a.clone(), a.id.clone());
    let place = if a.project.is_empty() {
        format!("Claude Code, {}", a.tool)
    } else {
        format!("Claude Code, {} 폴더, {}", a.project, a.tool)
    };
    let cls = format!("card ask {}", crate::ui::os_class(os, true));
    view! {
        <section class=cls role="alertdialog" aria-labelledby="ask-title" aria-describedby="ask-detail">
            <div class="ask-head">
                {tile(os, true, 44)}
                <div class="who"><b>{name}</b><span class="muted">{place}</span></div>
                <button class="link" on:click=move |_| st.asks.update(|v| {
                    v.iter_mut().filter(|x| x.id == later).for_each(|x| x.later = true)
                })>"나중에"</button>
            </div>
            <h2 id="ask-title">{question(&a.tool)}</h2>
            <pre id="ask-detail" class="ask-detail">{a.detail.clone()}</pre>
            {truncated.then(|| view! { <p class="warn">"명령이 길어 다 보이지 않습니다. 허용은 "{os_word(os)}" 에서 하세요"</p> })}
            <div class="left"><span class="fill" style=bar></span></div>
            <p class="muted">{left}"초 남음. 지나면 실행하지 않고 "{os_word(os)}" 화면에서 다시 묻습니다"
                {move || (more() > 0).then(|| view! { ". 기다리는 요청 "{more()}"개 더" })}</p>
            <div class="two">
                <button class="big-btn deny" data-ask="deny" disabled=move || !armed.get()
                    on:click=move |_| answer(st, &deny, false)>"거부"</button>
                <button class="big-btn go" data-ask="allow" disabled=move || !armed.get() || truncated
                    on:click=move |_| answer(st, &allow, true)>"허용"</button>
            </div>
        </section>
    }
}
