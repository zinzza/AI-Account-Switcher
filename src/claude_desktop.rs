//! Claude 데스크톱 앱의 파일 자리, config.json 다루기, 토큰 풀기, 설정 저널 처리.

use std::fmt;
use std::path::{Path, PathBuf};

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::Value;
use serde_json::value::RawValue;

use crate::auth_file::BearerToken;
use crate::error::{Error, Result};
use crate::util::{self, sha256_hex};

/// config.json 에서 로그인한 계정에 딸린 항목. 나머지는 계정과 상관없는 앱 상태다.
pub const AUTH_KEYS: [&str; 3] = ["oauth:tokenCache", TOKEN_CACHE_KEY, ACCOUNT_KEY];
pub const TOKEN_CACHE_KEY: &str = "oauth:tokenCacheV2";
pub const ACCOUNT_KEY: &str = "lastKnownAccountUuid";

// 모르는 로그인 항목을 가려내는 이름 머리
const TOKEN_CACHE_PREFIX: &str = "oauth:tokenCache";

/// Claude 데스크톱 앱의 데이터 폴더와 그 안의 로그인 관련 파일 자리.
#[derive(Clone, Debug, PartialEq)]
pub struct ClaudeFiles {
    pub dir: PathBuf,
}

impl ClaudeFiles {
    pub fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    pub fn journal_path(&self) -> PathBuf {
        self.dir.join("config.json.journal")
    }

    pub fn local_state_path(&self) -> PathBuf {
        self.dir.join("Local State")
    }

    /// claude.ai 웹 로그인이 담긴 쿠키 파일. 앱이 켜져 있는 동안은 잠겨 있다.
    pub fn cookie_paths(&self) -> [PathBuf; 2] {
        let network = self.dir.join("Network");
        let folder = if network.is_dir() { &network } else { &self.dir };
        [folder.join("Cookies"), folder.join("Cookies-journal")]
    }

    /// 전환 전에 통째로 떠 두는 파일들.
    pub fn snapshot_paths(&self) -> Vec<PathBuf> {
        [self.config_path(), self.journal_path()].into_iter().chain(self.cookie_paths()).collect()
    }

    /// 데이터 폴더를 찾는다. 스토어판은 버전에 따라 자리가 달라, config.json 이 가장 새것인 폴더를 고른다.
    /// 어디에도 config.json 이 없으면 None.
    pub fn find() -> Option<ClaudeFiles> {
        let local = util::local_app_data();
        let packages = util::sub_dirs(&local.join("Packages"))
            .into_iter()
            .filter(|d| starts_with_ignore_case(d, "Claude_"))
            .map(|d| d.join("LocalCache").join("Roaming").join("Claude"));
        let candidates: Vec<PathBuf> = packages
            .chain(util::sub_dirs(&local.join("Claude-Data")))
            .chain([util::roaming_app_data().join("Claude")])
            .collect();
        Self::newest(&candidates)
    }

    pub fn newest(candidates: &[PathBuf]) -> Option<ClaudeFiles> {
        let mut best = None;
        for dir in candidates {
            if let Ok(Some((time, _))) = util::file_stamp(&dir.join("config.json"))
                && best.as_ref().is_none_or(|(newest, _)| time > *newest)
            {
                best = Some((time, dir));
            }
        }
        best.map(|(_, dir)| ClaudeFiles { dir: dir.clone() })
    }

    /// 이 프로그램이 모르는 로그인 항목이 있으면 전환을 그만둔다. 아는 항목만 바꾸면 Claude 가 두 계정에 반씩 걸친다.
    /// Claude 가 마지막에 저장해 둔 저널도 다음 시작 때 config.json 에 들어가므로 함께 본다.
    pub fn check_sign_in_keys(&self) -> Result<()> {
        let mut names = Vec::new();
        if let Some(bytes) = util::read_settled(&self.config_path())? {
            names.extend(JsonEntries::parse(&bytes)?.names());
        }
        names.extend(journal::keys(self)?);
        names.retain(|n| n.starts_with(TOKEN_CACHE_PREFIX) && !AUTH_KEYS.contains(&n.as_str()));
        names.sort();
        names.dedup();
        if names.is_empty() {
            return Ok(());
        }

        Err(Error::Abort(format!(
            "Claude 가 이 프로그램이 모르는 방식({})으로 로그인을 보관하고 있어 전환을 그만뒀습니다.\n\
             아무것도 바꾸지 않았습니다. 프로그램을 새 버전으로 바꿔 주세요.",
            names.join(", ")
        )))
    }
}

pub fn starts_with_ignore_case(dir: &Path, prefix: &str) -> bool {
    dir.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(&prefix.to_lowercase()))
}

// ───────────── JSON 객체 ─────────────

/// 맨 위 항목의 순서와 값의 원래 글자를 그대로 지키는 JSON 객체.
/// config.json 에서 손댄 항목만 달라지게 한다.
pub struct JsonEntries {
    items: Vec<(String, String)>,

    // 항목 앞의 들여쓰기. None 이면 줄을 나누지 않고 붙여 적는다.
    indent: Option<String>,
}

struct RawEntries(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for RawEntries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Entries;
        impl<'de> Visitor<'de> for Entries {
            type Value = RawEntries;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("JSON 객체")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<RawEntries, A::Error> {
                let mut items = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    items.push(entry);
                }
                Ok(RawEntries(items))
            }
        }
        deserializer.deserialize_map(Entries)
    }
}

impl JsonEntries {
    pub fn new() -> Self {
        JsonEntries { items: Vec::new(), indent: Some("\t".into()) }
    }

    /// JSON 객체가 아니면 오류. 다시 적을 때는 Claude 데스크톱 앱처럼 탭으로 들여쓴다.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        // Claude 는 맨 앞의 BOM 을 건너뛰고 읽는다
        let RawEntries(raw) = serde_json::from_slice(skip_bom(bytes))?;
        let mut entries = JsonEntries::new();
        for (name, value) in raw {
            entries.set(&name, value.get());
        }
        Ok(entries)
    }

    /// 읽은 파일의 들여쓰기대로 다시 적는다.
    pub fn parse_keeping_style(bytes: &[u8]) -> Result<Self> {
        let mut entries = Self::parse(bytes)?;
        entries.indent = detect_indent(skip_bom(bytes));
        Ok(entries)
    }

    pub fn names(&self) -> Vec<String> {
        self.items.iter().map(|(n, _)| n.clone()).collect()
    }

    pub fn raw(&self, name: &str) -> Option<&str> {
        self.items.iter().find(|(n, _)| n == name).map(|(_, raw)| raw.as_str())
    }

    /// 값이 문자열이 아니거나 항목이 없으면 None.
    pub fn string(&self, name: &str) -> Option<String> {
        serde_json::from_str(self.raw(name)?).ok()
    }

    pub fn set(&mut self, name: &str, raw: &str) {
        match self.items.iter_mut().find(|(n, _)| n == name) {
            Some((_, slot)) => *slot = raw.into(),
            None => self.items.push((name.into(), raw.into())),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.items.retain(|(n, _)| n != name);
    }

    pub fn set_or_remove(&mut self, name: &str, raw: Option<&str>) {
        match raw {
            Some(raw) => self.set(name, raw),
            None => self.remove(name),
        }
    }

    /// Claude 가 쓰는 모양대로 적는다. 끝 줄바꿈이 없다.
    pub fn to_bytes(&self) -> Vec<u8> {
        if self.items.is_empty() {
            return b"{}".to_vec();
        }

        let quoted = |name: &str| Value::from(name).to_string();
        let text = match &self.indent {
            None => {
                let items: Vec<_> = self.items.iter().map(|(n, raw)| format!("{}:{raw}", quoted(n))).collect();
                format!("{{{}}}", items.join(","))
            }
            Some(indent) => {
                let items: Vec<_> = self.items.iter().map(|(n, raw)| format!("{indent}{}: {raw}", quoted(n))).collect();
                format!("{{\n{}\n}}", items.join(",\n"))
            }
        };
        text.into_bytes()
    }
}

fn skip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

// 여는 괄호와 첫 항목 사이에 줄바꿈이 있으면 그 뒤의 공백이 들여쓰기다
fn detect_indent(bytes: &[u8]) -> Option<String> {
    let start = bytes.iter().position(|b| *b == b'{')? + 1;
    let gap: Vec<u8> = bytes[start..].iter().copied().take_while(|b| b" \t\r\n".contains(b)).collect();
    let line = gap.iter().rposition(|b| *b == b'\n')?;
    String::from_utf8(gap[line + 1..].to_vec()).ok()
}

// ───────────── 토큰 풀기 ─────────────

/// Claude 가 로그인 토큰을 잠근 방식을 푼다. 열쇠는 Local State 에 있고 Windows 사용자 계정으로 잠겨 있다.
/// 값은 "v10" + 12바이트 nonce + 암호문 + 16바이트 꼬리표(AES-256-GCM)다.
pub mod crypto {
    use super::*;

    pub const KEY_HEADER: &[u8] = b"DPAPI";
    pub const VALUE_HEADER: &[u8] = b"v10";
    pub const NONCE_SIZE: usize = 12;
    const TAG_SIZE: usize = 16;

    // 프로필과 사용량을 읽을 수 있는 토큰만 고른다
    const PROFILE_SCOPE: &str = "user:profile";

    fn unknown(what: &str) -> Error {
        Error::Crypto(format!("{what} 알던 모양이 아닙니다."))
    }

    pub fn load_key(local_state: &Path) -> Result<Vec<u8>> {
        let root: Value = serde_json::from_slice(&util::read_required(local_state)?)?;
        let blob = root["os_crypt"]["encrypted_key"].as_str().and_then(|text| BASE64.decode(text).ok());
        let locked = blob.as_deref().and_then(|b| b.strip_prefix(KEY_HEADER)).filter(|b| !b.is_empty());
        util::unprotect(locked.ok_or_else(|| unknown("Local State 의 열쇠가"))?, &[])
    }

    pub fn decrypt(key: &[u8], base64_value: &str) -> Result<Vec<u8>> {
        let data = BASE64.decode(base64_value).map_err(|_| unknown("잠긴 값이"))?;
        let body = data
            .strip_prefix(VALUE_HEADER)
            .filter(|b| b.len() >= NONCE_SIZE + TAG_SIZE)
            .ok_or_else(|| unknown("잠긴 값이"))?;
        let (nonce, locked) = body.split_at(NONCE_SIZE);
        let nonce = Nonce::try_from(nonce).map_err(|_| unknown("잠긴 값이"))?;
        Aes256Gcm::new_from_slice(key)
            .map_err(|_| unknown("Local State 의 열쇠가"))?
            .decrypt(&nonce, locked)
            .map_err(|_| Error::Crypto("잠긴 값을 풀지 못했습니다.".into()))
    }

    /// 풀어 낸 토큰 묶음에서 그 계정의 가장 새 토큰을 고른다. 없으면 None.
    /// 항목 이름은 "acct:계정|클라이언트:조직:대상:권한" 모양이다.
    pub fn pick_token(plain_json: &[u8], account_uuid: &str) -> Option<BearerToken> {
        let root: Value = serde_json::from_slice(plain_json).ok()?;
        let prefix = format!("acct:{account_uuid}|");
        let (expiry, token) = root
            .as_object()?
            .iter()
            .filter(|(name, _)| name.starts_with(&prefix) && name.contains(PROFILE_SCOPE))
            .filter_map(|(_, entry)| Some((entry.get("expiresAt")?.as_f64()? as i64, entry.get("token")?.as_str()?)))
            .filter(|(expiry, token)| *expiry > 0 && !token.is_empty())
            .max_by_key(|(expiry, _)| *expiry)?;
        Some(BearerToken { token: token.into(), account_id: None, expires_at: util::from_unix_ms(expiry) })
    }
}

// ───────────── 설정 저널 ─────────────

/// Claude 는 설정을 config.json.journal 에 먼저 적고 config.json 에 옮긴다.
/// 저널 첫 줄은 "자료의 SHA-256, 덮어쓸 config.json 의 SHA-256, ..." 이고 그 뒤가 자료다.
/// 옮기기 전에 꺼진 Claude 는 다음 시작 때, config.json 이 그때 그 파일일 때에만 저널을 반영한다.
pub mod journal {
    use super::*;

    const DIGEST_LENGTH: usize = 64;
    const NO_FILE: &str = "-";
    const NO_DIGEST: &str = ".";

    pub fn changed_error() -> Error {
        Error::Abort(
            "전환하는 사이에 Claude 가 다시 켜졌거나 설정을 저장해서 전환을 그만뒀습니다.\n\
             Claude 가 켜진 뒤 다시 시도해 주세요."
                .into(),
        )
    }

    fn unknown_error() -> Error {
        Error::Abort(
            "Claude 의 설정 저널(config.json.journal)이 이 프로그램이 아는 모양이 아니라 전환을 그만뒀습니다.\n\
             아무것도 바꾸지 않았습니다. Claude 를 한 번 켰다가 다시 시도해 주세요."
                .into(),
        )
    }

    /// 남은 저널을 Claude 가 다음 시작 때 할 대로 처리한다. 전환이 config.json 을 고치기 전에 부른다.
    /// 맞는 저널은 config.json 에 반영하고, 나머지는 지운다. 반영했으면 applied 가 true 다.
    /// closed 는 Claude 가 아직 꺼져 있는지 답한다.
    pub fn settle(files: &ClaudeFiles, closed: &dyn Fn() -> bool, applied: &mut bool) -> Result<()> {
        // #01. 저널과 config.json 을 읽는다
        let Some(journal) = util::read_settled(&files.journal_path())? else { return Ok(()) };
        let config = util::read_settled(&files.config_path())?;

        // #02. 첫 줄이 온전한데 모르는 모양이면 손대지 않는다. 지우면 Claude 의 마지막 저장을 잃는다.
        let parts = split(&journal);
        if parts.as_ref().is_some_and(|(head, _)| !is_known(head)) {
            return Err(unknown_error());
        }

        // #03. 읽은 뒤로 Claude 가 켜졌거나 파일이 달라졌으면 그만둔다
        let as_read = |config: Option<&[u8]>| -> Result<bool> {
            Ok(closed()
                && util::read_settled(&files.journal_path())?.as_ref() == Some(&journal)
                && util::read_settled(&files.config_path())?.as_deref() == config)
        };
        let data = parts.and_then(|(head, data)| fits(&head, data, config.as_deref()));
        if !as_read(config.as_deref())? {
            return Err(changed_error());
        }

        // #04. 맞는 저널은 반영하고, 저널을 지운다
        if let Some(data) = data {
            util::write_atomic(&files.config_path(), data)?;
            *applied = true;
            if !as_read(Some(data))? {
                return Err(changed_error());
            }
        }

        util::remove_file(&files.journal_path())
    }

    /// 저널이 담은 설정의 항목 이름. 저널이 없거나 자료를 읽을 수 없으면 비어 있다.
    pub fn keys(files: &ClaudeFiles) -> Result<Vec<String>> {
        let journal = util::read_settled(&files.journal_path())?.unwrap_or_default();
        let entries = split(&journal).and_then(|(_, data)| JsonEntries::parse(data).ok());
        Ok(entries.map(|e| e.names()).unwrap_or_default())
    }

    // 첫 줄의 칸들과 자료. 첫 줄이 끝나지 않았으면(쓰다 만 저널) None.
    fn split(journal: &[u8]) -> Option<(Vec<String>, &[u8])> {
        let newline = journal.iter().position(|b| *b == b'\n')?;
        let head = String::from_utf8_lossy(&journal[..newline]).split(' ').map(str::to_owned).collect();
        Some((head, &journal[newline + 1..]))
    }

    // 첫 줄이 "자료 해시 + 덮어쓴 파일 해시 하나 이상" 인지
    fn is_known(head: &[String]) -> bool {
        let is_digest = |f: &str| f.len() == DIGEST_LENGTH && f.bytes().all(|b| b.is_ascii_hexdigit());
        head.len() >= 2
            && is_digest(&head[0])
            && head[1..].iter().all(|f| f == NO_FILE || f == NO_DIGEST || is_digest(f))
    }

    // 반영할 자료를 돌려준다. 온전하고, 지금 config.json 위에 쓰인 것이고, JSON 일 때만이다.
    fn fits<'a>(head: &[String], data: &'a [u8], config: Option<&[u8]>) -> Option<&'a [u8]> {
        let current = config.map_or(NO_FILE.into(), sha256_hex);
        (head[0] == sha256_hex(data) && head[1..].contains(&current) && JsonEntries::parse(data).is_ok())
            .then_some(data)
    }
}
