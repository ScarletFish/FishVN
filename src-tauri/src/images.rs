use std::path::{Path, PathBuf};

use crate::error::{AppError, Result};

pub(crate) fn import(
    raw: &str,
    game_id: &str,
    data_dir: &Path,
    copied: &mut Vec<PathBuf>,
) -> Result<String> {
    let path = Path::new(raw.trim());
    if path.as_os_str().is_empty() {
        return Err(AppError::BadRequest("图片路径无效".into()));
    }

    let dir = data_dir.join("images").join(game_id).join("source");
    if path.starts_with(&dir) {
        return Ok(path.to_string_lossy().into_owned());
    }
    if !path.is_file() {
        return Err(AppError::BadRequest(format!(
            "图片文件不存在：{}",
            path.display()
        )));
    }

    std::fs::create_dir_all(&dir)?;
    let name = path
        .file_name()
        .ok_or_else(|| AppError::BadRequest("图片路径无效".into()))?;
    let mut target = dir.join(name);
    if target != path && target.exists() {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut n = 2;
        loop {
            let candidate = if ext.is_empty() {
                dir.join(format!("{stem}-{n}"))
            } else {
                dir.join(format!("{stem}-{n}.{ext}"))
            };
            if !candidate.exists() {
                target = candidate;
                break;
            }
            n += 1;
        }
    }
    std::fs::copy(path, &target)?;
    copied.push(target.clone());
    Ok(target.to_string_lossy().into_owned())
}
