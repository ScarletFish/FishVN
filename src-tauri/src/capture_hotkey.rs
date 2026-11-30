use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use tauri::AppHandle;
use tauri_plugin_log::log;
use tauri_plugin_notification::NotificationExt;

use crate::error::Result;
use crate::notify;
use crate::settings;

const SHOT_SAVED: &str = "截图已保存";
const SHOT_FAILED: &str = "截图未保存";

static BINDING: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));
static LAST_SHOT: Mutex<Option<PathBuf>> = Mutex::new(None);

fn take_shot(app: &AppHandle) {
    let config = settings::current();
    let Some(root) = config.screenshot_dir.as_deref().map(Path::new) else {
        log::warn!(target: "hotkey", "截图快捷键触发但未设置截图目录");
        notify::toast(app, SHOT_FAILED, "先在设置里选择截图保存目录");
        return;
    };
    let Some((name, rect)) = crate::capture_dock::current_target() else {
        log::warn!(target: "hotkey", "截图快捷键触发但游戏窗口不在前台");
        notify::toast(app, SHOT_FAILED, "游戏不在前台");
        return;
    };
    match crate::screenshots::capture(root, &name, rect) {
        Ok(path) => {
            log::info!(target: "hotkey", "快捷键截图成功：{name}");
            let file = path
                .file_name()
                .map(|v| v.to_string_lossy().into_owned())
                .unwrap_or_default();
            *LAST_SHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
            notify::toast(app, SHOT_SAVED, &format!("{name} · {file}"));
        }
        Err(e) => {
            log::warn!(target: "hotkey", "快捷键截图失败：{e}");
            let detail = if e.kind() == "io" {
                "保存到截图目录失败，详见日志".to_owned()
            } else {
                e.to_string()
            };
            notify::toast(app, SHOT_FAILED, &detail);
        }
    }
}

pub fn install_actions(app: &AppHandle) {
    let registered = app.notification().on_action(move |action| {
        if action.action_id() != "tap" {
            return;
        }
        if action.notification().and_then(|note| note.title()) != Some(SHOT_SAVED) {
            return;
        }
        let path = LAST_SHOT.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(path) = path else {
            return;
        };
        let Some(raw) = path.to_str() else {
            log::warn!(target: "hotkey", "截图路径不是有效 UTF-8，无法从通知打开");
            return;
        };
        if let Err(e) = crate::reveal::open(raw) {
            log::warn!(target: "hotkey", "从通知打开截图目录失败：{e}");
        }
    });
    if let Err(e) = registered {
        log::warn!(target: "hotkey", "注册通知点击处理失败：{e}");
    }
}

pub fn probe(app: &AppHandle, raw: &str) -> Result<()> {
    crate::hotkey::probe(app, &BINDING, raw)
}

pub fn install(app: &AppHandle, target: Option<&str>) -> Result<()> {
    let handle = app.clone();
    crate::hotkey::install(app, &BINDING, target, Arc::new(move || take_shot(&handle)))
}

pub fn rebind(app: &AppHandle) -> Result<()> {
    let config = settings::current();
    install(app, config.screenshot_hotkey_binding.as_deref())
}
