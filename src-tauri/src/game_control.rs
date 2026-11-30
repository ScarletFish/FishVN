use std::sync::{Arc, LazyLock, Mutex};

use tauri::AppHandle;
use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, IsWindowVisible, ShowWindow, SW_MINIMIZE,
};

use crate::error::Result;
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

pub fn probe(app: &AppHandle, raw: &str) -> Result<()> {
    crate::hotkey::probe(app, &BINDING, raw)
}

pub fn install(app: &AppHandle, target: Option<&str>) -> Result<()> {
    crate::hotkey::install(app, &BINDING, target, Arc::new(minimize_all))
}

pub fn rebind(app: &AppHandle) -> Result<()> {
    let config = settings::current();
    install(app, config.hotkey_binding.as_deref())
}
