//! 사용량 응답을 해석하고, 계정마다 언제 물을지 정한다.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use crate::account_store::Account;
use crate::auth_file::{BearerToken, text};
use crate::http::Response;
use crate::util;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum UsageState {
    Ok = 0,
    Expired = 1,
    Failed = 2,
}

impl From<UsageState> for u8 {
    fn from(state: UsageState) -> u8 {
        state as u8
    }
}

impl TryFrom<u8> for UsageState {
    type Error = String;
    fn try_from(value: u8) -> Result<Self, String> {
        match value {
            0 => Ok(UsageState::Ok),
            1 => Ok(UsageState::Expired),
            2 => Ok(UsageState::Failed),
            _ => Err(format!("모르는 상태 {value}")),
        }
    }
}

/// 사용량 창 하나. 5시간 창이나 주간 창이다. name 은 모델 하나에만 걸린 한도의 모델 이름이다.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UsageWindow {
    pub used_percent: f64,
    pub window_seconds: i64,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub reset_at: Option<OffsetDateTime>,
    #[serde(default)]
    pub name: Option<String>,
}

/// extra 는 모델별 한도다.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UsageSnapshot {
    pub state: UsageState,
    #[serde(default)]
    pub primary: Option<UsageWindow>,
    #[serde(default)]
    pub secondary: Option<UsageWindow>,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    #[serde(default)]
    pub extra: Option<Vec<UsageWindow>>,
}

impl UsageSnapshot {
    pub fn empty(state: UsageState, at: OffsetDateTime) -> Self {
        UsageSnapshot { state, primary: None, secondary: None, at, extra: None }
    }

    fn windows(&self) -> impl Iterator<Item = &UsageWindow> {
        self.primary.iter().chain(&self.secondary).chain(self.extra.iter().flatten())
    }
}

/// 패널에 그리는 사용량 막대 하나. reset 은 초기화 시각이고, 지났거나 모르면 None 이다.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageBar {
    pub label: String,
    pub percent: i32,
    pub reset: Option<String>,
}

/// 응답 하나에서 읽은 창들.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageWindows {
    pub primary: Option<UsageWindow>,
    pub secondary: Option<UsageWindow>,
    pub extra: Option<Vec<UsageWindow>>,
}

// ───────────── 해석 ─────────────

const FIVE_HOURS: i64 = 5 * 3600;
const ONE_DAY: i64 = 24 * 3600;
const ONE_WEEK: i64 = 7 * ONE_DAY;

// 이보다 큰 초 값은 밀리초를 잘못 보낸 것으로 보고 버린다
const MAX_RESET_SECONDS: f64 = 1e11;

fn number(obj: &Value, name: &str) -> Option<f64> {
    obj.get(name)?.as_f64()
}

fn from_seconds(seconds: f64) -> Option<OffsetDateTime> {
    if seconds > 0.0 && seconds < MAX_RESET_SECONDS { util::from_unix_ms((seconds * 1000.0) as i64) } else { None }
}

/// Codex 의 응답. 모양이 다르면 None, 창이 하나도 없는 응답은 빈 결과다.
pub fn parse_codex(json: &[u8], now: OffsetDateTime) -> Option<UsageWindows> {
    let root: Value = serde_json::from_slice(json).ok()?;
    let limit = root.as_object()?.get("rate_limit").unwrap_or(&Value::Null);
    let window = |name: &str| {
        let w = limit.get(name).filter(|w| w.is_object())?;

        // 초기화 시각은 절대 시각이 우선이고, 없으면 남은 초로 계산한다
        let reset_at = number(w, "reset_at").and_then(from_seconds).or_else(|| {
            let after = number(w, "reset_after_seconds").filter(|s| *s > 0.0 && *s < MAX_RESET_SECONDS)?;
            now.checked_add(Duration::seconds_f64(after))
        });
        Some(UsageWindow {
            used_percent: number(w, "used_percent").unwrap_or(0.0),
            window_seconds: number(w, "limit_window_seconds").unwrap_or(0.0) as i64,
            reset_at,
            name: None,
        })
    };
    Some(UsageWindows { primary: window("primary_window"), secondary: window("secondary_window"), extra: None })
}

/// Claude 의 응답. 계정에 없는 한도는 항목이 없거나 값이 null 이다.
pub fn parse_claude(json: &[u8], _now: OffsetDateTime) -> Option<UsageWindows> {
    let root: Value = serde_json::from_slice(json).ok()?;
    root.as_object()?;
    let window = |name: &str, window_seconds: i64| {
        let w = root.get(name)?;
        Some(UsageWindow {
            used_percent: number(w, "utilization")?,
            window_seconds,
            reset_at: claude_reset(w),
            name: None,
        })
    };
    let extra: Vec<_> =
        root.get("limits").and_then(Value::as_array).into_iter().flatten().filter_map(model_limit).collect();
    Some(UsageWindows {
        primary: window("five_hour", FIVE_HOURS),
        secondary: window("seven_day", ONE_WEEK),
        extra: (!extra.is_empty()).then_some(extra),
    })
}

// 모델 하나에만 걸린 한도(scope.model.display_name 이 있는 것)만 읽는다. Fable 주간 한도가 여기에 온다.
fn model_limit(limit: &Value) -> Option<UsageWindow> {
    let name = limit.get("scope")?.get("model")?.get("display_name")?.as_str()?.trim();
    let used_percent = number(limit, "percent_precise").or_else(|| number(limit, "percent"))?;
    let window_seconds = match text(limit, "group").as_deref() {
        Some("weekly") => ONE_WEEK,
        Some("session") => FIVE_HOURS,
        _ => 0,
    };
    (!name.is_empty()).then(|| UsageWindow {
        used_percent,
        window_seconds,
        reset_at: claude_reset(limit),
        name: Some(name.into()),
    })
}

// 초기화 시각은 날짜 글이거나 1970년부터 센 초다. 시차를 적지 않은 글은 이 PC 의 시각으로 본다.
fn claude_reset(w: &Value) -> Option<OffsetDateTime> {
    match w.get("resets_at")? {
        Value::String(at) => OffsetDateTime::parse(at, &Rfc3339).ok().or_else(|| {
            let utc = OffsetDateTime::parse(&format!("{at}Z"), &Rfc3339).ok()?;
            Some(utc.replace_offset(util::to_local(utc).offset()))
        }),
        at => from_seconds(at.as_f64()?),
    }
}

// ───────────── 화면 글 ─────────────

fn rounded(value: f64) -> i64 {
    value.round_ties_even() as i64
}

/// 창의 길이를 부르는 이름.
pub fn label(seconds: i64) -> String {
    match seconds {
        ..=0 => "한도".into(),
        FIVE_HOURS => "5시간".into(),
        ONE_WEEK => "주간".into(),
        s if s < 2 * ONE_DAY => format!("{}시간", rounded(s as f64 / 3600.0).max(1)),
        s => format!("{}일", rounded(s as f64 / ONE_DAY as f64)),
    }
}

/// 초기화 시각이 지난 창은 다시 0% 에서 시작한다.
pub fn percent(window: &UsageWindow, now: OffsetDateTime) -> i32 {
    if window.reset_at.is_some_and(|at| at <= now) { 0 } else { rounded(window.used_percent.clamp(0.0, 100.0)) as i32 }
}

/// 풍선말에 적는 글. 보여 줄 것이 없으면 None. with_reset 이 false 면 초기화 시각을 뺀다.
pub fn describe(snapshot: Option<&UsageSnapshot>, now: OffsetDateTime, with_reset: bool) -> Option<String> {
    let snapshot = snapshot?;
    match snapshot.state {
        UsageState::Expired => return Some("사용량: 로그인 갱신 필요 (전환하면 갱신됩니다)".into()),
        UsageState::Failed => return Some("사용량: 조회 실패".into()),
        UsageState::Ok => {}
    }

    // 모델별 한도의 초기화 시각이 주간 창과 같으면 되풀이해 적지 않는다
    let weekly_reset = snapshot.secondary.as_ref().and_then(|w| w.reset_at);
    let parts: Vec<_> = snapshot
        .windows()
        .map(|w| {
            let text = format!("{} {}%", window_label(w), percent(w, now));
            let repeated = w.name.is_some() && w.reset_at == weekly_reset;
            match reset_text(w, now).filter(|_| with_reset && !repeated) {
                Some(at) => format!("{text} ({at} 초기화)"),
                None => text,
            }
        })
        .collect();
    Some(if parts.is_empty() { "사용량: 정보 없음".into() } else { parts.join("  ·  ") })
}

/// 패널의 계정 카드에 그리는 막대들. 막대가 없으면 둘째 값에 까닭을 적는다. 조회한 적이 없으면 둘 다 비어 있다.
/// retry_at 은 서버가 요청이 많다고 해서 다시 묻기로 한 시각이다.
pub fn bars(
    snapshot: Option<&UsageSnapshot>,
    now: OffsetDateTime,
    retry_at: Option<OffsetDateTime>,
) -> (Vec<UsageBar>, Option<String>) {
    let note = |text: &str| (Vec::new(), Some(text.to_owned()));

    // 보일 값 없이 기다리는 동안은 언제 다시 묻는지 알린다
    let has_values = snapshot.is_some_and(|s| s.state == UsageState::Ok);
    if let Some(retry) = retry_at.filter(|at| !has_values && *at > now) {
        return note(&format!("요청이 많아 {} 에 다시 조회합니다", clock(util::to_local(retry))));
    }
    let Some(snapshot) = snapshot else { return (Vec::new(), None) };
    match snapshot.state {
        UsageState::Expired => return note("로그인 갱신 필요 (전환하면 갱신됩니다)"),
        UsageState::Failed => return note("사용량 조회 실패"),
        UsageState::Ok => {}
    }

    let bars: Vec<_> = snapshot
        .windows()
        .map(|w| UsageBar { label: window_label(w), percent: percent(w, now), reset: reset_text(w, now) })
        .collect();
    if bars.is_empty() { note("사용량 정보 없음") } else { (bars, None) }
}

fn window_label(window: &UsageWindow) -> String {
    let length = label(window.window_seconds);
    window.name.as_ref().map_or(length.clone(), |name| format!("{name} {length}"))
}

fn clock(at: OffsetDateTime) -> String {
    format!("{:02}:{:02}", at.hour(), at.minute())
}

// 오늘이면 시각만, 아니면 날짜까지 적는다
fn reset_text(window: &UsageWindow, now: OffsetDateTime) -> Option<String> {
    let at = util::to_local(window.reset_at.filter(|at| *at > now)?);
    Some(if at.date() == util::to_local(now).date() {
        clock(at)
    } else {
        format!("{}/{} {}", at.month() as u8, at.day(), clock(at))
    })
}

// ───────────── 보관 ─────────────

/// 마지막으로 읽은 사용량을 파일에 둔다. 프로그램을 다시 띄운 직후에 보일 값이다.
/// 퍼센트와 시각만 담고 토큰은 담지 않는다.
pub struct UsageCache {
    path: PathBuf,
    items: RefCell<BTreeMap<String, UsageSnapshot>>,
    dirty: Cell<bool>,
}

impl UsageCache {
    /// 파일이 없거나 깨졌으면 빈 채로 시작한다.
    pub fn new(path: &Path) -> Self {
        let read = util::read_shared(path).ok().flatten();
        let mut items: BTreeMap<String, UsageSnapshot> =
            read.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        items.retain(|_, s| s.state == UsageState::Ok);
        UsageCache { path: path.into(), items: RefCell::new(items), dirty: Cell::new(false) }
    }

    pub fn get(&self, key: &str) -> Option<UsageSnapshot> {
        self.items.borrow().get(key).cloned()
    }

    fn set(&self, key: String, snapshot: &UsageSnapshot) {
        let old = self.items.borrow_mut().insert(key, snapshot.clone());
        self.dirty.set(self.dirty.get() || old.as_ref() != Some(snapshot));
    }

    fn remove(&self, key: &str) {
        let old = self.items.borrow_mut().remove(key);
        self.dirty.set(self.dirty.get() || old.is_some());
    }

    /// 바뀐 것이 있을 때만 쓴다. 쓰지 못해도 조회는 이어 간다.
    fn flush(&self) {
        if !self.dirty.get() {
            return;
        }
        let saved = serde_json::to_vec(&*self.items.borrow()).map_err(Into::into);
        match saved.and_then(|bytes| util::write_atomic(&self.path, &bytes)) {
            Ok(()) => self.dirty.set(false),
            Err(e) => crate::log!("[사용량] 보관 실패 {e}"),
        }
    }
}

// ───────────── 주기 조회 ─────────────

pub const ACTIVE_INTERVAL: Duration = Duration::minutes(2);
pub const IDLE_INTERVAL: Duration = Duration::minutes(10);

// 서버가 너무 잦다고 할 때 쉬는 시간. 거듭되면 두 배씩 늘린다.
pub const FIRST_BACKOFF: Duration = Duration::minutes(5);
pub const MAX_BACKOFF: Duration = Duration::minutes(30);

/// 사용량을 묻는 서비스 하나의 계정과 로그인.
pub trait UsageSource {
    fn accounts(&self) -> Vec<Account>;
    /// 그 계정의 로그인이 바뀌면 달라지는 값.
    fn stamp(&self, account: &Account) -> String;
    fn bearer(&self, account: &Account) -> Option<BearerToken>;
}

pub type ParseFn = fn(&[u8], OffsetDateTime) -> Option<UsageWindows>;

/// 서버에 물을 것 하나.
pub struct Job {
    account_id: String,
    account_name: String,
    stamp: String,
    at: OffsetDateTime,
    pub bearer: BearerToken,
}

#[derive(Default)]
struct Entry {
    snapshot: Option<UsageSnapshot>,
    last_attempt: Option<OffsetDateTime>,
    backoff: Option<Duration>,

    // 이 로그인으로는 더 물어도 소용없다는 표시. 로그인이 바뀌면 다시 묻는다.
    gave_up_stamp: Option<String>,
}

impl Entry {
    fn has_values(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| s.state == UsageState::Ok)
    }

    fn is_due(&mut self, stamp: impl FnOnce() -> String, is_active: bool, force: bool, now: OffsetDateTime) -> bool {
        // 포기한 계정은 로그인이 바뀐 때에만, 그리고 바뀐 즉시 다시 묻는다
        if let Some(gave_up) = &self.gave_up_stamp {
            if *gave_up == stamp() {
                return false;
            }
            self.gave_up_stamp = None;
            return true;
        }

        // 서버가 쉬라고 한 동안은 직접 새로 고쳐도 묻지 않는다
        let Some(last) = self.last_attempt else { return true };
        let elapsed = now - last;
        match self.backoff {
            Some(backoff) => elapsed >= backoff,
            None => force || elapsed >= if is_active { ACTIVE_INTERVAL } else { IDLE_INTERVAL },
        }
    }

    // 화면에 보일 값이 바뀌었으면 true
    fn give_up(&mut self, account: &str, stamp: String, now: OffsetDateTime) -> bool {
        let was_expired = self.snapshot.as_ref().is_some_and(|s| s.state == UsageState::Expired);
        self.gave_up_stamp = Some(stamp);
        self.backoff = None;
        self.snapshot = Some(UsageSnapshot::empty(UsageState::Expired, now));
        if !was_expired {
            crate::log!("[사용량] 상태 계정={account} 상태=Expired 이유=로그인 기한 지남");
        }
        !was_expired
    }
}

/// 계정마다 사용량을 받아 둔다. 묻는 일 자체는 부르는 쪽이 plan 과 apply 사이에 한다.
/// 안 쓰는 계정의 토큰은 갱신하지 않는다. 갱신하면 보관한 로그인과 어긋날 수 있다.
pub struct UsageMonitor {
    scope: &'static str,
    parse: ParseFn,
    cache: Option<Rc<UsageCache>>,
    entries: RefCell<HashMap<String, Entry>>,
}

impl UsageMonitor {
    /// cache 를 주면 읽은 값을 거기에 두고, 처음 묻기 전에는 거기 있던 값을 보인다. scope 는 서비스를 가르는 이름이다.
    pub fn new(scope: &'static str, parse: ParseFn, cache: Option<Rc<UsageCache>>) -> Self {
        UsageMonitor { scope, parse, cache, entries: RefCell::default() }
    }

    fn key(&self, id: &str) -> String {
        format!("{}:{id}", self.scope)
    }

    fn cached(&self, id: &str) -> Option<UsageSnapshot> {
        self.cache.as_ref()?.get(&self.key(id))
    }

    pub fn get(&self, id: &str) -> Option<UsageSnapshot> {
        match self.entries.borrow().get(id) {
            Some(entry) => entry.snapshot.clone(),
            None => self.cached(id),
        }
    }

    /// 서버가 요청이 많다고 해서 쉬는 중이면 다시 묻는 시각, 아니면 None.
    pub fn retry_at(&self, id: &str) -> Option<OffsetDateTime> {
        let entries = self.entries.borrow();
        let entry = entries.get(id)?;
        Some(entry.last_attempt? + entry.backoff?)
    }

    /// 물을 때가 된 계정을 고른다. 묻지 않고도 화면에 보일 값이 바뀌었으면 첫째 값이 true 다.
    pub fn plan(
        &self,
        source: &dyn UsageSource,
        active: Option<&str>,
        force: bool,
        now: OffsetDateTime,
    ) -> (bool, Vec<Job>) {
        let mut changed = false;
        let mut jobs = Vec::new();
        for account in source.accounts() {
            let mut entries = self.entries.borrow_mut();
            let entry = entries
                .entry(account.id.clone())
                .or_insert_with(|| Entry { snapshot: self.cached(&account.id), ..Entry::default() });
            if !entry.is_due(|| source.stamp(&account), active == Some(&account.id), force, now) {
                continue;
            }

            entry.last_attempt = Some(now);
            match source.bearer(&account) {
                // API 키 계정은 사용량이 없다
                None => {
                    entry.gave_up_stamp = Some(source.stamp(&account));
                    changed |= entry.snapshot.take().is_some();
                }
                // 기한이 지난 토큰은 보내지 않는다
                Some(bearer) if bearer.is_expired(now) => {
                    changed |= entry.give_up(&account.name, source.stamp(&account), now);
                }
                Some(bearer) => {
                    jobs.push(Job {
                        stamp: source.stamp(&account),
                        account_id: account.id,
                        account_name: account.name,
                        at: now,
                        bearer,
                    });
                    continue;
                }
            }
            self.store(&account.id, entry);
        }
        (changed, jobs)
    }

    /// 받은 답을 반영한다. 화면에 보일 값이 바뀌었으면 true.
    pub fn apply(&self, job: &Job, response: &Response) -> bool {
        let mut entries = self.entries.borrow_mut();
        let Some(entry) = entries.get_mut(&job.account_id) else { return false };
        let changed = self.apply_to(entry, job, response);
        self.store(&job.account_id, entry);
        changed
    }

    fn apply_to(&self, entry: &mut Entry, job: &Job, response: &Response) -> bool {
        let before = entry.snapshot.clone();
        let windows = response.body.as_ref().filter(|_| response.status == 200).and_then(|b| (self.parse)(b, job.at));
        match (response.status, windows) {
            (_, Some(windows)) => {
                entry.backoff = None;
                entry.snapshot = Some(UsageSnapshot {
                    state: UsageState::Ok,
                    primary: windows.primary,
                    secondary: windows.secondary,
                    at: job.at,
                    extra: windows.extra,
                });
            }
            (401, _) => return entry.give_up(&job.account_name, job.stamp.clone(), job.at),
            (429, _) => {
                // 서버가 알려 준 시간이 더 길 때만 그것을 따른다. 0초를 알려 주는 서버가 있어 그대로 믿으면 쉬지 않고 묻게 된다.
                let wait = entry.backoff.map_or(FIRST_BACKOFF, |b| b * 2).min(MAX_BACKOFF);
                let asked = response.retry_after.and_then(|a| Duration::try_from(a).ok()).unwrap_or_default();
                entry.backoff = Some(wait.max(asked));
                crate::log!(
                    "[사용량] 조회 쉼 계정={} 이유=429 쉬는시간={}초",
                    job.account_name,
                    wait.max(asked).whole_seconds()
                );

                // 보일 값이 없으면 카드의 안내가 바뀌므로 화면을 다시 그리게 한다
                return !entry.has_values();
            }
            _ => {
                // 받아 둔 값이 있으면 그대로 보여 주고, 없을 때만 실패로 적는다
                entry.backoff = None;
                if !entry.has_values() {
                    entry.snapshot = Some(UsageSnapshot::empty(UsageState::Failed, job.at));
                }
            }
        }

        if before.as_ref().map(|s| s.state) != entry.snapshot.as_ref().map(|s| s.state) {
            crate::log!(
                "[사용량] 상태 계정={} 상태={:?} 응답={} 값={}",
                job.account_name,
                entry.snapshot.as_ref().map(|s| s.state),
                response.status,
                describe(entry.snapshot.as_ref(), job.at, true).unwrap_or_default()
            );
        }
        before != entry.snapshot
    }

    fn store(&self, id: &str, entry: &Entry) {
        let Some(cache) = &self.cache else { return };
        match entry.snapshot.as_ref().filter(|_| entry.has_values()) {
            Some(snapshot) => cache.set(self.key(id), snapshot),
            None => cache.remove(&self.key(id)),
        }
    }

    /// 지운 계정의 값을 버리고, 바뀐 값을 파일에 적는다.
    pub fn finish(&self, source: &dyn UsageSource) {
        let accounts = source.accounts();
        self.entries.borrow_mut().retain(|id, _| {
            let keep = accounts.iter().any(|a| a.id == *id);
            if let (false, Some(cache)) = (keep, &self.cache) {
                cache.remove(&self.key(id));
            }
            keep
        });
        if let Some(cache) = &self.cache {
            cache.flush();
        }
    }
}
