use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_log::log;
use tauri_plugin_notification::NotificationExt;

const THROTTLE: Duration = Duration::from_millis(800);

#[derive(Default)]
struct Throttle {
    last: Option<(Instant, String)>,
}

impl Throttle {
    fn allow(&mut self, now: Instant, title: &str) -> bool {
        if let Some((at, last)) = self.last.as_ref() {
            if last == title && now.duration_since(*at) < THROTTLE {
                return false;
            }
        }
        self.last = Some((now, title.to_owned()));
        true
    }
}

static THROTTLE_STATE: Mutex<Throttle> = Mutex::new(Throttle { last: None });

pub fn toast(app: &AppHandle, title: &str, body: &str) {
    let allowed = THROTTLE_STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .allow(Instant::now(), title);
    if !allowed {
        log::debug!(target: "notify", "同一标题的通知被节流：{title}");
        return;
    }
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        log::warn!(target: "notify", "发送系统通知失败：{e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 同标题在节流窗口内只放行第一条() {
        let mut throttle = Throttle::default();
        let start = Instant::now();
        assert!(throttle.allow(start, "截图已保存"), "第一条要放行");
        assert!(
            !throttle.allow(start + Duration::from_millis(400), "截图已保存"),
            "窗口内的第二条要吞掉"
        );
        assert!(
            throttle.allow(start + THROTTLE, "截图已保存"),
            "窗口过去后恢复放行"
        );
    }

    #[test]
    fn 不同标题互不影响节流() {
        let mut throttle = Throttle::default();
        let start = Instant::now();
        assert!(throttle.allow(start, "截图已保存"));
        assert!(
            throttle.allow(start + Duration::from_millis(100), "截图未保存"),
            "换标题不受上一条影响"
        );
    }
}
