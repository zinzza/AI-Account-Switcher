//! Codex 와 Claude 계정을 바꿔 끼우는 Windows 트레이 프로그램.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod account_store;
mod app;
mod auth_file;
mod claude_code;
mod claude_desktop;
mod claude_processes;
mod claude_store;
mod codex_processes;
mod error;
mod flyout;
mod gfx;
mod http;
mod log;
mod processes;
mod settings;
#[cfg(test)]
mod tests;
mod ui;
mod usage;
mod util;

use std::cell::RefCell;
use std::fs;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::account_store::AccountStore;
use crate::app::App;
use crate::claude_code::{ClaudeCodeFiles, ClaudeCodeStore};
use crate::claude_desktop::ClaudeFiles;
use crate::claude_store::ClaudeStore;
use crate::error::Result;
use crate::util::wide;

const DATA_FOLDER: &str = ".ai-account-switcher";

// 다시 시작이 끝없이 되풀이되지 않게, 이 시간 안에는 한 번만 한다
const RELAUNCH_GUARD: Duration = Duration::from_secs(30);

// 로그인 파일의 변화를 살피는 주기
const SYNC_INTERVAL_MS: u32 = 3000;
const TIMER_ID: usize = 1;

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

// 탐색기가 다시 시작되면 모든 창에 보내는 메시지의 번호
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

fn main() {
    // Claude 안에서 시작됐으면 탐색기를 거쳐 밖에서 다시 시작한다
    if relaunch_outside_claude() {
        return;
    }

    // 알림 영역에 아이콘이 둘 뜨지 않게 하나만 실행한다. 핸들은 프로그램이 끝날 때 Windows 가 닫는다.
    let name = wide(r"Local\AIAccountSwitcher");
    unsafe {
        CreateMutexW(null(), 1, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }

    if let Err(e) = run() {
        log!("[오류] 시작 실패 {e:?}");
        ui::show_error(&e.to_string());
    }
    log!("[종료]");
}

fn run() -> Result<()> {
    let profile = util::profile_dir();
    let codex_home = util::env_path("CODEX_HOME").unwrap_or_else(|| profile.join(".codex"));
    let data_dir = profile.join(DATA_FOLDER);

    log::init(&data_dir);
    std::panic::set_hook(Box::new(|info| log!("[오류] 처리 안 된 오류 {info}")));

    let shown = |dir: Option<std::path::PathBuf>| dir.map_or("없음".into(), |d| d.display().to_string());
    log!(
        "[시작] 버전={} codexHome={} claude={} claudeCode={}",
        app::VERSION,
        codex_home.display(),
        shown(ClaudeFiles::find().map(|f| f.dir)),
        shown(ClaudeCodeFiles::find().map(|f| f.dir))
    );
    let app = App::new(
        AccountStore::new(&codex_home, &data_dir)?,
        ClaudeStore::new(&data_dir.join("claude"), ClaudeFiles::find)?,
        ClaudeCodeStore::new(&data_dir.join("claude-code"), ClaudeCodeFiles::find)?,
    );
    APP.set(Some(app.clone()));

    unsafe {
        TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));

        // 숨은 창은 메시지를 받고, 패널 창은 Alt+Tab 목록에 나오지 않게 한다
        let owner = create_window("AIAccountSwitcher.Main", Some(main_proc), 0, 0);
        let panel =
            create_window("AIAccountSwitcher.Panel", Some(panel_proc), CS_DROPSHADOW, WS_EX_TOOLWINDOW | WS_EX_TOPMOST);
        app.start(owner, panel);
        SetTimer(owner, TIMER_ID, SYNC_INTERVAL_MS, None);

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    app.stop();
    Ok(())
}

unsafe fn create_window(class: &str, procedure: WNDPROC, class_style: u32, ex_style: u32) -> HWND {
    unsafe {
        let (class, title) = (wide(class), wide(ui::TITLE));
        let instance = GetModuleHandleW(null());
        let mut info: WNDCLASSW = std::mem::zeroed();
        info.style = class_style;
        info.lpfnWndProc = procedure;
        info.hInstance = instance;
        info.lpszClassName = class.as_ptr();
        RegisterClassW(&info);
        CreateWindowExW(
            ex_style,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    }
}

fn app() -> Option<Rc<App>> {
    APP.with_borrow(Clone::clone)
}

unsafe extern "system" fn main_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(app) = app() {
        match message {
            WM_TIMER if wparam == TIMER_ID => {
                app.tick();
                return 0;
            }
            // 왼쪽 · 오른쪽 어느 쪽으로 눌러도 패널을 연다
            ui::WM_TRAY => {
                if matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
                    app.toggle_panel();
                }
                return 0;
            }
            app::WM_BACKGROUND_DONE => {
                app.background_done(wparam, lparam);
                return 0;
            }
            _ if TASKBAR_CREATED.get() == Some(&message) => app.restore_tray(),
            _ => {}
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn panel_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    app()
        .and_then(|app| app.flyout.handle(message, wparam, lparam))
        .unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

fn relaunch_outside_claude() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    if !claude_processes::is_inside_claude() {
        return false;
    }

    let marker = std::env::temp_dir().join("ai-account-switcher-relaunched");
    let written = fs::metadata(&marker).and_then(|m| m.modified()).ok();
    if written.is_some_and(|at| at.elapsed().is_ok_and(|e| e < RELAUNCH_GUARD)) {
        return false;
    }
    fs::write(&marker, []).is_ok() && processes::start_with_explorer(&exe.to_string_lossy())
}
