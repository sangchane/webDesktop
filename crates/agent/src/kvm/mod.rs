//! 마우스·키보드 함께 쓰기(FR-026, DL-30) — 옆 컴퓨터의 에이전트와 WebRTC 데이터 채널로 바로 잇는다.
//! 허브는 offer/answer 만 건넨다. 규칙은 core, 가로채기는 platform::hook, 넣기는 platform::inject.
pub mod core;

use self::core::{Core, Grab, Out, Raw, Rect};
use crate::helper::local_ip;
use crate::platform::{
    desktop, hook,
    inject::{release_stuck_mods, Injector},
};
use proto::{Input, KvmMsg, Side, WsMsg, KVM_BEAT_MS, KVM_SILENT_MS};
use std::collections::VecDeque;
use std::error::Error;
use std::net::{SocketAddr, UdpSocket};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpOffer};
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Output, Rtc};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tracing::{info, warn};

/// 03 상수 표 — offer 를 낸 뒤 이만큼 안에 안 이어지거나, 이어진 뒤 이만큼 조용하면 새로 잇는다.
const KVM_DEAD_SEC: u64 = 10;
/// 03 상수 표 — 다시 잇기 대기(두 배씩, 상한).
const KVM_RETRY_MIN_SEC: u64 = 2;
const KVM_RETRY_MAX_SEC: u64 = 60;
/// 멈춘 자리를 확실한 채널로 한 번 더 — 마지막 움직임을 잃어도 커서가 맞는 자리에 선다.
const SETTLE_MS: u64 = 30;

enum Cmd {
    Sdp(String),
    /// 옆 기기가 허브에 다시 붙었다 — 기다리지 말고 바로 잇는다.
    Kick,
}

/// 상주가 갖는 손잡이. 허브 재접속을 넘어 산다.
pub struct Kvm {
    cur: Option<(String, Sender<Cmd>)>,
    paused: Arc<AtomicBool>,
    tx: UnboundedSender<WsMsg>,
    pub rx: UnboundedReceiver<WsMsg>,
}

impl Kvm {
    pub fn new() -> Self {
        let (tx, rx) = unbounded_channel();
        Self {
            cur: None,
            paused: Arc::default(),
            tx,
            rx,
        }
    }

    /// 허브와 끊긴 동안 쌓인 옛 offer 는 버린다 — 다시 붙으면 허브가 kvm.link 를 새로 보낸다.
    pub fn offline(&mut self) {
        while self.rx.try_recv().is_ok() {}
    }

    pub fn on_hub(&mut self, m: WsMsg) {
        match m {
            WsMsg::KvmLink {
                link_id,
                side,
                offerer,
            } => {
                if let Some((id, tx)) = &self.cur {
                    if *id == link_id {
                        let _ = tx.send(Cmd::Kick);
                        return;
                    }
                }
                info!(event = "kvm.link", link_id, side = ?side, offerer);
                let (tx, rx) = mpsc::channel();
                self.cur = Some((link_id.clone(), tx)); // 앞 실은 보내는 쪽이 사라져 끝난다.
                let (out, paused) = (self.tx.clone(), self.paused.clone());
                std::thread::spawn(move || {
                    let mut os = Real::default();
                    run(&link_id, side, offerer, &paused, rx, &out, &mut os)
                });
            }
            WsMsg::KvmOff {} => {
                if self.cur.take().is_some() {
                    info!(event = "kvm.off");
                }
            }
            WsMsg::KvmSignal { link_id, sdp } => {
                if let Some((_, tx)) = self.cur.as_ref().filter(|(id, _)| *id == link_id) {
                    let _ = tx.send(Cmd::Sdp(sdp));
                }
            }
            _ => {}
        }
    }
}

/// 훅(다른 실)과 연결 실이 같이 쓰는 것.
pub struct Shared {
    core: Mutex<Core>,
    tx: Sender<(bool, KvmMsg)>,
    /// 연결 실은 UDP 를 기다린다 — 한 바이트를 보내 바로 깨운다.
    wake: UdpSocket,
}

impl Shared {
    fn core(&self) -> MutexGuard<'_, Core> {
        self.core.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn pass(&self, out: Out) -> (bool, Option<Grab>) {
        if !out.send.is_empty() {
            for m in out.send {
                let _ = self.tx.send(m);
            }
            let _ = self.wake.send(&[0]);
        }
        (out.swallow, out.grab)
    }

    /// 훅이 부른다 — (삼키나, 커서를 어떻게).
    pub fn feed(&self, raw: Raw) -> (bool, Option<Grab>) {
        let out = self.core().on(raw, Instant::now());
        self.pass(out)
    }

    pub fn away(&self) -> bool {
        self.core().is_away()
    }

    /// 몰던 것을 거둔다.
    pub fn recall(&self) -> Option<Grab> {
        let out = self.core().recall();
        self.pass(out).1
    }
}

/// 연결 실이 OS 에 시키는 것 — 시험은 진짜 마우스를 건드리지 않게 가짜를 넣는다.
trait Os {
    /// 모니터 전체와 기본 모니터 크기.
    fn screen(&self) -> (Rect, (f64, f64));
    fn watch(&mut self, s: &Arc<Shared>);
    fn unwatch(&mut self);
    fn grab(&self, g: Grab);
    fn locked(&self) -> bool;
    fn apply(&mut self, i: &Input);
    fn release(&mut self);
}

#[derive(Default)]
struct Real {
    hook: Option<hook::Hook>,
    inj: Injector,
    followed: Option<Instant>,
}

impl Os for Real {
    fn screen(&self) -> (Rect, (f64, f64)) {
        hook::screen()
    }
    fn watch(&mut self, s: &Arc<Shared>) {
        // 앞 에이전트가 몰리던 중에 죽었으면 눌린 채 남은 수정키가 있다 — 켜진 뒤 처음 이어질 때 한 번.
        static FIRST: Once = Once::new();
        FIRST.call_once(release_stuck_mods);
        if self.hook.is_none() {
            match hook::Hook::start(s.clone()) {
                Ok(h) => self.hook = Some(h),
                // 이 컴퓨터에서 넘어가지는 못해도 옆 컴퓨터가 몰 수는 있다.
                Err(e) => warn!(event = "kvm.hook_failed", why = %e),
            }
        }
    }
    fn unwatch(&mut self) {
        self.hook = None;
    }
    fn grab(&self, g: Grab) {
        hook::grab(g);
    }
    fn locked(&self) -> bool {
        !desktop::unlocked()
    }
    fn apply(&mut self, i: &Input) {
        // 잠금 화면에도 넣게 입력 바탕 화면을 따라간다 — 매번 묻지 않고 0.2초마다.
        let now = Instant::now();
        if self
            .followed
            .is_none_or(|t| now - t > Duration::from_millis(200))
        {
            self.followed = Some(now);
            let _ = desktop::follow_input();
        }
        self.inj.apply(i);
    }
    fn release(&mut self) {
        self.inj.release_all();
    }
}

enum End {
    /// 껐거나 배치가 바뀜.
    Off,
    /// 상대가 새로 잇자고 함.
    Offer(String),
    /// 앞 offer 를 상대가 못 받았다 — 바로 새로.
    Again,
    Lost,
}

fn run(
    link_id: &str,
    side: Side,
    offerer: bool,
    paused: &Arc<AtomicBool>,
    rx: Receiver<Cmd>,
    out: &UnboundedSender<WsMsg>,
    os: &mut dyn Os,
) {
    let mut next = None;
    let mut wait = KVM_RETRY_MIN_SEC;
    loop {
        let offer = if offerer {
            None
        } else {
            match next.take() {
                Some(o) => Some(o),
                None => match rx.recv() {
                    Ok(Cmd::Sdp(s)) => Some(s),
                    Ok(Cmd::Kick) => continue,
                    Err(_) => return,
                },
            }
        };
        let mut up = false;
        let mut shared = None;
        let r = catch_unwind(AssertUnwindSafe(|| {
            session(
                link_id,
                side,
                offer,
                paused,
                &rx,
                out,
                os,
                &mut up,
                &mut shared,
            )
        }));
        // 어떻게 끝났든 마우스·키보드를 돌려주고 눌린 것을 놓는다. 훅부터 — 거둔 뒤에 다시 넘어가지 않게.
        os.unwatch();
        if let Some(g) = shared.and_then(|s: Arc<Shared>| s.recall()) {
            os.grab(g);
        }
        os.release();
        if up {
            info!(event = "kvm.down", link_id);
            wait = KVM_RETRY_MIN_SEC;
            if offerer {
                let _ = out.send(WsMsg::KvmUp {
                    link_id: link_id.to_owned(),
                    up: false,
                });
            }
        }
        match r {
            Ok(Ok(End::Off)) => return,
            Ok(Ok(End::Offer(o))) => next = Some(o),
            Ok(Ok(End::Again)) => {
                wait = KVM_RETRY_MIN_SEC;
                continue;
            }
            Ok(Ok(End::Lost)) => {}
            Ok(Err(e)) => warn!(event = "kvm.failed", link_id, why = %e),
            Err(_) => warn!(event = "kvm.failed", link_id, why = "panic"),
        }
        if offerer {
            let until = Instant::now() + Duration::from_secs(wait);
            loop {
                match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(Cmd::Kick) => {
                        wait = KVM_RETRY_MIN_SEC;
                        break;
                    }
                    Ok(Cmd::Sdp(_)) => {} // 앞 offer 에 늦게 온 answer
                    Err(RecvTimeoutError::Timeout) => {
                        wait = (wait * 2).min(KVM_RETRY_MAX_SEC);
                        break;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn session(
    link_id: &str,
    side: Side,
    offer: Option<String>,
    paused: &Arc<AtomicBool>,
    rx: &Receiver<Cmd>,
    out: &UnboundedSender<WsMsg>,
    os: &mut dyn Os,
    up: &mut bool,
    keep: &mut Option<Arc<Shared>>,
) -> Result<End, Box<dyn Error>> {
    let offerer = offer.is_none();
    let ip = local_ip()?;
    let sock = UdpSocket::bind((ip, 0))?;
    let local = sock.local_addr()?;
    let wake = UdpSocket::bind((ip, 0))?;
    wake.connect(local)?;
    let wake_addr = wake.local_addr()?;
    let t0 = Instant::now();
    let mut rtc = Rtc::builder().build(t0);
    // shortcut: 같은 망의 주소만 — 서로 다른 망의 두 컴퓨터를 이으려면 helper 처럼 STUN 주소도 넣는다.
    rtc.add_local_candidate(Candidate::host(local, "udp")?);
    let signal = |sdp: String| {
        let _ = out.send(WsMsg::KvmSignal {
            link_id: link_id.to_owned(),
            sdp,
        });
    };
    let mut pending = None;
    match offer {
        Some(o) => {
            let answer = rtc.sdp_api().accept_offer(SdpOffer::from_sdp_string(&o)?)?;
            signal(answer.to_sdp_string());
        }
        None => {
            let mut api = rtc.sdp_api();
            api.add_channel("input".into());
            api.add_channel_with_config(ChannelConfig {
                label: "move".into(),
                ordered: false,
                reliability: Reliability::MaxRetransmits { retransmits: 0 },
                ..Default::default()
            });
            let (o, p) = api.apply().ok_or("offer 를 만들지 못함")?;
            signal(o.to_sdp_string());
            pending = Some(p);
        }
    }

    let (tx, from_hook) = mpsc::channel();
    let (bounds, mut main) = os.screen();
    let shared = Arc::new(Shared {
        core: Mutex::new(Core::new(side, bounds, paused.clone(), t0)),
        tx,
        wake,
    });
    *keep = Some(shared.clone());

    let (mut input, mut mv): (Option<ChannelId>, Option<ChannelId>) = (None, None);
    let mut queue: VecDeque<(bool, KvmMsg)> = VecDeque::new();
    let mut settle: Option<(Instant, KvmMsg)> = None;
    let mut last_rx = t0;
    let mut next_beat = t0;
    // 상대가 이 컴퓨터를 몰고 있나, 마지막으로 넣은 움직임 번호.
    let mut driven = false;
    let mut last_move: Option<u32> = None;
    let silent = Duration::from_millis(KVM_SILENT_MS);
    let mut buf = vec![0u8; 65536];

    loop {
        // 1. 상주가 넘긴 것.
        loop {
            match rx.try_recv() {
                Ok(Cmd::Sdp(s)) if offerer => {
                    if let Some(p) = pending.take() {
                        rtc.sdp_api()
                            .accept_answer(p, SdpAnswer::from_sdp_string(&s)?)?;
                    }
                }
                Ok(Cmd::Sdp(s)) => return Ok(End::Offer(s)),
                // 허브가 다시 붙었다 — 이어져 있음을 다시 알린다.
                Ok(Cmd::Kick) => {
                    if offerer && !*up {
                        return Ok(End::Again);
                    }
                    if offerer {
                        let _ = out.send(WsMsg::KvmUp {
                            link_id: link_id.to_owned(),
                            up: true,
                        });
                    }
                }
                Err(TryRecvError::Disconnected) => return Ok(End::Off),
                Err(TryRecvError::Empty) => break,
            }
        }

        // 2. 훅이 낸 것 — 이어진 움직임은 마지막 하나만.
        while let Ok(m) = from_hook.try_recv() {
            if m.0 && queue.back().is_some_and(|b| b.0) {
                queue.pop_back();
            }
            queue.push_back(m);
        }
        let now = Instant::now();
        if now >= next_beat {
            next_beat = now + Duration::from_millis(KVM_BEAT_MS);
            queue.push_back((false, KvmMsg::Beat {}));
            let (bounds, m) = os.screen();
            shared.core().bounds = bounds;
            if m != main {
                main = m;
                queue.push_back((
                    false,
                    KvmMsg::Hello {
                        w: main.0,
                        h: main.1,
                    },
                ));
            }
            // 잠기면 훅이 아무것도 못 본다 — 몰던 것을 거둔다.
            if *up && os.locked() {
                shared.core().forget_mods();
                if let Some(g) = shared.recall() {
                    os.grab(g);
                }
            }
        }
        if now - last_rx > silent {
            if let Some(g) = shared.recall() {
                warn!(event = "kvm.silent", link_id);
                os.grab(g);
            }
            if std::mem::take(&mut driven) {
                os.release();
                queue.push_back((false, KvmMsg::Stop {}));
            }
        }
        if now - last_rx > Duration::from_secs(KVM_DEAD_SEC) {
            return Ok(End::Lost);
        }
        if settle
            .as_ref()
            .is_some_and(|(t, _)| now - *t >= Duration::from_millis(SETTLE_MS))
        {
            queue.extend(settle.take().map(|(_, m)| (false, m)));
        }
        let mut full = false;
        if let Some(input) = input {
            while let Some((fast, m)) = queue.front() {
                let raw = serde_json::to_string(m)?;
                let id = if *fast { mv.unwrap_or(input) } else { input };
                let sent = match rtc.channel(id) {
                    Some(mut c) => c.write(false, raw.as_bytes())?,
                    None => false,
                };
                // 못 보낸 움직임은 버린다(다음 것이 자리를 통째로 담는다). 나머지는 자리가 날 때까지.
                if !sent && !*fast {
                    full = true;
                    break;
                }
                settle = if *fast {
                    Some((now, m.clone()))
                } else if matches!(m, KvmMsg::Beat {}) {
                    settle
                } else {
                    None
                };
                queue.pop_front();
            }
        } else {
            // 아직 안 열림 — 박자만 쌓이지 않게.
            queue.retain(|(_, m)| !matches!(m, KvmMsg::Beat {}));
        }

        // 3. str0m.
        let timeout = loop {
            match rtc.poll_output()? {
                Output::Transmit(t) => {
                    let _ = sock.send_to(&t.contents, t.destination);
                }
                Output::Timeout(t) => break t,
                Output::Event(Event::ChannelOpen(id, label)) => match label.as_str() {
                    "input" => {
                        input = Some(id);
                        queue.push_front((
                            false,
                            KvmMsg::Hello {
                                w: main.0,
                                h: main.1,
                            },
                        ));
                    }
                    "move" => mv = Some(id),
                    _ => {}
                },
                Output::Event(Event::ChannelData(d)) => {
                    let Ok(m) = std::str::from_utf8(&d.data)
                        .map_err(|_| proto::ErrorType::BadRequest)
                        .and_then(proto::parse::<KvmMsg>)
                    else {
                        warn!(event = "kvm.bad_msg", link_id);
                        continue;
                    };
                    last_rx = Instant::now();
                    shared.core().beat = last_rx;
                    match m {
                        KvmMsg::Beat {} => {}
                        KvmMsg::Hello { w, h } => {
                            shared.core().linked(w, h);
                            if !std::mem::replace(up, true) {
                                info!(event = "kvm.up", link_id);
                                os.watch(&shared);
                                if offerer {
                                    let _ = out.send(WsMsg::KvmUp {
                                        link_id: link_id.to_owned(),
                                        up: true,
                                    });
                                }
                            }
                        }
                        KvmMsg::Enter {} => {
                            if shared.core().paused() {
                                queue.push_back((false, KvmMsg::Stop {}));
                                continue;
                            }
                            // 서로 몰면 나중에 넘어온 쪽이 이긴다.
                            if let Some(g) = shared.recall() {
                                os.grab(g);
                            }
                            driven = true;
                        }
                        KvmMsg::Leave {} => {
                            driven = false;
                            os.release();
                        }
                        KvmMsg::Stop {} => {
                            if let Some(g) = shared.recall() {
                                os.grab(g);
                            }
                            if std::mem::take(&mut driven) {
                                os.release();
                            }
                        }
                        KvmMsg::In { i } => {
                            if !driven || shared.core().paused() {
                                continue;
                            }
                            if let Input::MouseMove { seq, .. } = i {
                                // 다른 채널로 늦게 온 옛 자리는 버린다.
                                if last_move.is_some_and(|l| seq.wrapping_sub(l) as i32 <= 0) {
                                    continue;
                                }
                                last_move = Some(seq);
                            }
                            os.apply(&i);
                        }
                    }
                }
                Output::Event(_) => {}
            }
        };
        if !rtc.is_alive() {
            return Ok(End::Lost);
        }
        if input.is_some() && !queue.is_empty() && !full {
            continue;
        }

        // 4. UDP 를 기다린다. 훅은 wake 로 깨운다.
        let mut until = timeout.min(next_beat);
        if let Some((t, _)) = &settle {
            until = until.min(*t + Duration::from_millis(SETTLE_MS));
        }
        let wait = until
            .saturating_duration_since(Instant::now())
            .clamp(Duration::from_millis(1), Duration::from_millis(50));
        sock.set_read_timeout(Some(wait))?;
        match sock.recv_from(&mut buf) {
            Ok((_, from)) if from == wake_addr => {}
            // 같은 망의 누군가가 보낸 엉뚱한 조각에 연결이 끝나지 않게.
            Ok((n, source)) => {
                if let Err(e) = receive(&mut rtc, &buf[..n], source, local) {
                    warn!(event = "kvm.bad_packet", why = %e);
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        // Windows: 상대가 닫힌 포트면 다음 recv 가 낸다.
                        | std::io::ErrorKind::ConnectionReset
                ) => {}
            Err(e) => warn!(event = "kvm.recv_error", why = %e),
        }
        rtc.handle_input(str0m::Input::Timeout(Instant::now()))?;
    }
}

fn receive(
    rtc: &mut Rtc,
    raw: &[u8],
    source: SocketAddr,
    destination: SocketAddr,
) -> Result<(), str0m::RtcError> {
    let Ok(contents) = raw.try_into() else {
        return Ok(());
    };
    rtc.handle_input(str0m::Input::Receive(
        Instant::now(),
        Receive {
            proto: Protocol::Udp,
            source,
            destination,
            contents,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proto::MouseButton;

    #[derive(Default)]
    struct Log {
        shared: Option<Arc<Shared>>,
        got: Vec<Input>,
        grabs: Vec<Grab>,
        releases: usize,
    }
    struct Fake(Arc<Mutex<Log>>);
    impl Os for Fake {
        fn screen(&self) -> (Rect, (f64, f64)) {
            let r = Rect {
                left: 0.0,
                top: 0.0,
                right: 1000.0,
                bottom: 500.0,
            };
            (r, (1000.0, 500.0))
        }
        fn watch(&mut self, s: &Arc<Shared>) {
            self.0.lock().unwrap().shared = Some(s.clone());
        }
        fn unwatch(&mut self) {
            self.0.lock().unwrap().shared = None;
        }
        fn grab(&self, g: Grab) {
            self.0.lock().unwrap().grabs.push(g);
        }
        fn locked(&self) -> bool {
            false
        }
        fn apply(&mut self, i: &Input) {
            self.0.lock().unwrap().got.push(i.clone());
        }
        fn release(&mut self) {
            self.0.lock().unwrap().releases += 1;
        }
    }

    struct End2 {
        /// 비우면 상주가 손을 놓은 것과 같다(끄기).
        cmd: Arc<Mutex<Option<Sender<Cmd>>>>,
        log: Arc<Mutex<Log>>,
        ups: Arc<Mutex<Vec<bool>>>,
    }

    /// 허브 대신 두 끝의 kvm.signal 을 서로 건네는 실.
    fn pair() -> (End2, End2) {
        str0m::crypto::from_feature_flags().install_process_default();
        let mk = |side, offerer| {
            let (cmd, rx) = mpsc::channel();
            let (out, msgs) = unbounded_channel();
            let log = Arc::new(Mutex::new(Log::default()));
            let mut os = Fake(log.clone());
            std::thread::spawn(move || {
                run("l1", side, offerer, &Arc::default(), rx, &out, &mut os)
            });
            let ups = Arc::default();
            (
                End2 {
                    cmd: Arc::new(Mutex::new(Some(cmd))),
                    log,
                    ups,
                },
                msgs,
            )
        };
        let (b, mut from_b) = mk(Side::Left, false);
        let (a, mut from_a) = mk(Side::Right, true);
        for (msgs, to, ups) in [
            (&mut from_a, &b, a.ups.clone()),
            (&mut from_b, &a, b.ups.clone()),
        ] {
            let to = to.cmd.clone();
            let mut msgs = std::mem::replace(msgs, unbounded_channel().1);
            std::thread::spawn(move || {
                while let Some(m) = msgs.blocking_recv() {
                    match m {
                        WsMsg::KvmSignal { sdp, .. } => {
                            if let Some(t) = &*to.lock().unwrap() {
                                let _ = t.send(Cmd::Sdp(sdp));
                            }
                        }
                        WsMsg::KvmUp { up, .. } => ups.lock().unwrap().push(up),
                        _ => {}
                    }
                }
            });
        }
        (a, b)
    }

    fn until(what: &str, f: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(8);
        while !f() {
            assert!(Instant::now() < end, "기다림 초과: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// 진짜 DTLS·데이터 채널로 두 에이전트를 잇는다(OS 입력만 가짜) — 넘어가기·누르기·돌아오기·꺼짐.
    #[test]
    fn two_agents_share_input_and_let_go_when_off() {
        let (a, b) = pair();
        let hook = |e: &End2| e.log.lock().unwrap().shared.clone();
        until("이어짐", || hook(&a).is_some() && hook(&b).is_some());
        let mv = |x, dx| Raw::Move {
            x,
            y: 250.0,
            dx,
            dy: 0.0,
        };
        let s = hook(&a).unwrap();
        assert_eq!(s.feed(mv(999.0, 60.0)), (true, Some(Grab::Away)));
        let t = Instant::now();
        s.feed(Raw::Key {
            hid: 0x04,
            down: true,
        });
        let got = |f: &dyn Fn(&Input) -> bool| b.log.lock().unwrap().got.iter().any(f);
        until("키", || {
            got(&|i| {
                matches!(
                    i,
                    Input::Key {
                        hid_usage: 4,
                        down: true,
                        ..
                    }
                )
            })
        });
        println!("키 하나 {:?}", t.elapsed());
        for _ in 0..500 {
            s.feed(mv(999.0, 1.0));
        }
        s.feed(Raw::Button(MouseButton::Left, true));
        until("누르기", || {
            got(&|i| matches!(i, Input::MouseButton { down: true, .. }))
        });
        // 누르기 바로 앞의 자리가 정확하다 — 0 + 500 / 999.
        let g = b.log.lock().unwrap().got.clone();
        let at = g
            .iter()
            .position(|i| matches!(i, Input::MouseButton { .. }))
            .unwrap();
        let x = g[..at].iter().rev().find_map(|i| match i {
            Input::MouseMove { x, .. } => Some(*x),
            _ => None,
        });
        assert!((x.unwrap() - 500.0 / 999.0).abs() < 1e-4, "{x:?}");
        s.feed(Raw::Button(MouseButton::Left, false));

        // 옆에서 넘어오면 나중 것이 이긴다.
        let sb = hook(&b).unwrap();
        assert_eq!(sb.feed(mv(0.0, -60.0)).1, Some(Grab::Away));
        until("A 가 거둠", || !s.core().is_away());
        assert!(matches!(a.log.lock().unwrap().grabs[..], [Grab::Home(..)]));

        // B 가 모는 중에 A 가 꺼짐 — B 의 마우스가 돌아온다.
        *a.cmd.lock().unwrap() = None;
        until("B 가 거둠", || {
            matches!(b.log.lock().unwrap().grabs.last(), Some(Grab::Home(..)))
        });
        until("A 꺼짐", || hook(&a).is_none());
        assert_eq!(*a.ups.lock().unwrap(), [true, false]);
        assert!(b.log.lock().unwrap().releases > 0);
    }
}
