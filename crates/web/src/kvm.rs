//! 마우스·키보드 함께 쓰기 설정(FR-026) — 옆 컴퓨터가 어느 쪽에 있는지 고른다. 잇기는 두 에이전트가 한다.
use crate::ui::{os_class, toast};
use crate::{api, errors, AppState};
use leptos::prelude::*;
use leptos::task::spawn_local;
use proto::{Device, KvmLayout, KvmReq, KvmState, Side, WsMsg};

pub fn on_hub(st: AppState, m: &WsMsg) -> bool {
    let WsMsg::KvmState { state } = m else {
        return false;
    };
    st.kvm.set(Some(state.clone()));
    true
}

/// 허브에 붙을 때마다 다시 받는다 — 끊긴 동안 바뀐 것을 놓치지 않게.
pub fn load(st: AppState) {
    spawn_local(async move {
        if let Ok(s) = api::get::<KvmState>("/api/kvm").await {
            st.kvm.set(Some(s));
        }
    });
}

/// `me` 와 이어진 기기와 그쪽 방향.
fn beside(l: Option<&KvmLayout>, me: &str) -> Option<(String, Side)> {
    let l = l?;
    if l.left == me {
        Some((l.right.clone(), Side::Right))
    } else if l.right == me {
        Some((l.left.clone(), Side::Left))
    } else {
        None
    }
}

fn layout(me: &str, peer: &str, side: Side) -> KvmLayout {
    let (l, r) = match side {
        Side::Left => (peer, me),
        Side::Right => (me, peer),
    };
    KvmLayout {
        left: l.into(),
        right: r.into(),
    }
}

/// 기기가 둘 이상일 때만 보인다.
#[component]
pub fn Share(device: Device) -> impl IntoView {
    let st = expect_context::<AppState>();
    let busy = RwSignal::new(false);
    let chosen = RwSignal::new(None::<String>);
    let me = StoredValue::new(device.id.clone());
    let others = Memo::new(move |_| {
        let me = me.get_value();
        st.devices.with(|v| {
            v.iter()
                .filter(|d| d.id != me)
                .map(|d| (d.id.clone(), d.name.clone()))
                .collect::<Vec<_>>()
        })
    });
    let now = Memo::new(move |_| {
        st.kvm.with(|k| {
            let k = k.as_ref()?;
            Some((beside(k.layout.as_ref(), &me.get_value()), k.up))
        })
    });
    let side = move || now.get().and_then(|(b, _)| b).map(|b| b.1);
    // 고른 것 → 지금 이어진 것 → 첫 기기.
    let peer = move || {
        let v = others.get();
        chosen
            .get()
            .or_else(|| now.get().and_then(|(b, _)| b).map(|b| b.0))
            .filter(|id| v.iter().any(|o| o.0 == *id))
            .or_else(|| v.first().map(|o| o.0.clone()))
    };
    let set = move |side: Option<Side>| {
        let layout = match (side, peer()) {
            (Some(s), Some(p)) => Some(layout(&me.get_value(), &p, s)),
            _ => None,
        };
        busy.set(true);
        spawn_local(async move {
            match api::post::<KvmState>("/api/kvm", &KvmReq { layout }).await {
                Ok(s) => st.kvm.set(Some(s)),
                Err(f) => toast(st.toast, true, errors::text(f).into()),
            }
            busy.set(false);
        });
    };
    let seg = move |text: &'static str, s: Option<Side>| {
        let on = move || now.get().is_some() && side() == s;
        view! {
            <button class:on=on aria-pressed=move || on().to_string() disabled=move || busy.get()
                on:click=move |_| set(s)>{text}</button>
        }
    };
    let name = device.name.clone();
    let place = move || {
        let v = others.get();
        let p = peer().and_then(|id| v.into_iter().find(|o| o.0 == id));
        p.map(|p| format!("{name} 옆 {}의 자리", p.1))
    };
    let state = move || {
        match now.get() {
        Some((Some(_), true)) => {
            "이어졌습니다. 마우스를 화면 끝에서 더 밀면 넘어갑니다. 멈추려면 Ctrl+Alt+Esc, 다시 누르면 풀립니다"
        }
        Some((Some(_), false)) => {
            "잇는 중입니다. 두 컴퓨터가 켜져 있고 같은 공유기에 있어야 합니다"
        }
        _ => "마우스 하나로 두 컴퓨터를 오갑니다",
    }
    };
    let cls = format!("kvm {}", os_class(device.os, true));
    view! {
        {move || (!others.with(Vec::is_empty) && now.get().is_some()).then(|| {
            let place = place.clone();
            view! {
                <section class=cls.clone() aria-label="마우스·키보드 함께 쓰기">
                    <h2>"마우스·키보드 함께 쓰기"</h2>
                    {(others.with(Vec::len) > 1).then(|| view! {
                        <select aria-label="함께 쓸 컴퓨터" on:change=move |e| chosen.set(Some(event_target_value(&e)))>
                            {others.get().into_iter().map(|(id, name)| {
                                let on = peer().as_deref() == Some(id.as_str());
                                view! { <option value=id selected=on>{name}</option> }
                            }).collect_view()}
                        </select>
                    })}
                    <p class="muted">{place}</p>
                    <div class="seg">{seg("끄기", None)}{seg("왼쪽", Some(Side::Left))}{seg("오른쪽", Some(Side::Right))}</div>
                    <p class="muted" role="status">{state}</p>
                </section>
            }
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_round_trips() {
        for s in [Side::Left, Side::Right] {
            let l = layout("me", "mac", s);
            assert_eq!(beside(Some(&l), "me"), Some(("mac".into(), s)));
            assert_ne!(beside(Some(&l), "mac").unwrap().1, s);
        }
        assert_eq!(beside(Some(&layout("a", "b", Side::Left)), "me"), None);
        assert_eq!(beside(None, "me"), None);
    }
}
