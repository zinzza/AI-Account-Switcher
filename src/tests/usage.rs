//! 가짜 응답과 가짜 시계만 쓴다. 서버에 묻지 않는다.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration as StdDuration;

use time::macros::datetime;
use time::{Duration, OffsetDateTime};

use super::{Auth, TempDir, auth, read};
use crate::account_store::{Account, AccountStore};
use crate::auth_file;
use crate::http::Response;
use crate::usage::*;
use crate::util;

const START: OffsetDateTime = datetime!(2026-12-18 10:00 +9);

fn ok(primary: i32, secondary: i32) -> Response {
    let body = format!(
        r#"{{"plan_type":"plus","rate_limit":{{"allowed":true,
            "primary_window":{{"used_percent":{primary},"limit_window_seconds":18000,"reset_after_seconds":3600,"reset_at":{}}},
            "secondary_window":{{"used_percent":{secondary},"limit_window_seconds":604800,"reset_at":{}}}}}}}"#,
        (START + Duration::HOUR).unix_timestamp(),
        (START + Duration::days(3)).unix_timestamp()
    );
    Response { status: 200, body: Some(body.into()), retry_after: None }
}

fn status(status: u32) -> Response {
    Response { status, ..Response::default() }
}

fn hhmm(at: OffsetDateTime) -> String {
    let at = util::to_local(at);
    format!("{:02}:{:02}", at.hour(), at.minute())
}

fn month_day(at: OffsetDateTime) -> String {
    let local = util::to_local(at);
    format!("{}/{} {}", local.month() as u8, local.day(), hhmm(at))
}

fn window(used_percent: f64, window_seconds: i64, reset_at: OffsetDateTime, name: Option<&str>) -> UsageWindow {
    UsageWindow { used_percent, window_seconds, reset_at: Some(reset_at), name: name.map(Into::into) }
}

fn snapshot(primary: Option<UsageWindow>, secondary: Option<UsageWindow>) -> UsageSnapshot {
    UsageSnapshot { primary, secondary, ..UsageSnapshot::empty(UsageState::Ok, START) }
}

struct Fixture {
    root: TempDir,
    store: AccountStore,
    calls: RefCell<Vec<(Option<String>, String)>>,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new();
        let store = AccountStore::new(&root.make("codex"), &root.path("data")).unwrap();
        Fixture { root, store, calls: RefCell::default() }
    }

    fn register(&self, auth: Auth) -> Account {
        fs::write(self.store.auth_path(), auth.bytes()).unwrap();
        self.store.register_current(None).unwrap()
    }

    fn a(&self) -> Account {
        self.register(auth("a@example.com", "acc-a"))
    }

    fn b(&self) -> Account {
        self.register(auth("b@example.com", "acc-b"))
    }

    fn cache_path(&self) -> PathBuf {
        self.root.path("data").join("usage.json")
    }

    // 묻고 답하는 한 차례를 그 자리에서 끝낸다
    fn refresh(
        &self,
        m: &UsageMonitor,
        active: Option<&Account>,
        force: bool,
        at: OffsetDateTime,
        answer: &Response,
    ) -> bool {
        let (mut changed, jobs) = m.plan(&self.store, active.map(|a| a.id.as_str()), force, at);
        for job in jobs {
            self.calls.borrow_mut().push((job.bearer.account_id.clone(), job.bearer.token.clone()));
            changed |= m.apply(&job, answer);
        }
        m.finish(&self.store);
        changed
    }

    fn asked(&self) -> Vec<String> {
        self.calls.take().into_iter().filter_map(|(id, _)| id).collect()
    }
}

fn monitor() -> UsageMonitor {
    UsageMonitor::new("codex", parse_codex, None)
}

fn used(m: &UsageMonitor, account: &Account) -> f64 {
    m.get(&account.id).unwrap().primary.unwrap().used_percent
}

// ───────────── 응답 해석 · 화면 글 ─────────────

#[test]
fn parse_reads_both_windows() {
    let windows = parse_codex(&ok(42, 17).body.unwrap(), START).unwrap();
    assert_eq!(windows.primary, Some(window(42.0, 18000, START + Duration::HOUR, None)));
    assert_eq!(windows.secondary.unwrap().used_percent, 17.0);
}

#[test]
fn parse_uses_remaining_seconds_when_reset_time_is_missing() {
    let json = br#"{"rate_limit":{"primary_window":{"used_percent":5,"limit_window_seconds":3600,"reset_after_seconds":120}}}"#;
    let windows = parse_codex(json, START).unwrap();
    assert_eq!(windows.primary.unwrap().reset_at, Some(START + Duration::seconds(120)));
    assert_eq!(windows.secondary, None);
}

#[test]
fn parse_accepts_response_without_limits() {
    assert_eq!(parse_codex(br#"{"plan_type":"enterprise","rate_limit":null}"#, START), Some(UsageWindows::default()));
    assert_eq!(describe(Some(&snapshot(None, None)), START, true).unwrap(), "사용량: 정보 없음");
}

#[test]
fn parse_returns_none_for_other_content() {
    for text in ["", "<html>blocked</html>", "[]"] {
        assert_eq!(parse_codex(text.as_bytes(), START), None);
        assert_eq!(parse_claude(text.as_bytes(), START), None);
    }
}

#[test]
fn parse_claude_leaves_out_a_limit_the_account_does_not_have() {
    let json = br#"{"five_hour":null,"seven_day":{"utilization":null,"resets_at":null}}"#;
    assert_eq!(parse_claude(json, START), Some(UsageWindows::default()));
}

#[test]
fn parse_claude_reads_the_limit_of_one_model() {
    let json = r#"{"five_hour":{"utilization":10,"resets_at":"2026-12-18T04:00:00Z"},
        "seven_day":{"utilization":28,"resets_at":"2026-12-20T01:00:00+00:00"},
        "limits":[
          {"kind":"session","group":"session","percent":10,"resets_at":"2026-12-18T04:00:00Z","scope":null},
          {"kind":"weekly_scoped","group":"weekly","percent":47,"percent_precise":46.9,"resets_at":"2026-12-20T01:00:00Z",
           "scope":{"model":{"id":null,"display_name":"Fable"},"surface":null}},
          {"kind":"weekly_scoped","group":"weekly","percent":5,"resets_at":null,"scope":{"model":null,"surface":"x"}}]}"#;
    let weekly = datetime!(2026-12-20 1:00 UTC);
    let windows = parse_claude(json.as_bytes(), START).unwrap();
    let fable = window(46.9, 7 * 24 * 3600, weekly, Some("Fable"));
    assert_eq!(windows.extra, Some(vec![fable.clone()]));

    // 초기화 시각이 주간 창과 같아 되풀이해 적지 않는다
    let mut read = UsageSnapshot { extra: windows.extra, ..snapshot(windows.primary, windows.secondary) };
    assert_eq!(describe(Some(&read), START, false).unwrap(), "5시간 10%  ·  주간 28%  ·  Fable 주간 47%");
    assert!(describe(Some(&read), START, true).unwrap().ends_with("초기화)  ·  Fable 주간 47%"));

    // 초기화 시각이 다르면 적는다
    read.extra = Some(vec![UsageWindow { reset_at: Some(weekly + Duration::DAY), ..fable }]);
    assert!(describe(Some(&read), START, true).unwrap().ends_with("초기화)"));
}

#[test]
fn label_names_window_by_length() {
    for (seconds, expected) in
        [(18000, "5시간"), (604800, "주간"), (3600, "1시간"), (86400, "24시간"), (2592000, "30일"), (0, "한도")]
    {
        assert_eq!(label(seconds), expected);
    }
}

#[test]
fn describe_shows_percent_and_reset_time() {
    let windows = parse_codex(&ok(42, 17).body.unwrap(), START).unwrap();
    let text = describe(Some(&snapshot(windows.primary, windows.secondary)), START, true).unwrap();
    let (today, later) = (hhmm(START + Duration::HOUR), month_day(START + Duration::days(3)));
    assert_eq!(text, format!("5시간 42% ({today} 초기화)  ·  주간 17% ({later} 초기화)"));
}

#[test]
fn describe_shows_zero_after_window_reset() {
    let read = snapshot(Some(window(42.0, 18000, START + Duration::HOUR, None)), None);
    assert_eq!(describe(Some(&read), START + Duration::hours(2), true).unwrap(), "5시간 0%");
}

#[test]
fn bars_list_every_window_with_its_reset_time() {
    let (today, later) = (START + Duration::HOUR, START + Duration::days(3));
    let week = 7 * 24 * 3600;
    let read = UsageSnapshot {
        extra: Some(vec![window(74.0, week, later, Some("Fable"))]),
        ..snapshot(Some(window(42.0, 18000, today, None)), Some(window(17.4, week, later, None)))
    };
    let bar = |label: &str, percent, reset| UsageBar { label: label.into(), percent, reset: Some(reset) };
    let expected =
        vec![bar("5시간", 42, hhmm(today)), bar("주간", 17, month_day(later)), bar("Fable 주간", 74, month_day(later))];
    assert_eq!(bars(Some(&read), START, None), (expected, None));

    // 초기화 시각이 지나면 0 에서 다시 시작한다
    let (after, _) = bars(Some(&read), START + Duration::hours(2), None);
    assert_eq!(after[0], UsageBar { label: "5시간".into(), percent: 0, reset: None });
}

#[test]
fn bars_say_why_there_is_nothing_to_draw() {
    let note = |state| bars(Some(&UsageSnapshot::empty(state, START)), START, None).1.unwrap();
    assert_eq!(bars(None, START, None), (vec![], None));
    assert_eq!(note(UsageState::Expired), "로그인 갱신 필요 (전환하면 갱신됩니다)");
    assert_eq!(note(UsageState::Failed), "사용량 조회 실패");
    assert_eq!(note(UsageState::Ok), "사용량 정보 없음");
}

#[test]
fn read_bearer_returns_token_account_and_expiry() {
    let expiry = START + Duration::days(10);
    let login = Auth { access_expiry: Some(expiry), ..auth("a@example.com", "acc-a") };
    let bearer = auth_file::read_bearer(&login.bytes()).unwrap();
    assert!(bearer.token.ends_with("access-a@example.com"));
    assert_eq!(bearer.account_id.as_deref(), Some("acc-a"));
    assert_eq!(bearer.expires_at, Some(expiry));
    assert!(auth_file::read_bearer(br#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-test"}"#).is_none());
}

// ───────────── 주기 조회 ─────────────

#[test]
fn refresh_asks_with_stored_login_of_each_account() {
    let f = Fixture::new();
    let (a, b, m) = (f.a(), f.b(), monitor());
    assert!(f.refresh(&m, Some(&b), false, START, &ok(42, 17)));
    let call = |id: &str, token: &str| (Some(id.to_owned()), token.to_owned());
    assert_eq!(f.calls.take(), [call("acc-a", "access-a@example.com"), call("acc-b", "access-b@example.com")]);
    assert_eq!(used(&m, &a), 42.0);
    assert_eq!(m.get(&b.id).unwrap().state, UsageState::Ok);
}

#[test]
fn refresh_asks_active_account_more_often_than_others() {
    let f = Fixture::new();
    let (a, _, m) = (f.a(), f.b(), monitor());
    let ask = |at| {
        f.refresh(&m, Some(&a), false, at, &ok(42, 17));
        f.asked()
    };
    ask(START);
    assert!(ask(START + ACTIVE_INTERVAL - Duration::SECOND).is_empty());
    assert_eq!(ask(START + ACTIVE_INTERVAL), ["acc-a"]);
    assert!(ask(START + IDLE_INTERVAL).contains(&"acc-b".to_owned()));
}

#[test]
fn refresh_with_force_asks_all_accounts_now() {
    let f = Fixture::new();
    let (a, _, m) = (f.a(), f.b(), monitor());
    f.refresh(&m, Some(&a), false, START, &ok(42, 17));
    f.asked();
    f.refresh(&m, Some(&a), true, START, &ok(42, 17));
    assert_eq!(f.asked().len(), 2);
}

#[test]
fn refresh_does_not_send_expired_token_until_the_login_is_renewed() {
    let f = Fixture::new();
    let login = |expiry| Auth { access_expiry: Some(expiry), ..auth("a@example.com", "acc-a") };
    let a = f.register(login(START - Duration::MINUTE));
    let m = monitor();
    f.refresh(&m, None, false, START, &ok(42, 17));
    f.refresh(&m, None, true, START + IDLE_INTERVAL, &ok(42, 17));
    assert!(f.asked().is_empty());
    let text = describe(m.get(&a.id).as_ref(), START, true).unwrap();
    assert_eq!(text, "사용량: 로그인 갱신 필요 (전환하면 갱신됩니다)");

    // Codex 가 그 계정의 토큰을 갱신했다
    f.register(login(START + Duration::days(10)));
    f.refresh(&m, Some(&a), false, START + IDLE_INTERVAL, &ok(42, 17));
    assert_eq!(f.asked().len(), 1);
    assert_eq!(m.get(&a.id).unwrap().state, UsageState::Ok);
}

#[test]
fn refresh_stops_asking_after_unauthorized() {
    let f = Fixture::new();
    let (a, m) = (f.a(), monitor());
    f.refresh(&m, Some(&a), false, START, &status(401));
    f.refresh(&m, Some(&a), true, START + IDLE_INTERVAL, &status(401));
    assert_eq!(f.asked().len(), 1);
    assert_eq!(m.get(&a.id).unwrap().state, UsageState::Expired);
}

#[test]
fn refresh_backs_off_when_server_says_too_many_requests() {
    let f = Fixture::new();
    let (a, m) = (f.a(), monitor());
    f.refresh(&m, Some(&a), false, START, &ok(42, 17));
    f.asked();
    let mut now = START + ACTIVE_INTERVAL;
    f.refresh(&m, Some(&a), false, now, &status(429));
    assert_eq!(f.asked().len(), 1);

    // 쉬는 동안은 직접 새로 고쳐도 묻지 않고, 받아 둔 값은 그대로 보인다
    now += FIRST_BACKOFF - Duration::SECOND;
    f.refresh(&m, Some(&a), true, now, &status(429));
    assert!(f.asked().is_empty());
    assert_eq!(used(&m, &a), 42.0);

    f.refresh(&m, Some(&a), false, now + Duration::SECOND, &ok(50, 20));
    assert_eq!(used(&m, &a), 50.0);
}

#[test]
fn backoff_doubles_up_to_the_limit() {
    let f = Fixture::new();
    let (a, m) = (f.a(), monitor());
    let mut now = START;
    for minutes in [5, 10, 20, 30, 30] {
        f.refresh(&m, Some(&a), false, now, &status(429));
        let retry = m.retry_at(&a.id).unwrap();
        assert_eq!(retry - now, Duration::minutes(minutes));
        now = retry;
    }
}

#[test]
fn server_wait_time_is_followed_only_when_it_is_longer() {
    // 0초를 알려 주는 서버를 그대로 믿으면 3초마다 다시 묻게 된다
    for (server, waited) in [(0, 5), (60, 60)] {
        let f = Fixture::new();
        let (a, m) = (f.a(), monitor());
        let busy = Response { retry_after: Some(StdDuration::from_secs(server * 60)), ..status(429) };
        f.refresh(&m, Some(&a), false, START, &busy);
        let retry = START + Duration::minutes(waited);
        f.refresh(&m, Some(&a), false, retry - Duration::SECOND, &busy);
        assert_eq!(f.asked().len(), 1);
        f.refresh(&m, Some(&a), false, retry, &busy);
        assert_eq!(f.asked().len(), 1);
    }
}

#[test]
fn card_says_when_it_asks_again_while_there_is_nothing_to_show() {
    let f = Fixture::new();
    let (a, m) = (f.a(), monitor());

    // 값이 없는 채로 거절당하면 화면을 다시 그리게 하고, 다시 묻는 시각을 알린다
    assert!(f.refresh(&m, Some(&a), false, START, &status(429)));
    assert_eq!(m.get(&a.id), None);
    let retry = START + FIRST_BACKOFF;
    assert_eq!(m.retry_at(&a.id), Some(retry));
    let note = format!("요청이 많아 {} 에 다시 조회합니다", hhmm(retry));
    assert_eq!(bars(None, START, m.retry_at(&a.id)), (vec![], Some(note)));

    // 값을 받으면 안내는 사라진다
    f.refresh(&m, Some(&a), false, retry, &ok(50, 20));
    assert_eq!(m.retry_at(&a.id), None);
    assert_eq!(bars(m.get(&a.id).as_ref(), retry, None).1, None);
}

#[test]
fn bars_stay_while_waiting_when_there_is_an_earlier_value() {
    let f = Fixture::new();
    let (a, m) = (f.a(), monitor());
    f.refresh(&m, Some(&a), false, START, &ok(42, 17));
    let now = START + ACTIVE_INTERVAL;
    assert!(!f.refresh(&m, Some(&a), false, now, &status(429)));
    let (bars, note) = bars(m.get(&a.id).as_ref(), now, m.retry_at(&a.id));
    assert_eq!((bars.len(), note), (2, None));
}

#[test]
fn last_values_are_shown_again_after_a_restart() {
    let f = Fixture::new();
    let a = f.a();
    let open = || UsageMonitor::new("codex", parse_codex, Some(Rc::new(UsageCache::new(&f.cache_path()))));
    f.refresh(&open(), Some(&a), false, START, &ok(42, 17));

    // 다시 띄운 뒤에는 묻기 전에도, 거절당한 뒤에도 보관한 값이 보인다
    let m = open();
    assert_eq!(used(&m, &a), 42.0);
    f.refresh(&m, Some(&a), false, START + Duration::minutes(30), &status(429));
    let read_back = m.get(&a.id).unwrap();
    assert_eq!(read_back.secondary.unwrap().used_percent, 17.0);
    assert_eq!(read_back.at, START);

    // 토큰은 파일에 담지 않는다
    let saved = read(f.cache_path()).to_lowercase();
    assert!(!saved.contains("token") && !saved.contains("example.com"));
}

#[test]
fn cache_written_by_the_csharp_version_is_read() {
    let f = Fixture::new();
    f.root.make("data");
    let text = r#"{"codex:x":{"State":0,"Primary":{"UsedPercent":42,"WindowSeconds":18000,"ResetAt":"2026-12-18T11:00:00+09:00","Name":null},"Secondary":null,"At":"2026-12-18T10:00:00+09:00","Extra":null}}"#;
    fs::write(f.cache_path(), text).unwrap();
    let expected = snapshot(Some(window(42.0, 18000, START + Duration::HOUR, None)), None);
    assert_eq!(UsageCache::new(&f.cache_path()).get("codex:x"), Some(expected));
}

#[test]
fn saved_values_follow_the_accounts_and_a_broken_file_is_ignored() {
    let f = Fixture::new();
    let a = f.a();
    let key = format!("codex:{}", a.id);
    let saved = || UsageCache::new(&f.cache_path()).get(&key);
    let m = UsageMonitor::new("codex", parse_codex, Some(Rc::new(UsageCache::new(&f.cache_path()))));
    f.refresh(&m, Some(&a), false, START, &ok(42, 17));
    assert!(saved().is_some());

    // 지운 계정의 값은 메모리와 파일에서 모두 지운다
    f.store.remove(&a.id).unwrap();
    f.refresh(&m, None, false, START, &ok(42, 17));
    assert_eq!(m.get(&a.id), None);
    assert_eq!(saved(), None);

    fs::write(f.cache_path(), "{ broken").unwrap();
    assert_eq!(saved(), None);
}

#[test]
fn refresh_keeps_last_values_when_server_is_unreachable() {
    let f = Fixture::new();
    let (a, m) = (f.a(), monitor());
    f.refresh(&m, Some(&a), false, START, &ok(42, 17));
    f.refresh(&m, Some(&a), false, START + ACTIVE_INTERVAL, &status(0));
    assert_eq!(m.get(&a.id).unwrap().state, UsageState::Ok);
    assert_eq!(used(&m, &a), 42.0);
}

#[test]
fn refresh_reports_failure_when_nothing_was_ever_received() {
    let f = Fixture::new();
    let (a, m) = (f.a(), monitor());
    let blocked = Response { body: Some(b"<html>blocked</html>".to_vec()), ..status(403) };
    f.refresh(&m, Some(&a), false, START, &blocked);
    assert_eq!(describe(m.get(&a.id).as_ref(), START, true).unwrap(), "사용량: 조회 실패");
}
