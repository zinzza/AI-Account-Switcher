//! 알림 영역 아이콘과 대화 상자.

use std::cell::Cell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::util::{from_wide, wide};

pub const TITLE: &str = "AI 계정 전환";

/// 알림 영역 아이콘이 보내는 메시지. lparam 이 마우스 동작이다.
pub const WM_TRAY: u32 = WM_APP + 1;

// ───────────── 알림 영역 ─────────────

pub struct TrayIcon {
    owner: HWND,
    icon: Cell<HICON>,
    tip: std::cell::RefCell<String>,
}

fn copy_text(target: &mut [u16], text: &str) {
    // 짝을 이루는 글자의 가운데에서 자르지 않는다
    let mut at = 0;
    let mut pair = [0u16; 2];
    for c in text.chars() {
        let units = c.encode_utf16(&mut pair);
        if at + units.len() >= target.len() {
            break;
        }
        target[at..at + units.len()].copy_from_slice(units);
        at += units.len();
    }
    target[at] = 0;
}

impl TrayIcon {
    pub fn new(owner: HWND) -> TrayIcon {
        TrayIcon { owner, icon: Cell::new(null_mut()), tip: Default::default() }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.owner;
        data.uID = 1;
        data
    }

    /// 아이콘을 올린다. 탐색기가 다시 시작돼 아이콘이 사라졌을 때도 부른다.
    pub fn show(&self) {
        let mut data = self.data();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = self.icon.get();
        copy_text(&mut data.szTip, &self.tip.borrow());
        unsafe {
            if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
                Shell_NotifyIconW(NIM_ADD, &data);
            }
        }
    }

    /// 그림과 풍선말을 바꾼다. icon 은 이제 여기서 지운다.
    pub fn update(&self, icon: HICON, tip: &str) {
        let old = self.icon.replace(icon);
        *self.tip.borrow_mut() = tip.into();
        self.show();
        unsafe { DestroyIcon(old) };
    }

    pub fn notify(&self, text: &str) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        copy_text(&mut data.szInfoTitle, TITLE);
        copy_text(&mut data.szInfo, text);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data());
            DestroyIcon(self.icon.get());
        }
    }
}

// ───────────── 대화 상자 ─────────────
// 트레이 프로그램은 주 창이 없어 메시지 창이 뒤에 깔린다. 맨 위에 뜨게 한다.
// 떠 있는 동안에도 다른 메시지가 처리되므로, 무엇이든 RefCell 을 빌린 채로 부르지 않는다.

fn message_box(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let (text, title) = (wide(text), wide(TITLE));
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), style | MB_TOPMOST | MB_SETFOREGROUND) }
}

pub fn confirm(text: &str) -> bool {
    message_box(text, MB_YESNO | MB_ICONQUESTION) == IDYES
}

pub fn show_error(text: &str) {
    message_box(text, MB_OK | MB_ICONERROR);
}

const EDIT_ID: u16 = 100;

struct PromptState {
    value: String,
}

/// 한 줄을 입력받는다. 취소했거나 비어 있으면 None.
pub fn prompt(caption: &str, label: &str, value: &str) -> Option<String> {
    const BUTTON: u16 = 0x80;
    const EDIT: u16 = 0x81;
    const STATIC: u16 = 0x82;

    // 크기는 글꼴에 맞춰 커지는 대화 상자 단위라 화면 배율을 따로 계산하지 않는다
    let mut t = Template::default();
    let style = WS_POPUP
        | WS_CAPTION
        | WS_SYSMENU
        | DS_MODALFRAME as u32
        | DS_CENTER as u32
        | (DS_SETFONT | DS_FIXEDSYS) as u32;
    t.long(style).long(WS_EX_TOPMOST).word(4);
    t.rect(0, 0, 210, 66).word(0).word(0).text(caption).word(9).text("MS Shell Dlg 2");
    let base = WS_CHILD | WS_VISIBLE;
    t.item(base, [8, 8, 194, 10], u16::MAX, STATIC, label);
    t.item(base | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32, [8, 22, 194, 13], EDIT_ID, EDIT, "");
    t.item(base | WS_TABSTOP | BS_DEFPUSHBUTTON as u32, [98, 45, 50, 14], IDOK as u16, BUTTON, "확인");
    t.item(base | WS_TABSTOP, [152, 45, 50, 14], IDCANCEL as u16, BUTTON, "취소");

    let mut state = PromptState { value: value.into() };
    let answer = unsafe {
        DialogBoxIndirectParamW(
            null_mut(),
            t.words.as_ptr() as _,
            null_mut(),
            Some(prompt_proc),
            &raw mut state as LPARAM,
        )
    };
    let name = state.value.trim();
    (answer == IDOK as isize && !name.is_empty()).then(|| name.to_owned())
}

unsafe extern "system" fn prompt_proc(dialog: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        match message {
            WM_INITDIALOG => {
                SetWindowLongPtrW(dialog, GWLP_USERDATA, lparam);
                let value = wide(&(*(lparam as *const PromptState)).value);
                SetDlgItemTextW(dialog, EDIT_ID as i32, value.as_ptr());
                SetForegroundWindow(dialog);

                // 1 을 돌려주면 첫 입력 칸에 초점이 가고 글이 모두 골라진다
                1
            }
            WM_COMMAND => {
                let id = wparam as u16 as i32;
                if id == IDOK {
                    let mut buffer = [0u16; 512];
                    GetDlgItemTextW(dialog, EDIT_ID as i32, buffer.as_mut_ptr(), buffer.len() as i32);
                    let state = GetWindowLongPtrW(dialog, GWLP_USERDATA) as *mut PromptState;
                    (*state).value = from_wide(&buffer);
                }
                if id == IDOK || id == IDCANCEL {
                    EndDialog(dialog, id as isize);
                }
                0
            }
            _ => 0,
        }
    }
}

/// 메모리에 만드는 대화 상자 틀(DLGTEMPLATE). 4바이트로 정렬돼야 해서 u32 로 담는다.
#[derive(Default)]
struct Template {
    words: Vec<u32>,
    half: bool,
}

impl Template {
    fn word(&mut self, value: u16) -> &mut Self {
        if self.half {
            *self.words.last_mut().unwrap() |= (value as u32) << 16;
        } else {
            self.words.push(value as u32);
        }
        self.half = !self.half;
        self
    }

    fn long(&mut self, value: u32) -> &mut Self {
        self.word(value as u16).word((value >> 16) as u16)
    }

    fn rect(&mut self, x: i16, y: i16, w: i16, h: i16) -> &mut Self {
        self.word(x as u16).word(y as u16).word(w as u16).word(h as u16)
    }

    fn text(&mut self, text: &str) -> &mut Self {
        for unit in wide(text) {
            self.word(unit);
        }
        self
    }

    fn item(&mut self, style: u32, [x, y, w, h]: [i16; 4], id: u16, class: u16, text: &str) {
        self.half = false;
        self.long(style).long(0).rect(x, y, w, h).word(id).word(0xFFFF).word(class).text(text).word(0);
    }
}

// ───────────── 열기 ─────────────

/// 파일 · 폴더 · 주소를 연결된 프로그램으로 연다.
pub fn open(target: &str, arguments: Option<&str>, folder: Option<&str>) -> bool {
    let target = wide(target);
    let arguments = arguments.map(wide);
    let folder = folder.map(wide);
    let pointer = |text: &Option<Vec<u16>>| text.as_ref().map_or(null(), |t| t.as_ptr());
    let result = unsafe {
        ShellExecuteW(null_mut(), null(), target.as_ptr(), pointer(&arguments), pointer(&folder), SW_SHOWNORMAL)
    };
    result as isize > 32
}
