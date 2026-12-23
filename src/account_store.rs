//! 계정별 로그인 파일을 보관하고 Codex 의 auth.json 과 바꿔 끼운다.
//! Codex 는 로그인을 갱신하면서 옛 토큰을 무효로 만들기 때문에, 떠나는 계정의 파일은 늘 되저장한다.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::auth_file::{self, AuthInfo};
use crate::error::{Error, Result};
use crate::util::{self, FileStamp};

// DPAPI 에 섞는 고정 값. 다른 프로그램이 같은 사용자로 만든 암호문과 구분한다.
// C# 버전이 보관한 로그인을 그대로 읽어야 하므로 바꾸지 않는다.
const ENTROPY: &[u8] = b"CodexAccountSwitcher.v1";

/// 보관함에 등록된 계정 하나. 토큰은 여기 없고 계정별 암호화 파일에 있다.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Account {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub identity: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default = "never", with = "time::serde::rfc3339")]
    pub saved_at: OffsetDateTime,
}

fn never() -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH
}

impl Account {
    pub fn new(identity: &str, name: String) -> Self {
        Account { id: util::new_id(), name, identity: identity.into(), email: None, plan: None, saved_at: never() }
    }

    /// 목록에 없는 이름을 만든다. 겹치면 요금제나 번호를 붙인다.
    pub fn unique_name(accounts: &[Account], base: &str, plan: Option<&str>) -> String {
        let exists = |name: &str| accounts.iter().any(|a| a.name.to_lowercase() == name.to_lowercase());
        if !exists(base) {
            return base.into();
        }

        plan.filter(|p| !p.is_empty())
            .map(|p| format!("{base} ({p})"))
            .into_iter()
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|name| !exists(name))
            .unwrap()
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct StoreState {
    accounts: Vec<Account>,
    codex_app_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SyncEvent {
    None,
    Added,
    AlreadyRegistered,
}

pub struct AccountStore {
    codex_home: PathBuf,
    data_dir: PathBuf,
    state: RefCell<StoreState>,
    last_stamp: Cell<FileStamp>,
    /// "새 계정 추가" 뒤 새 로그인이 나타나기를 기다리는 중인지.
    pub pending_add: Cell<bool>,
}

impl AccountStore {
    pub fn new(codex_home: &Path, data_dir: &Path) -> Result<Self> {
        let accounts = data_dir.join("accounts");
        fs::create_dir_all(&accounts).map_err(Error::io(&accounts))?;
        Ok(AccountStore {
            codex_home: codex_home.into(),
            data_dir: data_dir.into(),
            state: RefCell::new(load_state(data_dir)?),
            last_stamp: Cell::new(None),
            pending_add: Cell::new(false),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn auth_path(&self) -> PathBuf {
        self.codex_home.join("auth.json")
    }

    pub fn accounts(&self) -> Vec<Account> {
        self.state.borrow().accounts.clone()
    }

    /// 마지막으로 본 Codex 데스크톱 앱의 실행 ID.
    pub fn codex_app_id(&self) -> Option<String> {
        self.state.borrow().codex_app_id.clone()
    }

    pub fn set_codex_app_id(&self, id: String) -> Result<()> {
        if self.codex_app_id().as_ref() == Some(&id) {
            return Ok(());
        }
        self.state.borrow_mut().codex_app_id = Some(id);
        self.save_state()
    }

    /// 지금 auth.json 의 계정 정보와, 그것이 등록된 계정이면 그 계정.
    pub fn current(&self) -> (Option<AuthInfo>, Option<Account>) {
        let info = util::read_shared(&self.auth_path()).ok().flatten().and_then(|b| auth_file::parse(&b));
        let account = info.as_ref().and_then(|i| self.find(&i.identity));
        (info, account)
    }

    /// 지금 로그인을 보관함에 등록한다. 이미 있으면 로그인 파일만 새로 담는다.
    pub fn register_current(&self, name: Option<&str>) -> Result<Account> {
        self.save_current(name)?.ok_or_else(|| Error::refused("Codex 에 로그인된 계정이 없습니다."))
    }

    /// 고른 계정의 로그인으로 auth.json 을 바꾼다. Codex 를 닫은 뒤에 부른다.
    pub fn switch(&self, id: &str) -> Result<()> {
        let target = self.get(id)?;
        if !self.blob_path(id).is_file() {
            return Err(Error::Refused(format!(
                "'{}' 계정의 보관된 로그인 정보가 없습니다. 다시 등록해 주세요.",
                target.name
            )));
        }

        // #01. 떠나는 계정의 로그인을 되저장한다. 등록 안 된 계정이면 자동으로 등록해 잃지 않는다.
        self.save_current(None)?;

        // #02. 고른 계정의 로그인 파일로 교체한다
        let bytes = util::unprotect(&util::read_required(&self.blob_path(id))?, ENTROPY)?;
        util::write_atomic(&self.auth_path(), &bytes)
    }

    /// 보관한 로그인 파일을 풀어 돌려준다. 없으면 None.
    pub fn load_auth(&self, id: &str) -> Result<Option<Vec<u8>>> {
        util::read_settled(&self.blob_path(id))?.map(|locked| util::unprotect(&locked, ENTROPY)).transpose()
    }

    /// 지금 로그인을 보관한 뒤 auth.json 을 치워 Codex 가 로그인 화면을 띄우게 한다.
    pub fn clear_login(&self) -> Result<()> {
        self.save_current(None)?;
        util::remove_file(&self.auth_path())?;
        self.pending_add.set(true);
        Ok(())
    }

    /// auth.json 이 바뀌었으면 보관함에 반영한다. 주기적으로 부른다.
    /// 등록된 계정이면 갱신된 토큰을 되저장하고, 새 계정 추가 대기 중이면 새 로그인을 등록한다.
    /// 읽거나 쓰지 못했으면(쓰는 도중 등) 다음 차례에 다시 본다.
    pub fn sync(&self) -> (SyncEvent, Option<Account>) {
        self.try_sync().unwrap_or((SyncEvent::None, None))
    }

    fn try_sync(&self) -> Result<(SyncEvent, Option<Account>)> {
        const NOTHING: (SyncEvent, Option<Account>) = (SyncEvent::None, None);

        // #01. 파일이 그대로면 아무것도 하지 않는다
        let stamp = util::file_stamp(&self.auth_path())?;
        if stamp == self.last_stamp.get() {
            return Ok(NOTHING);
        }

        // #02. 해석할 수 없으면(쓰는 도중 등) 다음 차례에 다시 본다
        let Some(bytes) = util::read_shared(&self.auth_path())? else {
            self.last_stamp.set(stamp);
            return Ok(NOTHING);
        };
        let Some(info) = auth_file::parse(&bytes) else { return Ok(NOTHING) };

        // #03. 등록된 계정이면 되저장, 아니면 추가 대기 중일 때만 등록
        let known = self.find(&info.identity).is_some();
        if !known && !self.pending_add.get() {
            self.last_stamp.set(stamp);
            return Ok(NOTHING);
        }

        let saved = self.save_current(None)?;
        self.last_stamp.set(stamp);
        let event = match (self.pending_add.replace(false), known) {
            (false, _) => SyncEvent::None,
            (true, false) => SyncEvent::Added,
            (true, true) => SyncEvent::AlreadyRegistered,
        };
        Ok((event, saved))
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<()> {
        rename_in(&mut self.state.borrow_mut().accounts, id, name)?;
        self.save_state()
    }

    /// 보관한 로그인만 지운다. Codex 의 현재 로그인은 건드리지 않는다.
    pub fn remove(&self, id: &str) -> Result<()> {
        let account = self.get(id)?;
        util::remove_file(&self.blob_path(&account.id))?;
        self.state.borrow_mut().accounts.retain(|a| a.id != id);
        self.save_state()
    }

    fn save_current(&self, name: Option<&str>) -> Result<Option<Account>> {
        // #01. 로그인 파일이 없으면 보관할 것이 없다. 못 읽은 것을 "없음" 으로 보면 그 로그인을 잃으므로 오류로 둔다.
        let Some(bytes) = util::read_shared(&self.auth_path())? else { return Ok(None) };

        // #02. 누구 것인지 모르는 파일은 잃지 않게 따로 둔다
        let Some(info) = auth_file::parse(&bytes) else {
            if !bytes.is_empty() {
                let file = format!("unknown-{}.bin", util::format_file_time(util::now()));
                write_blob(&self.data_dir.join("backups").join(file), &bytes)?;
            }
            return Ok(None);
        };

        // #03. 로그인 파일을 담은 뒤에 목록에 올린다
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        let known = self.find(&info.identity);
        let is_new = known.is_none();
        let mut account = known.unwrap_or_else(|| {
            let base = name.unwrap_or(&info.label);
            Account::new(&info.identity, Account::unique_name(&self.accounts(), base, info.plan.as_deref()))
        });
        if let (false, Some(name)) = (is_new, name) {
            account.name = name.into();
        }
        account.email = info.email;
        account.plan = info.plan;
        account.saved_at = util::now();
        write_blob(&self.blob_path(&account.id), &bytes)?;

        {
            let accounts = &mut self.state.borrow_mut().accounts;
            match accounts.iter_mut().find(|a| a.id == account.id) {
                Some(slot) => *slot = account.clone(),
                None => accounts.push(account.clone()),
            }
        }
        self.save_state()?;
        Ok(Some(account))
    }

    fn find(&self, identity: &str) -> Option<Account> {
        self.state.borrow().accounts.iter().find(|a| a.identity == identity).cloned()
    }

    fn get(&self, id: &str) -> Result<Account> {
        self.state.borrow().accounts.iter().find(|a| a.id == id).cloned().ok_or_else(not_registered)
    }

    fn blob_path(&self, id: &str) -> PathBuf {
        self.data_dir.join("accounts").join(format!("{id}.bin"))
    }

    fn save_state(&self) -> Result<()> {
        save_state(&self.data_dir, &*self.state.borrow())
    }
}

fn write_blob(path: &Path, plain: &[u8]) -> Result<()> {
    util::write_atomic(path, &util::protect(plain, ENTROPY)?)
}

// ───────────── 세 보관함이 함께 쓰는 목록 파일 ─────────────

pub fn not_registered() -> Error {
    Error::refused("등록되지 않은 계정입니다.")
}

pub fn rename_in(accounts: &mut [Account], id: &str, name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::refused("이름이 비어 있습니다."));
    }
    accounts.iter_mut().find(|a| a.id == id).ok_or_else(not_registered)?.name = name.into();
    Ok(())
}

pub fn load_state<T: DeserializeOwned + Default>(data_dir: &Path) -> Result<T> {
    let path = data_dir.join("accounts.json");
    let Some(bytes) = util::read_settled(&path)? else { return Ok(T::default()) };
    match serde_json::from_slice(&bytes) {
        Ok(state) => Ok(state),
        Err(e) => {
            // 깨진 목록은 옆에 남겨 두고 빈 목록으로 시작한다
            crate::log!("[목록] 읽기 실패 {} {e}", path.display());
            fs::rename(&path, data_dir.join("accounts.broken.json")).map_err(Error::io(&path))?;
            Ok(T::default())
        }
    }
}

pub fn save_state<T: Serialize>(data_dir: &Path, state: &T) -> Result<()> {
    util::write_atomic(&data_dir.join("accounts.json"), &serde_json::to_vec_pretty(state)?)
}
