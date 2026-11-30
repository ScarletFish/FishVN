use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use tauri::AppHandle;
use tauri_plugin_log::log;

use crate::error::Result;
use crate::settings;

static BINDING: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));

fn take_shot() {
    let config = settings::current();
    let Some(root) = config.screenshot_dir.as_deref().map(Path::new) else {
        log::warn!(target: "hotkey", "截图快捷键触发但未设置截图目录");
        return;
    };
    let Some((name, rect)) = crate::capture_dock::current_target() else {
        log::warn!(target: "hotkey", "截图快捷键触发但游戏窗口不在前台");
        return;
    };
    match crate::screenshots::capture(root, &name, rect) {
        Ok(_) => log::info!(target: "hotkey", "快捷键截图成功：{name}"),
        Err(e) => log::warn!(target: "hotkey", "快捷键截图失败：{e}"),
    }
}

pub fn probe(app: &AppHandle, raw: &str) -> Result<()> {
    crate::hotkey::probe(app, &BINDING, raw)
}

pub fn install(app: &AppHandle, target: Option<&str>) -> Result<()> {
    crate::hotkey::install(app, &BINDING, target, Arc::new(take_shot))
}

pub fn rebind(app: &AppHandle) -> Result<()> {
    let config = settings::current();
    install(app, config.screenshot_hotkey_binding.as_deref())
}
