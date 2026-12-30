//! 함께 쓰기의 규칙 — 커서가 언제 넘어가고 돌아오나, 무엇을 삼키나, 비상 단축키(FR-026). OS·통신 없음.
//! 훅 안에서 불린다: 짧게 끝나야 하고, 상대가 조용하면 여기서 바로 커서를 돌려준다(연결 실이 멈춰도 입력이 갇히지 않게).
use proto::{Input, KvmMsg, MouseButton, Side, KVM_PUSH_PX, KVM_SILENT_MS};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ESC: u16 = 0x29;
/// 한/영·한자 — 놓기를 안 알리는 자판이 있어 「누른 채」로 세지 않는다.
const LANG: [u16; 2] = [0x90, 0x91];
/// 돌아온 커서를 끝에서 이만큼 안쪽에 둔다.
const INSET: f64 = 2.0;

/// 이 컴퓨터의 마우스·키보드가 낸 것(다른 프로그램이 만든 입력은 훅이 거른다).
#[derive(Debug, Clone, Copy)]
pub enum Raw {
    /// 지금 커서 자리와 이번 움직임.
    Move {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
    },
    Button(MouseButton, bool),
    /// 옮기지 않는 단추(앞·뒤로) — 번호, 눌림.
    OtherButton(u8, bool),
    /// 아래·오른쪽이 +, px.
    Wheel {
        dx: f32,
        dy: f32,
    },
    Key {
        hid: u16,
        down: bool,
    },
}

/// 모니터 전체를 두르는 네모.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// 커서를 붙잡거나 놓아 이 자리에 둔다 — 부른 쪽이 OS 에 시킨다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grab {
    Away,
    Home(f64, f64),
}

#[derive(Default)]
pub struct Out {
    /// 이 컴퓨터에는 전하지 않는다.
    pub swallow: bool,
    pub grab: Option<Grab>,
    /// (잃어도 되는 움직임인가, 메시지)
    pub send: Vec<(bool, KvmMsg)>,
}

pub struct Core {
    side: Side,
    pub bounds: Rect,
    /// 상대 화면 크기 — 없으면 아직 안 이어짐.
    peer: Option<(f64, f64)>,
    /// 상대 화면에서의 커서 자리. Some = 지금 상대를 몰고 있다.
    away: Option<(f64, f64)>,
    /// 끝에서 바깥으로 민 거리.
    push: f64,
    /// 상대에게서 마지막으로 무엇이든 받은 때.
    pub beat: Instant,
    paused: Arc<AtomicBool>,
    /// 누르고 있는 수정키(단축키 알아보기).
    mods: HashSet<u16>,
    /// 비상 단축키의 Esc 를 누르고 있다 — 자동 반복이 멈춤을 다시 뒤집지 않게.
    esc_held: bool,
    /// 이 컴퓨터에서 누른 단추 수 — 끌고 있는 동안은 넘어가지 않는다.
    local_buttons: HashSet<u8>,
    /// 이 컴퓨터에서 누른 채인 키 — 넘어간 뒤의 자동 반복·놓기도 이 컴퓨터로.
    local_keys: HashSet<u16>,
    /// 상대에 누른 키·단추 — 놓기를 같은 쪽으로 보낸다.
    keys: HashSet<u16>,
    buttons: HashSet<u8>,
    seq: u32,
}

impl Core {
    pub fn new(side: Side, bounds: Rect, paused: Arc<AtomicBool>, now: Instant) -> Self {
        Self {
            side,
            bounds,
            peer: None,
            away: None,
            push: 0.0,
            beat: now,
            paused,
            mods: HashSet::new(),
            esc_held: false,
            local_buttons: HashSet::new(),
            local_keys: HashSet::new(),
            keys: HashSet::new(),
            buttons: HashSet::new(),
            seq: 0,
        }
    }

    pub fn linked(&mut self, w: f64, h: f64) {
        self.peer = Some((w, h));
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn is_away(&self) -> bool {
        self.away.is_some()
    }

    pub fn silent(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.beat) > Duration::from_millis(KVM_SILENT_MS)
    }

    /// 화면이 잠기면 수정키 놓기를 못 본다 — 눌린 것으로 남으면 Esc 하나가 단축키가 된다.
    pub fn forget_mods(&mut self) {
        self.mods.clear();
        self.esc_held = false;
        self.local_buttons.clear();
        self.local_keys.clear();
    }

    /// 몰던 것을 거둔다. 이미 여기 있으면 빈 Out.
    pub fn recall(&mut self) -> Out {
        let mut out = Out::default();
        let Some((_, y)) = self.away.take() else {
            return out;
        };
        self.push = 0.0;
        self.keys.clear();
        self.buttons.clear();
        let b = self.bounds;
        let at = y / self.peer.map_or(1.0, |p| p.1).max(1.0);
        let x = match self.side {
            Side::Left => b.left + INSET,
            Side::Right => b.right - 1.0 - INSET,
        };
        out.grab = Some(Grab::Home(
            x,
            b.top + at.clamp(0.0, 1.0) * (b.bottom - b.top - 1.0),
        ));
        out.send.push((false, KvmMsg::Leave {}));
        out
    }

    fn seq(&mut self) -> u32 {
        self.seq = self.seq.wrapping_add(1);
        self.seq
    }

    fn position(&mut self) -> Option<KvmMsg> {
        let ((x, y), (w, h)) = (self.away?, self.peer?);
        let unit = |v: f64, max: f64| (v / (max - 1.0).max(1.0)).clamp(0.0, 1.0) as f32;
        Some(KvmMsg::In {
            i: Input::MouseMove {
                seq: self.seq(),
                x: unit(x, w),
                y: unit(y, h),
            },
        })
    }

    pub fn on(&mut self, raw: Raw, now: Instant) -> Out {
        if let Raw::Key { hid, down } = raw {
            if (0xE0..=0xE7).contains(&hid) {
                if down {
                    self.mods.insert(hid);
                } else {
                    self.mods.remove(&hid);
                }
            }
            // 비상 단축키 Ctrl+Alt+Esc — 다른 무엇보다 먼저. 커서를 거두고 멈춘다, 다시 누르면 풀린다.
            let held = |a, b| self.mods.contains(&a) || self.mods.contains(&b);
            if hid == ESC && down && held(0xE0, 0xE4) && held(0xE2, 0xE6) {
                if std::mem::replace(&mut self.esc_held, true) {
                    return Out {
                        swallow: true,
                        ..Out::default()
                    };
                }
                let paused = !self.paused();
                self.paused.store(paused, Ordering::Relaxed);
                let mut out = self.recall();
                if paused {
                    out.send.push((false, KvmMsg::Stop {}));
                }
                out.swallow = true;
                return out;
            }
            if hid == ESC && !down {
                self.esc_held = false;
            }
        }
        // 상대가 조용하다 — 이 입력부터 이 컴퓨터로.
        if self.away.is_some() && self.silent(now) {
            return self.recall();
        }
        if self.away.is_some() {
            self.on_away(raw)
        } else {
            self.on_home(raw, now)
        }
    }

    fn on_home(&mut self, raw: Raw, now: Instant) -> Out {
        let mut out = Out::default();
        match raw {
            Raw::Button(b, down) => {
                if down {
                    self.local_buttons.insert(b as u8);
                } else {
                    self.local_buttons.remove(&(b as u8));
                }
            }
            Raw::Move { x, y, dx, .. } => {
                let b = self.bounds;
                let (at_edge, outward) = match self.side {
                    Side::Left => (x <= b.left, -dx),
                    Side::Right => (x >= b.right - 1.0, dx),
                };
                let ready = self.peer.is_some()
                    && !self.paused()
                    && !self.silent(now)
                    && self.local_buttons.is_empty();
                if !at_edge || !ready || outward < 0.0 {
                    self.push = 0.0;
                    return out;
                }
                self.push += outward;
                if self.push < KVM_PUSH_PX {
                    return out;
                }
                self.push = 0.0;
                let (w, h) = self.peer.unwrap_or((1.0, 1.0));
                let at = ((y - b.top) / (b.bottom - b.top - 1.0).max(1.0)).clamp(0.0, 1.0);
                let x = match self.side {
                    Side::Left => w - 1.0,
                    Side::Right => 0.0,
                };
                self.away = Some((x, at * (h - 1.0)));
                out.swallow = true;
                out.grab = Some(Grab::Away);
                out.send.push((false, KvmMsg::Enter {}));
                out.send.extend(self.position().map(|m| (false, m)));
            }
            Raw::OtherButton(n, down) => {
                // 왼쪽·오른쪽·가운데(0~2)와 겹치지 않게.
                if down {
                    self.local_buttons.insert(n | 0x80);
                } else {
                    self.local_buttons.remove(&(n | 0x80));
                }
            }
            Raw::Key { hid, down: true } if !LANG.contains(&hid) => {
                self.local_keys.insert(hid);
            }
            Raw::Key { hid, down: false } => {
                self.local_keys.remove(&hid);
            }
            _ => {}
        }
        out
    }

    fn on_away(&mut self, raw: Raw) -> Out {
        let mut out = Out {
            swallow: true,
            ..Out::default()
        };
        let (Some((x, y)), Some((w, h))) = (self.away, self.peer) else {
            return Out::default();
        };
        match raw {
            Raw::Move { dx, dy, .. } => {
                let nx = x + dx;
                // 들어온 쪽 끝을 밀면 돌아온다. 끌고 있는 동안은 상대 화면에 머문다.
                let back = match self.side {
                    Side::Left => nx - (w - 1.0),
                    Side::Right => -nx,
                };
                self.push = if back > 0.0 && self.buttons.is_empty() {
                    self.push + back
                } else {
                    0.0
                };
                self.away = Some((nx.clamp(0.0, w - 1.0), (y + dy).clamp(0.0, h - 1.0)));
                if self.push >= KVM_PUSH_PX {
                    return Out {
                        swallow: true,
                        ..self.recall()
                    };
                }
                out.send.extend(self.position().map(|m| (true, m)));
            }
            Raw::Button(b, down) => {
                if down {
                    self.buttons.insert(b as u8);
                } else if !self.buttons.remove(&(b as u8)) {
                    out.swallow = false;
                    return out;
                }
                // 앞 움직임을 잃었어도 맞는 자리에서 눌리게 자리를 먼저.
                out.send.extend(self.position().map(|m| (false, m)));
                let i = Input::MouseButton {
                    seq: self.seq(),
                    button: b,
                    down,
                };
                out.send.push((false, KvmMsg::In { i }));
            }
            Raw::OtherButton(..) => {}
            Raw::Wheel { dx, dy } => {
                let i = Input::Wheel {
                    seq: self.seq(),
                    dx,
                    dy,
                };
                out.send.push((false, KvmMsg::In { i }));
            }
            Raw::Key { hid, down } => {
                // 넘어오기 전에 누른 키의 반복·놓기 — 이 컴퓨터가 받아야 눌린 채 남지 않는다.
                let local = if down {
                    self.local_keys.contains(&hid)
                } else {
                    self.local_keys.remove(&hid)
                };
                if down && !local {
                    self.keys.insert(hid);
                } else if local || !self.keys.remove(&hid) {
                    out.swallow = false;
                    return out;
                }
                let i = Input::Key {
                    seq: self.seq(),
                    hid_usage: hid,
                    down,
                };
                out.send.push((false, KvmMsg::In { i }));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Rect = Rect {
        left: 0.0,
        top: 0.0,
        right: 1920.0,
        bottom: 1080.0,
    };

    fn core(side: Side) -> (Core, Instant) {
        let t = Instant::now();
        let mut c = Core::new(side, B, Arc::default(), t);
        c.linked(1470.0, 956.0);
        (c, t)
    }
    fn mv(x: f64, dx: f64) -> Raw {
        Raw::Move {
            x,
            y: 540.0,
            dx,
            dy: 0.0,
        }
    }
    fn key(hid: u16, down: bool) -> Raw {
        Raw::Key { hid, down }
    }
    fn cross(c: &mut Core, t: Instant) {
        assert_eq!(c.on(mv(1919.0, 60.0), t).grab, Some(Grab::Away));
    }

    #[test]
    fn crosses_only_after_a_push_and_comes_back() {
        let (mut c, t) = core(Side::Right);
        assert!(!c.on(mv(1919.0, 30.0), t).swallow, "살짝 민 것");
        c.on(mv(1800.0, -5.0), t);
        assert!(!c.on(mv(1919.0, 30.0), t).swallow, "안쪽으로 가면 처음부터");
        let o = c.on(mv(1919.0, 30.0), t);
        assert!(o.swallow && c.is_away());
        assert!(matches!(o.send[0].1, KvmMsg::Enter {}));
        assert!(
            matches!(o.send[1], (false, KvmMsg::In { i: Input::MouseMove { x, y, .. } }) if x == 0.0 && (y - 0.5).abs() < 0.01)
        );
        assert!(matches!(
            c.on(mv(1919.0, 100.0), t).send[0],
            (true, KvmMsg::In { .. })
        ));
        assert!(c.on(mv(1919.0, -100.0), t).grab.is_none(), "끝에 닿음");
        let o = c.on(mv(1919.0, -60.0), t);
        assert!(
            matches!(o.grab, Some(Grab::Home(x, y)) if x == 1917.0 && (y - 540.0).abs() < 2.0),
            "{:?}",
            o.grab
        );
        assert!(matches!(o.send[0].1, KvmMsg::Leave {}));
        assert!(!c.on(mv(1000.0, 5.0), t).swallow);
    }

    #[test]
    fn left_side_mirrors() {
        let (mut c, t) = core(Side::Left);
        assert!(!c.on(mv(1919.0, 90.0), t).swallow);
        let o = c.on(mv(0.0, -60.0), t);
        assert!(matches!(&o.send[1].1, KvmMsg::In { i: Input::MouseMove { x, .. } } if *x == 1.0));
        assert!(matches!(
            c.on(mv(0.0, 60.0), t).grab,
            Some(Grab::Home(2.0, _))
        ));
    }

    #[test]
    fn dragging_and_unlinked_do_not_cross() {
        let (mut c, t) = core(Side::Right);
        c.on(Raw::Button(MouseButton::Left, true), t);
        assert!(!c.on(mv(1919.0, 90.0), t).swallow);
        c.on(Raw::Button(MouseButton::Left, false), t);
        c.on(Raw::OtherButton(1, true), t);
        assert!(!c.on(mv(1919.0, 90.0), t).swallow, "옆 단추를 누른 채");
        c.on(Raw::OtherButton(1, false), t);
        cross(&mut c, t);
        let mut c = Core::new(Side::Right, B, Arc::default(), t);
        assert!(!c.on(mv(1919.0, 90.0), t).swallow);
    }

    #[test]
    fn emergency_key_returns_and_pauses_until_pressed_again() {
        let (mut c, t) = core(Side::Right);
        cross(&mut c, t);
        c.on(key(0xE0, true), t);
        c.on(key(0xE6, true), t);
        let o = c.on(key(ESC, true), t);
        assert!(matches!(o.grab, Some(Grab::Home(..))) && o.swallow && !c.is_away());
        assert!(matches!(o.send.last().unwrap().1, KvmMsg::Stop {}));
        assert!(!c.on(mv(1919.0, 90.0), t).swallow, "멈춘 동안 안 넘어감");
        c.on(key(ESC, true), t);
        assert!(c.paused(), "누르고 있는 동안의 자동 반복은 뒤집지 않는다");
        c.on(key(ESC, false), t);
        c.on(key(ESC, true), t);
        c.on(key(ESC, false), t);
        cross(&mut c, t);
        // 수정키 없이 누른 Esc 는 상대로 가는 보통 키.
        let (mut c, t) = core(Side::Right);
        cross(&mut c, t);
        assert!(c.on(key(ESC, true), t).grab.is_none());
    }

    #[test]
    fn silent_peer_gives_input_back_at_once() {
        let (mut c, t) = core(Side::Right);
        cross(&mut c, t);
        let late = t + Duration::from_millis(KVM_SILENT_MS + 1);
        let o = c.on(key(0x04, true), late);
        assert!(!o.swallow && matches!(o.grab, Some(Grab::Home(..))));
        assert!(!c.on(mv(1919.0, 90.0), late).swallow, "조용하면 안 넘어감");
    }

    #[test]
    fn key_ups_go_where_the_downs_went() {
        let (mut c, t) = core(Side::Right);
        assert!(!c.on(key(0x04, true), t).swallow);
        cross(&mut c, t);
        assert!(!c.on(key(0x04, true), t).swallow, "자동 반복");
        assert!(!c.on(key(0x04, false), t).swallow, "넘어오기 전에 누른 키");
        assert!(
            c.on(key(0x04, true), t).swallow,
            "놓은 뒤 다시 누르면 상대로"
        );
        assert!(c.on(key(0x04, false), t).swallow);
        assert!(c.on(key(0x05, true), t).swallow);
        assert!(c.on(key(0x05, false), t).swallow);
        // 끌고 있으면 돌아오지 않는다.
        c.on(Raw::Button(MouseButton::Left, true), t);
        assert!(c.on(mv(1919.0, -500.0), t).grab.is_none());
        assert!(c.is_away());
    }
}
