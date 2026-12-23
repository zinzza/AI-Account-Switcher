//! 터미널 Claude Code 의 로그인 자리와, 계정별 로그인 보관 · 전환.

use std::cell::RefCell;
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;
use time::OffsetDateTime;

use crate::account_store::Account;
use crate::auth_file::{BearerToken, text};
use crate::claude_desktop::JsonEntries;
use crate::claude_store::{ClaudeAccountList, ClaudeProfile};
use crate::error::{Error, Result};
use crate::util::{self, capitalize, non_empty, sha256_hex};

const LOGIN_KEY: &str = "claudeAiOauth";
const ACCOUNT_KEY: &str = "oauthAccount";
const CONFIG_FILE: &str = ".claude.json";

/// 터미널 Claude Code 가 로그인을 두는 자리.
/// 토큰은 .credentials.json 의 claudeAiOauth 항목, 계정 표시는 .claude.json 의 oauthAccount 항목이다.
#[derive(Clone)]
pub struct ClaudeCodeFiles {
    pub dir: PathBuf,
    pub config_path: PathBuf,
}

impl ClaudeCodeFiles {
    pub fn credentials_path(&self) -> PathBuf {
        self.dir.join(".credentials.json")
    }

    /// Claude Code 의 설정 폴더가 없는 PC 면 None.
    pub fn find() -> Option<ClaudeCodeFiles> {
        let files = match util::env_path("CLAUDE_CONFIG_DIR") {
            Some(custom) => ClaudeCodeFiles { config_path: custom.join(CONFIG_FILE), dir: custom },
            None => {
                let home = util::profile_dir();
                ClaudeCodeFiles { dir: home.join(".claude"), config_path: home.join(CONFIG_FILE) }
            }
        };
        files.dir.is_dir().then_some(files)
    }
}

// 지문으로 쓰는 해시의 길이(16진수 글자 수)
const STAMP_LENGTH: usize = 16;

/// claudeAiOauth 항목 하나. raw 는 파일에 적힌 글 그대로라 토큰이 들어 있다. 로그에 적지 않는다.
#[derive(Clone)]
pub struct ClaudeCodeLogin {
    raw: String,
    access_token: String,
    refresh_token: String,
    pub expires_at: Option<OffsetDateTime>,
    plan: Option<String>,
}

impl ClaudeCodeLogin {
    /// 토큰이 없으면(로그아웃 상태) None.
    pub fn parse(raw: &str) -> Option<ClaudeCodeLogin> {
        let root: Value = serde_json::from_str(raw).ok()?;
        let access_token = text(&root, "accessToken").unwrap_or_default();
        let refresh_token = text(&root, "refreshToken").unwrap_or_default();
        if access_token.is_empty() && refresh_token.is_empty() {
            return None;
        }

        let expires_at =
            root.get("expiresAt").and_then(Value::as_i64).filter(|ms| *ms > 0).and_then(util::from_unix_ms);
        let plan = non_empty(text(&root, "subscriptionType")).map(|p| capitalize(&p));
        Some(ClaudeCodeLogin { raw: raw.into(), access_token, refresh_token, expires_at, plan })
    }

    /// 로그인이 바뀌면 달라지는 지문. 토큰을 새로 받아도 같은 로그인이면 되도록 갱신 토큰으로 만든다.
    /// 목록 파일에 적어 두고 견주므로 C# 버전과 같은 모양(대문자)이어야 한다.
    pub fn stamp(&self) -> String {
        hash(if self.refresh_token.is_empty() { &self.access_token } else { &self.refresh_token })
    }

    /// 토큰을 새로 받을 때마다 달라지는 지문.
    fn access_stamp(&self) -> String {
        hash(&self.access_token)
    }

    pub fn bearer(&self) -> Option<BearerToken> {
        (!self.access_token.is_empty()).then(|| BearerToken {
            token: self.access_token.clone(),
            account_id: None,
            expires_at: self.expires_at,
        })
    }
}

fn hash(text: &str) -> String {
    sha256_hex(text.as_bytes())[..STAMP_LENGTH].to_uppercase()
}

const LOGIN_FILE: &str = "login.bin";

// Claude Code 가 같은 파일을 고쳐 쓰는 중이면 이만큼 다시 해 본다
const WRITE_ATTEMPTS: u32 = 5;
const RETRY_PAUSE: Duration = Duration::from_millis(100);
const LOCK_WAIT: Duration = Duration::from_secs(2);
const LOCK_POLL: Duration = Duration::from_millis(50);

// C# 버전이 보관한 로그인을 그대로 읽어야 하므로 바꾸지 않는다
const ENTROPY: &[u8] = b"AIAccountSwitcher.ClaudeCode.v1";

/// 지금 로그인과, 누구 것인지 확인됐으면 그 식별자와 등록된 계정.
#[derive(Default)]
pub struct CodeCurrent {
    pub login: Option<ClaudeCodeLogin>,
    /// 확인 전에는 None 이다.
    pub uuid: Option<String>,
    pub account: Option<Account>,
}

struct Saved {
    login: String,
    account: Option<String>,
}

/// 터미널 Claude Code 의 계정별 로그인을 보관하고 바꿔 끼운다. 보관본은 Windows 사용자 계정으로 잠근다.
/// 로그인 파일에는 계정 이름이 없어, 누구 것인지는 서버에 물어 확인한 것만 믿는다.
pub struct ClaudeCodeStore {
    list: ClaudeAccountList,
    locate: Box<dyn Fn() -> Option<ClaudeCodeFiles>>,
    live_stamp: RefCell<Option<(PathBuf, SystemTime, u64)>>,
    live: RefCell<Option<ClaudeCodeLogin>>,
}

impl Deref for ClaudeCodeStore {
    type Target = ClaudeAccountList;
    fn deref(&self) -> &ClaudeAccountList {
        &self.list
    }
}

impl ClaudeCodeStore {
    pub fn new(data_dir: &Path, locate: impl Fn() -> Option<ClaudeCodeFiles> + 'static) -> Result<Self> {
        Ok(ClaudeCodeStore {
            list: ClaudeAccountList::new(data_dir)?,
            locate: Box::new(locate),
            live_stamp: RefCell::new(None),
            live: RefCell::new(None),
        })
    }

    /// 터미널 Claude Code 에 로그인한 적이 있는지. 없으면 Claude Code 구역을 감춘다.
    pub fn is_installed(&self) -> bool {
        (self.locate)().is_some_and(|f| f.credentials_path().is_file() || !self.state.borrow().accounts.is_empty())
    }

    pub fn current(&self) -> CodeCurrent {
        let login = self.read_live();
        let uuid = login.as_ref().and_then(|login| {
            let state = self.state.borrow();
            if state.live_stamp == Some(login.stamp()) { state.live_uuid.clone() } else { None }
        });
        let account = uuid.as_deref().and_then(|u| self.find(u));
        CodeCurrent { login, uuid, account }
    }

    /// 서버가 알려 준 계정을 그 지문의 로그인에 붙인다. 그사이 로그인이 바뀌었으면 버린다.
    pub fn identify(&self, stamp: &str, profile: &ClaudeProfile) -> Result<()> {
        if self.read_live().is_none_or(|l| l.stamp() != stamp) {
            return Ok(());
        }

        *self.seen_profile.borrow_mut() = Some(profile.clone());
        self.set_live(Some(stamp.into()), Some(profile.uuid.clone()))?;
        self.update_profile(profile)
    }

    fn set_live(&self, stamp: Option<String>, uuid: Option<String>) -> Result<()> {
        {
            let mut state = self.state.borrow_mut();
            state.live_stamp = stamp;
            state.live_uuid = uuid;
        }
        self.save_state()
    }

    /// Claude Code 를 닫기 전에, 전환할 수 없는 경우를 미리 가린다.
    pub fn prepare_switch(&self, id: &str) -> Result<()> {
        let target = self.get(id)?;
        self.prepare_change()?;
        if self.current().uuid.as_ref() != Some(&target.identity) && !self.login_path(id).is_file() {
            return Err(Error::Refused(format!(
                "'{}' 계정의 보관된 로그인 정보가 없습니다.\n'새 Claude Code 계정 추가' 로 다시 로그인해 주세요.",
                target.name
            )));
        }
        Ok(())
    }

    /// 누구 것인지 모르는 로그인은 보관할 수 없어 덮어쓰지 않는다.
    pub fn prepare_change(&self) -> Result<()> {
        let current = self.current();
        if current.login.is_some() && current.uuid.is_none() {
            return Err(Error::refused(
                "지금 터미널 Claude Code 의 로그인이 어느 계정인지 아직 확인하지 못했습니다.\n\
                 터미널에서 claude 를 한 번 실행한 뒤 다시 해 주세요.",
            ));
        }
        Ok(())
    }

    /// 고른 계정의 로그인으로 바꾼다. Claude Code 를 닫은 뒤에 부른다.
    pub fn switch(&self, id: &str, closed: &dyn Fn() -> bool) -> Result<()> {
        let target = self.get(id)?;
        self.change(closed, |files, current| {
            if current.uuid.as_ref() == Some(&target.identity) {
                return Ok(());
            }

            let saved = self
                .load_saved(&target.id)?
                .ok_or_else(|| Error::Refused(format!("'{}' 계정의 보관된 로그인 정보가 없습니다.", target.name)))?;
            self.save_active(files, current)?;
            replace(files, Some(&saved.login), saved.account.as_deref())?;
            self.set_live(ClaudeCodeLogin::parse(&saved.login).map(|l| l.stamp()), Some(target.identity.clone()))
        })
    }

    /// 지금 로그인을 보관한 뒤 지워, Claude Code 가 로그인을 다시 받게 한다. 로그아웃이 아니라 토큰은 살아 있다.
    pub fn clear_login(&self, closed: &dyn Fn() -> bool) -> Result<()> {
        self.change(closed, |files, current| {
            self.save_active(files, current)?;
            replace(files, None, None)?;
            self.set_live(None, None)
        })?;
        self.pending_add.set(true);
        Ok(())
    }

    /// 사용량 조회에 쓸 그 계정의 토큰. 지금 로그인한 계정은 Claude Code 의 파일에서, 나머지는 보관본에서 꺼낸다.
    pub fn bearer(&self, account: &Account) -> Option<BearerToken> {
        let current = self.current();
        if current.uuid.as_ref() == Some(&account.identity) {
            return current.login?.bearer();
        }
        ClaudeCodeLogin::parse(&self.load_saved(&account.id).ok()??.login)?.bearer()
    }

    /// 그 계정의 로그인이 바뀌면 달라지는 값.
    pub fn stamp(&self, account: &Account) -> String {
        match self.current() {
            CodeCurrent { login: Some(login), uuid: Some(uuid), .. } if uuid == account.identity => {
                format!("live:{}", login.access_stamp())
            }
            _ => format!("saved:{}", account.saved_at.unix_timestamp_nanos()),
        }
    }

    // ───────────── 바꾸기 ─────────────

    fn change(
        &self,
        closed: &dyn Fn() -> bool,
        change: impl FnOnce(&ClaudeCodeFiles, &CodeCurrent) -> Result<()>,
    ) -> Result<()> {
        let files = (self.locate)().ok_or_else(|| Error::refused("Claude Code 의 설정 폴더를 찾지 못했습니다."))?;
        *self.live_stamp.borrow_mut() = None;
        let result = self.prepare_change().and_then(|_| {
            let current = self.current();

            // 켜진 Claude Code 는 토큰을 새로 받으면서 옛 계정 값으로 덮어쓴다
            if !closed() {
                return Err(Error::refused("Claude Code 가 다시 실행돼 전환을 그만두었습니다."));
            }
            change(&files, &current)
        });
        *self.live_stamp.borrow_mut() = None;
        result
    }

    fn save_active(&self, files: &ClaudeCodeFiles, current: &CodeCurrent) -> Result<()> {
        let (Some(login), Some(uuid)) = (&current.login, &current.uuid) else { return Ok(()) };

        // 등록 안 된 계정이면 자동으로 등록해 로그인을 잃지 않는다
        let mut account = match self.find(uuid) {
            Some(account) => account,
            None => self.register(uuid, self.seen(uuid).as_ref(), None)?,
        };
        let mut saved = JsonEntries::new();
        saved.set(LOGIN_KEY, &login.raw);

        // 계정 표시는 데스크톱 앱의 Code 탭도 고쳐 쓴다. 이 계정 것일 때만 보관하고, 아니면 전에 보관한 것을 둔다.
        let info = match read_account_info(files, uuid) {
            Some(info) => Some(info),
            None => self.load_saved(&account.id)?.and_then(|s| s.account),
        };
        saved.set_or_remove(ACCOUNT_KEY, info.as_deref());

        util::write_atomic(&self.login_path(&account.id), &util::protect(&saved.to_bytes(), ENTROPY)?)?;
        account.saved_at = util::now();
        account.plan = account.plan.or_else(|| login.plan.clone());
        self.put(&account)
    }

    // ───────────── 읽기 ─────────────

    // 파일이 그대로면 지난번에 읽은 값을 쓴다. 쓰는 도중이라 못 읽으면 지난 값을 유지하고 다음 차례에 다시 읽는다.
    fn read_live(&self) -> Option<ClaudeCodeLogin> {
        let _ = self.refresh_live();
        self.live.borrow().clone()
    }

    fn refresh_live(&self) -> Result<()> {
        let path = (self.locate)().map(|f| f.credentials_path());
        let found = match &path {
            Some(path) => util::file_stamp(path)?.map(|(time, len)| (path.clone(), time, len)),
            None => None,
        };
        let Some(stamp) = found else {
            *self.live_stamp.borrow_mut() = None;
            *self.live.borrow_mut() = None;
            return Ok(());
        };
        if self.live_stamp.borrow().as_ref() == Some(&stamp) {
            return Ok(());
        }

        let Some(bytes) = util::read_shared(&stamp.0)? else { return Ok(()) };
        let login = JsonEntries::parse(&bytes)?.raw(LOGIN_KEY).and_then(ClaudeCodeLogin::parse);
        *self.live.borrow_mut() = login;
        *self.live_stamp.borrow_mut() = Some(stamp);
        Ok(())
    }

    fn load_saved(&self, id: &str) -> Result<Option<Saved>> {
        let Some(locked) = util::read_settled(&self.login_path(id))? else { return Ok(None) };
        let saved = JsonEntries::parse(&util::unprotect(&locked, ENTROPY)?)?;
        Ok(saved
            .raw(LOGIN_KEY)
            .map(|login| Saved { login: login.into(), account: saved.raw(ACCOUNT_KEY).map(str::to_owned) }))
    }

    fn login_path(&self, id: &str) -> PathBuf {
        self.profile_dir(id).join(LOGIN_FILE)
    }
}

// 로그인 항목과 계정 표시 항목만 바꾼다. 같은 파일의 다른 항목(MCP 토큰, 설정)은 그대로 둔다.
fn replace(files: &ClaudeCodeFiles, login: Option<&str>, account: Option<&str>) -> Result<()> {
    let credentials = files.credentials_path();
    let mut before = None;
    edit_json(&credentials, login.is_some(), |entries| {
        before = entries.raw(LOGIN_KEY).map(str::to_owned);
        entries.set_or_remove(LOGIN_KEY, login);
    })?;

    edit_json(&files.config_path, false, |entries| entries.set_or_remove(ACCOUNT_KEY, account)).map_err(|e| {
        // 반만 바뀐 채로 두지 않는다
        match edit_json(&credentials, true, |entries| entries.set_or_remove(LOGIN_KEY, before.as_deref())) {
            Ok(()) => e,
            Err(undo) => Error::Refused(format!("{e}\n\n로그인을 되돌리는 것도 실패했습니다.\n{undo}")),
        }
    })
}

/// JSON 파일의 항목 몇 개만 고친다. Claude Code 와 데스크톱 앱의 Code 탭이 같은 파일을 수시로 고쳐 쓰므로,
/// 읽은 뒤에 파일이 바뀌었으면 처음부터 다시 한다.
fn edit_json(path: &Path, create: bool, mut edit: impl FnMut(&mut JsonEntries)) -> Result<()> {
    let mut attempt = 1;
    loop {
        match try_edit(path, create, &mut edit) {
            Err(Error::Io(..) | Error::Json(_)) if attempt < WRITE_ATTEMPTS => thread::sleep(RETRY_PAUSE),
            result => return result,
        }
        attempt += 1;
    }
}

fn try_edit(path: &Path, create: bool, edit: &mut impl FnMut(&mut JsonEntries)) -> Result<()> {
    // #01. Claude Code 가 쓰는 중이라는 표시가 사라지기를 잠깐 기다린다
    wait_unlocked(path);
    let before = util::read_shared(path)?;
    if before.is_none() && !create {
        return Ok(());
    }

    // #02. 읽은 모양 그대로 두고 항목만 고친다
    let mut entries = match &before {
        Some(bytes) => JsonEntries::parse_keeping_style(bytes)?,
        None => JsonEntries::new(),
    };
    edit(&mut entries);
    let after = entries.to_bytes();
    if before.as_ref() == Some(&after) {
        return Ok(());
    }

    // #03. 그사이 바뀌지 않았을 때만 적는다
    if util::read_shared(path)? != before {
        return Err(Error::io(path)(io::Error::other("다른 프로그램이 파일을 고치는 중입니다")));
    }
    util::write_atomic(path, &after)
}

fn wait_unlocked(path: &Path) {
    let mut mark = path.as_os_str().to_owned();
    mark.push(".lock");
    let since = Instant::now();
    while Path::new(&mark).exists() && since.elapsed() < LOCK_WAIT {
        thread::sleep(LOCK_POLL);
    }
}

// .claude.json 의 계정 표시가 그 계정 것이면 적힌 글 그대로 돌려준다
fn read_account_info(files: &ClaudeCodeFiles, uuid: &str) -> Option<String> {
    let config = JsonEntries::parse(&util::read_shared(&files.config_path).ok()??).ok()?;
    let raw = config.raw(ACCOUNT_KEY)?;
    let info: Value = serde_json::from_str(raw).ok()?;
    (text(&info, "accountUuid")? == uuid).then(|| raw.to_owned())
}
