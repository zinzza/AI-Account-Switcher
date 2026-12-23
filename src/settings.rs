//! 패널의 설정과 색, 레지스트리에 두는 설정.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use serde_json::{Value, json};
use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW,
    RegGetValueW, RegSetKeyValueW,
};

use crate::error::{Error, Result};
use crate::util::{self, contains_ignore_case, from_wide, wide};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThemeMode {
    Auto,
    Light,
    Dark,
}

impl ThemeMode {
    /// 화면에 보이는 이름.
    pub fn name(self) -> &'static str {
        match self {
            ThemeMode::Auto => "Windows 설정 따름",
            ThemeMode::Light => "밝게",
            ThemeMode::Dark => "어둡게",
        }
    }

    pub fn next(self) -> ThemeMode {
        match self {
            ThemeMode::Auto => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Auto,
        }
    }
}

/// 패널의 설정. 데이터 폴더의 settings.json 에 둔다.
pub struct PanelSettings {
    path: PathBuf,
    mode: Cell<ThemeMode>,
    auto_start_set: Cell<bool>,
}

impl PanelSettings {
    /// 파일이 없거나 깨졌으면 기본값으로 시작한다.
    pub fn new(path: &Path) -> Self {
        let read = util::read_shared(path).ok().flatten();
        let root: Value = read.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mode = match root["theme"].as_str() {
            Some("Light") => ThemeMode::Light,
            Some("Dark") => ThemeMode::Dark,
            _ => ThemeMode::Auto,
        };
        PanelSettings {
            path: path.into(),
            mode: Cell::new(mode),
            auto_start_set: Cell::new(root["autoStartSet"] == true),
        }
    }

    pub fn mode(&self) -> ThemeMode {
        self.mode.get()
    }

    pub fn set_mode(&self, mode: ThemeMode) {
        self.mode.set(mode);
        self.save();
    }

    /// Windows 시작 시 실행을 처음 한 번 기본으로 켰는지. 켠 뒤에는 사용자가 끈 선택을 그대로 둔다.
    pub fn auto_start_set(&self) -> bool {
        self.auto_start_set.get()
    }

    pub fn mark_auto_start_set(&self) {
        self.auto_start_set.set(true);
        self.save();
    }

    fn save(&self) {
        let text = json!({ "theme": format!("{:?}", self.mode()), "autoStartSet": self.auto_start_set() }).to_string();
        if let Err(e) = util::write_atomic(&self.path, text.as_bytes()) {
            crate::log!("[설정] 저장 실패 {e}");
        }
    }
}

// ───────────── 색 ─────────────

/// 0xRRGGBB
pub type Rgb = u32;

/// 패널의 색.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub back: Rgb,
    pub card: Rgb,
    pub border: Rgb,
    pub hover: Rgb,
    pub text: Rgb,
    pub sub: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub warn: Rgb,
    pub danger: Rgb,
    pub track: Rgb,
    pub tag: Rgb,
}

// 사용률이 이 값부터 막대 색을 바꾼다
const WARN_PERCENT: i32 = 70;
const DANGER_PERCENT: i32 = 90;

impl Theme {
    pub const LIGHT: Theme = Theme {
        back: 0xF3F3F3,
        card: 0xFFFFFF,
        border: 0xDCDCDC,
        hover: 0xE8E8E8,
        text: 0x1B1B1B,
        sub: 0x5F5F5F,
        accent: 0x005FB8,
        on_accent: 0xFFFFFF,
        warn: 0xC27C0E,
        danger: 0xC42B1C,
        track: 0xD6D6D6,
        tag: 0xE6E6E6,
    };

    pub const DARK: Theme = Theme {
        back: 0x202020,
        card: 0x2B2B2B,
        border: 0x3D3D3D,
        hover: 0x383838,
        text: 0xFFFFFF,
        sub: 0xC5C5C5,
        accent: 0x60CDFF,
        on_accent: 0x000000,
        warn: 0xF2C14E,
        danger: 0xFF7B6E,
        track: 0x484848,
        tag: 0x3A3A3A,
    };

    pub fn for_mode(mode: ThemeMode) -> Theme {
        match mode {
            ThemeMode::Light => Theme::LIGHT,
            ThemeMode::Dark => Theme::DARK,
            ThemeMode::Auto if apps_use_light() => Theme::LIGHT,
            ThemeMode::Auto => Theme::DARK,
        }
    }

    pub fn bar(&self, percent: i32) -> Rgb {
        match percent {
            DANGER_PERCENT.. => self.danger,
            WARN_PERCENT.. => self.warn,
            _ => self.accent,
        }
    }
}

// ───────────── 레지스트리 ─────────────

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "AIAccountSwitcher";

fn read_string(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buffer = vec![0u16; 4096];
    let mut size = (buffer.len() * 2) as u32;
    let (key, name) = (wide(key), wide(name));
    let status = unsafe {
        RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), buffer.as_mut_ptr() as _, &mut size)
    };
    (status == 0).then(|| from_wide(&buffer))
}

fn apps_use_light() -> bool {
    let (key, name) =
        (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("AppsUseLightTheme"));
    let (mut value, mut size) = (1u32, 4u32);
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &raw mut value as _,
            &mut size,
        )
    };
    status != 0 || value != 0
}

/// Windows 11 은 창 모서리를 둥글게 깎고 테두리도 그려 준다.
pub fn rounds_windows() -> bool {
    let build = read_string(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber");
    build.and_then(|b| b.parse::<u32>().ok()).is_some_and(|b| b >= 22000)
}

fn exe_path() -> Option<String> {
    Some(std::env::current_exe().ok()?.to_string_lossy().into_owned())
}

pub fn is_auto_start() -> bool {
    let command = read_string(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
    matches!((command, exe_path()), (Some(command), Some(path)) if contains_ignore_case(&command, &path))
}

pub fn set_auto_start(on: bool) -> Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
    let status = unsafe {
        if on {
            let path = exe_path().ok_or_else(|| Error::refused("실행 파일의 자리를 알 수 없습니다."))?;
            let command = wide(&format!("\"{path}\""));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr() as _,
                (command.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr())
        }
    };
    if status != 0 && !(status == ERROR_FILE_NOT_FOUND && !on) {
        let cause = std::io::Error::from_raw_os_error(status as i32);
        return Err(Error::Refused(format!("Windows 시작 시 실행을 바꾸지 못했습니다.\n{cause}")));
    }
    crate::log!("[설정] Windows 시작 시 실행={on}");
    Ok(())
}
