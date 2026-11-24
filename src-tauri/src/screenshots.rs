use std::fs;
use std::path::{Path, PathBuf};

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    HGDIOBJ, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::error::{AppError, Result};

pub fn sanitize_name(name: &str) -> String {
    const ILLEGAL: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    let cleaned: String = name
        .chars()
        .map(|c| if ILLEGAL.contains(&c) || c.is_control() { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "未命名".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn game_dir(root: &Path, game_name: &str) -> PathBuf {
    root.join(sanitize_name(game_name))
}

pub fn next_filename(dir: &Path, stamp: &str) -> PathBuf {
    let base = dir.join(format!("{stamp}.png"));
    if !base.exists() {
        return base;
    }
    for n in 2..10000 {
        let path = dir.join(format!("{stamp}-{n}.png"));
        if !path.exists() {
            return path;
        }
    }
    dir.join(format!("{stamp}-{}.png", crate::new_id()))
}

fn timestamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

pub fn client_rect(hwnd: HWND) -> Option<RECT> {
    let mut local = RECT::default();
    unsafe { GetClientRect(hwnd, &mut local) }.ok()?;
    let mut origin = POINT { x: local.left, y: local.top };
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return None;
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + (local.right - local.left),
        bottom: origin.y + (local.bottom - local.top),
    })
}

struct Surface {
    dc: windows::Win32::Graphics::Gdi::HDC,
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    old: HGDIOBJ,
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

fn grab_rect(rect: RECT) -> Result<(Vec<u8>, u32, u32)> {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w <= 0 || h <= 0 {
        return Err(AppError::BadRequest("游戏窗口尺寸无效".into()));
    }
    let (w, h) = (w as u32, h as u32);

    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return Err(AppError::BadRequest("取屏幕画布失败".into()));
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.0.is_null() {
            let _ = ReleaseDC(None, screen);
            return Err(AppError::BadRequest("建内存画布失败".into()));
        }
        let bitmap = CreateCompatibleBitmap(screen, w as i32, h as i32);
        if bitmap.0.is_null() {
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            return Err(AppError::BadRequest("建位图失败".into()));
        }
        let old = SelectObject(mem, HGDIOBJ(bitmap.0));
        let surface = Surface { dc: mem, bitmap, old };

        let copied = BitBlt(
            surface.dc,
            0,
            0,
            w as i32,
            h as i32,
            Some(screen),
            rect.left,
            rect.top,
            SRCCOPY,
        );
        let _ = ReleaseDC(None, screen);
        copied.map_err(|e| AppError::BadRequest(format!("抓屏失败：{e}")))?;

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let lines = GetDIBits(
            surface.dc,
            surface.bitmap,
            0,
            h,
            Some(buf.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        if lines != h as i32 {
            return Err(AppError::BadRequest("读取像素失败".into()));
        }
        let mut rgba = vec![0u8; buf.len()];
        for (src, dst) in buf.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        Ok((rgba, w, h))
    }
}

pub fn capture(root: &Path, game_name: &str, rect: RECT) -> Result<PathBuf> {
    let (rgba, w, h) = grab_rect(rect)?;
    let dir = game_dir(root, game_name);
    fs::create_dir_all(&dir).map_err(AppError::Io)?;
    let path = next_filename(&dir, &timestamp());
    let mut file = fs::File::create(&path).map_err(AppError::Io)?;
    PngEncoder::new(&mut file)
        .write_image(&rgba, w, h, ExtendedColorType::Rgba8)
        .map_err(|e| AppError::BadRequest(format!("写图片失败：{e}")))?;
    Ok(path)
}

pub fn open_dir(root: &Path, game_name: &str) -> Result<()> {
    let dir = game_dir(root, game_name);
    fs::create_dir_all(&dir).map_err(AppError::Io)?;
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(AppError::Io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("fishvn-shot-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn 清洗作品名时非法字符与首尾点空格都被替换() {
        let got = sanitize_name("  A/B:C*D?E\"F<G>H|I.  ");
        assert_eq!(got, "A_B_C_D_E_F_G_H_I", "非法字符要换成下划线且首尾点空格去掉");
        assert_eq!(sanitize_name("   ...  "), "未命名", "全空白或点要回落未命名");
    }

    #[test]
    fn 时间戳用本地时间且是年月日时分秒格式() {
        let stamp = timestamp();
        let t = unsafe { GetLocalTime() };
        let expected = format!(
            "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
        assert_eq!(stamp.len(), 19, "时间戳形如 2026-04-20_22-45-33");
        assert!(stamp.starts_with(&format!("{:04}-{:02}-{:02}_", t.wYear, t.wMonth, t.wDay)), "日期部分要用本地时间");
        assert_eq!(stamp, expected, "格式要带横线与下划线分隔");
    }

    #[test]
    fn 同秒已有两张时新截图落到序号三() {
        let dir = temp_dir("seq");
        fs::write(dir.join("2026-04-20_22-45-33.png"), b"a").unwrap();
        fs::write(dir.join("2026-04-20_22-45-33-2.png"), b"b").unwrap();
        let got = next_filename(&dir, "2026-04-20_22-45-33");
        assert_eq!(got, dir.join("2026-04-20_22-45-33-3.png"), "序号要跳过已有文件");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn 作品目录按清洗后的名字落在根目录之下() {
        let root = temp_dir("dir");
        let got = game_dir(&root, "ノラ/皇女?");
        assert_eq!(got, root.join("ノラ_皇女_"), "目录名要用库里的作品名且过清洗");
        fs::remove_dir_all(root).unwrap();
    }
}
