//! 화면 캡처 — ScreenCaptureKit, 기본 모니터(Windows capture.rs 와 같은 뜻). 커서는 넣지 않는다(뷰어가 그린다).
//! SCK 가 자기 실에서 바뀐 장만 넘기면 마지막 한 장을 칸에 두고, `next` 가 가져간다.
use crate::helper::video::VIDEO_FPS;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass};
use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    kCVPixelFormatType_32BGRA, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString,
};
use objc2_screen_capture_kit::{
    SCContentFilter, SCFrameStatus, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamFrameInfoStatus, SCStreamOutput, SCStreamOutputType,
};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// 한 장 — BGRA(줄 사이 빈칸 없음).
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub bgra: Vec<u8>,
}

#[derive(Default)]
struct Slot {
    frame: Option<Frame>,
    /// SCK 가 멈춤(화면 꺼짐·권한 회수) — next 가 Err 로 알려 helper 가 다시 만들게.
    stopped: Option<String>,
}

struct Ivars {
    slot: Arc<Mutex<Slot>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "WebDesktopFrameSink"]
    #[ivars = Ivars]
    struct Sink;

    unsafe impl NSObjectProtocol for Sink {}

    unsafe impl SCStreamOutput for Sink {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn did_output(&self, _s: &SCStream, sb: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind != SCStreamOutputType::Screen || !complete(sb) {
                return;
            }
            if let Some(f) = copy_frame(sb) {
                if let Ok(mut s) = self.ivars().slot.lock() {
                    s.frame = Some(f);
                }
            }
        }
    }

    unsafe impl SCStreamDelegate for Sink {
        #[unsafe(method(stream:didStopWithError:))]
        fn did_stop(&self, _s: &SCStream, e: &NSError) {
            if let Ok(mut s) = self.ivars().slot.lock() {
                s.stopped = Some(e.localizedDescription().to_string());
            }
        }
    }
);

impl Sink {
    fn new(slot: Arc<Mutex<Slot>>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Ivars { slot });
        // SAFETY: NSObject init.
        unsafe { msg_send![super(this), init] }
    }
}

/// SCK 는 화면이 안 바뀌어도 Idle 장을 보낸다 — Complete 만 새 장.
fn complete(sb: &CMSampleBuffer) -> bool {
    // SAFETY: 첨부 배열은 NSArray<NSDictionary> 와 무료 다리(toll-free bridge)로 같은 객체.
    unsafe {
        let Some(arr) = sb.sample_attachments_array(false) else {
            return false;
        };
        let arr: &NSArray<NSDictionary<NSString, NSNumber>> = &*(&*arr as *const _ as *const _);
        arr.firstObject()
            .and_then(|d| d.objectForKey(SCStreamFrameInfoStatus))
            .is_some_and(|n| n.integerValue() == SCFrameStatus::Complete.0)
    }
}

fn copy_frame(sb: &CMSampleBuffer) -> Option<Frame> {
    // SAFETY: 잠근 동안만 바탕 주소를 읽고(줄 간격 bytes_per_row), 바로 푼다.
    unsafe {
        let px = sb.image_buffer()?;
        if CVPixelBufferLockBaseAddress(&px, CVPixelBufferLockFlags::ReadOnly) != 0 {
            return None;
        }
        let (w, h) = (CVPixelBufferGetWidth(&px), CVPixelBufferGetHeight(&px));
        let (base, stride) = (
            CVPixelBufferGetBaseAddress(&px) as *const u8,
            CVPixelBufferGetBytesPerRow(&px),
        );
        let row = w * 4;
        let mut bgra = vec![0u8; row * h];
        if !base.is_null() {
            for y in 0..h {
                let line = std::slice::from_raw_parts(base.add(y * stride), row);
                bgra[y * row..(y + 1) * row].copy_from_slice(line);
            }
        }
        CVPixelBufferUnlockBaseAddress(&px, CVPixelBufferLockFlags::ReadOnly);
        (!base.is_null()).then_some(Frame {
            width: w,
            height: h,
            bgra,
        })
    }
}

/// SCK 완료 처리기가 다른 실에서 돌려준 객체를 넘기기 위한 감싸개.
struct SendBox<T>(T);
// SAFETY: 받은 쪽 실 하나에서만 쓴다(Retained 는 원자 참조 수).
unsafe impl<T> Send for SendBox<T> {}

const SCK_WAIT: Duration = Duration::from_secs(5);

fn err(e: *mut NSError) -> String {
    // SAFETY: SCK 가 준 오류(없으면 null).
    unsafe { e.as_ref() }.map_or("알 수 없음".into(), |e| {
        e.localizedDescription().to_string()
    })
}

pub struct Capturer {
    stream: Retained<SCStream>,
    sink: Retained<Sink>,
    slot: Arc<Mutex<Slot>>,
    /// 만들 때의 기본 모니터와 크기(점) — 바뀌면 SCK 는 멈추지 않고 옛 크기로 보내므로 직접 알아채 다시 만든다.
    display: (u32, f64, f64),
}

fn main_display() -> (u32, f64, f64) {
    let id = CGMainDisplayID();
    let b = CGDisplayBounds(id);
    (id, b.size.width, b.size.height)
}

impl Capturer {
    pub fn new() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let done = RcBlock::new(move |c: *mut SCShareableContent, e: *mut NSError| {
            // SAFETY: 완료 처리기가 준 객체 — 참조 수를 하나 늘려 가진다.
            let r = unsafe { Retained::retain(c) }.ok_or_else(|| err(e));
            let _ = tx.send(SendBox(r));
        });
        // SAFETY: 블록은 SCK 가 복사해 가진다.
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&done) };
        let content = rx
            .recv_timeout(SCK_WAIT)
            .map_err(|_| "화면 목록 응답 없음".to_string())?
            .0
            .map_err(|e| format!("화면 기록 권한이 없거나 화면 목록 실패: {e}"))?;
        let main = CGMainDisplayID();
        // SAFETY: SCK 객체 읽기.
        let display = unsafe { content.displays() }
            .iter()
            .find(|d| unsafe { d.displayID() } == main)
            .ok_or("기본 모니터를 찾지 못함")?;
        let slot = Arc::new(Mutex::new(Slot::default()));
        let sink = Sink::new(slot.clone());
        // SAFETY: SCK 객체 만들기·설정 — 모두 이 실에서, 값은 이 함수 동안 살아 있다.
        let stream = unsafe {
            let filter = SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::new(),
            );
            let cfg = SCStreamConfiguration::new();
            // shortcut: 점(point) 크기로 받는다 — 레티나 원래 크기도 VIDEO_MAX_EDGE 로 줄어 같아진다. 5K 외장 모니터 글자가 거칠면 픽셀 크기로.
            cfg.setWidth(display.width() as usize);
            cfg.setHeight(display.height() as usize);
            cfg.setMinimumFrameInterval(CMTime::new(1, VIDEO_FPS as i32));
            cfg.setPixelFormat(kCVPixelFormatType_32BGRA);
            cfg.setShowsCursor(false);
            cfg.setQueueDepth(3);
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &cfg,
                Some(ProtocolObject::from_ref(&*sink)),
            );
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*sink),
                    SCStreamOutputType::Screen,
                    None,
                )
                .map_err(|e| e.localizedDescription().to_string())?;
            stream
        };
        let (tx, rx) = mpsc::channel();
        let started = RcBlock::new(move |e: *mut NSError| {
            let _ = tx.send(if e.is_null() { Ok(()) } else { Err(err(e)) });
        });
        // SAFETY: 블록은 SCK 가 복사해 가진다.
        unsafe { stream.startCaptureWithCompletionHandler(Some(&started)) };
        let me = Self {
            stream,
            sink,
            slot,
            display: main_display(),
        };
        // 실패·시한 넘김이면 me 의 Drop 이 멈춘다(늦게 시작돼 녹화 표시가 남지 않게).
        rx.recv_timeout(SCK_WAIT)
            .map_err(|_| "캡처 시작 응답 없음".to_string())?
            .map_err(|e| format!("캡처 시작 실패: {e}"))?;
        Ok(me)
    }

    /// 바뀐 화면이 있으면 한 장. 없으면 None. SCK 가 멈췄으면 Err(helper 가 1초 뒤 다시 만든다).
    pub fn next(&mut self) -> Result<Option<Frame>, String> {
        if main_display() != self.display {
            return Err("기본 모니터·해상도가 바뀜".into());
        }
        let mut s = self.slot.lock().map_err(|_| "캡처 칸 잠김".to_string())?;
        if let Some(e) = s.stopped.take() {
            return Err(format!("캡처 멈춤: {e}"));
        }
        Ok(s.frame.take())
    }
}

impl Drop for Capturer {
    fn drop(&mut self) {
        // SAFETY: 출력 객체를 먼저 떼어 큐에 남은 콜백이 오지 않게 하고, 멈춤 완료는 기다리지 않는다.
        unsafe {
            let _ = self.stream.removeStreamOutput_type_error(
                ProtocolObject::from_ref(&*self.sink),
                SCStreamOutputType::Screen,
            );
            self.stream.stopCaptureWithCompletionHandler(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 실제 화면을 연다 — 화면 기록 권한과 켜진 모니터가 필요해 기본은 건너뛴다(`cargo test -- --ignored`).
    #[test]
    #[ignore]
    fn opens_and_gets_a_frame() {
        let t = std::time::Instant::now();
        let mut c = Capturer::new().expect("캡처 열기");
        eprintln!("열기 {:?}", t.elapsed());
        let end = std::time::Instant::now() + Duration::from_secs(5);
        let mut n = 0;
        while std::time::Instant::now() < end {
            if let Some(f) = c.next().expect("캡처") {
                n += 1;
                assert!(f.width > 0 && f.bgra.len() == f.width * f.height * 4);
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        eprintln!("5초 동안 새 장 {n}개");
        assert!(n > 0, "새 장 없음");
    }
}
