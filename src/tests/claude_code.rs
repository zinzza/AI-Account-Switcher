//! 임시 폴더에 만든 가짜 Claude Code 설정 폴더만 쓴다.

use std::fs;
use std::path::PathBuf;

use time::OffsetDateTime;
use time::macros::datetime;

use super::{TempDir, read};
use crate::account_store::Account;
use crate::claude_code::{ClaudeCodeFiles, ClaudeCodeStore};
use crate::claude_desktop::JsonEntries;
use crate::claude_processes::is_terminal_path;
use crate::claude_store::ClaudeProfile;
use crate::error::Error;

const UUID_A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const UUID_B: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const UUID_DESKTOP: &str = "dddddddd-0000-4000-8000-000000000009";
const LATER: OffsetDateTime = datetime!(2027-01-20 0:00 UTC);
const MCP_ONLY: &str = r#"{"mcpOAuth":{"plugin:x|1":{"serverName":"x","accessToken":"mcp-secret"}}}"#;

fn closed() -> bool {
    true
}

fn profile(uuid: &str, email: Option<&str>) -> ClaudeProfile {
    ClaudeProfile { uuid: uuid.into(), email: email.map(Into::into), name: None, plan: Some("Max".into()) }
}

// Claude Code 가 쓰는 모양(한 줄, 끝 줄바꿈 없음). MCP 토큰이 같은 파일에 있다.
fn credentials(access: &str, refresh: &str) -> String {
    format!(
        r#"{{"claudeAiOauth":{{"accessToken":"{access}","refreshToken":"{refresh}","expiresAt":{},"scopes":["user:inference","user:profile"],"subscriptionType":"max"}},{}"#,
        LATER.unix_timestamp() * 1000,
        &MCP_ONLY[1..]
    )
}

// Claude Code 가 쓰는 모양(두 칸 들여쓰기, 끝 줄바꿈 없음)의 .claude.json
fn config(uuid: Option<&str>, startups: i32) -> String {
    let mut lines = vec![format!("  \"numStartups\": {startups}")];
    if let Some(uuid) = uuid {
        lines.push(format!(
            "  \"oauthAccount\": {{\n    \"accountUuid\": \"{uuid}\",\n    \"emailAddress\": \"{}@example.com\"\n  }}",
            &uuid[..1]
        ));
    }
    lines.push("  \"projects\": {\n    \"C:/work\": {\n      \"allowedTools\": []\n    }\n  }".into());
    format!("{{\n{}\n}}", lines.join(",\n"))
}

struct Fixture {
    root: TempDir,
    files: ClaudeCodeFiles,
    store: ClaudeCodeStore,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new();
        let files = ClaudeCodeFiles { dir: root.make(".claude"), config_path: root.path(".claude.json") };
        let store = open(&root, &files);
        Fixture { root, files, store }
    }

    fn write_credentials(&self, access: &str, refresh: &str) {
        fs::write(self.files.credentials_path(), credentials(access, refresh)).unwrap();
    }

    fn write_config(&self, text: &str) {
        fs::write(&self.files.config_path, text).unwrap();
    }

    fn live_stamp(&self) -> String {
        self.store.current().login.unwrap().stamp()
    }

    // 로그인하고, 서버가 누구인지 알려 준 것까지 흉내 낸다
    fn sign_in(&self, uuid: &str, access: &str, refresh: &str) -> Account {
        self.write_credentials(access, refresh);
        self.write_config(&config(Some(uuid), 48));
        let profile = profile(uuid, Some(&format!("{}@example.com", &uuid[..1])));
        self.store.identify(&self.live_stamp(), &profile).unwrap();
        self.store.register(uuid, Some(&profile), None).unwrap()
    }

    fn register_two(&self) -> (Account, Account) {
        let a = self.sign_in(UUID_A, "access-a", "refresh-a");
        self.store.clear_login(&closed).unwrap();
        self.store.pending_add.set(false);
        (a, self.sign_in(UUID_B, "access-b", "refresh-b"))
    }

    fn credentials(&self) -> String {
        read(self.files.credentials_path())
    }

    fn config(&self) -> String {
        read(&self.files.config_path)
    }

    fn current_id(&self) -> Option<String> {
        self.store.current().account.map(|a| a.id)
    }

    fn token(&self, account: &Account) -> Option<String> {
        self.store.bearer(account).map(|b| b.token)
    }

    fn saved(&self, account: &Account) -> PathBuf {
        self.store.data_dir().join("accounts").join(&account.id).join("login.bin")
    }
}

fn open(root: &TempDir, files: &ClaudeCodeFiles) -> ClaudeCodeStore {
    let files = files.clone();
    ClaudeCodeStore::new(&root.path("data"), move || Some(files.clone())).unwrap()
}

#[test]
fn json_entries_write_the_file_back_in_its_own_style() {
    for text in [
        "{\n  \"a\": 1,\n  \"b\": {\n    \"c\": [\n      1\n    ]\n  }\n}",
        r#"{"a":1,"b":{"c":[1]}}"#,
        "{\n\t\"a\": 1,\n\t\"b\": \"x\"\n}",
    ] {
        let written = JsonEntries::parse_keeping_style(text.as_bytes()).unwrap().to_bytes();
        assert_eq!(String::from_utf8(written).unwrap(), text);
    }
}

// ───────────── 지금 로그인 ─────────────

#[test]
fn signed_out_file_is_no_login() {
    let f = Fixture::new();
    assert!(!f.store.is_installed());

    // Claude Code 는 로그아웃하면 항목을 지우지 않고 토큰만 비운다
    f.write_credentials("", "");
    assert!(f.store.is_installed());
    let current = f.store.current();
    assert!(current.login.is_none() && current.uuid.is_none() && current.account.is_none());
}

#[test]
fn login_is_nobodys_until_the_server_names_it() {
    let f = Fixture::new();
    f.write_credentials("access-a", "refresh-a");
    f.write_config(&config(Some(UUID_A), 48));

    // 파일의 계정 표시는 데스크톱 앱도 고쳐 쓰므로 믿지 않는다
    let current = f.store.current();
    assert!(current.login.is_some() && current.uuid.is_none() && current.account.is_none());
    assert!(matches!(f.store.prepare_change(), Err(Error::Refused(_))));
    assert!(matches!(f.store.clear_login(&closed), Err(Error::Refused(_))));
    assert!(f.credentials().contains("access-a"));

    f.store.identify(&f.live_stamp(), &profile(UUID_A, Some("a@example.com"))).unwrap();

    assert_eq!(f.store.current().uuid.as_deref(), Some(UUID_A));
    assert_eq!(f.current_id(), None);
    let registered = f.store.register(UUID_A, f.store.seen(UUID_A).as_ref(), None).unwrap();
    assert_eq!(registered.name, "a@example.com");
    assert_eq!(f.current_id(), Some(registered.id));
}

#[test]
fn answer_for_an_older_login_is_dropped() {
    let f = Fixture::new();
    f.write_credentials("access-a", "refresh-a");
    let old = f.live_stamp();
    f.write_credentials("access-b", "refresh-b-longer");
    f.store.identify(&old, &profile(UUID_A, None)).unwrap();
    assert_eq!(f.store.current().uuid, None);
}

#[test]
fn same_login_is_still_known_after_claude_code_renews_the_token() {
    let f = Fixture::new();
    let a = f.sign_in(UUID_A, "access-a", "refresh-a");
    let before = f.store.stamp(&a);
    f.write_credentials("access-a-renewed", "refresh-a");
    assert_eq!(f.current_id(), Some(a.id.clone()));
    assert_eq!(f.token(&a).as_deref(), Some("access-a-renewed"));
    assert_ne!(f.store.stamp(&a), before);
}

// ───────────── 전환 ─────────────

#[test]
fn add_account_keeps_the_login_and_clears_only_the_login_entries() {
    let f = Fixture::new();
    let a = f.sign_in(UUID_A, "access-a", "refresh-a");
    f.store.clear_login(&closed).unwrap();
    assert!(f.store.pending_add.get());
    assert_eq!(f.credentials(), MCP_ONLY);
    assert_eq!(f.config(), config(None, 48));
    assert!(f.store.current().login.is_none());
    assert_eq!(f.token(&a).as_deref(), Some("access-a"));
}

#[test]
fn switch_swaps_the_login_and_leaves_the_rest_of_both_files() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    f.write_config(&config(Some(UUID_B), 77));

    f.store.switch(&a.id, &closed).unwrap();
    assert_eq!(f.credentials(), credentials("access-a", "refresh-a"));
    assert_eq!(f.config(), config(Some(UUID_A), 77));
    assert_eq!(f.current_id(), Some(a.id));

    f.store.switch(&b.id, &closed).unwrap();
    assert_eq!(f.credentials(), credentials("access-b", "refresh-b"));
    assert_eq!(f.config(), config(Some(UUID_B), 77));
    assert_eq!(f.current_id(), Some(b.id));
}

#[test]
fn switch_keeps_the_token_claude_code_renewed_last() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    f.write_credentials("access-b-renewed", "refresh-b-rotated");
    f.store.identify(&f.live_stamp(), &profile(UUID_B, None)).unwrap();
    f.store.switch(&a.id, &closed).unwrap();
    f.store.switch(&b.id, &closed).unwrap();
    assert_eq!(f.credentials(), credentials("access-b-renewed", "refresh-b-rotated"));
}

#[test]
fn account_info_written_by_the_desktop_app_is_not_kept_as_this_accounts() {
    let f = Fixture::new();
    let (a, b) = f.register_two();

    // 데스크톱 앱의 Code 탭이 자기 계정으로 고쳐 쓴 상태
    f.write_config(&config(Some(UUID_DESKTOP), 48));
    f.store.switch(&a.id, &closed).unwrap();
    assert_eq!(f.config(), config(Some(UUID_A), 48));

    // B 의 표시는 보관된 적이 없으므로 지워서 Claude Code 가 다시 받게 한다
    f.write_config(&config(Some(UUID_DESKTOP), 48));
    f.store.switch(&b.id, &closed).unwrap();
    assert_eq!(f.config(), config(None, 48));
    assert_eq!(f.current_id(), Some(b.id));
}

#[test]
fn switch_is_called_off_while_claude_code_runs() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    assert!(matches!(f.store.switch(&a.id, &|| false), Err(Error::Refused(_))));
    assert_eq!(f.credentials(), credentials("access-b", "refresh-b"));
    assert_eq!(f.current_id(), Some(b.id));
}

#[test]
fn switch_to_an_account_without_a_saved_login_is_refused_before_anything_closes() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    fs::remove_file(f.saved(&a)).unwrap();
    assert!(matches!(f.store.prepare_switch(&a.id), Err(Error::Refused(_))));
    assert!(matches!(f.store.switch(&a.id, &closed), Err(Error::Refused(_))));
    assert_eq!(f.credentials(), credentials("access-b", "refresh-b"));
}

#[test]
fn failed_switch_puts_the_login_back() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    f.write_config("{ 쓰다 만 파일");
    assert!(matches!(f.store.switch(&a.id, &closed), Err(Error::Json(_))));
    assert_eq!(f.credentials(), credentials("access-b", "refresh-b"));
    assert_eq!(f.current_id(), Some(b.id));
}

#[test]
fn missing_config_file_is_not_created() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    fs::remove_file(&f.files.config_path).unwrap();
    f.store.switch(&a.id, &closed).unwrap();
    assert_eq!(f.credentials(), credentials("access-a", "refresh-a"));
    assert!(!f.files.config_path.exists());
}

// ───────────── 보관 ─────────────

#[test]
fn saved_login_is_locked_and_removed_with_the_account() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    let saved = f.saved(&a);
    assert!(!String::from_utf8_lossy(&fs::read(&saved).unwrap()).contains("refresh-a"));
    assert_eq!(f.token(&a).as_deref(), Some("access-a"));
    assert_eq!(f.token(&b).as_deref(), Some("access-b"));
    assert!(f.store.stamp(&a).starts_with("saved:"));
    assert!(f.store.stamp(&b).starts_with("live:"));

    f.store.remove(&a.id).unwrap();
    assert!(!saved.exists());
    assert_eq!(f.store.accounts().iter().map(|x| &x.id).collect::<Vec<_>>(), [&b.id]);
    assert_eq!(f.credentials(), credentials("access-b", "refresh-b"));
}

#[test]
fn list_and_known_login_survive_a_restart() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    let again = open(&f.root, &f.files);
    assert_eq!(again.accounts().into_iter().map(|x| x.name).collect::<Vec<_>>(), [a.name, b.name]);
    assert_eq!(again.current().account.unwrap().id, b.id);
}

#[test]
fn claude_code_started_by_the_desktop_app_is_not_a_terminal_one() {
    let root = TempDir::new();
    let data = root.path("Claude-Data").join("claude_x");
    let terminal = root.path("bin").join("claude.exe").display().to_string();
    let inside = data.join("claude-code").join("2.1.0").join("claude.exe").display().to_string();
    assert!(is_terminal_path(Some(&terminal), Some(&data)));
    assert!(is_terminal_path(Some(&terminal), None));
    assert!(!is_terminal_path(Some(&inside), Some(&data)));
    assert!(!is_terminal_path(None, Some(&data)));
}
