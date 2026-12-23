use std::fs;
use std::path::PathBuf;

use super::{Auth, TempDir, auth};
use crate::account_store::{AccountStore, SyncEvent};
use crate::auth_file;
use crate::codex_processes::{CodexKind, classify};
use crate::error::Error;

struct Fixture {
    root: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new();
        root.make("codex");
        Fixture { root }
    }

    fn store(&self) -> AccountStore {
        AccountStore::new(&self.root.path("codex"), &self.root.path("data")).unwrap()
    }

    fn auth_path(&self) -> PathBuf {
        self.root.path("codex").join("auth.json")
    }

    fn sign_in(&self, auth: Auth) -> Vec<u8> {
        let bytes = auth.bytes();
        fs::write(self.auth_path(), &bytes).unwrap();
        bytes
    }

    fn live(&self) -> Vec<u8> {
        fs::read(self.auth_path()).unwrap()
    }
}

#[test]
fn parse_reads_email_plan_and_identity() {
    let info = auth_file::parse(&Auth { plan: "team", ..auth("a@example.com", "acc-a") }.bytes()).unwrap();
    assert_eq!(info.email.as_deref(), Some("a@example.com"));
    assert_eq!(info.plan.as_deref(), Some("team"));
    assert_eq!(info.label, "a@example.com");

    // C# 버전이 목록에 적어 둔 값과 같아야 같은 계정으로 알아본다
    assert_eq!(info.identity, "chatgpt:user-a@example.com:acc-a");
}

#[test]
fn parse_separates_workspaces_of_same_user() {
    let personal = auth_file::parse(&auth("a@example.com", "acc-personal").bytes()).unwrap();
    let team = auth_file::parse(&auth("a@example.com", "acc-team").bytes()).unwrap();
    assert_ne!(personal.identity, team.identity);
}

#[test]
fn parse_keeps_identity_when_tokens_refresh() {
    let before = auth_file::parse(&auth("a@example.com", "acc-a").bytes()).unwrap();
    let after = auth_file::parse(&Auth { refresh: "refresh-2", ..auth("a@example.com", "acc-a") }.bytes()).unwrap();
    assert_eq!(before.identity, after.identity);
}

#[test]
fn parse_reads_api_key_login_without_exposing_key() {
    let info = auth_file::parse(br#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-test-abcdwxyz"}"#).unwrap();
    assert!(info.identity.starts_with("apikey:"));
    assert!(!format!("{}{}", info.identity, info.label).contains("sk-test-abcd"));
}

#[test]
fn parse_returns_none_for_unknown_content() {
    for text in ["", "not json", "[]", r#"{"tokens":{}}"#] {
        assert_eq!(auth_file::parse(text.as_bytes()), None, "{text}");
    }
}

#[test]
fn register_without_login_is_refused() {
    assert!(matches!(Fixture::new().store().register_current(None), Err(Error::Refused(_))));
}

#[test]
fn register_stores_encrypted_copy() {
    let f = Fixture::new();
    f.sign_in(Auth { refresh: "secret-refresh-token", ..auth("a@example.com", "acc-a") });
    let store = f.store();

    let account = store.register_current(Some("회사")).unwrap();

    assert_eq!(account.name, "회사");
    assert_eq!(store.current().1, Some(account.clone()));
    let blob = f.root.path("data").join("accounts").join(format!("{}.bin", account.id));
    for file in [blob, f.root.path("data").join("accounts.json")] {
        assert!(!String::from_utf8_lossy(&fs::read(file).unwrap()).contains("secret-refresh-token"));
    }
}

#[test]
fn register_twice_keeps_one_account() {
    let f = Fixture::new();
    f.sign_in(auth("a@example.com", "acc-a"));
    let store = f.store();
    store.register_current(None).unwrap();
    store.register_current(None).unwrap();
    assert_eq!(store.accounts().len(), 1);
}

#[test]
fn switch_restores_exact_login_file() {
    let f = Fixture::new();
    let store = f.store();
    let auth_a = f.sign_in(auth("a@example.com", "acc-a"));
    let a = store.register_current(None).unwrap();
    let auth_b = f.sign_in(auth("b@example.com", "acc-b"));
    let b = store.register_current(None).unwrap();

    store.switch(&a.id).unwrap();
    assert_eq!(f.live(), auth_a);
    assert_eq!(store.current().1.unwrap().id, a.id);

    store.switch(&b.id).unwrap();
    assert_eq!(f.live(), auth_b);
}

#[test]
fn switch_saves_refreshed_tokens_of_account_being_left() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-a"));
    let a = store.register_current(None).unwrap();
    f.sign_in(auth("b@example.com", "acc-b"));
    let b = store.register_current(None).unwrap();
    store.switch(&a.id).unwrap();

    // Codex 가 A 계정으로 도는 동안 토큰을 갱신했다
    let refreshed = f.sign_in(Auth { refresh: "refresh-2", ..auth("a@example.com", "acc-a") });
    store.switch(&b.id).unwrap();
    store.switch(&a.id).unwrap();
    assert_eq!(f.live(), refreshed);
}

#[test]
fn switch_registers_unknown_current_login_instead_of_losing_it() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-a"));
    let a = store.register_current(None).unwrap();
    let auth_c = f.sign_in(auth("c@example.com", "acc-c"));

    store.switch(&a.id).unwrap();

    assert_eq!(store.accounts().len(), 2);
    let c = store.accounts().into_iter().find(|x| x.email.as_deref() == Some("c@example.com")).unwrap();
    store.switch(&c.id).unwrap();
    assert_eq!(f.live(), auth_c);
}

#[test]
fn switch_without_current_login_still_works() {
    let f = Fixture::new();
    let store = f.store();
    let auth_a = f.sign_in(auth("a@example.com", "acc-a"));
    let a = store.register_current(None).unwrap();
    fs::remove_file(f.auth_path()).unwrap();

    store.switch(&a.id).unwrap();
    assert_eq!(f.live(), auth_a);
}

#[test]
fn switch_without_a_saved_copy_leaves_the_login_alone() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-a"));
    let a = store.register_current(None).unwrap();
    let auth_b = f.sign_in(auth("b@example.com", "acc-b"));
    fs::remove_file(f.root.path("data").join("accounts").join(format!("{}.bin", a.id))).unwrap();

    assert!(matches!(store.switch(&a.id), Err(Error::Refused(_))));
    assert_eq!(f.live(), auth_b);
}

#[test]
fn clear_login_then_new_login_is_registered_by_sync() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-a"));

    store.clear_login().unwrap();
    assert!(!f.auth_path().exists());
    assert_eq!(store.accounts().len(), 1);
    assert_eq!(store.sync().0, SyncEvent::None);

    f.sign_in(auth("b@example.com", "acc-b"));
    let (event, account) = store.sync();
    assert_eq!(event, SyncEvent::Added);
    assert_eq!(account.unwrap().email.as_deref(), Some("b@example.com"));
    assert_eq!(store.accounts().len(), 2);
    assert!(!store.pending_add.get());
}

#[test]
fn clear_login_then_same_account_login_reports_already_registered() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-a"));
    store.clear_login().unwrap();

    f.sign_in(Auth { refresh: "refresh-2", ..auth("a@example.com", "acc-a") });
    assert_eq!(store.sync().0, SyncEvent::AlreadyRegistered);
    assert_eq!(store.accounts().len(), 1);
}

#[test]
fn sync_does_not_register_unknown_login_on_its_own() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-a"));
    assert_eq!(store.sync().0, SyncEvent::None);
    assert!(store.accounts().is_empty());
}

#[test]
fn sync_saves_refreshed_tokens_of_registered_account() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-a"));
    let a = store.register_current(None).unwrap();
    let refreshed = f.sign_in(Auth { refresh: "refresh-2-longer", ..auth("a@example.com", "acc-a") });

    store.sync();
    fs::remove_file(f.auth_path()).unwrap();
    store.switch(&a.id).unwrap();
    assert_eq!(f.live(), refreshed);
}

#[test]
fn accounts_survive_restart() {
    let f = Fixture::new();
    let auth_a = f.sign_in(auth("a@example.com", "acc-a"));
    let id = f.store().register_current(Some("회사")).unwrap().id;
    fs::remove_file(f.auth_path()).unwrap();

    let reopened = f.store();
    reopened.switch(&id).unwrap();
    assert_eq!(reopened.accounts()[0].name, "회사");
    assert_eq!(f.live(), auth_a);
}

#[test]
fn list_written_by_the_csharp_version_is_read() {
    let f = Fixture::new();
    let data = f.root.make("data");
    fs::write(
        data.join("accounts.json"),
        r#"{
  "Accounts": [
    {
      "Id": "0f8fad5bd9cb469fa16570867728950e",
      "Name": "\uD68C\uC0AC",
      "Identity": "chatgpt:user-a@example.com:acc-a",
      "Email": "a@example.com",
      "Plan": null,
      "SavedAt": "2026-12-18T10:00:00.1234567+09:00"
    }
  ],
  "CodexAppId": "OpenAI.Codex_x!App"
}"#,
    )
    .unwrap();
    f.sign_in(auth("a@example.com", "acc-a"));

    let store = f.store();
    let account = store.current().1.unwrap();
    assert_eq!(account.name, "회사");
    assert_eq!(account.saved_at.nanosecond(), 123_456_700);
    assert_eq!(store.codex_app_id().as_deref(), Some("OpenAI.Codex_x!App"));
}

#[test]
fn broken_list_is_kept_aside() {
    let f = Fixture::new();
    let data = f.root.make("data");
    fs::write(data.join("accounts.json"), "{ broken").unwrap();
    assert!(f.store().accounts().is_empty());
    assert_eq!(super::read(data.join("accounts.broken.json")), "{ broken");
}

#[test]
fn rename_and_remove_leave_current_login_untouched() {
    let f = Fixture::new();
    let auth_a = f.sign_in(auth("a@example.com", "acc-a"));
    let store = f.store();
    let a = store.register_current(None).unwrap();

    store.rename(&a.id, "  개인  ").unwrap();
    assert_eq!(store.accounts()[0].name, "개인");
    assert!(store.rename(&a.id, "  ").is_err());

    store.remove(&a.id).unwrap();
    assert!(store.accounts().is_empty());
    assert_eq!(fs::read_dir(f.root.path("data").join("accounts")).unwrap().count(), 0);
    assert_eq!(f.live(), auth_a);
}

#[test]
fn same_email_in_two_workspaces_gets_distinct_names() {
    let f = Fixture::new();
    let store = f.store();
    f.sign_in(auth("a@example.com", "acc-personal"));
    store.register_current(None).unwrap();
    f.sign_in(Auth { plan: "team", ..auth("a@example.com", "acc-team") });
    store.register_current(None).unwrap();

    let names: Vec<_> = store.accounts().into_iter().map(|a| a.name).collect();
    assert_eq!(names, ["a@example.com", "a@example.com (team)"]);
}

#[test]
fn classify_recognizes_codex_processes_only() {
    for (path, expected) in [
        (
            r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1212.5555.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe",
            CodexKind::DesktopApp,
        ),
        (
            r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1212.5555.0_x64__2p2nqsd0c76g0\app\resources\codex.exe",
            CodexKind::DesktopChild,
        ),
        (
            r"C:\Program Files\WindowsApps\OpenAI.CodexPrimaryRuntime.v26-1215-218-0_26.1215.218.0_x64__3k8sg7r9htsxt\dependencies\node\bin\node.exe",
            CodexKind::DesktopChild,
        ),
        (r"C:\Users\someone\AppData\Local\Programs\OpenAI\Codex\bin\codex.exe", CodexKind::Cli),
        (
            r"C:\Program Files\WindowsApps\OpenAI.ChatGPT-Desktop_1.2025.0_x64__2p2nqsd0c76g0\app\ChatGPT.exe",
            CodexKind::None,
        ),
        (r"D:\tools\AIAccountSwitcher.exe", CodexKind::None),
        (r"C:\Program Files\nodejs\node.exe", CodexKind::None),
    ] {
        assert_eq!(classify(path), expected, "{path}");
    }
}
