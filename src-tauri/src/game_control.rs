use std::sync::{LazyLock, Mutex};

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};
use tauri_plugin_log::log;
use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, IsWindowVisible, ShowWindow, SW_MINIMIZE,
};

use crate::error::{AppError, Result};
use crate::settings;

static BINDING: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));

unsafe extern "system" fn minimize_window(hwnd: windows::Win32::Foundation::HWND, _: windows::Win32::Foundation::LPARAM) -> BOOL {
    if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    }
    BOOL(1)
}

pub fn minimize_all() {
    unsafe {
        let _ = EnumWindows(Some(minimize_window), windows::Win32::Foundation::LPARAM(0));
    }
}

fn register(app: &AppHandle, raw: &str) -> Result<()> {
    app.global_shortcut()
        .on_shortcut(raw, move |_app, _hit, event: ShortcutEvent| {
            if event.state() == ShortcutState::Pressed {
                minimize_all();
            }
        })
        .map_err(|_| AppError::BadRequest("这个组合键被占用".into()))
}

pub fn probe(app: &AppHandle, raw: &str) -> Result<()> {
    let normalized = validate_binding(raw)?;
    let current = BINDING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if current.as_deref() == Some(normalized.as_str()) {
        return Ok(());
    }
    app.global_shortcut()
        .register(normalized.as_str())
        .map_err(|_| AppError::BadRequest("这个组合键被占用".into()))?;
    if let Err(e) = app.global_shortcut().unregister(normalized.as_str()) {
        log::warn!(target: "hotkey", "释放探测热键失败：{e}");
    }
    Ok(())
}

pub fn install(app: &AppHandle, target: Option<&str>) -> Result<()> {
    let previous = BINDING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(old) = &previous {
        if let Err(e) = app.global_shortcut().unregister(old.as_str()) {
            log::warn!(target: "hotkey", "注销旧热键失败：{e}");
        }
    }
    if let Some(raw) = target {
        if let Err(e) = register(app, raw) {
            if let Some(old) = &previous {
                let _ = register(app, old);
            }
            return Err(e);
        }
    }
    *BINDING.lock().unwrap_or_else(|e| e.into_inner()) = target.map(str::to_owned);
    Ok(())
}

pub fn rebind(app: &AppHandle) -> Result<()> {
    let config = settings::current();
    install(app, config.hotkey_binding.as_deref())
}

pub fn validate_binding(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("组合键不能为空".into()));
    }
    let _: Shortcut = trimmed
        .parse()
        .map_err(|_| AppError::BadRequest("组合键格式不正确".into()))?;
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 有效组合键解析通过() {
        assert!(validate_binding("Ctrl+Alt+M").is_ok());
        assert!(validate_binding("Ctrl+Shift+F12").is_ok());
    }

    #[test]
    fn 空串被拒绝且格式合法的单键可用() {
        assert!(validate_binding("").is_err());
        assert!(validate_binding("   ").is_err());
        assert!(validate_binding("M").is_ok());
    }
}
