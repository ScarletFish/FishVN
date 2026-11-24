use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT, WPARAM};

use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, IsIconic,
    PostThreadMessageW, SetWindowLongPtrW, SetWindowPos, TranslateMessage, MSG,
    EVENT_OBJECT_LOCATIONCHANGE, GWL_EXSTYLE, HWND_TOPMOST, OBJID_WINDOW, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, WINEVENT_OUTOFCONTEXT, WM_QUIT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use crate::error::Result;
use crate::sessions;

const DOCK_W: i32 = 24;
const DOCK_H: i32 = 64;
const GAP: i32 = 4;
const BOTTOM_INSET: i32 = 8;
const POLL: Duration = Duration::from_millis(80);
const LOST_TICKS: u32 = 6;

static ACTIVE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static GAME_HWND: AtomicIsize = AtomicIsize::new(0);
static CAPTURE_RECT: Mutex<Option<RECT>> = Mutex::new(None);
static LAST_PLACE: Mutex<(i32, i32)> = Mutex::new((i32::MIN, i32::MIN));
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static HOOK_GEN: AtomicU32 = AtomicU32::new(0);
static HOOK_CTX: Mutex<Option<HookCtx>> = Mutex::new(None);

#[derive(Clone)]
struct HookCtx {
    app: AppHandle,
    dock: isize,
    job: isize,
    name: String,
}

struct DockSession {
    name: String,
    job: sessions::JobHandle,
}

pub fn game_hwnd() -> Option<HWND> {
    let raw = GAME_HWND.load(Ordering::Relaxed);
    (raw != 0).then_some(HWND(raw as *mut core::ffi::c_void))
}

pub fn capture_rect() -> Option<RECT> {
    CAPTURE_RECT.lock().ok().and_then(|r| *r)
}

fn set_capture_rect(rect: RECT) {
    if let Ok(mut slot) = CAPTURE_RECT.lock() {
        *slot = Some(rect);
    }
}

fn no_activate(app: &AppHandle) {
    let Some(window) = app.get_webview_window("capture-bar") else {
        tauri_plugin_log::log::warn!(target: "capture", "截图条窗口不存在");
        return;
    };
    let Ok(hwnd) = window.hwnd() else {
        tauri_plugin_log::log::warn!(target: "capture", "截图条窗口拿不到句柄");
        return;
    };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let applied = SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            style | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize,
        );
        if applied == 0 {
            tauri_plugin_log::log::warn!(target: "capture", "截图条窗口扩展样式设置失败");
        }
    }
}

pub fn hide_now(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("capture-bar") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            if let Ok(mut last) = LAST_PLACE.lock() {
                *last = (i32::MIN, i32::MIN);
            }
            tauri_plugin_log::log::debug!(target: "capture", "截图条已隐藏");
        }
    }
}

fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn fullscreen(rect: &RECT, screen: (i32, i32)) -> bool {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    rect.left <= 0 && rect.top <= 0 && w >= screen.0 && h >= screen.1
}

fn compute_place(rect: &RECT) -> Option<(i32, i32)> {
    let screen = screen_size();
    if fullscreen(rect, screen) {
        return None;
    }
    let top = (rect.bottom - DOCK_H - BOTTOM_INSET).max(0);
    let left_x = rect.left - GAP - DOCK_W;
    let right_x = rect.right + GAP;
    if left_x >= 0 {
        Some((left_x, top))
    } else if right_x + DOCK_W <= screen.0 {
        Some((right_x, top))
    } else {
        None
    }
}

fn apply_place(app: &AppHandle, dock: HWND, rect: &RECT, name: &str) {
    let Some((x, top)) = compute_place(rect) else {
        hide_now(app);
        return;
    };
    let moved = LAST_PLACE
        .lock()
        .map(|mut last| {
            let changed = *last != (x, top);
            if changed {
                *last = (x, top);
            }
            changed
        })
        .unwrap_or(true);
    let visible = app
        .get_webview_window("capture-bar")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if moved || !visible {
        unsafe {
            let _ = SetWindowPos(
                dock,
                Some(HWND_TOPMOST),
                x,
                top,
                DOCK_W,
                DOCK_H,
                SWP_NOACTIVATE,
            );
        }
        if !visible {
            if let Some(window) = app.get_webview_window("capture-bar") {
                let _ = window.show();
                let _ = app.emit("capture-bar-game", name.to_owned());
            }
        }
    }
}

fn refresh(ctx: &HookCtx) {
    let job = HANDLE(ctx.job as *mut core::ffi::c_void);
    let scaled = crate::magpie::scaling_window()
        .and_then(|hwnd| crate::magpie::read_scaling(hwnd, job));
    if let Some(scaling) = scaled {
        set_capture_rect(scaling.dest);
        let dock = HWND(ctx.dock as *mut core::ffi::c_void);
        apply_place(&ctx.app, dock, &scaling.dest, &ctx.name);
        return;
    }
    let Some(hwnd) = game_hwnd() else {
        return;
    };
    let mut frame = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut frame) }.is_err() {
        return;
    }
    if let Some(client) = crate::screenshots::client_rect(hwnd) {
        set_capture_rect(client);
    }
    let dock = HWND(ctx.dock as *mut core::ffi::c_void);
    apply_place(&ctx.app, dock, &frame, &ctx.name);
}

unsafe extern "system" fn on_location(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _time: u32,
) {
    if event != EVENT_OBJECT_LOCATIONCHANGE || id_object != OBJID_WINDOW.0 {
        return;
    }
    let tracked = GAME_HWND.load(Ordering::Relaxed);
    if tracked == 0 || hwnd.0 as isize != tracked {
        return;
    }
    if let Some(ctx) = HOOK_CTX.lock().ok().and_then(|g| g.clone()) {
        refresh(&ctx);
    }
}

fn hook_loop(flag: Arc<AtomicBool>, gen: u32) {
    unsafe {
        let hook = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_location),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.0.is_null() {
            tauri_plugin_log::log::warn!(target: "capture", "窗口位置事件钩子安装失败，回退轮询跟随");
            return;
        }
        HOOK_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
        let mut msg = MSG::default();
        while flag.load(Ordering::Relaxed) {
            let ret = GetMessageW(&mut msg, None, 0, 0);
            if !ret.as_bool() {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWinEvent(hook);
        if HOOK_GEN.load(Ordering::Relaxed) == gen {
            HOOK_THREAD.store(0, Ordering::Relaxed);
        }
    }
}

fn poll(app: AppHandle, session: DockSession, flag: Arc<AtomicBool>) {
    let dock = app
        .get_webview_window("capture-bar")
        .and_then(|w| w.hwnd().ok());
    let Some(dock) = dock else {
        return;
    };
    if let Ok(mut ctx) = HOOK_CTX.lock() {
        *ctx = Some(HookCtx {
            app: app.clone(),
            dock: dock.0 as isize,
            job: session.job.raw().0 as isize,
            name: session.name.clone(),
        });
    }
    let mut lost_ticks = 0u32;
    while flag.load(Ordering::Relaxed) {
        thread::sleep(POLL);
        if !flag.load(Ordering::Relaxed) {
            break;
        }
        if sessions::foreground_hwnd().is_some_and(|f| f.0 == dock.0) {
            continue;
        }

        let magpie = crate::magpie::scaling_window()
            .and_then(|hwnd| crate::magpie::read_scaling(hwnd, session.job.raw()));
        if let Some(scaling) = magpie {
            lost_ticks = 0;
            GAME_HWND.store(scaling.hwnd.0 as isize, Ordering::Relaxed);
            set_capture_rect(scaling.dest);
            apply_place(&app, dock, &scaling.dest, &session.name);
            continue;
        }

        let Some(hwnd) = sessions::foreground_hwnd() else {
            lost_ticks += 1;
            if lost_ticks >= LOST_TICKS {
                hide_now(&app);
            }
            continue;
        };
        if hwnd.0 == dock.0 {
            continue;
        }
        let pid = sessions::hwnd_pid(hwnd);
        if !sessions::pid_is_game(pid, session.job.raw()) {
            lost_ticks += 1;
            if lost_ticks >= LOST_TICKS {
                hide_now(&app);
            }
            continue;
        }
        lost_ticks = 0;
        GAME_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
        if unsafe { IsIconic(hwnd) }.as_bool() {
            hide_now(&app);
            continue;
        }
        let mut frame = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut frame) }.is_err() {
            hide_now(&app);
            continue;
        }
        if let Some(client) = crate::screenshots::client_rect(hwnd) {
            set_capture_rect(client);
        }
        apply_place(&app, dock, &frame, &session.name);
    }
    if let Ok(mut ctx) = HOOK_CTX.lock() {
        *ctx = None;
    }
    let _ = CAPTURE_RECT.lock().map(|mut r| *r = None);
    hide_now(&app);
}

pub fn init(app: &AppHandle) -> Result<()> {
    no_activate(app);
    hide_now(app);
    let deferred = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        if ACTIVE.lock().map(|g| g.is_none()).unwrap_or(false) {
            hide_now(&deferred);
        }
    });
    Ok(())
}

pub fn start(app: AppHandle, name: String, job: sessions::JobHandle) {
    stop();
    no_activate(&app);
    let flag = Arc::new(AtomicBool::new(true));
    if let Ok(mut active) = ACTIVE.lock() {
        *active = Some(flag.clone());
    }
    let gen = HOOK_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let hook_flag = flag.clone();
    thread::spawn(move || hook_loop(hook_flag, gen));
    thread::spawn(move || poll(app, DockSession { name, job }, flag));
}

pub fn stop() {
    GAME_HWND.store(0, Ordering::Relaxed);
    if let Ok(mut ctx) = HOOK_CTX.lock() {
        if let Some(ctx) = ctx.take() {
            hide_now(&ctx.app);
        }
    }
    if let Ok(mut active) = ACTIVE.lock() {
        if let Some(flag) = active.take() {
            flag.store(false, Ordering::Relaxed);
        }
    }
    HOOK_GEN.fetch_add(1, Ordering::Relaxed);
    let tid = HOOK_THREAD.swap(0, Ordering::Relaxed);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
