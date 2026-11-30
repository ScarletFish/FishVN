use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::IsIconic;

use crate::sessions;

const POLL: Duration = Duration::from_millis(80);
const LOST_TICKS: u32 = 6;

static ACTIVE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static CAPTURE_RECT: Mutex<Option<RECT>> = Mutex::new(None);
static GAME_NAME: Mutex<Option<String>> = Mutex::new(None);

struct DockSession {
    job: sessions::JobHandle,
    scope: sessions::GameScope,
}

pub fn current_target() -> Option<(String, RECT)> {
    let name = GAME_NAME.lock().ok()?.clone()?;
    let rect = (*CAPTURE_RECT.lock().ok()?)?;
    Some((name, rect))
}

fn set_capture_rect(rect: RECT) {
    if let Ok(mut slot) = CAPTURE_RECT.lock() {
        *slot = Some(rect);
    }
}

fn clear_context() {
    if let Ok(mut rect) = CAPTURE_RECT.lock() {
        *rect = None;
    }
}

fn poll(session: DockSession, flag: Arc<AtomicBool>) {
    let mut lost_ticks = 0u32;
    while flag.load(Ordering::Relaxed) {
        thread::sleep(POLL);
        if !flag.load(Ordering::Relaxed) {
            break;
        }

        let magpie = crate::magpie::scaling_window()
            .and_then(|hwnd| crate::magpie::read_scaling(hwnd, session.job.raw(), &session.scope));
        if let Some(scaling) = magpie {
            lost_ticks = 0;
            set_capture_rect(scaling.dest);
            continue;
        }

        let Some(hwnd) = sessions::foreground_hwnd() else {
            lost_ticks += 1;
            if lost_ticks >= LOST_TICKS {
                clear_context();
            }
            continue;
        };
        let pid = sessions::hwnd_pid(hwnd);
        if !sessions::pid_is_game(pid, session.job.raw(), &session.scope) {
            lost_ticks += 1;
            if lost_ticks >= LOST_TICKS {
                clear_context();
            }
            continue;
        }
        lost_ticks = 0;
        if unsafe { IsIconic(hwnd) }.as_bool() {
            clear_context();
            continue;
        }
        if let Some(client) = crate::screenshots::client_rect(hwnd) {
            set_capture_rect(client);
        }
    }
    clear_context();
}

pub fn start(name: String, job: sessions::JobHandle, scope: sessions::GameScope) {
    stop();
    let flag = Arc::new(AtomicBool::new(true));
    if let Ok(mut active) = ACTIVE.lock() {
        *active = Some(flag.clone());
    }
    if let Ok(mut slot) = GAME_NAME.lock() {
        *slot = Some(name);
    }
    thread::spawn(move || poll(DockSession { job, scope }, flag));
}

pub fn stop() {
    clear_context();
    if let Ok(mut slot) = GAME_NAME.lock() {
        *slot = None;
    }
    if let Ok(mut active) = ACTIVE.lock() {
        if let Some(flag) = active.take() {
            flag.store(false, Ordering::Relaxed);
        }
    }
}
