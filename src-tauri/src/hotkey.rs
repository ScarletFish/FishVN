use std::sync::{Arc, Mutex};

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};
use tauri_plugin_log::log;

use crate::error::{AppError, Result};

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

pub fn probe(app: &AppHandle, binding: &Mutex<Option<String>>, raw: &str) -> Result<()> {
    let normalized = validate_binding(raw)?;
    let current = binding.lock().unwrap_or_else(|e| e.into_inner()).clone();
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

fn register(app: &AppHandle, raw: &str, on_press: Arc<dyn Fn() + Send + Sync>) -> Result<()> {
    app.global_shortcut()
        .on_shortcut(raw, move |_app, _hit, event: ShortcutEvent| {
            if event.state() == ShortcutState::Pressed {
                on_press();
            }
        })
        .map_err(|_| AppError::BadRequest("这个组合键被占用".into()))
}

pub fn install(
    app: &AppHandle,
    binding: &Mutex<Option<String>>,
    target: Option<&str>,
    on_press: Arc<dyn Fn() + Send + Sync>,
) -> Result<()> {
    let previous = binding.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(old) = &previous {
        if let Err(e) = app.global_shortcut().unregister(old.as_str()) {
            log::warn!(target: "hotkey", "注销旧热键失败：{e}");
        }
    }
    if let Some(raw) = target {
        if let Err(e) = register(app, raw, on_press.clone()) {
            if let Some(old) = &previous {
                let _ = register(app, old, on_press);
            }
            return Err(e);
        }
    }
    *binding.lock().unwrap_or_else(|e| e.into_inner()) = target.map(str::to_owned);
    Ok(())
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
        assert!(validate_binding("F11").is_ok());
    }
}
