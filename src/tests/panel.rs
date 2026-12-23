//! 패널에 보일 내용과 그리기. 가짜 폴더만 쓰고 창은 띄우지 않는다.

use std::fs;
use std::rc::Rc;

use time::Duration;

use super::{Auth, TempDir, auth};
use crate::account_store::AccountStore;
use crate::app::{App, Service};
use crate::claude_code::{ClaudeCodeFiles, ClaudeCodeStore};
use crate::claude_desktop::ClaudeFiles;
use crate::claude_store::{ClaudeProfile, ClaudeStore};
use crate::flyout::{PanelCard, PanelItem, PanelPage};
use crate::gfx::Canvas;
use crate::http::Response;
use crate::settings::{PanelSettings, Theme, ThemeMode};
use crate::util;

struct Fixture {
    root: TempDir,
    app: Rc<App>,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new();
        let codex = AccountStore::new(&root.make("codex"), &root.path("data")).unwrap();
        let desktop = ClaudeFiles { dir: root.path("claude-app") };
        let claude =
            ClaudeStore::new(&root.path("data/claude"), move || Some(desktop.clone()).filter(|f| f.dir.is_dir()))
                .unwrap();
        let files = ClaudeCodeFiles { dir: root.path(".claude"), config_path: root.path(".claude.json") };
        let code = ClaudeCodeStore::new(&root.path("data/claude-code"), move || Some(files.clone())).unwrap();
        Fixture { app: App::new(codex, claude, code), root }
    }

    fn sign_in_codex(&self, auth: Auth) {
        fs::write(self.app.codex.auth_path(), auth.bytes()).unwrap();
    }

    fn sign_in_code(&self) {
        let expires = (util::now() + Duration::hours(5)).unix_timestamp() * 1000;
        let text = format!(
            r#"{{"claudeAiOauth":{{"accessToken":"a-one","refreshToken":"r-one","expiresAt":{expires},"subscriptionType":"max"}}}}"#
        );
        fs::write(self.root.make(".claude").join(".credentials.json"), text).unwrap();
    }

    fn row_names(&self) -> Vec<String> {
        let rows = self.app.add_page().items.into_iter();
        rows.filter_map(|i| if let PanelItem::Row(row) = i { Some(row.text) } else { None }).collect()
    }

    fn draw(&self, page: PanelPage, theme: Theme, height: Option<i32>, scroll: i32) -> Canvas {
        self.app.flyout.preview(page, 1.0, theme, None, height, scroll)
    }
}

fn heading(item: &PanelItem) -> &str {
    if let PanelItem::Heading(text) = item { text } else { panic!("구역 이름이 아니다") }
}

fn note(item: &PanelItem) -> &str {
    if let PanelItem::Note(text) = item { text } else { panic!("안내가 아니다") }
}

fn cards(page: &PanelPage) -> Vec<&PanelCard> {
    page.items.iter().filter_map(|i| if let PanelItem::Card(card) = i { Some(card) } else { None }).collect()
}

#[test]
fn main_page_leaves_out_a_service_without_account_or_login() {
    let page = Fixture::new().app.main_page();
    assert_eq!(page.items.len(), 1);
    assert!(note(&page.items[0]).contains("등록한 계정이 없습니다"));
    assert!(matches!(&page.footer[..], [PanelItem::Divider, PanelItem::Row(row)] if row.text == "계정 추가"));
}

#[test]
fn main_page_shows_a_card_per_account_and_only_other_accounts_can_be_clicked() {
    let f = Fixture::new();
    f.sign_in_codex(Auth { plan: "team", ..auth("dev@example.com", "acc-a") });
    f.app.codex.register_current(Some("회사 계정")).unwrap();
    f.sign_in_codex(auth("me@example.com", "acc-b"));
    f.app.codex.register_current(None).unwrap();
    let reset = (util::now() + Duration::days(3)).unix_timestamp();
    let body = format!(
        r#"{{"rate_limit":{{"secondary_window":{{"used_percent":92,"limit_window_seconds":604800,"reset_at":{reset}}}}}}}"#
    );
    let (_, jobs) = f.app.codex_usage.plan(&f.app.codex, None, true, util::now());
    for job in &jobs {
        f.app.codex_usage.apply(job, &Response { status: 200, body: Some(body.clone().into()), retry_after: None });
    }

    let page = f.app.main_page();
    assert_eq!(heading(&page.items[0]), "Codex");
    assert_eq!(page.items.len(), 3);
    let [first, second] = cards(&page)[..] else { panic!("카드가 둘이어야 한다") };

    // 이름에 이미 들어 있는 이메일은 되풀이해 적지 않는다
    assert_eq!((first.name.as_str(), &first.detail, first.active), ("me@example.com", &None, true));
    assert_eq!((second.name.as_str(), second.active), ("회사 계정", false));
    assert_eq!((second.detail.as_deref(), second.plan.as_deref()), (Some("dev@example.com"), Some("team")));
    assert!(first.click.is_none() && second.click.is_some());
    assert!(first.more.is_some() && second.more.is_some());
    assert_eq!((second.bars[0].label.as_str(), second.bars[0].percent), ("주간", 92));
    assert_ne!(first.tint, second.tint);
    assert_eq!(page.updated.as_deref(), Some("방금 갱신"));
}

#[test]
fn each_group_shows_its_active_account_first_and_keeps_other_accounts_in_registration_order() {
    let f = Fixture::new();
    for (name, email, id) in
        [("A", "A@example.com", "acc-A"), ("B", "B@example.com", "acc-B"), ("C", "C@example.com", "acc-C")]
    {
        f.sign_in_codex(auth(email, id));
        f.app.codex.register_current(Some(name)).unwrap();
        f.app.claude.register(&format!("uuid-{name}"), None, Some(name)).unwrap();
    }
    let config = r#"{"lastKnownAccountUuid":"uuid-B","oauth:tokenCacheV2":"test"}"#;
    fs::write(f.root.make("claude-app").join("config.json"), config).unwrap();

    let page = f.app.main_page();
    assert_eq!((heading(&page.items[0]), heading(&page.items[4])), ("Codex", "Claude"));
    let shown: Vec<_> = cards(&page).iter().map(|c| (c.name.as_str(), c.active)).collect();
    assert_eq!(shown, [("C", true), ("A", false), ("B", false), ("B", true), ("A", false), ("C", false)]);

    f.sign_in_codex(auth("A@example.com", "acc-A"));
    let after = f.app.main_page();
    assert_eq!(cards(&after).iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C", "B", "A", "C"]);
    assert_eq!(cards(&page)[0].tint, cards(&after)[2].tint);
}

#[test]
fn login_that_is_not_registered_gets_a_register_card() {
    let f = Fixture::new();
    f.sign_in_codex(auth("new@example.com", "acc-new"));
    f.sign_in_code();

    // Claude Code 는 누구 로그인인지 확인하기 전에는 등록할 수 없다
    let before = f.app.main_page().items;
    assert_eq!(heading(&before[0]), "Codex");
    assert!(matches!(&before[1], PanelItem::Login { label, register: Some(_) } if label == "new@example.com"));
    assert_eq!(heading(&before[2]), "Claude Code (터미널)");
    assert!(note(&before[3]).contains("확인하는 중"));

    let stamp = f.app.code.current().login.unwrap().stamp();
    let email = Some("code@example.com".into());
    f.app.code.identify(&stamp, &ClaudeProfile { uuid: "u-new".into(), email, name: None, plan: None }).unwrap();
    assert!(matches!(&f.app.main_page().items[3], PanelItem::Login { label, .. } if label == "code@example.com"));
}

#[test]
fn add_page_offers_only_the_services_found_on_this_pc() {
    let f = Fixture::new();
    assert_eq!(f.row_names(), ["Codex"]);
    f.sign_in_code();
    assert_eq!(f.row_names(), ["Codex", "Claude Code"]);
}

// ───────────── 그리기 · 설정 ─────────────

#[test]
fn every_page_draws_at_the_screen_scale() {
    let f = Fixture::new();
    f.sign_in_codex(Auth { plan: "team", ..auth("dev@example.com", "acc-a") });
    let work = f.app.codex.register_current(Some("회사 계정")).unwrap();
    f.sign_in_codex(auth("new@example.com", "acc-new"));
    f.sign_in_code();

    for (scale, width) in [(1.0f32, 360), (1.75, 630)] {
        let pages =
            [f.app.main_page(), f.app.add_page(), f.app.settings_page(), f.app.account_page(&work, Service::Codex)];
        let mut heights = Vec::new();
        for page in pages {
            for theme in [Theme::LIGHT, Theme::DARK] {
                let drawn = f.app.flyout.preview(page.clone(), scale, theme, Some(1), None, 0);
                assert_eq!(drawn.width, width);
                assert!(((80.0 * scale) as i32..=(600.0 * scale) as i32).contains(&drawn.height));
                assert_eq!(drawn.pixel(2, drawn.height - 2), theme.back);
                heights.push(drawn.height);
            }
        }

        // 카드가 있는 화면이 더 길다
        assert!(heights[0] > heights[2]);
    }
}

#[test]
fn add_row_stays_at_the_bottom_when_the_cards_do_not_fit() {
    const LIMIT: i32 = 300;
    const FOOTER: i32 = 40;
    let f = Fixture::new();
    for i in 0..8 {
        f.sign_in_codex(auth(&format!("user{i}@example.com"), &format!("acc-{i}")));
        f.app.codex.register_current(None).unwrap();
    }

    let draw = |height, scroll| f.draw(f.app.main_page(), Theme::LIGHT, height, scroll);
    let (whole, top, scrolled) = (draw(None, 0), draw(Some(LIMIT), 0), draw(Some(LIMIT), 200));

    // 다 들어가지 않으면 정한 높이까지만 쓴다
    assert!(whole.height > LIMIT);
    assert_eq!(top.height, LIMIT);

    // 맨 아래 계정 추가 줄은 전체를 그린 것과 같고, 스크롤해도 그대로다. 그 위의 카드 자리는 달라진다.
    assert!(same_rows(&whole, whole.height - FOOTER, &top, LIMIT - FOOTER, FOOTER));
    assert!(same_rows(&top, LIMIT - FOOTER, &scrolled, LIMIT - FOOTER, FOOTER));
    assert!(!same_rows(&top, 60, &scrolled, 60, 150));
}

// 오른쪽 끝의 스크롤 위치 막대는 빼고 견준다
fn same_rows(a: &Canvas, from_a: i32, b: &Canvas, from_b: i32, rows: i32) -> bool {
    (0..rows).all(|y| (0..a.width - 8).all(|x| a.pixel(x, from_a + y) == b.pixel(x, from_b + y)))
}

#[test]
fn settings_are_kept_and_fall_back_when_the_file_is_broken() {
    let root = TempDir::new();
    let path = root.path("settings.json");
    assert_eq!(PanelSettings::new(&path).mode(), ThemeMode::Auto);
    assert!(!PanelSettings::new(&path).auto_start_set());

    PanelSettings::new(&path).mark_auto_start_set();
    PanelSettings::new(&path).set_mode(ThemeMode::Dark);
    assert_eq!(PanelSettings::new(&path).mode(), ThemeMode::Dark);
    assert!(PanelSettings::new(&path).auto_start_set());

    fs::write(&path, r#"{"theme":"보라""#).unwrap();
    assert_eq!(PanelSettings::new(&path).mode(), ThemeMode::Auto);
}
