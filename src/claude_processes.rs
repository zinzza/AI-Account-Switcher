//! 실행 중인 Claude 데스크톱 앱과 터미널 Claude Code 를 찾고 끝낸다. 데스크톱 앱은 다시 켠다.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::WindowsAndMessaging::{
    ENDSESSION_CLOSEAPP, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_ENDSESSION,
};

use crate::claude_desktop::{ClaudeFiles, starts_with_ignore_case};
use crate::error::{Error, Result};
use crate::processes::{self, Entry, Proc};
use crate::util::{self, contains_ignore_case};

const PROCESS_NAME: &str = "claude";
const STORE_MARKER: &str = r"\WindowsApps\";
const STORE_APP_NAME: &str = "Claude";

// 끝내 달라고 한 뒤 스스로 끝나기를 기다리는 시간. 돌던 대화를 멈추느라 오래 걸릴 수 있다.
const QUIT_GRACE: Duration = Duration::from_secs(20);
const KILL_WAIT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(300);

// 프로세스가 사라진 뒤 쿠키 파일의 잠금이 풀리기를 기다리는 시간
const RELEASE_WAIT: Duration = Duration::from_millis(700);

const SEND_TIMEOUT_MS: u32 = 2000;

pub struct ClaudeProc {
    pub proc: Proc,
    pub path: String,
}

/// 실행 파일 경로만 보고 Claude 데스크톱 앱인지 가린다.
/// 터미널용 Claude Code 도 claude.exe 라, 폴더에 앱 묶음 파일이 있는 것만 데스크톱 앱으로 본다.
pub fn is_desktop_app(path: &str) -> bool {
    let path = Path::new(path);
    path.file_stem().is_some_and(|n| n.eq_ignore_ascii_case(PROCESS_NAME))
        && path.parent().is_some_and(|dir| dir.join("resources").join("app.asar").is_file())
}

// 이름이 claude.exe 인 프로세스. 경로를 못 읽은 것은 뺀다.
fn claude_exes(all: &[Entry]) -> Vec<ClaudeProc> {
    all.iter()
        .filter(|e| e.exe.eq_ignore_ascii_case("claude.exe"))
        .filter_map(|e| Proc::open(e.pid))
        .filter_map(|proc| Some(ClaudeProc { path: proc.path()?, proc }))
        .collect()
}

pub fn find() -> Vec<ClaudeProc> {
    let mut found = claude_exes(&processes::list());
    found.retain(|p| is_desktop_app(&p.path));
    found
}

pub fn is_running() -> bool {
    !find().is_empty()
}

/// 스토어판의 실행 ID. 실행 중인 앱에서 읽고, 못 읽으면 설치 폴더 이름에서 만든다.
pub fn find_app_id(procs: &[ClaudeProc]) -> Option<String> {
    procs.iter().find_map(|p| p.proc.app_id()).or_else(|| procs.iter().find_map(|p| app_id_from_path(&p.path)))
}

/// ...\WindowsApps\Claude_버전_x64__게시자\app\Claude.exe 에서 "Claude_게시자!Claude" 를 만든다.
/// 스토어판이 아니면 None.
pub fn app_id_from_path(exe: &str) -> Option<String> {
    if !contains_ignore_case(exe, STORE_MARKER) {
        return None;
    }
    let package = Path::new(exe).parent()?.parent()?.file_name()?.to_str()?;
    let (name, _) = package.split_once('_').filter(|(name, _)| !name.is_empty())?;
    let (_, publisher) = package.rsplit_once("__")?;
    Some(format!("{name}_{publisher}!{STORE_APP_NAME}"))
}

/// Claude 를 끝낸다. 창 닫기 요청은 Claude 가 알림 영역으로 숨는 것으로 받아들이므로,
/// 설치 프로그램처럼 "Windows 가 앱을 닫는다" 고 알린다. 그러면 돌던 대화를 멈추고 스스로 끝난다.
/// 끝내 남으면 오류다.
pub fn quit() -> Result<()> {
    // #01. 끝내 달라고 알리고 기다린다
    let procs = find();
    if procs.is_empty() {
        return Ok(());
    }

    let pids: HashSet<u32> = procs.iter().map(|p| p.proc.pid).collect();
    for window in processes::top_windows() {
        if pids.contains(&processes::window_pid(window)) {
            let mut answer = 0;
            unsafe {
                SendMessageTimeoutW(
                    window,
                    WM_ENDSESSION,
                    1,
                    ENDSESSION_CLOSEAPP as isize,
                    SMTO_ABORTIFHUNG,
                    SEND_TIMEOUT_MS,
                    &mut answer,
                )
            };
        }
    }
    drop(procs);
    if wait_gone(QUIT_GRACE) {
        return Ok(());
    }

    // #02. 남은 것은 강제로 끝낸다. 자식까지 끝내면 Claude 의 터미널에서 띄운 다른 프로그램도 같이 죽는다.
    find().iter().for_each(|p| p.proc.kill());
    if wait_gone(KILL_WAIT) {
        Ok(())
    } else {
        Err(Error::refused("Claude 를 닫지 못했습니다. Claude 를 직접 종료한 뒤 다시 시도해 주세요."))
    }
}

fn wait_gone(timeout: Duration) -> bool {
    let since = Instant::now();
    while since.elapsed() < timeout {
        if !is_running() {
            thread::sleep(RELEASE_WAIT);
            return true;
        }
        thread::sleep(POLL_INTERVAL);
    }
    false
}

/// Claude 를 켠다. 스토어판은 실행 파일로 켤 수 없어 실행 ID 로 켠다. 켤 방법을 못 찾으면 false.
pub fn launch(exe: Option<String>, app_id: Option<String>) -> bool {
    let app_id = app_id.or_else(|| match &exe {
        Some(exe) => app_id_from_path(exe),
        None => installed_app_id(),
    });
    if let Some(app_id) = app_id {
        return processes::start_with_explorer(&format!(r"shell:AppsFolder\{app_id}"));
    }

    let local = util::local_app_data();
    exe.map(Into::into)
        .into_iter()
        .chain([
            local.join("AnthropicClaude").join("claude.exe"),
            local.join("Programs").join("Claude").join("Claude.exe"),
        ])
        .find(|path| path.is_file())
        .is_some_and(|path| Command::new(path).spawn().is_ok())
}

// 설치된 스토어판의 패키지 폴더 이름에서 실행 ID 를 만든다
fn installed_app_id() -> Option<String> {
    let packages = util::sub_dirs(&util::local_app_data().join("Packages"));
    let family = packages.iter().find(|d| starts_with_ignore_case(d, "Claude_"))?;
    Some(format!("{}!{STORE_APP_NAME}", family.file_name()?.to_str()?))
}

/// 이 프로그램이 Claude 앱 아래에서(예: Claude 안의 터미널에서) 시작됐는지.
/// Claude 는 끝날 때 자기가 띄운 프로그램도 끝내므로, 그대로 두면 전환 도중에 이 프로그램이 죽는다.
pub fn is_inside_claude() -> bool {
    let all = processes::list();
    let claude: HashSet<u32> =
        claude_exes(&all).iter().filter(|p| is_desktop_app(&p.path)).map(|p| p.proc.pid).collect();
    !claude.is_empty() && processes::has_ancestor(std::process::id(), &claude, &all)
}

/// 터미널이나 편집기 확장에서 도는 Claude Code. 데스크톱 앱과, 그 앱이 Code 탭용으로 띄운 것은 뺀다.
/// npm 으로 설치해 node.exe 로 도는 것은 찾지 못한다.
pub fn find_terminal() -> Vec<Proc> {
    let all = processes::list();
    let exes = claude_exes(&all);
    let desktop: HashSet<u32> = exes.iter().filter(|p| is_desktop_app(&p.path)).map(|p| p.proc.pid).collect();
    let desktop_data = ClaudeFiles::find().map(|f| f.dir);
    exes.into_iter()
        .filter(|p| {
            is_terminal_path(Some(&p.path), desktop_data.as_deref())
                && !processes::has_ancestor(p.proc.pid, &desktop, &all)
        })
        .map(|p| p.proc)
        .collect()
}

/// 경로를 못 읽은 것과 데스크톱 앱의 데이터 폴더 안에 있는 것은 터미널용으로 보지 않는다.
pub fn is_terminal_path(path: Option<&str>, desktop_data: Option<&Path>) -> bool {
    let Some(path) = path.filter(|p| !is_desktop_app(p)) else { return false };
    desktop_data.is_none_or(|dir| {
        let dir = format!(r"{}\", dir.to_string_lossy().trim_end_matches('\\')).to_lowercase();
        !path.to_lowercase().starts_with(&dir)
    })
}

pub fn is_terminal_running() -> bool {
    !find_terminal().is_empty()
}

/// 터미널 Claude Code 를 끝낸다. 콘솔 프로그램이라 창 닫기를 부탁할 길이 없어 바로 끝낸다.
pub fn kill_terminal(procs: &[Proc]) {
    procs.iter().filter(|p| !p.has_exited()).for_each(Proc::kill_tree);
    processes::wait_for_exit(procs.iter(), KILL_WAIT);
}
