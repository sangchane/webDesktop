//! 첫 화면에 보일 마지막 화면 그림 — 세션이 끝날 때 영상 한 장을 작게 줄여 이 브라우저에만 둔다(허브로 보내지 않는다).
use crate::api::window;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlVideoElement};

const PREFIX: &str = "webdesktop.shot.";
/// 03 상수 표 — 그림 폭(px). 첫 화면 카드(폰 358, PC 592)에 충분하고 한 장이 수십 KB.
const SHOT_WIDTH: u32 = 640;

/// 지금 그려진 프레임을 저장한다. 첫 프레임이 없었으면 앞 그림을 그대로 둔다.
pub fn save(video: &HtmlVideoElement, device_id: &str) {
    let _ = try_save(video, device_id);
}

fn try_save(video: &HtmlVideoElement, device_id: &str) -> Option<()> {
    let (vw, vh) = (video.video_width(), video.video_height());
    if vw == 0 || vh == 0 {
        return None;
    }
    let w = vw.min(SHOT_WIDTH);
    let h = (vh * w / vw).max(1);
    let c: HtmlCanvasElement = window()
        .document()?
        .create_element("canvas")
        .ok()?
        .unchecked_into();
    c.set_width(w);
    c.set_height(h);
    let g: CanvasRenderingContext2d = c.get_context("2d").ok()??.unchecked_into();
    g.draw_image_with_html_video_element_and_dw_and_dh(video, 0.0, 0.0, w as f64, h as f64)
        .ok()?;
    let url = c.to_data_url_with_type("image/jpeg").ok()?;
    let now = js_sys::Date::now();
    window()
        .local_storage()
        .ok()??
        .set_item(&format!("{PREFIX}{device_id}"), &format!("{now} {url}"))
        .ok()
}

/// (찍은 시각 ms, data URL).
pub fn load(device_id: &str) -> Option<(f64, String)> {
    let v = window()
        .local_storage()
        .ok()??
        .get_item(&format!("{PREFIX}{device_id}"))
        .ok()??;
    let (t, url) = v.split_once(' ')?;
    url.starts_with("data:image/jpeg")
        .then(|| Some((t.parse().ok()?, url.to_owned())))?
}

/// 목록에 없는 기기(제거함)의 그림을 지운다.
pub fn prune(known: &[proto::Device]) {
    let Ok(Some(s)) = window().local_storage() else {
        return;
    };
    let keys: Vec<String> = (0..s.length().unwrap_or(0))
        .filter_map(|i| s.key(i).ok().flatten())
        .collect();
    for k in keys {
        if let Some(id) = k.strip_prefix(PREFIX) {
            if !known.iter().any(|d| d.id == id) {
                let _ = s.remove_item(&k);
            }
        }
    }
}
