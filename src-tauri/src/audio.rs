use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2,
    ISimpleAudioVolume, IMMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::core::{GUID, Interface};

use tauri_plugin_log::log;

use crate::error::{AppError, Result};

struct Original {
    muted: bool,
}

static ORIGINALS: OnceLock<Mutex<HashMap<u32, Original>>> = OnceLock::new();

fn originals() -> &'static Mutex<HashMap<u32, Original>> {
    ORIGINALS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct ComGuard(bool);

impl ComGuard {
    fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

const CLSID_MM_DEVICE_ENUMERATOR: GUID =
    GUID::from_values(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);

fn manager() -> Result<IAudioSessionManager2> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_ALL) }?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }?;
    let manager = unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }?;
    Ok(manager)
}

fn mute_session(control: &IAudioSessionControl2, muted: bool) -> Result<()> {
    let volume: ISimpleAudioVolume = control.cast()?;
    unsafe { volume.SetMute(muted, std::ptr::null()) }.map_err(AppError::from)
}

fn for_each_session<F>(mut visit: F) -> Result<()>
where
    F: FnMut(u32, &IAudioSessionControl2) -> Result<()>,
{
    let _com = ComGuard::new();
    let manager = manager()?;
    let sessions: IAudioSessionEnumerator = unsafe { manager.GetSessionEnumerator() }?;
    let count = unsafe { sessions.GetCount() }?;
    for index in 0..count {
        let control = match unsafe { sessions.GetSession(index) } {
            Ok(control) => control,
            Err(_) => continue,
        };
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let Ok(pid) = (unsafe { control2.GetProcessId() }) else {
            continue;
        };
        visit(pid, &control2)?;
    }
    Ok(())
}

pub fn mute(pid: u32) -> Result<()> {
    let mut originals = originals().lock().unwrap_or_else(|e| e.into_inner());
    if originals.contains_key(&pid) {
        return Ok(());
    }
    let mut captured = None;
    let mut matched = 0usize;
    for_each_session(|session_pid, control| {
        if session_pid != pid {
            return Ok(());
        }
        matched += 1;
        if captured.is_none() {
            let muted = control
                .cast::<ISimpleAudioVolume>()
                .ok()
                .and_then(|volume| unsafe { volume.GetMute() }.ok())
                .is_some_and(|value| value.as_bool());
            captured = Some(muted);
        }
        mute_session(control, true)
    })?;
    log::debug!(target: "audio", "静音 PID {pid}：匹配 {matched} 个会话");
    originals.insert(pid, Original { muted: captured.unwrap_or(false) });
    Ok(())
}

pub fn restore(pid: u32) -> Result<()> {
    let original = originals()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&pid)
        .map(|o| o.muted);
    let Some(muted) = original else {
        return Ok(());
    };
    for_each_session(|session_pid, control| {
        if session_pid == pid {
            mute_session(control, muted)?;
        }
        Ok(())
    })
}

pub fn restore_all() {
    let pids: Vec<u32> = originals()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .keys()
        .copied()
        .collect();
    for pid in pids {
        if let Err(e) = restore(pid) {
            log::warn!(target: "audio", "恢复 {pid} 音量失败：{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 未静音的进程恢复是空操作() {
        assert!(restore(u32::MAX).is_ok());
    }

    #[test]
    fn 枚举器的clsid是系统注册的那个() {
        let g = CLSID_MM_DEVICE_ENUMERATOR;
        assert_eq!(g.data1, 0xBCDE0395);
        assert_eq!(g.data2, 0xE52F);
        assert_eq!(g.data3, 0x467C);
        assert_eq!(g.data4, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
    }
}
