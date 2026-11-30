use std::path::Path;
use std::process::Command;

use crate::error::{AppError, Result};

fn build(raw: &str) -> Result<Command> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("路径为空".into()));
    }
    let path = Path::new(trimmed);
    if !path.exists() {
        return Err(AppError::BadRequest("路径不存在".into()));
    }
    let mut command = Command::new("explorer");
    if path.is_dir() {
        command.arg(path);
    } else {
        command.arg("/select,").arg(path);
    }
    Ok(command)
}

pub fn open(raw: &str) -> Result<()> {
    build(raw)?
        .spawn()
        .map_err(AppError::Io)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn 空路径与不存在的路径被拒绝() {
        assert!(build("").is_err());
        assert!(build("   ").is_err());
        assert!(build("C:\\__fishvn_no_such_path__").is_err());
    }

    #[test]
    fn 目录直接打开_文件带选中参数() {
        let dir = tempfile::tempdir().unwrap();
        let dir_cmd = build(dir.path().to_str().unwrap()).unwrap();
        let dir_arg: Vec<_> = dir_cmd.get_args().collect();
        assert_eq!(dir_arg, vec![dir.path().as_os_str()]);

        let file = dir.path().join("game.exe");
        fs::write(&file, b"x").unwrap();
        let file_cmd = build(file.to_str().unwrap()).unwrap();
        let file_arg: Vec<_> = file_cmd.get_args().collect();
        assert_eq!(file_arg, vec![std::ffi::OsStr::new("/select,"), file.as_os_str()]);
    }
}
