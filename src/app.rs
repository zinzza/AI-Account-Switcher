//! 패널에 보일 내용과 계정 전환 · 등록 · 삭제 동작.
//!
//! 모든 것은 화면 스레드에서 돈다. 오래 걸리는 일(서버에 묻기, 프로세스 끝내기)만 background 로 넘기고,
//! 그 결과는 창 메시지로 돌려받는다.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::thread;
use std::time::Duration;

use time::OffsetDateTime;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, PostQuitMessage, WM_APP};

use crate::account_store::{Account, AccountStore, SyncEvent};
use crate::auth_file::{AuthInfo, BearerToken};
use crate::claude_code::{ClaudeCodeLogin, ClaudeCodeStore};
use crate::claude_desktop::ClaudeFiles;
use crate::claude_store::{ClaudeAccountList, ClaudeProfile, ClaudeStore};
use crate::codex_processes::{self, CodexKind};
use crate::error::{Error, Result};
use crate::flyout::{Action, Flyout, PageSource, PanelButton, PanelCard, PanelItem, PanelPage, PanelRow, glyph};
use crate::gfx;
use crate::http::{self, Response};
use crate::settings::{self, PanelSettings, Rgb};
use crate::ui::{self, TITLE, TrayIcon};
use crate::usage::{self, Job, UsageCache, UsageMonitor, UsageSource};
use crate::util::{self, contains_ignore_case, first_letter};
use crate::{claude_processes, log};

pub const VERSION: &str = env!("APP_VERSION");

const PRODUCT_NAME: &str = "AI Account Switcher";
const REPO_URL: &str = "https://github.com/zinzza/AI-Account-Switcher";

/// background 로 넘긴 일이 끝났다는 메시지.
pub const WM_BACKGROUND_DONE: u32 = WM_APP + 2;

// 터미널 Claude Code 구역의 이름
const CODE_HEADER: &str = "Claude Code (터미널)";

// 풍선말이 받는 최대 글자 수(127)보다 조금 짧게 자른다
const TOOLTIP_MAX: usize = 120;

// 창 닫기를 요청한 뒤 Codex 가 스스로 끝나기를 기다리는 시간
const CLOSE_GRACE: Duration = Duration::from_secs(5);

// Claude 가 새 로그인의 쿠키를 디스크에 적기까지 걸리는 최대 시간. 그 전에 끄면 웹 로그인을 잃는다.
const COOKIE_COMMIT_WAIT: time::Duration = time::Duration::seconds(35);
const COOKIE_POLL: Duration = Duration::from_millis(500);

// Claude 계정 정보를 묻는 데 실패했을 때 다시 묻기까지 쉬는 시간
const PROFILE_RETRY: time::Duration = time::Duration::seconds(30);

// 패널이 닫힌 뒤 이 시간(밀리초) 안의 아이콘 클릭은 닫으려던 클릭으로 본다
const REOPEN_GUARD_MS: u64 = 250;

// 계정 순서대로 돌려 쓰는 아이콘 바탕색
const PALETTE: [Rgb; 6] = [0x10A37F, 0x3B82F6, 0xF59E0B, 0xEF4444, 0x8B5CF6, 0xEC4899];
const IDLE_COLOR: Rgb = 0x6B7280;

#[derive(Clone, Copy, PartialEq)]
pub enum Service {
    Codex,
    Claude,
    Code,
}

impl Service {
    const ALL: [Service; 3] = [Service::Codex, Service::Claude, Service::Code];

    fn name(self) -> &'static str {
        match self {
            Service::Codex => "Codex",
            Service::Claude => "Claude",
            Service::Code => "Claude Code",
        }
    }
}

impl UsageSource for AccountStore {
    fn accounts(&self) -> Vec<Account> {
        self.accounts()
    }

    fn stamp(&self, account: &Account) -> String {
        account.saved_at.unix_timestamp_nanos().to_string()
    }

    fn bearer(&self, account: &Account) -> Option<BearerToken> {
        crate::auth_file::read_bearer(&self.load_auth(&account.id).ok()??)
    }
}

impl UsageSource for ClaudeStore {
    fn accounts(&self) -> Vec<Account> {
        ClaudeAccountList::accounts(self)
    }

    fn stamp(&self, account: &Account) -> String {
        self.stamp(account)
    }

    fn bearer(&self, account: &Account) -> Option<BearerToken> {
        self.bearer(account)
    }
}

impl UsageSource for ClaudeCodeStore {
    fn accounts(&self) -> Vec<Account> {
        ClaudeAccountList::accounts(self)
    }

    fn stamp(&self, account: &Account) -> String {
        self.stamp(account)
    }

    fn bearer(&self, account: &Account) -> Option<BearerToken> {
        self.bearer(account)
    }
}

type Done = Box<dyn FnOnce(&App, Box<dyn Any + Send>)>;

/// 로그인을 바꾸는 일. 인자는 앱이 아직 꺼져 있는지 답한다.
type Swap = Box<dyn FnOnce(&App, &dyn Fn() -> bool) -> Result<()>>;

/// 계정 정보를 묻는 상태. 실패해도 잇달아 묻지 않게 한다.
#[derive(Default)]
struct ProfileAsk {
    at: Cell<Option<OffsetDateTime>>,
    running: Cell<bool>,
}

impl ProfileAsk {
    fn can_ask(&self, now: OffsetDateTime) -> bool {
        !self.running.get() && self.at.get().is_none_or(|at| now - at >= PROFILE_RETRY)
    }
}

pub struct App {
    me: Weak<App>,
    pub codex: AccountStore,
    pub claude: ClaudeStore,
    pub code: ClaudeCodeStore,
    pub codex_usage: UsageMonitor,
    claude_usage: UsageMonitor,
    code_usage: UsageMonitor,
    settings: Rc<PanelSettings>,
    pub flyout: Rc<Flyout>,

    // 창과 알림 영역 아이콘. 테스트에서는 없다.
    hwnd: Cell<HWND>,
    tray: RefCell<Option<TrayIcon>>,
    icon_key: RefCell<String>,

    // background 로 넘긴 일의 뒷일
    pending: RefCell<HashMap<usize, Done>>,
    next_job: Cell<usize>,

    busy: Cell<bool>,

    // 새로 고침을 직접 누른 뒤인지, 사용량을 묻는 중인지, 끝나면 모두 다시 물을지
    refreshing: Cell<bool>,
    asking_usage: Cell<bool>,
    force_again: Cell<bool>,

    // 지난번에 본 Claude 로그인(아직 본 적이 없으면 None)과, 새 로그인이 나타난 시각
    claude_seen: RefCell<Option<Option<String>>>,
    claude_signed_in_at: Cell<Option<OffsetDateTime>>,
    claude_ask: ProfileAsk,

    // 지난번에 본 터미널 Claude Code 로그인의 지문
    code_stamp: RefCell<Option<String>>,
    code_ask: ProfileAsk,
}

impl App {
    pub fn new(codex: AccountStore, claude: ClaudeStore, code: ClaudeCodeStore) -> Rc<App> {
        let settings = Rc::new(PanelSettings::new(&codex.data_dir().join("settings.json")));

        // 마지막으로 읽은 사용량은 파일에 두어, 다시 띄운 직후에도 보이게 한다
        let cache = Rc::new(UsageCache::new(&codex.data_dir().join("usage.json")));
        let monitor = |scope, parse| UsageMonitor::new(scope, parse, Some(cache.clone()));
        Rc::new_cyclic(|me| App {
            me: me.clone(),
            codex_usage: monitor("codex", usage::parse_codex),
            claude_usage: monitor("claude", usage::parse_claude),
            code_usage: monitor("claude-code", usage::parse_claude),
            codex,
            claude,
            code,
            flyout: Flyout::new(settings.clone()),
            settings,
            hwnd: Cell::new(std::ptr::null_mut()),
            tray: RefCell::new(None),
            icon_key: RefCell::default(),
            pending: RefCell::default(),
            next_job: Cell::new(0),
            busy: Cell::new(false),
            refreshing: Cell::new(false),
            asking_usage: Cell::new(false),
            force_again: Cell::new(false),
            claude_seen: RefCell::new(None),
            claude_signed_in_at: Cell::new(None),
            claude_ask: ProfileAsk::default(),
            code_stamp: RefCell::new(None),
            code_ask: ProfileAsk::default(),
        })
    }

    /// 창에 붙이고 알림 영역에 아이콘을 올린다.
    pub fn start(&self, hwnd: HWND, flyout: HWND) {
        self.hwnd.set(hwnd);
        self.flyout.attach(flyout);
        *self.tray.borrow_mut() = Some(TrayIcon::new(hwnd));

        // Windows 시작 시 실행은 처음 한 번 기본으로 켠다. 그 뒤에 끈 선택은 건드리지 않는다.
        if !self.settings.auto_start_set() {
            match settings::set_auto_start(true) {
                Ok(()) => self.settings.mark_auto_start_set(),
                Err(e) => log!("[설정] Windows 시작 시 실행 기본 등록 실패 {e}"),
            }
        }
        self.tick();
    }

    /// 알림 영역의 아이콘을 치운다.
    pub fn stop(&self) {
        self.tray.borrow_mut().take();
    }

    /// 탐색기가 다시 시작되면 아이콘을 다시 올린다.
    pub fn restore_tray(&self) {
        if let Some(tray) = &*self.tray.borrow() {
            tray.show();
        }
    }

    // ───────────── 화면 스레드 밖에서 하는 일 ─────────────

    /// work 를 다른 스레드에서 하고, 그 결과를 화면 스레드에서 then 에 넘긴다.
    fn background<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&App, T) + 'static,
    ) {
        let id = self.next_job.get();
        self.next_job.set(id.wrapping_add(1));
        let done: Done = Box::new(move |app, result| {
            if let Ok(result) = result.downcast::<T>() {
                then(app, *result);
            }
        });
        self.pending.borrow_mut().insert(id, done);

        let hwnd = self.hwnd.get() as usize;
        thread::spawn(move || {
            let result: Box<Box<dyn Any + Send>> = Box::new(Box::new(work()));
            unsafe { PostMessageW(hwnd as HWND, WM_BACKGROUND_DONE, id, Box::into_raw(result) as LPARAM) };
        });
    }

    /// WM_BACKGROUND_DONE 을 받았을 때 부른다.
    pub fn background_done(&self, id: WPARAM, result: LPARAM) {
        // 같은 사용자의 다른 프로그램도 메시지를 보낼 수 있으므로, 넘긴 적 있는 일일 때만 lparam 을 믿는다
        let done = self.pending.borrow_mut().remove(&id);
        if let Some(done) = done {
            let result = unsafe { Box::from_raw(result as *mut Box<dyn Any + Send>) };
            done(self, *result);
        }
    }

    // ───────────── 서비스마다 같은 것 ─────────────

    fn monitor(&self, service: Service) -> &UsageMonitor {
        match service {
            Service::Codex => &self.codex_usage,
            Service::Claude => &self.claude_usage,
            Service::Code => &self.code_usage,
        }
    }

    fn source(&self, service: Service) -> &dyn UsageSource {
        match service {
            Service::Codex => &self.codex,
            Service::Claude => &self.claude,
            Service::Code => &self.code,
        }
    }

    fn active(&self, service: Service) -> Option<Account> {
        match service {
            Service::Codex => self.codex.current().1,
            Service::Claude => self.claude.current().1,
            Service::Code => self.code.current().account,
        }
    }

    // ───────────── 패널 ─────────────

    pub fn toggle_panel(&self) {
        // 패널이 떠 있을 때 아이콘을 누르면 패널이 포커스를 잃어 먼저 닫힌다. 그 클릭으로 다시 열지 않는다.
        if self.flyout.is_visible() || self.flyout.hidden_for() < REOPEN_GUARD_MS {
            self.flyout.hide();
        } else {
            self.flyout.show_at_cursor(self.page(App::main_page));
        }
    }

    // 누를 때 할 일. 프로그램이 끝난 뒤에는 아무 일도 하지 않는다.
    fn action(&self, run: impl Fn(&App) + 'static) -> Action {
        let me = self.me.clone();
        Rc::new(move || {
            if let Some(app) = me.upgrade() {
                run(&app);
            }
        })
    }

    fn page(&self, build: impl Fn(&App) -> PanelPage + 'static) -> PageSource {
        let me = self.me.clone();
        Rc::new(move || me.upgrade().map_or_else(PanelPage::default, |app| build(&app)))
    }

    // 다른 화면으로 가는 동작
    fn go(&self, build: impl Fn(&App) -> PanelPage + Clone + 'static) -> Action {
        self.action(move |app| app.flyout.go(app.page(build.clone())))
    }

    // 패널을 닫고 하는 동작
    fn close(&self, run: impl Fn(&App) + 'static) -> Action {
        self.action(move |app| {
            app.flyout.hide();
            run(app);
        })
    }

    // 계정을 바꾸는 동작. 다른 전환이 진행 중이면 누를 수 없게 None 을 준다.
    fn act(&self, run: impl Fn(&App) + 'static) -> Option<Action> {
        (!self.busy.get()).then(|| self.close(run))
    }

    // 설정을 바꾸고 패널을 그 값으로 다시 그리는 동작
    fn change(&self, run: impl Fn(&App) + 'static) -> Action {
        self.action(move |app| {
            run(app);
            app.flyout.reload();
        })
    }

    /// 첫 화면. 구역마다 계정 카드를 쌓는다. 계정도 로그인도 없는 구역은 뺀다.
    pub fn main_page(&self) -> PanelPage {
        let now = util::now();
        let mut items = Vec::new();

        // #01. Codex
        let (info, active) = self.codex.current();
        let accounts = self.codex.accounts();
        if !accounts.is_empty() || info.is_some() {
            items.push(PanelItem::Heading("Codex".into()));
            self.add_cards(&mut items, Service::Codex, &accounts, active.as_ref(), now);
            if let (Some(info), None) = (info, active) {
                let label = info.label.clone();
                items.push(PanelItem::Login { label, register: self.act(move |app| app.register_codex(&info)) });
            }
        }

        // #02. Claude 데스크톱 앱
        let (uuid, active) = self.claude.current();
        let accounts = self.claude.accounts();
        if self.claude.is_installed() && (!accounts.is_empty() || uuid.is_some()) {
            items.push(PanelItem::Heading("Claude".into()));
            self.add_cards(&mut items, Service::Claude, &accounts, active.as_ref(), now);
            if let (Some(uuid), None) = (uuid, active) {
                items.push(PanelItem::Login {
                    label: label(&self.claude, &uuid),
                    register: self.act(move |app| app.register_seen(&app.claude, &uuid, "Claude 등록")),
                });
            }
        }

        // #03. 터미널 Claude Code. 로그인 파일에는 계정 이름이 없어 서버에 물어야 안다. 토큰 기한이 지나면 물을 수 없다.
        let current = self.code.current();
        let accounts = self.code.accounts();
        if self.code.is_installed() && (!accounts.is_empty() || current.login.is_some()) {
            items.push(PanelItem::Heading(CODE_HEADER.into()));
            self.add_cards(&mut items, Service::Code, &accounts, current.account.as_ref(), now);
            match (current.login, current.uuid) {
                (Some(login), None) => {
                    let expired = login.expires_at.is_some_and(|at| at <= now);
                    items.push(PanelItem::Note(
                        if expired {
                            "지금 로그인을 확인할 수 없습니다. 터미널에서 claude 를 한 번 실행해 주세요."
                        } else {
                            "지금 로그인을 확인하는 중입니다..."
                        }
                        .into(),
                    ));
                }
                (_, Some(uuid)) if current.account.is_none() => items.push(PanelItem::Login {
                    label: label(&self.code, &uuid),
                    register: self.act(move |app| app.register_seen(&app.code, &uuid, "Claude Code 등록")),
                }),
                _ => {}
            }
        }

        if items.is_empty() {
            items.push(PanelItem::Note("등록한 계정이 없습니다. 아래에서 계정을 추가해 주세요.".into()));
        }

        PanelPage {
            title: TITLE.into(),
            can_go_back: false,
            items,
            buttons: vec![
                PanelButton {
                    glyph: glyph::REFRESH,
                    tip: "사용량 새로 고침",
                    click: self.action(|app| app.refresh_usage(true)),
                },
                PanelButton { glyph: glyph::SETTINGS, tip: "설정", click: self.go(App::settings_page) },
            ],
            status: self.busy.get().then(|| "계정을 바꾸는 중입니다...".into()),
            updated: self.updated_text(now),

            // 계정이 많아 카드를 스크롤해도 계정 추가는 패널 아래에 남는다
            footer: vec![
                PanelItem::Divider,
                PanelItem::Row(PanelRow {
                    glyph: glyph::ADD,
                    text: "계정 추가".into(),
                    click: (!self.busy.get()).then(|| self.go(App::add_page)),
                    ..PanelRow::default()
                }),
            ],
        }
    }

    // 계정 카드. 지금 쓰는 계정은 눌러도 할 일이 없어 누를 수 없게 둔다.
    // 등록 순서로 카드 색을 정하고, 사용 중인 카드만 이 구역 맨 앞에 넣는다.
    fn add_cards(
        &self,
        items: &mut Vec<PanelItem>,
        service: Service,
        accounts: &[Account],
        active: Option<&Account>,
        now: OffsetDateTime,
    ) {
        let start = items.len();
        let monitor = self.monitor(service);
        for (i, account) in accounts.iter().enumerate() {
            let is_active = active.is_some_and(|a| a.id == account.id);
            let (bars, note) = usage::bars(monitor.get(&account.id).as_ref(), now, monitor.retry_at(&account.id));

            // 이름에 이미 들어 있는 이메일과 요금제는 되풀이해 적지 않는다
            let shown = |text: &Option<String>, part: &dyn Fn(&str) -> String| {
                text.clone().filter(|t| !t.is_empty() && !contains_ignore_case(&account.name, &part(t)))
            };
            let (target, opened) = (account.clone(), account.clone());
            let card = PanelItem::Card(PanelCard {
                name: account.name.clone(),
                detail: shown(&account.email, &|t| t.into()),
                plan: shown(&account.plan, &|t| format!("({t})")),
                active: is_active,
                tint: PALETTE[i % PALETTE.len()],
                bars,
                note,
                click: if is_active { None } else { self.act(move |app| app.switch(service, &target)) },
                more: (!self.busy.get()).then(|| self.go(move |app| app.account_page(&opened, service))),
            });
            items.insert(if is_active { start } else { items.len() }, card);
        }
    }

    /// 계정 하나의 이름 바꾸기 · 삭제 화면.
    pub fn account_page(&self, account: &Account, service: Service) -> PanelPage {
        let app = service.name();
        let heading = match account.email.as_deref().filter(|e| !e.is_empty()) {
            Some(email) => format!("{app} · {email}"),
            None => app.into(),
        };
        let (renamed, removed) = (account.clone(), account.clone());
        PanelPage {
            title: account.name.clone(),
            can_go_back: true,
            items: vec![
                PanelItem::Heading(heading),
                PanelItem::Row(PanelRow {
                    glyph: glyph::EDIT,
                    text: "이름 바꾸기".into(),
                    click: self.act(move |app| app.rename(service, &renamed)),
                    ..PanelRow::default()
                }),
                PanelItem::Row(PanelRow {
                    glyph: glyph::DELETE,
                    text: "삭제".into(),
                    click: self.act(move |app| app.remove(service, &removed)),
                    danger: true,
                    ..PanelRow::default()
                }),
            ],
            ..PanelPage::default()
        }
    }

    /// 어느 서비스의 계정을 추가할지 고르는 화면.
    pub fn add_page(&self) -> PanelPage {
        let row = |text: &str, value: Option<&str>, click| {
            let (text, value) = (text.into(), value.map(Into::into));
            PanelItem::Row(PanelRow { glyph: glyph::ADD, text, value, click, ..PanelRow::default() })
        };
        let mut items = vec![row("Codex", None, self.act(App::add_codex))];
        if self.claude.is_installed() {
            items.push(row("Claude", Some("데스크톱 앱"), self.act(App::add_claude)));
        }
        if self.code.is_installed() {
            items.push(row("Claude Code", Some("터미널"), self.act(App::add_code)));
        }
        items.push(PanelItem::Note(
            "지금 로그인은 보관해 두고 로그인 화면을 엽니다. 새 계정으로 로그인하면 자동으로 등록됩니다.".into(),
        ));
        PanelPage { title: "계정 추가".into(), can_go_back: true, items, ..PanelPage::default() }
    }

    /// 프로그램 설정과 버전 정보 화면.
    pub fn settings_page(&self) -> PanelPage {
        let auto_start = settings::is_auto_start();
        let mode = self.settings.mode();
        let row = |glyph, text: &str, click| PanelRow { glyph, text: text.into(), click, ..PanelRow::default() };
        let open =
            |glyph, text, target: String| PanelItem::Row(row(glyph, text, Some(self.close(move |_| open(&target)))));
        let toggle_start = self.change(move |_| {
            if let Err(e) = settings::set_auto_start(!auto_start) {
                log!("[설정] Windows 시작 시 실행 바꾸기 실패 {e}");
            }
        });
        let next_mode = self.change(move |app| app.settings.set_mode(mode.next()));
        PanelPage {
            title: "설정".into(),
            can_go_back: true,
            items: vec![
                PanelItem::Row(PanelRow {
                    toggle: Some(auto_start),
                    ..row(glyph::START, "Windows 시작 시 실행", Some(toggle_start))
                }),
                PanelItem::Row(PanelRow {
                    value: Some(mode.name().into()),
                    ..row(glyph::COLOR, "화면 모드", Some(next_mode))
                }),
                open(glyph::FOLDER, "데이터 폴더 열기", self.codex.data_dir().display().to_string()),
                PanelItem::Divider,
                PanelItem::Row(PanelRow {
                    value: Some(format!("버전 {VERSION}")),
                    ..row(glyph::INFO, PRODUCT_NAME, None)
                }),
                open(glyph::LINK, "GitHub 에서 보기", REPO_URL.into()),
                open(glyph::DOWNLOAD, "최신 버전 받기", format!("{REPO_URL}/releases/latest")),
                PanelItem::Divider,
                PanelItem::Row(row(glyph::QUIT, "프로그램 종료", Some(self.close(|_| unsafe { PostQuitMessage(0) })))),
            ],
            ..PanelPage::default()
        }
    }

    // 사용량을 마지막으로 읽은 때. 다시 띄운 직후에는 보관해 둔 값이라 오래됐을 수 있다.
    fn updated_text(&self, now: OffsetDateTime) -> Option<String> {
        if self.refreshing.get() {
            return Some("읽는 중...".into());
        }

        let read_at = |service: Service| {
            let accounts = self.source(service).accounts();
            accounts.into_iter().filter_map(move |a| Some(self.monitor(service).get(&a.id)?.at))
        };
        let minutes = (now - Service::ALL.into_iter().flat_map(read_at).max()?).whole_minutes();
        Some(match minutes {
            ..1 => "방금 갱신".into(),
            1..60 => format!("{minutes}분 전 갱신"),
            _ => format!("{}시간 전 갱신", minutes / 60),
        })
    }

    // ───────────── 전환의 공통 흐름 ─────────────

    fn switch(&self, service: Service, target: &Account) {
        match service {
            Service::Codex => self.switch_codex(target),
            Service::Claude => self.switch_claude(target),
            Service::Code => self.switch_code(target),
        }
    }

    // 닫아도 되는지 묻는다. 묻는 사이에 다른 전환이 시작됐으면 그만둔다.
    fn may_close(&self, running: bool, always_confirm: bool, text: &str, tag: &str) -> bool {
        if (running || always_confirm) && !ui::confirm(text) {
            log!("[{tag}] 취소 사용자가 닫기를 거절");
            return false;
        }
        !self.busy.get()
    }

    // 안 될 전환 때문에 앱을 껐다 켜지 않게, 끄기 전에 가릴 수 있는 것은 미리 가린다
    fn prepared(&self, prepare: Result<()>, tag: &str) -> bool {
        match prepare {
            Ok(()) => !self.busy.get(),
            Err(e) => {
                log!("[{tag}] 시작 전 그만둠 {e}");
                ui::show_error(&e.to_string());
                false
            }
        }
    }

    fn begin_swap(&self) {
        self.busy.set(true);
        self.flyout.reload();
    }

    // 전환을 마치고 결과를 알린다. 성공했으면 done 을 부른다.
    fn end_swap(&self, result: Result<()>, tag: &str, done: impl FnOnce(&App)) {
        self.busy.set(false);
        self.refresh_icon();
        match result {
            Ok(()) => done(self),
            Err(e) => {
                log!("[{tag}] 실패 {e:?}");
                ui::show_error(&e.to_string());
            }
        }
    }

    fn rename(&self, service: Service, account: &Account) {
        let Some(name) = ui::prompt("이름 바꾸기", "새 이름을 적어 주세요.", &account.name) else {
            return;
        };
        let result = match service {
            Service::Codex => self.codex.rename(&account.id, &name),
            Service::Claude => self.claude.rename(&account.id, &name),
            Service::Code => self.code.rename(&account.id, &name),
        };
        self.report("이름 바꾸기", result.map(|_| name));
    }

    fn remove(&self, service: Service, account: &Account) {
        let text = format!(
            "'{}' 계정의 보관된 로그인 정보를 지웁니다.\n{} 에 지금 로그인된 상태는 그대로 둡니다.\n\n지울까요?",
            account.name,
            service.name()
        );
        if !ui::confirm(&text) {
            return;
        }
        let result = match service {
            Service::Codex => self.codex.remove(&account.id),
            Service::Claude => self.claude.remove(&account.id),
            Service::Code => self.code.remove(&account.id),
        };
        self.report("삭제", result.map(|_| format!("{} {}", service.name(), account.name)));
    }

    // 등록 · 이름 바꾸기 · 삭제의 결과를 적고 화면에 반영한다
    fn report(&self, tag: &str, result: Result<String>) {
        match result {
            Ok(name) => {
                log!("[{tag}] 완료 이름={name}");
                self.refresh_icon();
            }
            Err(e) => {
                log!("[{tag}] 실패 {e:?}");
                ui::show_error(&e.to_string());
            }
        }
    }

    // ───────────── Codex 동작 ─────────────

    fn switch_codex(&self, target: &Account) {
        if self.codex.current().1.is_some_and(|a| a.id == target.id) {
            return;
        }

        log!("[전환] 요청 대상={}", target.name);
        let (id, name) = (target.id.clone(), target.name.clone());
        self.codex_swap(
            &format!("'{name}' 계정으로 전환할까요?"),
            false,
            Box::new(move |app, _| app.codex.switch(&id)),
            move |app| {
                log!("[전환] 완료 대상={name}");
                app.notify(&format!("Codex 를 '{name}' 계정으로 전환했습니다."));
            },
        );
    }

    fn add_codex(&self) {
        log!("[추가] 요청");
        self.codex_swap(
            "지금 로그인은 보관해 두고 Codex 를 로그인 화면으로 엽니다.\n\
             Codex 에서 새 계정으로 로그인하면 자동으로 등록됩니다.\n\n계속할까요?",
            true,
            Box::new(|app, _| app.codex.clear_login()),
            |app| app.notify("Codex 에서 새 계정으로 로그인해 주세요. 로그인하면 자동으로 등록됩니다."),
        );
    }

    /// Codex 를 닫고, 로그인 파일을 바꾸고, 필요하면 Codex 를 다시 켠다.
    /// adding 이면 꺼져 있어도 묻고, 끝난 뒤 늘 켠다.
    fn codex_swap(&self, question: &str, adding: bool, swap: Swap, done: impl FnOnce(&App) + 'static) {
        const TAG: &str = "전환";
        if self.busy.get() {
            return;
        }

        // #01. Codex 가 켜져 있으면 닫아도 되는지 묻는다
        let procs = codex_processes::find();
        let text = if procs.is_empty() {
            question.to_owned()
        } else {
            format!(
                "{}이(가) 실행 중입니다.\n닫으면 진행 중이던 Codex 작업이 끊깁니다.\n\n{question}",
                codex_processes::describe(&procs)
            )
        };
        if !self.may_close(!procs.is_empty(), adding, &text, TAG) {
            return;
        }

        // #02. 켜져 있던 Codex 를 닫는다. 켜진 채로 바꾸면 Codex 가 옛 계정 값으로 덮어쓴다.
        self.begin_swap();
        let relaunch = adding || procs.iter().any(|p| p.kind == CodexKind::DesktopApp);
        if let Some(id) = codex_processes::find_app_id(&procs)
            && let Err(e) = self.codex.set_codex_app_id(id)
        {
            log!("[{TAG}] 실행 ID 저장 실패 {e}");
        }
        let close = move || {
            if procs.is_empty() {
                return Ok(());
            }
            log!("[{TAG}] Codex 닫기 프로세스={}", procs.len());
            codex_processes::close_all(&procs, CLOSE_GRACE)
        };
        self.background(close, move |app, closed: Result<()>| {
            // #03. 로그인 파일을 바꾸고, 켜져 있었으면 다시 켠다
            let result = closed.and_then(|_| swap(app, &|| true));
            if result.is_ok() && relaunch {
                let id = app.codex.codex_app_id();
                let launched =
                    codex_processes::launch_desktop(id.as_deref().unwrap_or(codex_processes::DEFAULT_APP_ID));
                log!("[{TAG}] Codex 다시 켜기 결과={launched}");
            }
            app.end_swap(result, TAG, done);
        });
    }

    fn register_codex(&self, info: &AuthInfo) {
        if let Some(name) = ui::prompt("계정 등록", "이 계정을 부를 이름을 적어 주세요.", &info.label)
        {
            self.report("등록", self.codex.register_current(Some(&name)).map(|a| a.name));
        }
    }

    // ───────────── Claude 동작 ─────────────

    fn switch_claude(&self, target: &Account) {
        if self.claude.current().1.is_some_and(|a| a.id == target.id) {
            return;
        }

        log!("[Claude 전환] 요청 대상={}", target.name);
        let (id, name) = (target.id.clone(), target.name.clone());
        self.claude_swap(
            &format!("'{name}' 계정으로 전환할까요?"),
            false,
            self.claude.prepare_switch(&target.id),
            Box::new(move |app, closed| app.claude.switch(&id, closed)),
            move |app| {
                log!("[Claude 전환] 완료 대상={name}");
                app.notify(&format!("Claude 를 '{name}' 계정으로 전환했습니다."));
            },
        );
    }

    fn add_claude(&self) {
        log!("[Claude 추가] 요청");
        self.claude_swap(
            "지금 로그인은 보관해 두고 Claude 를 로그인 화면으로 엽니다.\n\
             Claude 에서 새 계정으로 로그인하면 자동으로 등록됩니다.\n\n\
             Claude 메뉴의 로그아웃은 쓰지 마세요. 보관해 둔 로그인까지 못 쓰게 됩니다.\n\n계속할까요?",
            true,
            self.claude.prepare_change(),
            Box::new(|app, closed| app.claude.clear_login(closed)),
            |app| app.notify("Claude 에서 새 계정으로 로그인해 주세요. 로그인하면 자동으로 등록됩니다."),
        );
    }

    /// Claude 를 끝내고, 로그인 파일을 바꾸고, 필요하면 Claude 를 다시 켠다.
    /// adding 이면 꺼져 있어도 묻고, 끝난 뒤 늘 켠다.
    fn claude_swap(
        &self,
        question: &str,
        adding: bool,
        prepare: Result<()>,
        swap: Swap,
        done: impl FnOnce(&App) + 'static,
    ) {
        const TAG: &str = "Claude 전환";
        if self.busy.get() || !self.prepared(prepare, TAG) {
            return;
        }

        // #01. Claude 가 켜져 있으면 닫아도 되는지 묻는다
        let running = self.remember_claude_app();
        let text = if running {
            format!("Claude 데스크톱 앱이 실행 중입니다.\n닫으면 진행 중이던 대화와 작업이 멈춥니다.\n\n{question}")
        } else {
            question.to_owned()
        };
        if !self.may_close(running, adding, &text, TAG) {
            return;
        }

        // #02. 방금 한 로그인이 디스크에 적히기를 기다렸다가 Claude 를 끝낸다
        self.begin_swap();
        let signed_in_at = self.claude_signed_in_at.get();
        let quit = move || {
            if !running {
                return Ok(());
            }
            log!("[{TAG}] Claude 끝내기");
            wait_cookies_saved(signed_in_at);
            claude_processes::quit()
        };
        self.background(quit, move |app, quit: Result<()>| {
            if quit.is_err() {
                return app.end_swap(quit, TAG, done);
            }

            // #03. 로그인 파일을 바꾼다
            app.claude_signed_in_at.set(None);
            let result = swap(app, &|| !claude_processes::is_running());

            // #04. 켜져 있었으면 다시 켠다. 파일을 되돌리지 못한 경우만 켜지 않는다.
            if (running || adding) && !matches!(result, Err(Error::Broken(_))) {
                let (exe, app_id) = app.claude.app();
                let launched = claude_processes::launch(exe, app_id);
                log!("[{TAG}] Claude 다시 켜기 결과={launched}");
                if !launched && result.is_ok() {
                    app.notify("Claude 를 다시 켜지 못했습니다. 직접 켜 주세요.");
                }
            }
            app.end_swap(result, TAG, done);
        });
    }

    // 켜져 있는 Claude 의 실행 파일과 실행 ID 를 적어 둔다. 켜져 있으면 true.
    fn remember_claude_app(&self) -> bool {
        let procs = claude_processes::find();
        let Some(first) = procs.first() else { return false };
        if let Err(e) = self.claude.remember_app(&first.path, claude_processes::find_app_id(&procs)) {
            log!("[Claude 전환] 실행 파일 저장 실패 {e}");
        }
        true
    }

    // 지금 로그인한 Claude · Claude Code 계정을 이름을 물어 등록한다
    fn register_seen(&self, store: &ClaudeAccountList, uuid: &str, tag: &str) {
        if let Some(name) = ui::prompt("계정 등록", "이 계정을 부를 이름을 적어 주세요.", &label(store, uuid))
        {
            self.report(tag, store.register(uuid, store.seen(uuid).as_ref(), Some(&name)).map(|a| a.name));
        }
    }

    // 추가 대기 중에 나타난 로그인을 등록하고 알린다
    fn finish_adding(&self, store: &ClaudeAccountList, uuid: &str, known: Option<&Account>, app: &str) {
        store.pending_add.set(false);
        if let Some(account) = known {
            log!("[{app} 추가] 이미 등록된 계정으로 로그인 이름={}", account.name);
            return self.notify(&format!("이미 등록된 계정입니다: {}", account.name));
        }
        match store.register(uuid, store.seen(uuid).as_ref(), None) {
            Ok(added) => {
                log!("[{app} 추가] 새 계정 등록 이름={}", added.name);
                self.notify(&format!("새 {app} 계정을 등록했습니다: {}", added.name));
            }
            Err(e) => log!("[{app} 추가] 등록 실패 {e:?}"),
        }
    }

    /// Claude 의 로그인이 바뀌었는지 살핀다. 추가 대기 중이면 새 로그인을 등록한다.
    fn watch_claude(&self) {
        let (uuid, account) = self.claude.current();

        // #01. 새 로그인이 나타난 때를 적어 둔다. 프로그램을 켰을 때 이미 있던 로그인은 새 로그인이 아니다.
        let before = self.claude_seen.replace(Some(uuid.clone()));
        if uuid.is_some() && before.is_some_and(|b| b != uuid) {
            self.claude_signed_in_at.set(Some(util::now()));
        }
        let Some(uuid) = uuid else { return };

        // #02. 추가 대기 중이면 등록한다. 누구인지 아직 모르면 서버에 묻는다.
        let seen = self.claude.seen(&uuid).is_some();
        if self.claude.pending_add.get() && (account.is_some() || seen) {
            self.finish_adding(&self.claude, &uuid, account.as_ref(), "Claude");
        } else if !seen {
            self.ask_claude_profile(uuid);
        }
    }

    fn ask_claude_profile(&self, uuid: String) {
        let now = util::now();
        if !self.claude_ask.can_ask(now) {
            return;
        }
        self.claude_ask.at.set(Some(now));
        let Some(bearer) = self.claude.live_bearer(&uuid).filter(|b| !b.is_expired(now)) else { return };

        self.claude_ask.running.set(true);
        self.background(
            move || http::fetch_claude_profile(&bearer),
            move |app, response| {
                app.claude_ask.running.set(false);
                let Some(profile) = read_profile(&response).filter(|p| p.uuid == uuid) else {
                    return log!("[Claude 계정] 정보 조회 실패 응답={}", response.status);
                };

                // 등록은 다음 차례의 watch_claude 가 한다
                log!("[Claude 계정] 정보 조회 완료 요금제={}", profile.plan.as_deref().unwrap_or("-"));
                if let Err(e) = app.claude.update_profile(&profile) {
                    log!("[Claude 계정] 저장 실패 {e}");
                }
                *app.claude.seen_profile.borrow_mut() = Some(profile);
            },
        );
    }

    // ───────────── Claude Code 동작 ─────────────

    fn switch_code(&self, target: &Account) {
        if self.code.current().account.is_some_and(|a| a.id == target.id) {
            return;
        }

        log!("[Claude Code 전환] 요청 대상={}", target.name);
        let (id, name) = (target.id.clone(), target.name.clone());
        self.code_swap(
            &format!("'{name}' 계정으로 전환할까요?"),
            false,
            self.code.prepare_switch(&target.id),
            Box::new(move |app, closed| app.code.switch(&id, closed)),
            move |app| {
                log!("[Claude Code 전환] 완료 대상={name}");
                app.notify(&format!("터미널 Claude Code 를 '{name}' 계정으로 전환했습니다."));
            },
        );
    }

    fn add_code(&self) {
        log!("[Claude Code 추가] 요청");
        self.code_swap(
            "지금 로그인은 보관해 두고, 터미널을 열어 로그인을 시작합니다.\n\
             새 계정으로 로그인하면 자동으로 등록됩니다.\n\n\
             Claude Code 의 /logout 은 쓰지 마세요. 보관해 둔 로그인까지 못 쓰게 될 수 있습니다.\n\n계속할까요?",
            true,
            self.code.prepare_change(),
            Box::new(|app, closed| app.code.clear_login(closed)),
            |app| {
                // 새 터미널 창에서 Claude Code 의 로그인을 시작한다
                let home = util::profile_dir().display().to_string();
                let opened = ui::open("cmd.exe", Some("/k claude auth login"), Some(&home));
                log!("[Claude Code 추가] 로그인 터미널 열기 결과={opened}");
                app.notify(if opened {
                    "열린 터미널에서 새 계정으로 로그인해 주세요. 로그인하면 자동으로 등록됩니다."
                } else {
                    "터미널에서 claude 를 실행해 새 계정으로 로그인해 주세요. 로그인하면 자동으로 등록됩니다."
                });
            },
        );
    }

    /// 터미널 Claude Code 를 끝내고 로그인 항목을 바꾼다. 터미널 프로그램이라 다시 켜지는 않는다.
    fn code_swap(
        &self,
        question: &str,
        adding: bool,
        prepare: Result<()>,
        swap: Swap,
        done: impl FnOnce(&App) + 'static,
    ) {
        const TAG: &str = "Claude Code 전환";
        if self.busy.get() || !self.prepared(prepare, TAG) {
            return;
        }

        // #01. 켜져 있으면 닫아도 되는지 묻는다
        let procs = claude_processes::find_terminal();
        let text = if procs.is_empty() {
            question.to_owned()
        } else {
            format!(
                "Claude Code 가 {}개 실행 중입니다(터미널 · 편집기 확장).\n\
                 닫으면 진행 중이던 작업이 끊깁니다. 대화는 claude --resume 으로 이어 갈 수 있습니다.\n\n{question}",
                procs.len()
            )
        };
        if !self.may_close(!procs.is_empty(), adding, &text, TAG) {
            return;
        }

        // #02. 켜진 채로 바꾸면 Claude Code 가 토큰을 새로 받으면서 옛 계정 값으로 덮어쓴다
        self.begin_swap();
        let kill = move || {
            if !procs.is_empty() {
                log!("[{TAG}] Claude Code 끝내기 프로세스={}", procs.len());
                claude_processes::kill_terminal(&procs);
            }
        };
        self.background(kill, move |app, _| {
            // #03. 로그인 항목을 바꾼다
            let result = swap(app, &|| !claude_processes::is_terminal_running());
            app.end_swap(result, TAG, done);
        });
    }

    /// 터미널 Claude Code 의 로그인이 누구 것인지 확인한다. 추가 대기 중이면 새 로그인을 등록한다.
    fn watch_code(&self) {
        let current = self.code.current();

        // #01. 로그인이 바뀌면 기다리지 않고 바로 누구인지 묻는다
        let stamp = current.login.as_ref().map(ClaudeCodeLogin::stamp);
        if self.code_stamp.replace(stamp.clone()) != stamp {
            self.code_ask.at.set(None);
        }

        let Some(login) = current.login else { return };
        let Some(uuid) = current.uuid else { return self.ask_code_profile(login) };

        // #02. 추가 대기 중이면 등록한다
        if self.code.pending_add.get() {
            self.finish_adding(&self.code, &uuid, current.account.as_ref(), "Claude Code");
        }
    }

    fn ask_code_profile(&self, login: ClaudeCodeLogin) {
        let now = util::now();
        if !self.code_ask.can_ask(now) {
            return;
        }
        self.code_ask.at.set(Some(now));
        let Some(bearer) = login.bearer().filter(|b| !b.is_expired(now)) else { return };

        self.code_ask.running.set(true);
        self.background(
            move || http::fetch_claude_profile(&bearer),
            move |app, response| {
                app.code_ask.running.set(false);
                let Some(profile) = read_profile(&response) else {
                    return log!("[Claude Code 계정] 확인 실패 응답={}", response.status);
                };

                // 등록은 다음 차례의 watch_code 가 한다
                match app.code.identify(&login.stamp(), &profile) {
                    Ok(()) => log!("[Claude Code 계정] 확인 완료 요금제={}", profile.plan.as_deref().unwrap_or("-")),
                    Err(e) => log!("[Claude Code 계정] 저장 실패 {e}"),
                }
            },
        );
    }

    // ───────────── 주기 ─────────────

    /// 로그인 파일의 변화를 살핀다. 몇 초마다 부른다.
    pub fn tick(&self) {
        if self.busy.get() {
            return;
        }

        match self.codex.sync() {
            (SyncEvent::Added, Some(account)) => {
                log!("[추가] 새 계정 등록 이름={}", account.name);
                self.notify(&format!("새 Codex 계정을 등록했습니다: {}", account.name));
            }
            (SyncEvent::AlreadyRegistered, Some(account)) => {
                log!("[추가] 이미 등록된 계정으로 로그인 이름={}", account.name);
                self.notify(&format!("이미 등록된 계정입니다: {}", account.name));
            }
            _ => {}
        }

        self.watch_claude();
        self.watch_code();
        self.refresh_icon();
        self.refresh_usage(false);
    }

    fn refresh_usage(&self, force: bool) {
        // 직접 누른 새로 고침은 패널에 읽는 중이라고 알린다. 이미 묻는 중이면 끝난 뒤 모두 다시 묻는다.
        if force {
            self.refreshing.set(true);
            self.flyout.reload();
        }
        if self.asking_usage.replace(true) {
            self.force_again.set(self.force_again.get() || force);
            return;
        }

        let now = util::now();
        let mut changed = false;
        let mut jobs = VecDeque::new();
        for service in Service::ALL {
            let active = self.active(service).map(|a| a.id);
            let (moved, planned) = self.monitor(service).plan(self.source(service), active.as_deref(), force, now);
            changed |= moved;
            jobs.extend(planned.into_iter().map(|job| (service, job)));
        }
        self.ask_next(jobs, changed);
    }

    // 하나씩 차례로 묻는다. 다 물었으면 화면에 반영한다.
    fn ask_next(&self, mut jobs: VecDeque<(Service, Job)>, changed: bool) {
        if let Some((service, job)) = jobs.pop_front() {
            let bearer = job.bearer.clone();
            let fetch = if service == Service::Codex { http::fetch_codex } else { http::fetch_claude };
            return self.background(
                move || fetch(&bearer),
                move |app, response| {
                    let moved = app.monitor(service).apply(&job, &response);
                    app.ask_next(jobs, changed | moved);
                },
            );
        }

        for service in Service::ALL {
            self.monitor(service).finish(self.source(service));
        }
        self.asking_usage.set(false);
        if self.force_again.replace(false) {
            return self.refresh_usage(true);
        }
        let was_refreshing = self.refreshing.replace(false);
        if changed || was_refreshing {
            self.refresh_icon();
        }
    }

    // ───────────── 아이콘 ─────────────

    fn notify(&self, text: &str) {
        if let Some(tray) = &*self.tray.borrow() {
            tray.notify(text);
        }
    }

    fn refresh_icon(&self) {
        // 패널이 떠 있으면 같은 값으로 다시 그린다
        self.flyout.reload();

        let now = util::now();
        let (info, codex) = self.codex.current();
        let (uuid, claude) = self.claude.current();
        let code = self.code.current();
        let signed_in = info.is_some() || uuid.is_some() || code.login.is_some();

        // #01. 풍선말은 서비스마다 계정과 사용량을 적는다. 길면 초기화 시각을, 그래도 길면 사용량을 뺀다.
        let title = |service: Service, active: &Option<Account>, unknown: Option<String>| match (active, unknown) {
            (Some(account), _) => format!("{}: {}", service.name(), account.name),
            (None, Some(label)) => format!("{}: {label}", service.name()),
            (None, None) => format!("{}: 로그인 없음", service.name()),
        };
        let mut services = Vec::new();
        let unknown = info.map(|i| format!("{} (등록 안 됨)", i.label));
        services.push((title(Service::Codex, &codex, unknown), Service::Codex, codex));
        if self.claude.is_installed() {
            let unknown = uuid.map(|u| format!("{} (등록 안 됨)", label(&self.claude, &u)));
            services.push((title(Service::Claude, &claude, unknown), Service::Claude, claude));
        }
        if self.code.is_installed() {
            let unknown = code.login.map(|_| "등록 안 됨".to_owned());
            services.push((title(Service::Code, &code.account, unknown), Service::Code, code.account));
        }

        let usage_of = |service: Service, account: &Account| self.monitor(service).get(&account.id);
        let tooltip = |with_usage: bool, with_reset: bool| {
            let mut lines = Vec::new();
            for (title, service, active) in &services {
                lines.push(title.clone());
                if let Some(account) = active.as_ref().filter(|_| with_usage) {
                    lines.extend(usage::describe(usage_of(*service, account).as_ref(), now, with_reset));
                }
            }
            lines.join("\n")
        };
        let fits = |tip: &String| tip.encode_utf16().count() <= TOOLTIP_MAX;
        let tip = Some(tooltip(true, true))
            .filter(fits)
            .or_else(|| Some(tooltip(true, false)).filter(fits))
            .unwrap_or_else(|| tooltip(false, false));

        // #02. 아이콘은 Codex, Claude, Claude Code 순서로 처음 나오는 지금 계정을 그린다
        let shown = services.iter().find_map(|(_, service, active)| Some((*service, active.as_ref()?)));
        let (letter, color, percent) = match shown {
            Some((service, account)) => {
                let index = self.source(service).accounts().iter().position(|a| a.id == account.id).unwrap_or(0);

                // 5시간 창이 없으면 주간 창을 막대로 그린다
                let window = usage_of(service, account).and_then(|s| s.primary.or(s.secondary));
                let percent = window.map(|w| usage::percent(&w, now));
                (first_letter(&account.name), PALETTE[index % PALETTE.len()], percent)
            }
            None => (if signed_in { "?" } else { "-" }.into(), IDLE_COLOR, None),
        };

        let key = format!("{letter}|{color}|{percent:?}|{tip}");
        if self.icon_key.replace(key.clone()) == key {
            return;
        }
        if let Some(tray) = &*self.tray.borrow() {
            tray.update(gfx::make_icon(&letter, color, percent), &tip);
        }
    }
}

fn label(store: &ClaudeAccountList, uuid: &str) -> String {
    store.seen(uuid).and_then(|p| p.email.or(p.name)).unwrap_or_else(|| "Claude 계정".into())
}

fn read_profile(response: &Response) -> Option<ClaudeProfile> {
    ClaudeProfile::parse(response.body.as_ref().filter(|_| response.status == 200)?)
}

fn open(target: &str) {
    if !ui::open(target, None, None) {
        log!("[열기] 실패 {target}");
    }
}

// Claude 는 쿠키를 얼마간 모았다가 디스크에 적는다. 로그인 직후에 끄면 그 로그인의 쿠키가 빠진다.
fn wait_cookies_saved(signed_in_at: Option<OffsetDateTime>) {
    let (Some(since), Some(files)) = (signed_in_at, ClaudeFiles::find()) else { return };
    let cookies: PathBuf = files.cookie_paths()[0].clone();
    while util::now() - since < COOKIE_COMMIT_WAIT && claude_processes::is_running() {
        if let Ok(Some((written, _))) = util::file_stamp(&cookies)
            && OffsetDateTime::from(written) > since
        {
            return;
        }
        thread::sleep(COOKIE_POLL);
    }
}
