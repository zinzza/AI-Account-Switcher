//! Claude 계정 목록의 공통 부분과, 데스크톱 앱의 계정별 로그인 보관 · 전환 · 되돌리기.

use std::cell::{Cell, RefCell};
use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::account_store::{self, Account, not_registered};
use crate::auth_file::{BearerToken, text};
use crate::claude_desktop::{ACCOUNT_KEY, AUTH_KEYS, ClaudeFiles, JsonEntries, TOKEN_CACHE_KEY, crypto, journal};
use crate::error::{Error, Result};
use crate::util::{self, capitalize, non_empty, sha256_hex};

/// Claude 서버가 알려 준 계정 정보. 토큰이 누구 것인지 가려낸다.
#[derive(Clone, Debug, PartialEq)]
pub struct ClaudeProfile {
    pub uuid: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub plan: Option<String>,
}

impl ClaudeProfile {
    /// 응답 모양이 아니면 None.
    pub fn parse(json: &[u8]) -> Option<ClaudeProfile> {
        let root: Value = serde_json::from_slice(json).ok()?;
        let account = root.get("account")?;
        let uuid = non_empty(text(account, "uuid"))?;

        // 요금제는 조직 종류가 우선이고, 없으면 계정 표시를 본다
        let kind = root.get("organization").and_then(|org| text(org, "organization_type"));
        let kind = kind.as_deref().map(|k| k.strip_prefix("claude_").unwrap_or(k));
        let flag = |name: &str| account.get(name) == Some(&Value::Bool(true));
        let plan = match kind {
            Some(k @ ("max" | "pro" | "team" | "enterprise")) => Some(capitalize(k)),
            _ if flag("has_claude_max") => Some("Max".into()),
            _ if flag("has_claude_pro") => Some("Pro".into()),
            _ => None,
        };
        Some(ClaudeProfile { uuid, email: text(account, "email"), name: text(account, "display_name"), plan })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ClaudeState {
    pub accounts: Vec<Account>,
    pub app_exe: Option<String>,
    pub app_id: Option<String>,

    // 터미널 Claude Code 전용. 누구 것인지 확인한 로그인의 지문과 그 계정.
    pub live_stamp: Option<String>,
    pub live_uuid: Option<String>,
}

// 이름을 모르는 계정을 부를 때 쓰는 식별자 앞자리 수
const SHORT_ID_LENGTH: usize = 8;

/// Claude 계정 목록의 공통 부분. 등록 · 이름 · 목록 파일을 맡는다.
pub struct ClaudeAccountList {
    data_dir: PathBuf,
    pub(crate) state: RefCell<ClaudeState>,
    /// "새 계정 추가" 뒤 새 로그인이 나타나기를 기다리는 중인지.
    pub pending_add: Cell<bool>,
    /// 등록 안 된 지금 로그인의 계정 정보. 서버에서 받아 오면 채운다.
    pub seen_profile: RefCell<Option<ClaudeProfile>>,
}

impl ClaudeAccountList {
    pub fn new(data_dir: &Path) -> Result<Self> {
        let accounts = data_dir.join("accounts");
        fs::create_dir_all(&accounts).map_err(Error::io(&accounts))?;
        Ok(ClaudeAccountList {
            data_dir: data_dir.into(),
            state: RefCell::new(account_store::load_state(data_dir)?),
            pending_add: Cell::new(false),
            seen_profile: RefCell::new(None),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn accounts(&self) -> Vec<Account> {
        self.state.borrow().accounts.clone()
    }

    /// 서버가 알려 준 계정 정보가 그 식별자의 것이면 돌려준다.
    pub fn seen(&self, uuid: &str) -> Option<ClaudeProfile> {
        self.seen_profile.borrow().clone().filter(|p| p.uuid == uuid)
    }

    /// 지금 로그인한 계정을 목록에 올린다. 로그인은 다음 전환 때 보관한다.
    pub fn register(&self, uuid: &str, profile: Option<&ClaudeProfile>, name: Option<&str>) -> Result<Account> {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        let known = self.find(uuid);
        let is_new = known.is_none();
        let mut account = known.unwrap_or_else(|| {
            let short: String = uuid.chars().take(SHORT_ID_LENGTH).collect();
            let base = name
                .map(str::to_owned)
                .or_else(|| profile.and_then(|p| p.email.clone().or_else(|| p.name.clone())))
                .unwrap_or_else(|| format!("Claude 계정 {short}"));
            let plan = profile.and_then(|p| p.plan.as_deref());
            Account::new(uuid, Account::unique_name(&self.accounts(), &base, plan))
        });
        if let (false, Some(name)) = (is_new, name) {
            account.name = name.into();
        }
        if let Some(profile) = profile {
            account.email = profile.email.clone();
            account.plan = profile.plan.clone();
        }

        self.put(&account)?;
        Ok(account)
    }

    /// 등록된 계정의 이메일 · 요금제를 새로 받은 값으로 맞춘다.
    pub fn update_profile(&self, profile: &ClaudeProfile) -> Result<()> {
        match self.find(&profile.uuid) {
            Some(mut account) if account.email != profile.email || account.plan != profile.plan => {
                account.email = profile.email.clone();
                account.plan = profile.plan.clone();
                self.put(&account)
            }
            _ => Ok(()),
        }
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<()> {
        account_store::rename_in(&mut self.state.borrow_mut().accounts, id, name)?;
        self.save_state()
    }

    /// 보관한 로그인만 지운다. 지금 로그인된 상태는 건드리지 않는다.
    pub fn remove(&self, id: &str) -> Result<()> {
        let dir = self.profile_dir(&self.get(id)?.id);
        if dir.is_dir() {
            fs::remove_dir_all(&dir).map_err(Error::io(&dir))?;
        }
        self.state.borrow_mut().accounts.retain(|a| a.id != id);
        self.save_state()
    }

    pub(crate) fn find(&self, uuid: &str) -> Option<Account> {
        self.state.borrow().accounts.iter().find(|a| a.identity == uuid).cloned()
    }

    pub(crate) fn get(&self, id: &str) -> Result<Account> {
        self.state.borrow().accounts.iter().find(|a| a.id == id).cloned().ok_or_else(not_registered)
    }

    // 같은 계정이 있으면 바꾸고 없으면 더한 뒤 저장한다
    pub(crate) fn put(&self, account: &Account) -> Result<()> {
        {
            let accounts = &mut self.state.borrow_mut().accounts;
            match accounts.iter_mut().find(|a| a.id == account.id) {
                Some(slot) => *slot = account.clone(),
                None => accounts.push(account.clone()),
            }
        }
        self.save_state()
    }

    pub(crate) fn profile_dir(&self, id: &str) -> PathBuf {
        self.data_dir.join("accounts").join(id)
    }

    pub(crate) fn save_state(&self) -> Result<()> {
        account_store::save_state(&self.data_dir, &*self.state.borrow())
    }
}

// ───────────── 데스크톱 앱 ─────────────

const PROFILE_CONFIG: &str = "config.json";

// 전환 전에 떠 두는 사본을 이만큼만 남긴다
const KEEP_BACKUPS: usize = 10;

// 로그인이 바뀌었는지 가리는 해시의 길이(16진수 글자 수)
const STAMP_LENGTH: usize = 16;

#[derive(Clone, Default)]
struct Live {
    uuid: Option<String>,
    token_cache: Option<String>,
}

/// 데스크톱 앱의 계정별 로그인(config.json 의 로그인 항목 + 쿠키 파일)을 보관하고 바꿔 끼운다.
/// 토큰은 Claude 가 잠근 그대로 옮기고, 풀어서 적지 않는다. 파일을 고치는 일은 모두 Claude 를 닫은 뒤에 한다.
pub struct ClaudeStore {
    list: ClaudeAccountList,
    locate: Box<dyn Fn() -> Option<ClaudeFiles>>,
    live_stamp: RefCell<Option<(PathBuf, SystemTime, u64)>>,
    live: RefCell<Live>,
}

impl Deref for ClaudeStore {
    type Target = ClaudeAccountList;
    fn deref(&self) -> &ClaudeAccountList {
        &self.list
    }
}

impl ClaudeStore {
    pub fn new(data_dir: &Path, locate: impl Fn() -> Option<ClaudeFiles> + 'static) -> Result<Self> {
        Ok(ClaudeStore {
            list: ClaudeAccountList::new(data_dir)?,
            locate: Box::new(locate),
            live_stamp: RefCell::new(None),
            live: RefCell::default(),
        })
    }

    /// Claude 데스크톱 앱의 데이터 폴더가 있는지. 없으면 Claude 기능을 감춘다.
    pub fn is_installed(&self) -> bool {
        (self.locate)().is_some()
    }

    /// 마지막으로 본 Claude 앱의 실행 파일과 실행 ID. 다시 켤 때 쓴다.
    pub fn app(&self) -> (Option<String>, Option<String>) {
        let state = self.state.borrow();
        (state.app_exe.clone(), state.app_id.clone())
    }

    pub fn remember_app(&self, exe: &str, app_id: Option<String>) -> Result<()> {
        {
            let mut state = self.state.borrow_mut();
            if state.app_exe.as_deref() == Some(exe) && state.app_id == app_id {
                return Ok(());
            }
            state.app_exe = Some(exe.into());
            state.app_id = app_id.or(state.app_id.take());
        }
        self.save_state()
    }

    /// 지금 로그인한 계정의 식별자와, 등록된 계정이면 그 계정. 로그인이 없으면 둘 다 None.
    pub fn current(&self) -> (Option<String>, Option<Account>) {
        let uuid = self.read_live().uuid;
        let account = uuid.as_deref().and_then(|u| self.find(u));
        (uuid, account)
    }

    /// Claude 를 닫기 전에, 전환할 수 없는 경우를 미리 가린다.
    pub fn prepare_switch(&self, id: &str) -> Result<()> {
        let target = self.get(id)?;
        if self.current().0.as_ref() != Some(&target.identity) && !self.profile_dir(id).join(PROFILE_CONFIG).is_file() {
            return Err(Error::Refused(format!(
                "'{}' 계정의 보관된 로그인 정보가 없습니다.\n'새 Claude 계정 추가' 로 다시 로그인해 주세요.",
                target.name
            )));
        }
        self.prepare_change()
    }

    /// Claude 를 닫기 전에, 모르는 로그인 항목이 있는지 본다. 지금 못 읽는 파일은 닫은 뒤에 다시 본다.
    pub fn prepare_change(&self) -> Result<()> {
        match self.require_files()?.check_sign_in_keys() {
            Err(Error::Io(..) | Error::Json(_)) => Ok(()),
            other => other,
        }
    }

    /// 고른 계정의 로그인으로 바꾼다. Claude 를 닫은 뒤에 부른다.
    pub fn switch(&self, id: &str, closed: &dyn Fn() -> bool) -> Result<()> {
        let target = self.get(id)?;
        let files = self.require_files()?;
        self.guarded(&files, closed, |active| {
            if active == Some(&target.identity) {
                return Ok(());
            }

            // #01. Claude 가 꺼지면서 더한 항목이 있는지 다시 본다
            files.check_sign_in_keys()?;

            // #02. 떠나는 계정의 로그인을 보관하고, 고른 계정의 것을 넣는다
            self.save_active(&files, active)?;
            restore_profile(&files, &self.profile_dir(&target.id))
        })
    }

    /// 지금 로그인을 보관한 뒤 지워, Claude 가 로그인 화면을 띄우게 한다. 로그아웃이 아니라 토큰은 살아 있다.
    pub fn clear_login(&self, closed: &dyn Fn() -> bool) -> Result<()> {
        let files = self.require_files()?;
        self.guarded(&files, closed, |active| {
            files.check_sign_in_keys()?;
            self.save_active(&files, active)?;

            let mut config = JsonEntries::parse(&util::read_required(&files.config_path())?)?;
            for key in AUTH_KEYS {
                config.remove(key);
            }
            for cookie in files.cookie_paths() {
                util::remove_file(&cookie)?;
            }
            util::write_atomic(&files.config_path(), &config.to_bytes())
        })?;
        self.pending_add.set(true);
        Ok(())
    }

    /// 사용량 조회에 쓸 그 계정의 토큰. 지금 로그인한 계정은 Claude 의 파일에서, 나머지는 보관본에서 꺼낸다.
    pub fn bearer(&self, account: &Account) -> Option<BearerToken> {
        let live = self.read_live();
        let cache = if live.uuid.as_ref() == Some(&account.identity) {
            live.token_cache
        } else {
            let saved = util::read_settled(&self.profile_dir(&account.id).join(PROFILE_CONFIG)).ok()??;
            JsonEntries::parse(&saved).ok()?.string(TOKEN_CACHE_KEY)
        };
        self.unlock(&cache?, &account.identity)
    }

    /// 등록 안 된 지금 로그인의 토큰.
    pub fn live_bearer(&self, uuid: &str) -> Option<BearerToken> {
        let live = self.read_live();
        if live.uuid.as_deref() == Some(uuid) { self.unlock(&live.token_cache?, uuid) } else { None }
    }

    /// 그 계정의 로그인이 바뀌면 달라지는 값.
    pub fn stamp(&self, account: &Account) -> String {
        let live = self.read_live();
        if live.uuid.as_ref() != Some(&account.identity) {
            return format!("saved:{}", account.saved_at.unix_timestamp_nanos());
        }
        format!("live:{}", &sha256_hex(live.token_cache.unwrap_or_default().as_bytes())[..STAMP_LENGTH])
    }

    // ───────────── 전환의 안전 장치 ─────────────

    /// 사본을 뜨고, 남은 저널을 처리하고, change 로 파일을 고친다. 고치다 실패하면 사본으로 되돌린다.
    /// change 는 지금 로그인한 계정의 식별자(없으면 None)를 받는다.
    fn guarded(
        &self,
        files: &ClaudeFiles,
        closed: &dyn Fn() -> bool,
        change: impl FnOnce(Option<&String>) -> Result<()>,
    ) -> Result<()> {
        let backup = self.backup(files)?;
        let result = self.guarded_change(files, closed, change, &backup);
        *self.live_stamp.borrow_mut() = None;
        result
    }

    fn guarded_change(
        &self,
        files: &ClaudeFiles,
        closed: &dyn Fn() -> bool,
        change: impl FnOnce(Option<&String>) -> Result<()>,
        backup: &Path,
    ) -> Result<()> {
        // #01. 저널 처리. 그만둔 경우와 아무것도 안 바뀐 실패는 되돌릴 것이 없다.
        let mut applied = false;
        let active = journal::settle(files, closed, &mut applied).and_then(|_| read_active(files)).and_then(|active| {
            // 이제부터 Claude 의 파일을 고치므로 여전히 꺼져 있어야 한다
            if closed() { Ok(active) } else { Err(journal::changed_error()) }
        });
        let active = match active {
            Err(e) if applied && !matches!(e, Error::Abort(_)) => return Err(restore(files, backup, e)),
            other => other?,
        };

        // #02. 파일을 고친다. 실패하면 전환 전으로 되돌린다.
        change(active.as_ref()).map_err(|e| restore(files, backup, e))
    }

    fn backup(&self, files: &ClaudeFiles) -> Result<PathBuf> {
        let root = self.data_dir().join("backups");
        let dir = root.join(util::format_file_time(util::now()));
        fs::create_dir_all(&dir).map_err(Error::io(&dir))?;
        for path in files.snapshot_paths() {
            copy_or_remove(&path, &dir.join(path.file_name().unwrap()))?;
        }

        // 이름이 시각이라 이름순이 곧 오래된 순이다
        let mut old = util::sub_dirs(&root);
        old.sort();
        for stale in &old[..old.len().saturating_sub(KEEP_BACKUPS)] {
            fs::remove_dir_all(stale).map_err(Error::io(stale))?;
        }
        Ok(dir)
    }

    fn save_active(&self, files: &ClaudeFiles, active: Option<&String>) -> Result<()> {
        let Some(active) = active else { return Ok(()) };

        // 등록 안 된 계정이면 자동으로 등록해 로그인을 잃지 않는다
        let mut account = match self.find(active) {
            Some(account) => account,
            None => self.register(active, self.seen(active).as_ref(), None)?,
        };
        let dir = self.profile_dir(&account.id);
        let config = JsonEntries::parse(&util::read_required(&files.config_path())?)?;
        let mut saved = JsonEntries::new();
        for key in AUTH_KEYS {
            saved.set_or_remove(key, config.raw(key));
        }

        util::write_atomic(&dir.join(PROFILE_CONFIG), &saved.to_bytes())?;
        for cookie in files.cookie_paths() {
            copy_or_remove(&cookie, &dir.join(cookie.file_name().unwrap()))?;
        }

        account.saved_at = util::now();
        self.put(&account)
    }

    // ───────────── 읽기 ─────────────

    // config.json 이 그대로면 지난번에 읽은 값을 쓴다. 쓰는 도중이라 못 읽으면 지난 값을 유지하고 다음 차례에 다시 읽는다.
    fn read_live(&self) -> Live {
        let _ = self.refresh_live();
        self.live.borrow().clone()
    }

    fn refresh_live(&self) -> Result<()> {
        let path = (self.locate)().map(|f| f.config_path());
        let found = match &path {
            Some(path) => util::file_stamp(path)?.map(|(time, len)| (path.clone(), time, len)),
            None => None,
        };
        let Some(stamp) = found else {
            *self.live_stamp.borrow_mut() = None;
            *self.live.borrow_mut() = Live::default();
            return Ok(());
        };
        if self.live_stamp.borrow().as_ref() == Some(&stamp) {
            return Ok(());
        }

        let Some(bytes) = util::read_shared(&stamp.0)? else { return Ok(()) };
        let config = JsonEntries::parse(&bytes)?;
        let token_cache = config.string(TOKEN_CACHE_KEY);
        let uuid = token_cache.as_ref().and_then(|_| non_empty(config.string(ACCOUNT_KEY)));
        *self.live.borrow_mut() = Live { uuid, token_cache };
        *self.live_stamp.borrow_mut() = Some(stamp);
        Ok(())
    }

    // 잠긴 토큰 묶음을 풀어 그 계정의 토큰을 고른다. 못 풀면 None.
    fn unlock(&self, token_cache: &str, uuid: &str) -> Option<BearerToken> {
        let key = crypto::load_key(&(self.locate)()?.local_state_path()).ok()?;
        crypto::pick_token(&crypto::decrypt(&key, token_cache).ok()?, uuid)
    }

    fn require_files(&self) -> Result<ClaudeFiles> {
        (self.locate)().ok_or_else(|| Error::refused("Claude 데스크톱 앱의 데이터 폴더를 찾지 못했습니다."))
    }
}

// 사본으로 되돌리고 원래 오류를 돌려준다.
// 되돌리기도 실패하면 로그인이 두 계정에 반씩 걸쳤을 수 있다. Claude 를 켜지 않게 따로 알린다.
fn restore(files: &ClaudeFiles, backup: &Path, cause: Error) -> Error {
    let mut failed = false;
    for path in files.snapshot_paths() {
        if let Err(e) = copy_or_remove(&backup.join(path.file_name().unwrap()), &path) {
            crate::log!("[Claude 전환] 되돌리기 실패 {e}");
            failed = true;
        }
    }

    if !failed {
        return cause;
    }
    Error::Broken(format!(
        "{cause}\n\nClaude 의 파일을 되돌리는 것도 실패해 Claude 를 다시 켜지 않았습니다.\n전환 전 파일은 여기에 있습니다:\n{}",
        backup.display()
    ))
}

fn restore_profile(files: &ClaudeFiles, dir: &Path) -> Result<()> {
    let saved = JsonEntries::parse(&util::read_required(&dir.join(PROFILE_CONFIG))?)?;
    let mut config = JsonEntries::parse(&util::read_required(&files.config_path())?)?;
    for key in AUTH_KEYS {
        config.set_or_remove(key, saved.raw(key));
    }

    for cookie in files.cookie_paths() {
        copy_or_remove(&dir.join(cookie.file_name().unwrap()), &cookie)?;
    }
    util::write_atomic(&files.config_path(), &config.to_bytes())
}

// 원본이 없으면 대상도 지운다. 사본이 가진 파일 그대로 되돌아가게 한다.
fn copy_or_remove(source: &Path, target: &Path) -> Result<()> {
    if util::file_stamp(source)?.is_none() {
        return util::remove_file(target);
    }

    util::create_parent(target)?;
    let temp = util::temp_name(target);
    fs::copy(source, &temp).map_err(Error::io(source))?;
    fs::rename(&temp, target).map_err(Error::io(target))
}

fn read_active(files: &ClaudeFiles) -> Result<Option<String>> {
    let Some(bytes) = util::read_settled(&files.config_path())? else { return Ok(None) };
    let config = JsonEntries::parse(&bytes)?;
    Ok(config.raw(TOKEN_CACHE_KEY).and_then(|_| non_empty(config.string(ACCOUNT_KEY))))
}
