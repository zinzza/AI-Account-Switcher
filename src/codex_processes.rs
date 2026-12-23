//! 실행 중인 Codex 를 찾고, 닫고, 다시 켠다.

use std::path::Path;
use std::time::Duration;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow, IsWindowVisible, PostMessageW, WM_CLOSE};

use crate::error::{Error, Result};
use crate::processes::{self, Proc};
use crate::util::{self, contains_ignore_case};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CodexKind {
    None,
    DesktopApp,
    DesktopChild,
    Cli,
}

pub struct CodexProc {
    pub proc: Proc,
    pub kind: CodexKind,
}

/// 스토어판 Codex 데스크톱 앱의 실행 ID. 실행 중인 앱에서 읽은 값이 있으면 그쪽을 쓴다.
pub const DEFAULT_APP_ID: &str = "OpenAI.Codex_2p2nqsd0c76g0!App";

// 스토어 앱이 설치되는 폴더 아래의 Codex 패키지 이름 머리. 본체와 런타임 패키지가 모두 이 이름으로 시작한다.
const PACKAGE_MARKER: &str = r"\WindowsApps\OpenAI.Codex";
const APP_PACKAGE_MARKER: &str = r"\WindowsApps\OpenAI.Codex_";
const DESKTOP_EXE: &str = "ChatGPT.exe";
const CLI_EXE: &str = "codex.exe";

// 강제 종료 뒤 프로세스가 사라지기를 기다리는 시간
const KILL_WAIT: Duration = Duration::from_secs(5);

/// 실행 파일 경로만 보고 Codex 인지 가린다.
pub fn classify(path: &str) -> CodexKind {
    let file = Path::new(path).file_name().unwrap_or_default();
    if contains_ignore_case(path, PACKAGE_MARKER) {
        let is_main = contains_ignore_case(path, APP_PACKAGE_MARKER) && file.eq_ignore_ascii_case(DESKTOP_EXE);
        return if is_main { CodexKind::DesktopApp } else { CodexKind::DesktopChild };
    }
    if file.eq_ignore_ascii_case(CLI_EXE) { CodexKind::Cli } else { CodexKind::None }
}

pub fn find() -> Vec<CodexProc> {
    // 경로를 읽을 수 없는 프로세스(서비스 등)는 건드리지 않는다
    processes::list()
        .iter()
        .filter(|e| e.pid != std::process::id())
        .filter_map(|e| Proc::open(e.pid))
        .filter_map(|proc| Some(CodexProc { kind: classify(&proc.path()?), proc }))
        .filter(|p| p.kind != CodexKind::None)
        .collect()
}

pub fn describe(procs: &[CodexProc]) -> String {
    let mut parts = Vec::new();
    if procs.iter().any(|p| p.kind != CodexKind::Cli) {
        parts.push("Codex 데스크톱 앱".to_owned());
    }
    let cli = procs.iter().filter(|p| p.kind == CodexKind::Cli).count();
    if cli > 0 {
        parts.push(format!("Codex CLI {cli}개"));
    }
    parts.join(", ")
}

/// 실행 중인 데스크톱 앱에서 실행 ID 를 읽는다.
pub fn find_app_id(procs: &[CodexProc]) -> Option<String> {
    procs.iter().filter(|p| p.kind == CodexKind::DesktopApp).find_map(|p| p.proc.app_id())
}

/// 닫기를 먼저 요청하고, 남은 것은 강제로 끝낸다. 끝내 남으면 오류다.
pub fn close_all(procs: &[CodexProc], grace: Duration) -> Result<()> {
    // #01. 창을 가진 본체에 닫기를 요청하고, 스스로 끝나기를 기다린다
    let windows = processes::top_windows();
    let mut asked = false;
    for app in procs.iter().filter(|p| p.kind == CodexKind::DesktopApp) {
        let main = windows.iter().find(|w| unsafe {
            processes::window_pid(**w) == app.proc.pid
                && GetWindow(**w, GW_OWNER).is_null()
                && IsWindowVisible(**w) != 0
        });
        if let Some(window) = main {
            asked |= unsafe { IsWindowEnabled(*window) != 0 && PostMessageW(*window, WM_CLOSE, 0, 0) != 0 };
        }
    }
    if asked {
        processes::wait_for_exit(procs.iter().map(|p| &p.proc), grace);
    }

    // #02. 남은 것은 강제로 끝낸다
    kill(procs);

    // #03. 그 사이에 새로 뜬 것까지 한 번 더 훑는다
    let left = find();
    if left.is_empty() {
        return Ok(());
    }

    kill(&left);
    if find().is_empty() {
        Ok(())
    } else {
        Err(Error::refused("Codex 를 닫지 못했습니다. Codex 를 직접 닫은 뒤 다시 시도해 주세요."))
    }
}

fn kill(procs: &[CodexProc]) {
    // 이미 끝났거나 권한이 없는 프로세스는 넘어간다. 남았는지는 뒤에서 다시 훑어 확인한다.
    procs.iter().filter(|p| !p.proc.has_exited()).for_each(|p| p.proc.kill_tree());
    processes::wait_for_exit(procs.iter().map(|p| &p.proc), KILL_WAIT);
}

/// 데스크톱 앱이 설치돼 있지 않으면 false.
pub fn launch_desktop(app_id: &str) -> bool {
    let family = app_id.split('!').next().unwrap_or_default();
    util::local_app_data().join("Packages").join(family).is_dir()
        && processes::start_with_explorer(&format!(r"shell:AppsFolder\{app_id}"))
}
