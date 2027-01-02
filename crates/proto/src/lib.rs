//! 공유 계약 계층 — 허브·에이전트·웹이 같이 쓰는 메시지 이름·오류 이름 (05-api-contract.md).
//! 웹앱(`crates/web`, wasm)도 이 크레이트를 그대로 쓴다 — 타입 생성 단계 없음.
use serde::{Deserialize, Serialize};

pub mod vault;

/// 판 major. 다르면 상대는 `upgrade_required` 로 닫는다 (05 「규약」).
pub const PROTO_MAJOR: u32 = 1;
/// 03 상수 표.
pub const WS_MSG_MAX_BYTES: usize = 65536;
pub const REG_CODE_LEN: usize = 8;
/// 등록 코드 글자 — 헷갈리는 0·1·I·O 뺌 (05 OpenAPI `^[2-9A-HJ-NP-Z]{8}$`).
pub const REG_CODE_ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
/// 05 OpenAPI 필드 상한.
pub const NAME_MAX: usize = 64;
pub const AGENT_VERSION_MAX: usize = 32;
/// ed25519 공개키 32바이트의 base64(패딩 포함) 길이.
pub const PUBKEY_B64_LEN: usize = 44;
/// 식별자(uuid 문자열)·서명(64바이트 base64 88자)·nonce 상한.
pub const ID_MAX: usize = 64;
pub const SIG_B64_MAX: usize = 128;
/// 03 상수 표 — 등록·유지 신호·오프라인 판정·빈도.
pub const REG_CODE_TTL_MIN: u64 = 10;
pub const REG_CODE_MAX_TRIES: u32 = 5;
pub const INSTALL_LINK_TTL_MIN: u64 = 10;
pub const AGENT_HEARTBEAT_SEC: u64 = 30;
pub const OFFLINE_DETECT_SEC: u64 = 90;
pub const OFFLINE_WARN_HOURS: u64 = 24;
pub const RATE_LIMIT_PER_MIN: u32 = 60;
pub const TURN_CRED_TTL_MIN: u64 = 60;
/// E-13 뷰어 입장권 수명(1회용).
pub const WS_TICKET_TTL_SEC: u64 = 60;
/// 접속 기록에 남기는 뷰어 User-Agent 글자 수 상한.
pub const VIEWER_UA_MAX: usize = 256;

/// 03 상수 표 — 권한 요청 카드(FR-023, DL-24).
pub const ASK_WAIT_SEC: u32 = 110;
pub const ASK_HOOK_TIMEOUT_SEC: u32 = 120;
pub const ASK_PORT: u16 = 47913;
pub const ASK_DETAIL_MAX: usize = 2000;
pub const ASK_PENDING_MAX: usize = 8;
/// 카드의 폴더·도구 이름 상한.
pub const ASK_LABEL_MAX: usize = 128;
/// 훅이 127.0.0.1 로 보내는 본문 상한(Write 는 파일 전체가 온다 — 허브로는 잘린 detail 만 간다).
pub const ASK_BODY_MAX: usize = 1024 * 1024;

/// 03 상수 표 — 패널(FR-024, DL-25). 글 상한은 모든 글자가 `\u0001` 꼴로 늘어도 WS_MSG_MAX_BYTES 안이 되게.
pub const PANEL_TEXT_MAX: usize = 10_000;
pub const PANEL_WAIT_SEC: u32 = 6;
pub const PANEL_PENDING_MAX: usize = 8;

/// 03 상수 표 — 마우스·키보드 함께 쓰기(FR-026, DL-30).
/// 서로 살아 있음을 알리는 간격과, 이만큼 조용하면 커서를 제자리로 돌리는 시한.
pub const KVM_BEAT_MS: u64 = 300;
pub const KVM_SILENT_MS: u64 = 1500;
/// 화면 끝에서 이만큼 더 밀어야 넘어간다 — 끝에 있는 스크롤 막대를 잡다가 넘어가지 않게.
pub const KVM_PUSH_PX: f64 = 50.0;

/// E-05 서명 대상 = nonce 글자 바이트 ‖ device_id 글자 바이트. 허브·에이전트가 같은 함수를 쓴다.
pub fn auth_message(nonce: &str, device_id: &str) -> Vec<u8> {
    [nonce.as_bytes(), device_id.as_bytes()].concat()
}

/// 05 「오류 이름」 전체. 직렬화 이름이 RFC 9457 `type` 값이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorType {
    Unauthorized,
    NotFound,
    BadRequest,
    CodeInvalid,
    CodeExpired,
    DeviceOffline,
    DeviceRevoked,
    BadSignature,
    UpgradeRequired,
    RateLimited,
    TooLarge,
    Internal,
}

impl ErrorType {
    /// 05 표의 HTTP 상태.
    pub fn status(self) -> u16 {
        match self {
            Self::Unauthorized | Self::BadSignature => 401,
            Self::NotFound => 404,
            Self::BadRequest | Self::CodeInvalid | Self::CodeExpired => 400,
            Self::DeviceOffline => 409,
            Self::DeviceRevoked => 403,
            Self::UpgradeRequired => 426,
            Self::RateLimited => 429,
            Self::TooLarge => 413,
            Self::Internal => 500,
        }
    }
}

/// RFC 9457 Problem JSON.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: ErrorType,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl Problem {
    pub fn new(kind: ErrorType, detail: Option<String>) -> Self {
        let title = serde_json::to_value(kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        Self {
            kind,
            title,
            status: kind.status(),
            detail,
        }
    }
}

/// 입구 꼴 검사 — 허브 `entry`·에이전트가 받은 직후 한 번 부른다.
pub trait Validate {
    fn validate(&self) -> Result<(), ErrorType>;
}

/// 크기 → JSON → 꼴 검사를 한 번에. 크기 초과는 `too_large`, 나머지는 `bad_request`.
pub fn parse<T: serde::de::DeserializeOwned + Validate>(raw: &str) -> Result<T, ErrorType> {
    if raw.len() > WS_MSG_MAX_BYTES {
        return Err(ErrorType::TooLarge);
    }
    let v: T = serde_json::from_str(raw).map_err(|_| ErrorType::BadRequest)?;
    v.validate()?;
    Ok(v)
}

fn check(ok: bool) -> Result<(), ErrorType> {
    if ok {
        Ok(())
    } else {
        Err(ErrorType::BadRequest)
    }
}

fn text_ok(s: &str, max: usize) -> bool {
    !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

/// 식별자 꼴(uuid 글자) — 허브 입구와 에이전트 설정 검사가 같이 쓴다.
pub fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= ID_MAX && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// 카드 한 줄 이름 — 비어도 되고, 제어 문자 없이 ASK_LABEL_MAX 자까지.
fn label_ok(s: &str) -> bool {
    s.chars().count() <= ASK_LABEL_MAX && !s.chars().any(char::is_control)
}

fn b64_ok(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

/// 등록 코드 꼴 — 자리 수와 글자만 본다(맞는지는 허브가 해시로).
pub fn reg_code_ok(s: &str) -> bool {
    s.len() == REG_CODE_LEN && s.bytes().all(|b| REG_CODE_ALPHABET.contains(&b))
}

/// E-11 `/healthz` 응답.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Health {
    pub ok: bool,
    pub proto: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Os {
    Windows,
    Macos,
}

/// 호스트 권한 상태 (ERD `device.perm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Perm {
    Ok,
    NeedScreen,
    NeedAccess,
    NeedLocalnet,
    NeedMulti,
}

/// 연결 경로 — 뷰어가 본 선택 후보 쌍 (M-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetPath {
    Direct,
    Relay,
}

/// 세션 종료 사유 (05 「규약」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    ViewerClosed,
    HostClosed,
    TakenOver,
    HostShutdown,
    Failed,
    DeviceRevoked,
}

/// WebRTC `RTCIceServer` 꼴.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IceServer {
    pub urls: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
}

// ---- HTTP (시각은 ISO8601 문자열 — 05 「데이터 규칙」) ----

/// E-02 목록 한 줄 (VPN 칸은 2단계).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub os: Os,
    pub online: bool,
    pub last_seen_at: Option<String>,
    pub perm: Perm,
    pub connectable: bool,
    pub offline_long: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InstallLinks {
    pub windows: String,
    pub macos: String,
}

/// E-09 한 번에 돌려주는 줄 수, 보관 기간.
pub const ACCESS_LOG_PAGE: usize = 50;
pub const ACCESS_LOG_DAYS: u64 = 90;

/// E-09 접속 기록 한 줄 (세션 하나).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccessLogItem {
    pub session_id: String,
    pub device_id: String,
    pub viewer_id: String,
    pub viewer_ua: Option<String>,
    pub path: Option<NetPath>,
    pub click_to_first_frame_ms: Option<u32>,
    pub latency_p50_ms: Option<u32>,
    pub reconnect_count: u32,
    pub reconnect_ms_max: Option<u32>,
    pub reconnect_ms: Vec<u32>,
    pub restarts: u32,
    pub new_session_used: bool,
    pub encoder: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub end_reason: Option<EndReason>,
}

/// E-09 응답 — `next` 를 다음 `?before=` 로.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccessLog {
    pub items: Vec<AccessLogItem>,
    pub next: Option<String>,
}

/// E-03 응답.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EnrollCode {
    pub code: String,
    pub expires_at: String,
    pub install_links: InstallLinks,
}

/// E-04 요청.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EnrollReq {
    pub code: String,
    pub pubkey: String,
    pub name: String,
    pub os: Os,
    pub agent_version: String,
}

impl Validate for EnrollReq {
    fn validate(&self) -> Result<(), ErrorType> {
        // 꼴이 틀린 코드도 시도 수로 세야 하므로(FR-002) 코드 글자는 허브가 본다 — 여기선 길이만.
        check(
            !self.code.is_empty()
                && self.code.len() <= REG_CODE_LEN
                && self.pubkey.len() == PUBKEY_B64_LEN
                && b64_ok(&self.pubkey)
                && text_ok(&self.name, NAME_MAX)
                && text_ok(&self.agent_version, AGENT_VERSION_MAX),
        )
    }
}

/// E-04 응답.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EnrollResp {
    pub device_id: String,
}

/// E-13 요청.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WsTicketReq {
    pub viewer_id: String,
}

impl Validate for WsTicketReq {
    fn validate(&self) -> Result<(), ErrorType> {
        check(id_ok(&self.viewer_id))
    }
}

/// E-13 응답.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WsTicket {
    pub ticket: String,
    pub hub_ws_url: String,
    pub expires_at: String,
}

/// E-07 요청.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionReq {
    pub device_id: String,
    pub viewer_id: String,
}

impl Validate for SessionReq {
    fn validate(&self) -> Result<(), ErrorType> {
        check(id_ok(&self.device_id) && id_ok(&self.viewer_id))
    }
}

/// E-07 응답.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionResp {
    pub session_id: String,
    pub ice_servers: Vec<IceServer>,
}

// ---- WebSocket (E-05·E-06). `t` 로 구분. 문자열 `ping`/`pong`(M-09)은 JSON 이 아니라 여기 없다. ----
// 한 열거형에 모든 방향을 둔다. 보낸 쪽이 보낼 수 없는 `t` 는 허브 entry 가 match 에서 거절한다.

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t")]
pub enum WsMsg {
    /// E-05 1) 허브→에이전트.
    #[serde(rename = "hello")]
    Hello {
        nonce: String,
        proto: u32,
        /// 허브 시각(ms) — 에이전트가 `panel.do` 의 나이를 허브 시계로 재게.
        #[serde(default)]
        now: i64,
    },
    /// E-05 2) 에이전트→허브. sig = ed25519(nonce‖device_id), base64.
    #[serde(rename = "auth")]
    Auth {
        device_id: String,
        sig: String,
        proto: u32,
    },
    /// E-06 뷰어→허브 첫 메시지.
    #[serde(rename = "viewer.hello")]
    ViewerHello {
        viewer_id: String,
        proto: u32,
        /// 뷰어 시각(ms) — 허브가 `panel.do` 의 나이를 잴 때 시계 차이를 뺀다.
        #[serde(default)]
        now: i64,
    },
    /// M-01 허브→뷰어.
    #[serde(rename = "device.status")]
    DeviceStatus {
        device_id: String,
        online: bool,
        perm: Perm,
        connectable: bool,
        last_seen_at: Option<String>,
    },
    /// M-02 허브→에이전트.
    #[serde(rename = "session.start")]
    SessionStart {
        session_id: String,
        ice_servers: Vec<IceServer>,
    },
    /// M-03 양방향.
    #[serde(rename = "signal.offer")]
    SignalOffer { session_id: String, sdp: String },
    #[serde(rename = "signal.answer")]
    SignalAnswer { session_id: String, sdp: String },
    #[serde(rename = "signal.candidate")]
    SignalCandidate {
        session_id: String,
        candidate: String,
    },
    /// ICE 재시작 요청 — 새 offer 는 `signal.offer` 로 따로 간다.
    #[serde(rename = "signal.restart")]
    SignalRestart { session_id: String },
    /// M-04 양방향.
    #[serde(rename = "session.end")]
    SessionEnd {
        session_id: String,
        reason: EndReason,
    },
    /// M-10 뷰어→허브.
    #[serde(rename = "session.viewer_stats")]
    ViewerStats {
        session_id: String,
        click_to_first_frame_ms: Option<u32>,
        latency_p50_ms: Option<u32>,
        reconnect_ms: Vec<u32>,
        restarts: u32,
        new_session_used: bool,
        path: Option<NetPath>,
    },
    /// FR-023 에이전트→허브→뷰어: Claude Code 가 권한을 묻는다. 허브가 device_id 를 인증된 값으로 덮는다.
    #[serde(rename = "ask.new")]
    AskNew {
        ask_id: String,
        device_id: String,
        project: String,
        tool: String,
        detail: String,
        /// detail 을 ASK_DETAIL_MAX 로 잘랐다 — 다 못 본 명령은 폰에서 허용하지 않는다.
        truncated: bool,
        wait_sec: u32,
    },
    /// FR-023 뷰어→허브→에이전트.
    #[serde(rename = "ask.answer")]
    AskAnswer {
        ask_id: String,
        device_id: String,
        allow: bool,
    },
    /// FR-023 끝남(답함·시간 초과) 에이전트→허브→뷰어. 뷰어가 없으면 허브→에이전트.
    #[serde(rename = "ask.done")]
    AskDone { ask_id: String, device_id: String },
    /// FR-023 허브→에이전트: 새 뷰어가 붙었다 — 기다리는 요청을 다시 보내라.
    #[serde(rename = "ask.sync")]
    AskSync {},
    /// FR-024 뷰어→허브→에이전트: 패널 단추 하나. 허브가 viewer_id 를 그 연결의 값으로 덮는다. text 는 Paste 만.
    #[serde(rename = "panel.do")]
    PanelDo {
        req_id: String,
        device_id: String,
        viewer_id: String,
        action: PanelAction,
        text: Option<String>,
        /// 누른 시각(ms, 보내는 쪽 시계 — 허브가 자기 시계로 바꿔 넘긴다). PANEL_WAIT_SEC 보다 늦으면 버린다.
        at: i64,
    },
    /// FR-024 결과 에이전트→허브→누른 뷰어 하나. error 가 없으면 됨. text 는 Copy 만.
    #[serde(rename = "panel.done")]
    PanelDone {
        req_id: String,
        device_id: String,
        viewer_id: String,
        error: Option<PanelError>,
        text: Option<String>,
    },
    /// FR-026 허브→에이전트: 옆 컴퓨터와 이어라. side = 옆 컴퓨터가 있는 쪽, offerer 가 먼저 offer 를 낸다.
    #[serde(rename = "kvm.link")]
    KvmLink {
        link_id: String,
        side: Side,
        offerer: bool,
    },
    /// FR-026 허브→에이전트: 함께 쓰기를 껐다.
    #[serde(rename = "kvm.off")]
    KvmOff {},
    /// FR-026 에이전트→허브→옆 에이전트: offer 또는 answer(받는 쪽이 자기 역할로 안다). 후보는 SDP 안에 있다.
    #[serde(rename = "kvm.signal")]
    KvmSignal { link_id: String, sdp: String },
    /// FR-026 offerer→허브: 이어짐·끊김.
    #[serde(rename = "kvm.up")]
    KvmUp { link_id: String, up: bool },
    /// FR-026 허브→뷰어: 배치나 이어짐이 바뀌었다.
    #[serde(rename = "kvm.state")]
    KvmState { state: KvmState },
    /// WebSocket 오류 `{t:"error", type, detail}` (05 「규약」).
    #[serde(rename = "error")]
    Error {
        #[serde(rename = "type")]
        kind: ErrorType,
        detail: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// FR-026 배치 — 책상에 놓인 차례대로 두 기기.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KvmLayout {
    pub left: String,
    pub right: String,
}

/// E-15 응답·M-20. layout 이 없으면 꺼짐.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct KvmState {
    pub layout: Option<KvmLayout>,
    pub up: bool,
}

/// E-15 요청 — layout 이 없으면 끈다.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KvmReq {
    pub layout: Option<KvmLayout>,
}

impl Validate for KvmReq {
    fn validate(&self) -> Result<(), ErrorType> {
        check(
            self.layout
                .as_ref()
                .is_none_or(|l| id_ok(&l.left) && id_ok(&l.right) && l.left != l.right),
        )
    }
}

/// 에이전트끼리 DataChannel 메시지(FR-026) — 채널 `input`(차례대로)·`move`(빠르게, 잃어도 됨).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum KvmMsg {
    /// 붙은 뒤 처음 — 기본 모니터 크기(OS 입력 좌표 단위).
    Hello {
        w: f64,
        h: f64,
    },
    Beat {},
    /// 커서가 넘어왔다 / 돌아갔다.
    Enter {},
    Leave {},
    /// 받은 쪽이 멈춤(비상 단축키) — 몰던 쪽은 커서를 거둔다.
    Stop {},
    In {
        i: Input,
    },
}

impl Validate for KvmMsg {
    fn validate(&self) -> Result<(), ErrorType> {
        match self {
            KvmMsg::Hello { w, h } => {
                let ok = |v: f64| (1.0..=100_000.0).contains(&v);
                check(ok(*w) && ok(*h))
            }
            KvmMsg::In { i } => i.validate(),
            _ => Ok(()),
        }
    }
}

/// FR-024 패널 동작 — 닫힌 목록. 폰은 이름만 보내고 무엇을 할지는 에이전트가 정한다(명령·경로를 받지 않는다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelAction {
    /// Windows 시작 / 맥 Spotlight.
    Start,
    /// Windows 바탕 화면 / 맥 Mission Control.
    Overview,
    /// 직전 창·앱으로.
    Switch,
    /// 화면 전체를 그림 파일로.
    Capture,
    Terminal,
    Vscode,
    Browser,
    /// 탐색기 / Finder.
    Files,
    PrevTrack,
    PlayPause,
    NextTrack,
    VolDown,
    Mute,
    VolUp,
    /// 폰의 글을 클립보드에 넣고 붙여넣기 키를 누른다.
    Paste,
    /// 클립보드 글을 폰으로.
    Copy,
    Lock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelError {
    /// 기기가 허브에 안 붙어 있음 — 허브가 답한다.
    Offline,
    /// 화면이 잠김.
    Locked,
    /// 맥 손쉬운 사용 권한 없음.
    NoPermission,
    /// 앱이 설치돼 있지 않음.
    NotInstalled,
    /// 클립보드에 글이 없음.
    Empty,
    /// 클립보드 글이 PANEL_TEXT_MAX 를 넘음.
    TooLong,
    /// 앞 동작이 PANEL_PENDING_MAX 개 밀려 있음.
    Busy,
    Failed,
}

fn panel_text_ok(t: &str) -> bool {
    !t.is_empty() && t.chars().count() <= PANEL_TEXT_MAX
}

/// 재연결 기록 배열 상한 — 한 세션에 이보다 많으면 꼴이 틀린 것으로 본다.
pub const RECONNECT_LOG_MAX: usize = 100;

impl Validate for WsMsg {
    fn validate(&self) -> Result<(), ErrorType> {
        use WsMsg::*;
        match self {
            Hello { nonce, .. } => {
                check(!nonce.is_empty() && nonce.len() <= SIG_B64_MAX && b64_ok(nonce))
            }
            Auth { device_id, sig, .. } => check(
                id_ok(device_id) && !sig.is_empty() && sig.len() <= SIG_B64_MAX && b64_ok(sig),
            ),
            ViewerHello { viewer_id, .. } => check(id_ok(viewer_id)),
            DeviceStatus { device_id, .. } => check(id_ok(device_id)),
            SessionStart { session_id, .. }
            | SignalRestart { session_id }
            | SessionEnd { session_id, .. } => check(id_ok(session_id)),
            // sdp·candidate 길이는 parse() 의 WS_MSG_MAX_BYTES 가 막는다.
            SignalOffer { session_id, sdp } | SignalAnswer { session_id, sdp } => {
                check(id_ok(session_id) && !sdp.is_empty())
            }
            SignalCandidate { session_id, .. } => check(id_ok(session_id)),
            ViewerStats {
                session_id,
                reconnect_ms,
                ..
            } => check(id_ok(session_id) && reconnect_ms.len() <= RECONNECT_LOG_MAX),
            AskNew {
                ask_id,
                device_id,
                project,
                tool,
                detail,
                wait_sec,
                ..
            } => check(
                id_ok(ask_id)
                    && id_ok(device_id)
                    && label_ok(project)
                    && label_ok(tool)
                    && detail.chars().count() <= ASK_DETAIL_MAX
                    && *wait_sec <= ASK_WAIT_SEC,
            ),
            AskAnswer {
                ask_id, device_id, ..
            }
            | AskDone { ask_id, device_id } => check(id_ok(ask_id) && id_ok(device_id)),
            PanelDo {
                req_id,
                device_id,
                viewer_id,
                action,
                text,
                ..
            } => check(
                id_ok(req_id)
                    && id_ok(device_id)
                    && id_ok(viewer_id)
                    && match text {
                        Some(t) => *action == PanelAction::Paste && panel_text_ok(t),
                        None => *action != PanelAction::Paste,
                    },
            ),
            PanelDone {
                req_id,
                device_id,
                viewer_id,
                error,
                text,
            } => check(
                id_ok(req_id)
                    && id_ok(device_id)
                    && id_ok(viewer_id)
                    && text
                        .as_deref()
                        .is_none_or(|t| error.is_none() && panel_text_ok(t)),
            ),
            KvmLink { link_id, .. } | KvmUp { link_id, .. } => check(id_ok(link_id)),
            KvmSignal { link_id, sdp } => check(id_ok(link_id) && !sdp.is_empty()),
            AskSync {} | KvmOff {} | KvmState { .. } | Error { .. } => Ok(()),
        }
    }
}

// ---- DataChannel (뷰어↔도우미). JSON 글 — decision-log DL-12. ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// 채널 `input` (D-01·D-02·D-03). 좌표는 모니터 기준 0~1.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Input {
    MouseMove {
        seq: u32,
        x: f32,
        y: f32,
    },
    MouseButton {
        seq: u32,
        button: MouseButton,
        down: bool,
    },
    Wheel {
        seq: u32,
        dx: f32,
        dy: f32,
    },
    /// USB HID 키보드 페이지(0x07) 사용 번호.
    Key {
        seq: u32,
        hid_usage: u16,
        down: bool,
    },
    /// 완성 문자열(한글 조합이 끝난 글자).
    Text {
        seq: u32,
        text: String,
    },
}

/// 한 번에 보내는 글자 수 상한.
pub const INPUT_TEXT_MAX: usize = 1024;

impl Validate for Input {
    fn validate(&self) -> Result<(), ErrorType> {
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        match self {
            Input::MouseMove { x, y, .. } => check(unit(*x) && unit(*y)),
            Input::Wheel { dx, dy, .. } => check(dx.is_finite() && dy.is_finite()),
            Input::MouseButton { .. } | Input::Key { .. } => Ok(()),
            Input::Text { text, .. } => {
                check(!text.is_empty() && text.chars().count() <= INPUT_TEXT_MAX)
            }
        }
    }
}

/// 호스트가 화면을 못 찍는 까닭 (D-09).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NoPicture {
    /// 맥북 덮개가 닫혀 켜진 모니터가 없다.
    LidClosed,
    /// 맥의 화면 기록 권한이 없다.
    NoPermission,
    Other,
}

/// 채널 `control` (이번 범위는 D-08·D-09).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t")]
pub enum Control {
    /// D-08 도우미→뷰어: 입력 반영 뒤 첫 인코딩 프레임의 RTP 타임스탬프.
    #[serde(rename = "input.applied")]
    InputApplied { seq: u32, rtp_ts: u32 },
    /// D-09 도우미→뷰어: 화면을 못 찍고 있는 까닭. 다시 찍히면 null.
    #[serde(rename = "picture")]
    Picture { why: Option<NoPicture> },
}

impl Validate for Control {
    fn validate(&self) -> Result<(), ErrorType> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn problem_uses_snake_case_type_and_status() {
        let p = Problem::new(ErrorType::CodeExpired, None);
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["type"], "code_expired");
        assert_eq!(v["status"], 400);
        let back: Problem = serde_json::from_value(v).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn ws_tags_match_contract() {
        let cases = [
            (
                json!({"t":"hello","nonce":"abc","proto":1,"now":5}),
                "hello",
            ),
            (
                json!({"t":"signal.candidate","session_id":"s1","candidate":"candidate:1 1 udp 1 1.2.3.4 5 typ host"}),
                "signal.candidate",
            ),
            (
                json!({"t":"session.end","session_id":"s1","reason":"taken_over"}),
                "session.end",
            ),
            (
                json!({"t":"session.viewer_stats","session_id":"s1","click_to_first_frame_ms":1200,
                       "latency_p50_ms":null,"reconnect_ms":[300],"restarts":1,"new_session_used":false,"path":"relay"}),
                "session.viewer_stats",
            ),
            (
                json!({"t":"error","type":"device_offline","detail":null}),
                "error",
            ),
        ];
        for (v, t) in cases {
            let m: WsMsg = parse(&v.to_string()).unwrap_or_else(|e| panic!("{t}: {e:?}"));
            assert_eq!(serde_json::to_value(&m).unwrap(), v, "{t} 왕복");
        }
    }

    #[test]
    fn ask_messages_round_trip_and_check() {
        let cases = [
            json!({"t":"ask.new","ask_id":"a1","device_id":"d1","project":"WebDesktop","tool":"Bash","detail":"rm -rf x\nls","truncated":false,"wait_sec":110}),
            json!({"t":"ask.answer","ask_id":"a1","device_id":"d1","allow":true}),
            json!({"t":"ask.done","ask_id":"a1","device_id":"d1"}),
            json!({"t":"ask.sync"}),
        ];
        for v in cases {
            let m: WsMsg = parse(&v.to_string()).unwrap_or_else(|e| panic!("{v}: {e:?}"));
            assert_eq!(serde_json::to_value(&m).unwrap(), v);
        }
        let bad = [
            json!({"t":"ask.new","ask_id":"a 1","device_id":"d1","project":"p","tool":"Bash","detail":"","truncated":false,"wait_sec":1}),
            json!({"t":"ask.new","ask_id":"a1","device_id":"d1","project":"p\n","tool":"Bash","detail":"","truncated":false,"wait_sec":1}),
            json!({"t":"ask.new","ask_id":"a1","device_id":"d1","project":"p","tool":"Bash","detail":"x".repeat(ASK_DETAIL_MAX + 1),"truncated":false,"wait_sec":1}),
            json!({"t":"ask.new","ask_id":"a1","device_id":"d1","project":"p","tool":"Bash","detail":"","truncated":false,"wait_sec":ASK_WAIT_SEC + 1}),
            json!({"t":"ask.answer","ask_id":"","device_id":"d1","allow":false}),
        ];
        for v in bad {
            assert!(parse::<WsMsg>(&v.to_string()).is_err(), "{v}");
        }
    }

    #[test]
    fn panel_messages_round_trip_and_check() {
        let cases = [
            json!({"t":"panel.do","req_id":"r1","at":5,"device_id":"d1","viewer_id":"v1","action":"play_pause","text":null}),
            json!({"t":"panel.do","req_id":"r1","at":5,"device_id":"d1","viewer_id":"v1","action":"paste","text":"가\nb"}),
            json!({"t":"panel.done","req_id":"r1","device_id":"d1","viewer_id":"v1","error":null,"text":"가"}),
            json!({"t":"panel.done","req_id":"r1","device_id":"d1","viewer_id":"v1","error":"not_installed","text":null}),
        ];
        for v in cases {
            let m: WsMsg = parse(&v.to_string()).unwrap_or_else(|e| panic!("{v}: {e:?}"));
            assert_eq!(serde_json::to_value(&m).unwrap(), v);
        }
        let bad = [
            // 목록에 없는 동작 — 명령은 받지 않는다.
            json!({"t":"panel.do","req_id":"r1","device_id":"d1","viewer_id":"v1","action":"lock","text":null}),
            json!({"t":"panel.do","req_id":"r1","at":5,"device_id":"d1","viewer_id":"v1","action":"cmd.exe","text":null}),
            json!({"t":"panel.do","req_id":"r 1","at":5,"device_id":"d1","viewer_id":"v1","action":"lock","text":null}),
            json!({"t":"panel.do","req_id":"r1","at":5,"device_id":"d1","viewer_id":"v1","action":"lock","text":"x"}),
            json!({"t":"panel.do","req_id":"r1","at":5,"device_id":"d1","viewer_id":"v1","action":"paste","text":null}),
            json!({"t":"panel.do","req_id":"r1","at":5,"device_id":"d1","viewer_id":"v1","action":"paste","text":""}),
            json!({"t":"panel.do","req_id":"r1","at":5,"device_id":"d1","viewer_id":"v1","action":"paste","text":"x".repeat(PANEL_TEXT_MAX + 1)}),
            json!({"t":"panel.done","req_id":"r1","device_id":"d1","viewer_id":"v1","error":"failed","text":"x"}),
        ];
        for v in bad {
            assert!(parse::<WsMsg>(&v.to_string()).is_err(), "{v}");
        }
        // 가장 크게 늘어나는 글도 한 메시지에 든다.
        let worst = WsMsg::PanelDone {
            req_id: "r".repeat(ID_MAX),
            device_id: "d".repeat(ID_MAX),
            viewer_id: "v".repeat(ID_MAX),
            error: None,
            text: Some("\u{1}".repeat(PANEL_TEXT_MAX)),
        };
        assert!(parse::<WsMsg>(&serde_json::to_string(&worst).unwrap()).is_ok());
    }

    #[test]
    fn parse_rejects_bad_shapes() {
        assert_eq!(
            parse::<WsMsg>(&"x".repeat(WS_MSG_MAX_BYTES + 1)),
            Err(ErrorType::TooLarge)
        );
        assert_eq!(
            parse::<WsMsg>("{\"t\":\"nope\"}"),
            Err(ErrorType::BadRequest)
        );
        assert_eq!(
            parse::<WsMsg>(r#"{"t":"viewer.hello","viewer_id":"a b","proto":1}"#),
            Err(ErrorType::BadRequest)
        );
        assert_eq!(
            parse::<SessionReq>(r#"{"device_id":"","viewer_id":"v"}"#),
            Err(ErrorType::BadRequest)
        );
    }

    #[test]
    fn enroll_req_checks_fields() {
        let ok = EnrollReq {
            code: "ABCD2345".into(),
            pubkey: format!("{}=", "A".repeat(43)),
            name: "집 PC".into(),
            os: Os::Windows,
            agent_version: "0.1.0".into(),
        };
        assert_eq!(ok.validate(), Ok(()));
        let bad = |f: fn(&mut EnrollReq)| {
            let mut r = ok.clone();
            f(&mut r);
            r.validate()
        };
        assert!(bad(|r| {
            r.pubkey.pop();
        })
        .is_err());
        assert!(bad(|r| r.name = "가".repeat(NAME_MAX + 1)).is_err());
        assert!(bad(|r| r.name = "a\nb".into()).is_err());
        assert!(bad(|r| r.code = "ABCD23456".into()).is_err());
        assert!(parse::<EnrollReq>(
            r#"{"code":"A","pubkey":"","name":"n","os":"linux","agent_version":"1"}"#
        )
        .is_err());
    }

    #[test]
    fn reg_code_alphabet_has_no_lookalikes() {
        assert_eq!(REG_CODE_ALPHABET.len(), 32);
        assert!(reg_code_ok("ABCD2345"));
        for bad in ["ABCD234O", "ABCD2341", "ABCD234I", "abcd2345", "ABC"] {
            assert!(!reg_code_ok(bad), "{bad}");
        }
    }

    #[test]
    fn input_checks_range_and_text() {
        let m: Input = parse(r#"{"t":"mouse_move","seq":1,"x":0.5,"y":1.0}"#).unwrap();
        assert_eq!(
            m,
            Input::MouseMove {
                seq: 1,
                x: 0.5,
                y: 1.0
            }
        );
        assert!(parse::<Input>(r#"{"t":"mouse_move","seq":1,"x":1.5,"y":0}"#).is_err());
        assert!(parse::<Input>(r#"{"t":"text","seq":2,"text":""}"#).is_err());
        let t: Input = parse(r#"{"t":"text","seq":3,"text":"안녕하세요 원격 테스트"}"#).unwrap();
        assert!(matches!(t, Input::Text { .. }));
        let c: Control = parse(r#"{"t":"input.applied","seq":3,"rtp_ts":90000}"#).unwrap();
        assert_eq!(
            c,
            Control::InputApplied {
                seq: 3,
                rtp_ts: 90000
            }
        );
    }
}
