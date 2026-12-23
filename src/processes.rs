//! 실행 중인 프로세스를 찾고 끝내는 공통 도구.

use std::collections::{HashMap, HashSet};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE};
use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess,
};

use crate::util::from_wide;

// 실행 ID 를 받는 버퍼 크기. Windows 가 정한 최대 길이(130)보다 넉넉하게 잡는다.
const APP_ID_CAPACITY: usize = 512;
const PATH_CAPACITY: usize = 32 * 1024;
const POLL: Duration = Duration::from_millis(50);

/// 프로세스 목록의 한 줄.
pub struct Entry {
    pub pid: u32,
    pub parent: u32,
    pub exe: String,
}

/// 지금 실행 중인 모든 프로세스.
pub fn list() -> Vec<Entry> {
    let mut found = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            found.push(Entry {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                exe: from_wide(&entry.szExeFile),
            });
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    found
}

/// 열어 둔 프로세스. 들고 있는 동안은 Windows 가 그 번호를 다른 프로세스에 다시 쓰지 않는다.
pub struct Proc {
    pub pid: u32,
    handle: HANDLE,
}

// 프로세스 핸들은 어느 스레드에서 써도 된다
unsafe impl Send for Proc {}

impl Drop for Proc {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}

impl Proc {
    /// 열 수 없거나(서비스 등) 이미 끝났으면 None.
    pub fn open(pid: u32) -> Option<Proc> {
        unsafe {
            let mut handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, 0, pid);
            if handle.is_null() {
                handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            }
            if handle.is_null() {
                return None;
            }
            Some(Proc { pid, handle }).filter(|p| !p.has_exited())
        }
    }

    pub fn has_exited(&self) -> bool {
        let mut code = 0;
        unsafe { GetExitCodeProcess(self.handle, &mut code) == 0 || code != STILL_ACTIVE as u32 }
    }

    pub fn path(&self) -> Option<String> {
        let mut buffer = vec![0u16; PATH_CAPACITY];
        let mut size = buffer.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(self.handle, 0, buffer.as_mut_ptr(), &mut size) };
        (ok != 0).then(|| from_wide(&buffer))
    }

    /// 스토어 앱 프로세스의 실행 ID. 스토어 앱이 아니거나 읽을 수 없으면 None.
    pub fn app_id(&self) -> Option<String> {
        let mut buffer = [0u16; APP_ID_CAPACITY];
        let mut length = buffer.len() as u32;
        let status = unsafe { GetApplicationUserModelId(self.handle, &mut length, buffer.as_mut_ptr()) };
        Some(from_wide(&buffer)).filter(|id| status == 0 && !id.is_empty())
    }

    fn started_at(&self) -> u64 {
        unsafe {
            let mut times: [FILETIME; 4] = std::mem::zeroed();
            let [created, exited, kernel, user] = &mut times;
            GetProcessTimes(self.handle, created, exited, kernel, user);
            (times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64
        }
    }

    /// 이 프로세스만 끝낸다.
    pub fn kill(&self) {
        unsafe { TerminateProcess(self.handle, 1) };
    }

    /// 이 프로세스와 거기서 띄운 것을 모두 끝낸다. 그 안에 이 프로그램이 있으면 아무것도 끝내지 않는다.
    pub fn kill_tree(&self) {
        let all = list();
        let mut tree: Vec<Proc> = Vec::new();
        let mut seen = HashSet::from([self.pid]);
        let mut pending = vec![(self.pid, self.started_at())];
        while let Some((parent, parent_start)) = pending.pop() {
            for entry in all.iter().filter(|e| e.parent == parent) {
                // 번호가 다시 쓰였으면 부모보다 먼저 태어난 "자식" 이 보인다. 그런 것은 남의 프로세스다.
                if let Some(child) = Proc::open(entry.pid)
                    && child.started_at() >= parent_start
                    && seen.insert(entry.pid)
                {
                    pending.push((child.pid, child.started_at()));
                    tree.push(child);
                }
            }
        }

        if seen.contains(&std::process::id()) {
            crate::log!("[프로세스] 이 프로그램을 띄운 프로세스라 끝내지 않음 pid={}", self.pid);
            return;
        }
        self.kill();
        tree.iter().for_each(Proc::kill);
    }
}

/// 모두 끝나기를 timeout 까지 기다린다.
pub fn wait_for_exit<'a>(procs: impl Iterator<Item = &'a Proc> + Clone, timeout: Duration) {
    let since = Instant::now();
    while since.elapsed() < timeout && procs.clone().any(|p| !p.has_exited()) {
        thread::sleep(POLL);
    }
}

// 조상을 거슬러 오르는 최대 단계. 프로세스 ID 재사용으로 고리가 생겨도 멈춘다.
const MAX_ANCESTORS: usize = 32;

/// ancestors 중 하나가 pid 의 조상인지.
pub fn has_ancestor(pid: u32, ancestors: &HashSet<u32>, all: &[Entry]) -> bool {
    let parents: HashMap<u32, u32> = all.iter().map(|e| (e.pid, e.parent)).collect();
    let mut id = pid;
    for _ in 0..MAX_ANCESTORS {
        match parents.get(&id) {
            Some(parent) if ancestors.contains(parent) => return true,
            Some(parent) if *parent != 0 => id = *parent,
            _ => return false,
        }
    }
    false
}

/// 탐색기를 거쳐 띄운다. 이 프로그램의 자식이 되지 않는다.
pub fn start_with_explorer(argument: &str) -> bool {
    std::process::Command::new("explorer.exe").arg(argument).spawn().is_ok()
}

/// 창이 속한 프로세스 번호.
pub fn window_pid(window: windows_sys::Win32::Foundation::HWND) -> u32 {
    let mut pid = 0;
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// 맨 위 창들.
pub fn top_windows() -> Vec<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;

    unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> i32 {
        unsafe { (*(found as *mut Vec<HWND>)).push(window) };
        1
    }
    let mut found: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), &raw mut found as LPARAM) };
    found.retain(|w| !w.is_null());
    found
}
