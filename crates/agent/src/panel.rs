//! 패널 동작(FR-024) — 허브가 넘긴 단추 하나를 작업 실에서 차례로 하고 결과를 돌려준다(OS 공통).
//! 받는 것은 닫힌 이름(`PanelAction`)뿐이고, 글(붙여넣기·복사)은 로그에 남기지 않는다.
use crate::platform;
use proto::{PanelAction, PanelError, WsMsg, PANEL_PENDING_MAX, PANEL_TEXT_MAX, PANEL_WAIT_SEC};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tracing::{info, warn};

type Run = fn(PanelAction, Option<&str>) -> Result<Option<String>, PanelError>;

struct Job {
    req_id: String,
    device_id: String,
    viewer_id: String,
    action: PanelAction,
    text: Option<String>,
    /// 받을 때 이미 지난 시간(허브 시계로 잰 것).
    late: Duration,
    at: Instant,
    epoch: u32,
}

impl Job {
    fn done(self, r: Result<Option<String>, PanelError>) -> WsMsg {
        let (error, text) = match r {
            Ok(t) => (None, t),
            Err(e) => (Some(e), None),
        };
        WsMsg::PanelDone {
            req_id: self.req_id,
            device_id: self.device_id,
            viewer_id: self.viewer_id,
            error,
            text,
        }
    }
}

pub struct Panel {
    jobs: SyncSender<Job>,
    /// 허브가 끊길 때마다 는다 — 앞 연결에서 밀린 동작을 늦게 하지 않게(폰은 이미 실패로 보였다).
    epoch: Arc<AtomicU32>,
    pub rx: mpsc::UnboundedReceiver<WsMsg>,
}

impl Panel {
    pub fn new() -> Self {
        Self::with(platform::panel::run)
    }

    fn with(run: Run) -> Self {
        let (jobs, todo) = sync_channel(PANEL_PENDING_MAX);
        let (out, rx) = mpsc::unbounded_channel();
        let epoch = Arc::new(AtomicU32::new(0));
        let now = epoch.clone();
        std::thread::spawn(move || work(todo, &now, &out, run));
        Self { jobs, epoch, rx }
    }

    /// 허브 → 작업 실. 밀려 있으면 바로 돌려줄 답(Busy)을 준다. `hub_now` = 지금의 허브 시각(ms).
    pub fn on_hub(&self, m: WsMsg, hub_now: i64) -> Option<WsMsg> {
        let WsMsg::PanelDo {
            req_id,
            device_id,
            viewer_id,
            action,
            text,
            at,
        } = m
        else {
            return None;
        };
        let job = Job {
            req_id,
            device_id,
            viewer_id,
            action,
            text,
            late: Duration::from_millis(hub_now.saturating_sub(at).max(0) as u64),
            at: Instant::now(),
            epoch: self.epoch.load(Ordering::Relaxed),
        };
        match self.jobs.try_send(job) {
            Ok(()) => None,
            Err(TrySendError::Full(j)) => Some(j.done(Err(PanelError::Busy))),
            Err(TrySendError::Disconnected(j)) => Some(j.done(Err(PanelError::Failed))),
        }
    }

    /// 허브가 끊김 — 밀린 동작과 못 보낸 결과를 버린다.
    pub fn offline(&mut self) {
        self.epoch.fetch_add(1, Ordering::Relaxed);
        while self.rx.try_recv().is_ok() {}
    }
}

fn work(todo: Receiver<Job>, epoch: &AtomicU32, out: &mpsc::UnboundedSender<WsMsg>, run: Run) {
    for job in todo {
        let (action, req_id) = (job.action, job.req_id.clone());
        if job.epoch != epoch.load(Ordering::Relaxed)
            || job.late + job.at.elapsed() >= Duration::from_secs(PANEL_WAIT_SEC as u64)
        {
            info!(event = "panel.dropped", req_id, action = ?action);
            continue;
        }
        // panic 해도 작업 실이 살아 다음 단추를 받게.
        let r = catch_unwind(AssertUnwindSafe(|| run(action, job.text.as_deref())))
            .unwrap_or(Err(PanelError::Failed))
            .and_then(|t| t.as_deref().map(phone_text).transpose());
        match &r {
            Ok(_) => info!(event = "panel.done", req_id, action = ?action),
            Err(e) => warn!(event = "panel.failed", req_id, action = ?action, error = ?e),
        }
        if out.send(job.done(r)).is_err() {
            return;
        }
    }
}

/// 클립보드 글 → 폰으로 보낼 글(줄바꿈은 LF).
fn phone_text(raw: &str) -> Result<String, PanelError> {
    let t = raw.replace("\r\n", "\n");
    match t.chars().count() {
        0 => Err(PanelError::Empty),
        n if n > PANEL_TEXT_MAX => Err(PanelError::TooLong),
        _ => Ok(t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(id: &str, action: PanelAction) -> WsMsg {
        WsMsg::PanelDo {
            req_id: id.into(),
            device_id: "d1".into(),
            viewer_id: "v1".into(),
            action,
            text: None,
            at: 1_000,
        }
    }

    fn slow(a: PanelAction, _: Option<&str>) -> Result<Option<String>, PanelError> {
        std::thread::sleep(Duration::from_millis(300));
        match a {
            PanelAction::Copy => Ok(Some("a\r\nb".into())),
            PanelAction::Mute => panic!("시험"),
            _ => Ok(None),
        }
    }

    #[test]
    fn result_echoes_request_and_survives_panic() {
        let mut p = Panel::with(slow);
        assert!(p.on_hub(press("r1", PanelAction::Mute), 1_000).is_none());
        assert!(p.on_hub(press("r2", PanelAction::Copy), 1_000).is_none());
        let done = |id: &str, error, text: Option<&str>| WsMsg::PanelDone {
            req_id: id.into(),
            device_id: "d1".into(),
            viewer_id: "v1".into(),
            error,
            text: text.map(Into::into),
        };
        assert_eq!(
            p.rx.blocking_recv(),
            Some(done("r1", Some(PanelError::Failed), None))
        );
        assert_eq!(p.rx.blocking_recv(), Some(done("r2", None, Some("a\nb"))));
    }

    #[test]
    fn full_queue_is_busy_and_reconnect_drops_the_rest() {
        let mut p = Panel::with(slow);
        // 하나는 작업 실이 꺼내 도는 중, 나머지가 줄을 채운다.
        p.on_hub(press("r0", PanelAction::Start), 1_000);
        std::thread::sleep(Duration::from_millis(100));
        for i in 0..PANEL_PENDING_MAX {
            assert!(
                p.on_hub(press("q", PanelAction::Start), 1_000).is_none(),
                "{i}"
            );
        }
        assert!(matches!(
            p.on_hub(press("over", PanelAction::Start), 1_000),
            Some(WsMsg::PanelDone { req_id, error: Some(PanelError::Busy), .. }) if req_id == "over"
        ));
        p.offline();
        // 돌던 r0 의 결과만 오고 밀린 것은 하지 않는다.
        assert!(
            matches!(p.rx.blocking_recv(), Some(WsMsg::PanelDone { req_id, .. }) if req_id == "r0")
        );
        std::thread::sleep(Duration::from_millis(400));
        assert!(p.rx.try_recv().is_err());
    }

    #[test]
    fn press_that_arrives_late_is_dropped() {
        let mut p = Panel::with(slow);
        let late = 1_000 + PANEL_WAIT_SEC as i64 * 1000;
        assert!(p.on_hub(press("late", PanelAction::Start), late).is_none());
        // 시계가 조금 앞선 것은 받는다.
        assert!(p.on_hub(press("ok", PanelAction::Start), 0).is_none());
        assert!(
            matches!(p.rx.blocking_recv(), Some(WsMsg::PanelDone { req_id, .. }) if req_id == "ok")
        );
    }

    #[test]
    fn phone_text_limits() {
        assert_eq!(phone_text("가\r\n나\n").as_deref(), Ok("가\n나\n"));
        assert_eq!(phone_text(""), Err(PanelError::Empty));
        assert!(phone_text(&"가".repeat(PANEL_TEXT_MAX)).is_ok());
        assert_eq!(
            phone_text(&"a".repeat(PANEL_TEXT_MAX + 1)),
            Err(PanelError::TooLong)
        );
    }
}
