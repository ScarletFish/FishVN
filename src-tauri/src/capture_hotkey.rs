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

fn screenshot_root(configured: Option<&str>, base: &Path) -> PathBuf {
    configured
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| base.join("screenshots"))
}

fn take_shot(app: &AppHandle) {
    let config = settings::current();
    let base = match crate::data_dir(app) {
        Ok(dir) => dir,
        Err(err) => {
            log::warn!(target: "hotkey", "无法确定截图保存位置：{err}");
            notify::toast(app, SHOT_FAILED, "无法确定截图保存位置");
            return;
        }
    };
    let root = screenshot_root(config.screenshot_dir.as_deref(), &base);
    let Some((name, rect)) = crate::capture_dock::current_target() else {
        log::warn!(target: "hotkey", "截图快捷键触发但游戏窗口不在前台");
        notify::toast(app, SHOT_FAILED, "游戏不在前台");
        return;
    };
    match crate::screenshots::capture(&root, &name, rect) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 截图目录未设置时回退到数据目录() {
        assert_eq!(
            screenshot_root(None, Path::new("D:/data")),
            PathBuf::from("D:/data/screenshots")
        );
    }

    #[test]
    fn 截图目录为空白时回退到数据目录() {
        assert_eq!(
            screenshot_root(Some("   "), Path::new("D:/data")),
            PathBuf::from("D:/data/screenshots")
        );
    }

    #[test]
    fn 截图目录已设置时使用配置值() {
        assert_eq!(
            screenshot_root(Some("D:/shots"), Path::new("D:/data")),
            PathBuf::from("D:/shots")
        );
    }
}
