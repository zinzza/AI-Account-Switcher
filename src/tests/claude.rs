//! 임시 폴더에 만든 가짜 Claude 데이터 폴더만 쓴다.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use time::OffsetDateTime;
use time::macros::datetime;

use super::{TempDir, read};
use crate::account_store::Account;
use crate::claude_desktop::{AUTH_KEYS, ClaudeFiles, JsonEntries, crypto};
use crate::claude_processes::{app_id_from_path, is_desktop_app};
use crate::claude_store::{ClaudeProfile, ClaudeStore};
use crate::error::Error;
use crate::http::Response;
use crate::usage::{self, UsageMonitor, UsageState};
use crate::util::{self, sha256_hex};

const UUID_A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const UUID_B: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const LATER: OffsetDateTime = datetime!(2027-01-20 0:00 UTC);
const KEY: [u8; 32] = [7; 32];

fn unix_ms(at: OffsetDateTime) -> i64 {
    at.unix_timestamp() * 1000
}

fn profile(uuid: &str, email: &str, plan: &str) -> ClaudeProfile {
    ClaudeProfile { uuid: uuid.into(), email: Some(email.into()), name: None, plan: Some(plan.into()) }
}

fn token_cache_until(uuid: &str, token: &str, expires_at: OffsetDateTime) -> String {
    let far = unix_ms(LATER + time::Duration::days(9));
    let plain = format!(
        r#"{{
          "acct:{uuid}|client:org:aud:user:inference": {{ "token": "wrong-scope", "expiresAt": {far} }},
          "acct:{uuid}|client:org:aud:user:inference user:profile": {{ "token": "{token}", "expiresAt": {} }},
          "acct:someone-else|client:org:aud:user:profile": {{ "token": "other-account", "expiresAt": {far} }}
        }}"#,
        unix_ms(expires_at)
    );
    let nonce = [3u8; crypto::NONCE_SIZE];
    let locked = Aes256Gcm::new_from_slice(&KEY)
        .unwrap()
        .encrypt(&Nonce::try_from(&nonce[..]).unwrap(), plain.as_bytes())
        .unwrap();
    BASE64.encode([crypto::VALUE_HEADER, &nonce, &locked].concat())
}

fn token_cache(uuid: &str, token: &str) -> String {
    token_cache_until(uuid, token, LATER)
}

// Claude 가 쓰는 모양(탭 들여쓰기, 끝 줄바꿈 없음)의 config.json
fn config(uuid: &str, token_cache: Option<&str>) -> String {
    let mut lines = vec![
        "\t\"locale\": \"ko-KR\"".to_owned(),
        "\t\"bootFrameLayout\": {\n\t\t\"width\": 1280,\n\t\t\"sidebar\": [\n\t\t\t1,\n\t\t\t2.50\n\t\t]\n\t}".into(),
        format!("\t\"lastKnownAccountUuid\": \"{uuid}\""),
    ];
    if let Some(cache) = token_cache {
        lines.push(format!("\t\"oauth:tokenCache\": \"old-{uuid}\""));
        lines.push(format!("\t\"oauth:tokenCacheV2\": \"{cache}\""));
    }
    lines.push("\t\"updaterAppliedTimes\": 3".into());
    format!("{{\n{}\n}}", lines.join(",\n"))
}

struct Fixture {
    root: TempDir,
    files: ClaudeFiles,
    store: ClaudeStore,
}

fn closed() -> bool {
    true
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new();
        root.make("claude-app/Network");
        let files = ClaudeFiles { dir: root.path("claude-app") };

        // Claude 와 같은 방식으로, Windows 사용자 계정으로 잠근 열쇠를 Local State 에 둔다
        let locked = util::protect(&KEY, &[]).unwrap();
        let blob = BASE64.encode([crypto::KEY_HEADER, &locked].concat());
        let state = format!(r#"{{"os_crypt":{{"audit_enabled":true,"encrypted_key":"{blob}"}}}}"#);
        fs::write(files.local_state_path(), state).unwrap();

        let located = files.clone();
        let store = ClaudeStore::new(&root.path("data"), move || Some(located.clone())).unwrap();
        Fixture { root, files, store }
    }

    fn sign_in(&self, uuid: &str, token: &str, cookies: &str) {
        self.write_config(&config(uuid, Some(&token_cache(uuid, token))));
        let [main, journal] = self.files.cookie_paths();
        fs::write(main, cookies).unwrap();
        fs::write(journal, "").unwrap();
    }

    fn write_config(&self, text: &str) {
        fs::write(self.files.config_path(), text).unwrap();
    }

    fn live_config(&self) -> String {
        read(self.files.config_path())
    }

    fn entries(&self) -> JsonEntries {
        JsonEntries::parse(self.live_config().as_bytes()).unwrap()
    }

    fn live_cookies(&self) -> String {
        read(&self.files.cookie_paths()[0])
    }

    // A 로 로그인해 등록하고, 로그인 화면으로 보낸 뒤 B 로 로그인해 등록한다
    fn register_two(&self) -> (Account, Account) {
        self.sign_in(UUID_A, "token-a", "cookies-a");
        let a = self.store.register(UUID_A, Some(&profile(UUID_A, "a@example.com", "Max")), None).unwrap();
        self.store.clear_login(&closed).unwrap();
        self.sign_in(UUID_B, "token-b", "cookies-b");
        let b = self.store.register(UUID_B, Some(&profile(UUID_B, "b@example.com", "Pro")), None).unwrap();
        (a, b)
    }

    fn token(&self, account: &Account) -> Option<String> {
        self.store.bearer(account).map(|b| b.token)
    }

    fn write_journal(&self, data: &str, written_over: &str) {
        let text = format!("{} {written_over} .\n{data}", sha256_hex(data.as_bytes()));
        fs::write(self.files.journal_path(), text).unwrap();
    }

    fn saved_config(&self, account: &Account) -> std::path::PathBuf {
        self.store.data_dir().join("accounts").join(&account.id).join("config.json")
    }
}

// ───────────── config.json 다루기 ─────────────

#[test]
fn json_entries_write_back_the_same_bytes() {
    let text = config(UUID_A, Some("cache-value"));
    assert_eq!(JsonEntries::parse(text.as_bytes()).unwrap().to_bytes(), text.as_bytes());
}

#[test]
fn json_entries_change_only_the_touched_entries() {
    let text = config(UUID_A, Some("cache-value"));
    let mut entries = JsonEntries::parse(text.as_bytes()).unwrap();
    entries.set("lastKnownAccountUuid", &format!("\"{UUID_B}\""));
    entries.remove("oauth:tokenCache");

    let expected = text.replace(&format!("\t\"oauth:tokenCache\": \"old-{UUID_A}\",\n"), "").replace(UUID_A, UUID_B);
    assert_eq!(String::from_utf8(entries.to_bytes()).unwrap(), expected);
}

#[test]
fn json_entries_skip_a_leading_byte_order_mark() {
    assert_eq!(JsonEntries::parse(b"\xEF\xBB\xBF{\"a\": 1}").unwrap().raw("a"), Some("1"));
}

#[test]
fn json_entries_keep_names_and_values_as_written() {
    let text = "{\n\t\"한글 \\\"이름\\\"\": \"\\u00e9 \\/ 값\",\n\t\"큰 수\": 12345678901234567890.10\n}";
    assert_eq!(String::from_utf8(JsonEntries::parse(text.as_bytes()).unwrap().to_bytes()).unwrap(), text);
    assert!(JsonEntries::parse(b"[]").is_err());
}

#[test]
fn newest_picks_the_folder_whose_config_was_written_last() {
    let f = Fixture::new();
    let (old, empty) = (f.root.make("old"), f.root.make("empty"));
    let file = fs::File::create(old.join("config.json")).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(3 * 86400)).unwrap();
    f.write_config("{}");

    assert_eq!(ClaudeFiles::newest(&[old, empty.clone(), f.files.dir.clone()]), Some(f.files.clone()));
    assert_eq!(ClaudeFiles::newest(&[empty, f.root.path("missing")]), None);
}

// ───────────── 토큰 풀기 ─────────────

#[test]
fn token_is_unlocked_with_the_key_from_local_state() {
    let f = Fixture::new();
    let key = crypto::load_key(&f.files.local_state_path()).unwrap();
    let plain = crypto::decrypt(&key, &token_cache(UUID_A, "token-a")).unwrap();
    let bearer = crypto::pick_token(&plain, UUID_A).unwrap();
    assert_eq!(bearer.token, "token-a");
    assert_eq!(bearer.expires_at, Some(LATER));
}

#[test]
fn pick_token_ignores_other_accounts() {
    let plain = crypto::decrypt(&KEY, &token_cache(UUID_A, "token-a")).unwrap();
    assert!(crypto::pick_token(&plain, UUID_B).is_none());
}

#[test]
fn decrypt_rejects_a_value_changed_after_locking() {
    let mut bytes = BASE64.decode(token_cache(UUID_A, "token-a")).unwrap();
    *bytes.last_mut().unwrap() ^= 0xFF;
    assert!(matches!(crypto::decrypt(&KEY, &BASE64.encode(bytes)), Err(Error::Crypto(_))));
}

// ───────────── 지금 로그인 ─────────────

#[test]
fn current_is_empty_without_a_token_cache() {
    let f = Fixture::new();
    f.write_config(&config(UUID_A, None));
    assert_eq!(f.store.current(), (None, None));
}

#[test]
fn current_follows_the_config_file() {
    let f = Fixture::new();
    f.sign_in(UUID_A, "token-a", "cookies-a");
    let a = f.store.register(UUID_A, None, Some("회사")).unwrap();
    assert_eq!(f.store.current(), (Some(UUID_A.into()), Some(a)));

    f.sign_in(UUID_B, "token-b-longer", "cookies-b");
    assert_eq!(f.store.current(), (Some(UUID_B.into()), None));
}

#[test]
fn register_names_the_account_by_email_and_keeps_names_apart() {
    let f = Fixture::new();
    let first = f.store.register(UUID_A, Some(&profile(UUID_A, "same@example.com", "Max")), None).unwrap();
    let second = f.store.register(UUID_B, Some(&profile(UUID_B, "same@example.com", "Pro")), None).unwrap();
    let third = f.store.register("cccccccc-0000-4000-8000-000000000003", None, None).unwrap();
    assert_eq!(first.name, "same@example.com");
    assert_eq!(second.name, "same@example.com (Pro)");
    assert_eq!(third.name, "Claude 계정 cccccccc");
}

// ───────────── 전환 ─────────────

#[test]
fn switch_swaps_the_sign_in_and_leaves_other_settings_alone() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    let cache_b = f.entries().string("oauth:tokenCacheV2");

    f.store.switch(&a.id, &closed).unwrap();

    let config = f.entries();
    assert_eq!(config.string("lastKnownAccountUuid").as_deref(), Some(UUID_A));
    assert_eq!(config.string("oauth:tokenCache"), Some(format!("old-{UUID_A}")));
    assert_eq!(f.token(&a).as_deref(), Some("token-a"));
    assert_eq!(f.live_cookies(), "cookies-a");
    assert_eq!(config.raw("locale"), Some("\"ko-KR\""));
    assert_eq!(config.raw("updaterAppliedTimes"), Some("3"));
    assert_eq!(f.store.current().1.unwrap().id, a.id);

    // 떠난 계정의 로그인은 보관돼 있어 되돌아갈 수 있다
    f.store.switch(&b.id, &closed).unwrap();
    assert_eq!(f.entries().string("oauth:tokenCacheV2"), cache_b);
    assert_eq!(f.live_cookies(), "cookies-b");
}

#[test]
fn switch_keeps_the_latest_tokens_of_the_account_it_leaves() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    f.store.switch(&a.id, &closed).unwrap();

    // Claude 가 A 로 도는 동안 토큰과 쿠키를 새로 받았다
    f.sign_in(UUID_A, "token-a-renewed", "cookies-a-renewed");
    f.store.switch(&b.id, &closed).unwrap();
    f.store.switch(&a.id, &closed).unwrap();

    assert_eq!(f.token(&a).as_deref(), Some("token-a-renewed"));
    assert_eq!(f.live_cookies(), "cookies-a-renewed");
}

#[test]
fn switch_registers_an_unknown_account_before_leaving_it() {
    let f = Fixture::new();
    f.sign_in(UUID_A, "token-a", "cookies-a");
    let a = f.store.register(UUID_A, None, Some("A")).unwrap();
    f.store.clear_login(&closed).unwrap();
    f.sign_in(UUID_B, "token-b", "cookies-b");
    *f.store.seen_profile.borrow_mut() = Some(profile(UUID_B, "b@example.com", "Pro"));

    f.store.switch(&a.id, &closed).unwrap();

    let b = f.store.accounts().into_iter().find(|x| x.identity == UUID_B).unwrap();
    assert_eq!(b.name, "b@example.com");
    f.store.switch(&b.id, &closed).unwrap();
    assert_eq!(f.live_cookies(), "cookies-b");
}

#[test]
fn switch_to_the_signed_in_account_changes_nothing() {
    let f = Fixture::new();
    let (_, b) = f.register_two();
    let before = f.live_config();
    f.store.switch(&b.id, &closed).unwrap();
    assert_eq!(f.live_config(), before);
}

#[test]
fn prepare_switch_refuses_an_account_without_a_saved_sign_in() {
    let f = Fixture::new();
    f.sign_in(UUID_A, "token-a", "cookies-a");
    f.store.register(UUID_A, None, Some("A")).unwrap();
    let b = f.store.register(UUID_B, None, Some("B")).unwrap();
    let error = f.store.prepare_switch(&b.id).unwrap_err();
    assert!(matches!(&error, Error::Refused(text) if text.contains("보관된 로그인 정보가 없습니다")));
}

#[test]
fn clear_login_saves_the_sign_in_and_removes_it_from_claude() {
    let f = Fixture::new();
    f.sign_in(UUID_A, "token-a", "cookies-a");
    let a = f.store.register(UUID_A, None, Some("A")).unwrap();

    f.store.clear_login(&closed).unwrap();

    let config = f.entries();
    assert!(AUTH_KEYS.iter().all(|key| config.raw(key).is_none()));
    assert_eq!(config.raw("locale"), Some("\"ko-KR\""));
    assert!(!f.files.cookie_paths()[0].exists());
    assert!(f.store.pending_add.get());
    assert_eq!(f.store.current().0, None);
    assert_eq!(f.token(&a).as_deref(), Some("token-a"));
}

// ───────────── 그만두기 · 되돌리기 ─────────────

#[test]
fn switch_is_called_off_when_claude_keeps_a_sign_in_entry_we_do_not_know() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let text = f
        .live_config()
        .replace("\t\"updaterAppliedTimes\"", "\t\"oauth:tokenCacheV3\": \"new\",\n\t\"updaterAppliedTimes\"");
    f.write_config(&text);

    let error = f.store.switch(&a.id, &closed).unwrap_err();
    assert!(matches!(&error, Error::Abort(text) if text.contains("oauth:tokenCacheV3")));
    assert_eq!(f.live_config(), text);
    assert_eq!(f.live_cookies(), "cookies-b");
}

#[test]
fn switch_is_called_off_when_claude_is_running_again() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let before = f.live_config();
    assert!(matches!(f.store.switch(&a.id, &|| false), Err(Error::Abort(_))));
    assert_eq!(f.live_config(), before);
    assert_eq!(f.live_cookies(), "cookies-b");
}

#[test]
fn failed_switch_puts_the_files_back() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let before = f.live_config();
    fs::write(f.saved_config(&a), "not json").unwrap();

    assert!(matches!(f.store.switch(&a.id, &closed), Err(Error::Json(_))));
    assert_eq!(f.live_config(), before);
    assert_eq!(f.live_cookies(), "cookies-b");
    assert_eq!(f.store.current().0.as_deref(), Some(UUID_B));
}

#[test]
fn backups_keep_only_the_latest_ten() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    for _ in 0..7 {
        f.store.switch(&a.id, &closed).unwrap();
        f.store.switch(&b.id, &closed).unwrap();
    }
    assert_eq!(util::sub_dirs(&f.store.data_dir().join("backups")).len(), 10);
}

#[test]
fn remove_deletes_the_saved_sign_in() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let dir = f.saved_config(&a).parent().map(Path::to_path_buf).unwrap();
    assert!(dir.is_dir());
    f.store.remove(&a.id).unwrap();
    assert!(!dir.exists());
    assert!(f.store.accounts().iter().all(|x| x.id != a.id));
}

// ───────────── 설정 저널 ─────────────

#[test]
fn journal_written_over_the_current_config_is_applied_before_the_switch() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let now = f.live_config();
    f.write_journal(&now.replace("ko-KR", "en-US"), &sha256_hex(now.as_bytes()));

    f.store.switch(&a.id, &closed).unwrap();

    assert_eq!(f.entries().raw("locale"), Some("\"en-US\""));
    assert_eq!(f.entries().string("lastKnownAccountUuid").as_deref(), Some(UUID_A));
    assert!(!f.files.journal_path().exists());
}

#[test]
fn journal_written_over_another_config_is_dropped() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    f.write_journal(&f.live_config().replace("ko-KR", "en-US"), &sha256_hex(b"something else"));

    f.store.switch(&a.id, &closed).unwrap();

    assert_eq!(f.entries().raw("locale"), Some("\"ko-KR\""));
    assert!(!f.files.journal_path().exists());
}

#[test]
fn journal_in_an_unknown_form_calls_the_switch_off() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let before = f.live_config();
    fs::write(f.files.journal_path(), "v2 header we do not know\n{}").unwrap();

    assert!(matches!(f.store.switch(&a.id, &closed), Err(Error::Abort(_))));
    assert_eq!(f.live_config(), before);
    assert!(f.files.journal_path().exists());
}

#[test]
fn journal_with_an_unknown_sign_in_entry_calls_the_switch_off() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let before = f.live_config();
    f.write_journal(r#"{"oauth:tokenCacheV3": "new"}"#, &sha256_hex(b"something else"));

    // Claude 를 끄기 전에 미리 가려낸다
    assert!(matches!(f.store.prepare_switch(&a.id), Err(Error::Abort(_))));
    assert_eq!(f.live_config(), before);
}

#[test]
fn failure_after_applying_the_journal_puts_the_journal_back_too() {
    let f = Fixture::new();
    let (a, _) = f.register_two();
    let before = f.live_config();
    f.write_journal(&before.replace("ko-KR", "en-US"), &sha256_hex(before.as_bytes()));
    let journal = read(f.files.journal_path());
    fs::write(f.saved_config(&a), "not json").unwrap();

    assert!(f.store.switch(&a.id, &closed).is_err());
    assert_eq!(f.live_config(), before);
    assert_eq!(read(f.files.journal_path()), journal);
}

// ───────────── 사용량 · 계정 정보 ─────────────

#[test]
fn bearer_reads_the_saved_sign_in_of_an_account_that_is_not_signed_in() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    assert_eq!(f.token(&a).as_deref(), Some("token-a"));
    assert_eq!(f.token(&b).as_deref(), Some("token-b"));
    assert_eq!(f.store.live_bearer(UUID_B).unwrap().token, "token-b");
    assert!(f.store.live_bearer(UUID_A).is_none());
}

#[test]
fn stamp_changes_when_claude_renews_the_tokens_of_the_signed_in_account() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    let (live, saved) = (f.store.stamp(&b), f.store.stamp(&a));
    f.sign_in(UUID_B, "token-b-renewed", "cookies-b");
    assert_ne!(f.store.stamp(&b), live);
    assert_eq!(f.store.stamp(&a), saved);
}

#[test]
fn usage_is_asked_with_each_accounts_own_token() {
    let f = Fixture::new();
    let (a, b) = f.register_two();
    let now = LATER - time::Duration::days(1);
    let monitor = UsageMonitor::new("claude", usage::parse_claude, None);
    let weekly = now + time::Duration::days(3);
    let body = format!(
        r#"{{"five_hour":{{"utilization":42.4,"resets_at":"2027-01-19T02:00:00.123456+00:00"}},
            "seven_day":{{"utilization":18,"resets_at":{}}},"limits":[]}}"#,
        weekly.unix_timestamp()
    );

    let (_, jobs) = monitor.plan(&f.store, Some(&b.id), false, now);
    assert_eq!(jobs.iter().map(|j| j.bearer.token.as_str()).collect::<Vec<_>>(), ["token-a", "token-b"]);
    for job in &jobs {
        monitor.apply(job, &Response { status: 200, body: Some(body.clone().into()), retry_after: None });
    }

    let read = monitor.get(&a.id).unwrap();
    assert_eq!(read.state, UsageState::Ok);
    let primary = read.primary.as_ref().unwrap();
    assert_eq!(primary.used_percent, 42.4);
    assert_eq!(primary.reset_at, Some(datetime!(2027-01-19 2:00:00.123456 UTC)));
    assert_eq!(read.secondary.as_ref().unwrap().reset_at, Some(weekly));
    assert!(usage::describe(Some(&read), now, true).unwrap().starts_with("5시간 42% ("));
    assert_eq!(usage::describe(Some(&read), now, false).unwrap(), "5시간 42%  ·  주간 18%");
}

#[test]
fn expired_token_is_not_sent() {
    let f = Fixture::new();
    let cache = token_cache_until(UUID_A, "token-a", LATER - time::Duration::days(30));
    f.write_config(&config(UUID_A, Some(&cache)));
    let a = f.store.register(UUID_A, None, Some("A")).unwrap();
    let monitor = UsageMonitor::new("claude", usage::parse_claude, None);

    let (changed, jobs) = monitor.plan(&f.store, Some(&a.id), false, LATER);
    assert!(changed && jobs.is_empty());
    assert_eq!(monitor.get(&a.id).unwrap().state, UsageState::Expired);
}

#[test]
fn profile_reads_the_plan() {
    for (json, plan) in [
        (
            r#"{"account":{"uuid":"u1","email":"a@example.com","display_name":"A"},"organization":{"organization_type":"claude_max"}}"#,
            Some("Max"),
        ),
        (
            r#"{"account":{"uuid":"u1","email":"a@example.com","has_claude_pro":true},"organization":{"organization_type":"other"}}"#,
            Some("Pro"),
        ),
        (r#"{"account":{"uuid":"u1","email":"a@example.com"}}"#, None),
    ] {
        let profile = ClaudeProfile::parse(json.as_bytes()).unwrap();
        assert_eq!(profile.uuid, "u1");
        assert_eq!(profile.email.as_deref(), Some("a@example.com"));
        assert_eq!(profile.plan.as_deref(), plan);
    }
}

#[test]
fn profile_without_an_account_is_not_a_profile() {
    assert_eq!(ClaudeProfile::parse(br#"{"error":"unauthorized"}"#), None);
    assert_eq!(ClaudeProfile::parse(b"not json"), None);
}

// ───────────── 실행 파일 ─────────────

#[test]
fn app_id_is_made_from_the_store_install_folder() {
    let store = r"C:\Program Files\WindowsApps\Claude_19.39161.1.0_x64__pzs8sxrjxfjjc\app\Claude.exe";
    assert_eq!(app_id_from_path(store).as_deref(), Some("Claude_pzs8sxrjxfjjc!Claude"));
    assert_eq!(app_id_from_path(r"C:\Users\me\AppData\Local\AnthropicClaude\claude.exe"), None);
}

#[test]
fn only_a_claude_exe_next_to_the_app_bundle_is_the_desktop_app() {
    let root = TempDir::new();
    fs::write(root.make("app/resources").join("app.asar"), "").unwrap();
    let exe = |name: &str| root.path(name).display().to_string();
    assert!(is_desktop_app(&exe("app/Claude.exe")));
    assert!(!is_desktop_app(&exe("claude-code/claude.exe")));
    assert!(!is_desktop_app(&exe("app/other.exe")));
}
