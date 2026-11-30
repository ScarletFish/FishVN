use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetPropW, IsWindow, IsWindowVisible};

use crate::sessions;

const SCALING_WINDOW_CLASS: windows::core::PCWSTR =
    w!("Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22");

pub struct Scaling {
    pub hwnd: HWND,
    pub dest: RECT,
    pub src: HWND,
}

fn prop_isize(hwnd: HWND, name: windows::core::PCWSTR) -> Option<isize> {
    let handle: HANDLE = unsafe { GetPropW(hwnd, name) };
    (!handle.0.is_null()).then_some(handle.0 as isize)
}

pub fn scaling_window() -> Option<HWND> {
    let hwnd = unsafe { FindWindowW(SCALING_WINDOW_CLASS, None) }.ok()?;
    if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return None;
    }
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return None;
    }
    Some(hwnd)
}

pub fn read_scaling(hwnd: HWND, job: HANDLE, scope: &sessions::GameScope) -> Option<Scaling> {
    let src_raw = prop_isize(hwnd, w!("Magpie.SrcHWND"))?;
    let src = HWND(src_raw as *mut core::ffi::c_void);
    if !sessions::pid_is_game(sessions::hwnd_pid(src), job, scope) {
        return None;
    }
    let left = prop_isize(hwnd, w!("Magpie.DestLeft"))? as i32;
    let top = prop_isize(hwnd, w!("Magpie.DestTop"))? as i32;
    let right = prop_isize(hwnd, w!("Magpie.DestRight"))? as i32;
    let bottom = prop_isize(hwnd, w!("Magpie.DestBottom"))? as i32;
    if right <= left || bottom <= top {
        return None;
    }
    Some(Scaling {
        hwnd,
        dest: RECT {
            left,
            top,
            right,
            bottom,
        },
        src,
    })
}
