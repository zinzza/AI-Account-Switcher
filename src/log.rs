//! 데이터 폴더의 switcher.log 에 한 줄씩 적는다. 토큰 값은 적지 않는다.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::util;

// 이 크기를 넘으면 옛 로그 하나만 남기고 새로 시작한다
const MAX_BYTES: u64 = 1024 * 1024;

static PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init(data_dir: &Path) {
    let _ = fs::create_dir_all(data_dir);
    *PATH.lock().unwrap_or_else(|e| e.into_inner()) = Some(data_dir.join("switcher.log"));
}

/// 로그를 못 적어도 프로그램은 계속 돈다.
pub fn write(message: &str) {
    let guard = PATH.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = guard.as_ref() else { return };
    if fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = fs::rename(path, path.with_extension("log.old"));
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(format!("{} {message}\r\n", util::format_log_time(util::now())).as_bytes());
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log::write(&format!($($arg)*)) };
}
