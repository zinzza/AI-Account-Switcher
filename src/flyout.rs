//! 알림 영역 아이콘 곁에 뜨는 패널. 받은 화면을 그리고, 누른 자리의 동작을 부른다.
//!
//! 창을 다루는 Windows 함수는 도중에 이 창의 메시지 처리를 다시 부를 수 있다.
//! 그래서 view 를 빌린 채로 그런 함수나 누른 자리의 동작을 부르지 않는다.

use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::{self, Align, Canvas, Font, Rect, colorref};
use crate::settings::{PanelSettings, Rgb, Theme, rounds_windows};
use crate::usage::UsageBar;
use crate::util::{first_letter, wide};

// ───────────── 패널에 보일 내용 ─────────────

pub type Action = Rc<dyn Fn()>;
pub type PageSource = Rc<dyn Fn() -> PanelPage>;

/// 계정 카드. click 이 None 이면 누를 수 없다. more 는 이름 바꾸기 · 삭제 화면을 연다.
#[derive(Clone)]
pub struct PanelCard {
    pub name: String,
    pub detail: Option<String>,
    pub plan: Option<String>,
    pub active: bool,
    pub tint: Rgb,
    pub bars: Vec<UsageBar>,
    pub note: Option<String>,
    pub click: Option<Action>,
    pub more: Option<Action>,
}

/// 한 줄 항목. toggle 이 있으면 오른쪽에 스위치를 그린다.
#[derive(Clone, Default)]
pub struct PanelRow {
    pub glyph: &'static str,
    pub text: String,
    pub value: Option<String>,
    pub click: Option<Action>,
    pub danger: bool,
    pub toggle: Option<bool>,
}

#[derive(Clone)]
pub enum PanelItem {
    /// 구역 이름.
    Heading(String),
    Card(PanelCard),
    /// 등록하지 않은 계정으로 로그인돼 있을 때 보이는 카드.
    Login {
        label: String,
        register: Option<Action>,
    },
    Note(String),
    Divider,
    Row(PanelRow),
}

/// 머리줄 오른쪽의 아이콘 버튼.
#[derive(Clone)]
pub struct PanelButton {
    pub glyph: &'static str,
    pub tip: &'static str,
    pub click: Action,
}

/// 패널 화면 하나.
#[derive(Clone, Default)]
pub struct PanelPage {
    pub title: String,
    pub can_go_back: bool,
    pub items: Vec<PanelItem>,
    pub buttons: Vec<PanelButton>,
    /// 머리줄 아래 안내 줄.
    pub status: Option<String>,
    /// 머리줄 오른쪽의 흐린 글.
    pub updated: Option<String>,
    /// 본문을 스크롤해도 패널 아래에 남는 항목.
    pub footer: Vec<PanelItem>,
}

/// Windows 아이콘 글꼴(Segoe Fluent Icons · Segoe MDL2 Assets)의 글자.
pub mod glyph {
    pub const BACK: &str = "\u{E72B}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const MORE: &str = "\u{E712}";
    pub const ADD: &str = "\u{E710}";
    pub const PERSON: &str = "\u{E77B}";
    pub const EDIT: &str = "\u{E70F}";
    pub const DELETE: &str = "\u{E74D}";
    pub const START: &str = "\u{E768}";
    pub const COLOR: &str = "\u{E790}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const INFO: &str = "\u{E946}";
    pub const LINK: &str = "\u{E71B}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const QUIT: &str = "\u{E7E8}";
}

// ───────────── 배치 ─────────────

// 치수는 모두 배율 100% 기준이다
const PANEL_WIDTH: i32 = 360;
const SCREEN_GAP: i32 = 12;
const PAD: i32 = 8;
const HEADER_HEIGHT: i32 = 44;
const STATUS_HEIGHT: i32 = 38;
const BUTTON_SIZE: i32 = 32;
const HEADING_HEIGHT: i32 = 30;
const CARD_PAD: i32 = 12;
const CARD_GAP: i32 = 6;
const AVATAR_SIZE: i32 = 28;
const NAME_LINE: i32 = 18;
const DETAIL_LINE: i32 = 16;
const BAR_LINE: i32 = 18;
const BAR_HEIGHT: i32 = 4;
const ROW_HEIGHT: i32 = 36;
const DIVIDER_HEIGHT: i32 = 9;
const NOTE_LINE: i32 = 18;
const WHEEL_STEP: i32 = 48;

/// 누를 수 있는 자리가 속한 영역.
#[derive(Clone, Copy, PartialEq)]
enum Area {
    Header,
    Body,
    Footer,
}

/// 누를 수 있는 자리. inner 는 카드 안의 작은 버튼이라 카드보다 먼저 잡힌다.
#[derive(Clone)]
struct Zone {
    bounds: Rect,
    click: Option<Action>,
    area: Area,

    // 그 영역에서 몇 번째 항목인지. 머리줄의 버튼에는 뜻이 없다.
    owner: usize,
    inner: bool,
    tip: &'static str,
    glyph: &'static str,
}

struct Fonts {
    scale: f32,
    title: Font,
    body: Font,
    sub: Font,
    small: Font,
    avatar: Font,
    icon: Font,
}

impl Fonts {
    fn new(scale: f32) -> Fonts {
        let family = gfx::message_font_family();
        let text = |pixels: f32, bold| Font::new(&family, pixels * scale, bold);
        Fonts {
            scale,
            title: text(14.0, true),
            body: text(13.0, false),
            sub: text(12.0, false),
            small: text(11.0, false),
            avatar: text(12.0, true),
            icon: Font::new(gfx::icon_font_family(), 16.0 * scale, false),
        }
    }
}

struct View {
    page: PanelPage,
    theme: Theme,
    fonts: Fonts,
    zones: Vec<Zone>,

    // 항목마다의 자리. 세로 좌표는 그 영역의 맨 위를 0 으로 센다.
    slots: Vec<Rect>,
    foot_slots: Vec<Rect>,

    // 그리는 크기, 머리줄 높이, 아래 고정 영역 높이, 본문 높이, 스크롤한 양
    width: i32,
    height: i32,
    top: i32,
    bottom: i32,
    content_height: i32,
    scroll: i32,

    // 마우스가 올라간 자리, 누르기 시작한 자리, 키보드로 고른 자리
    hot: Option<usize>,
    pressed: Option<usize>,
    focus: Option<usize>,
    rounded: bool,
}

const USED: &str = "사용 중";
const REGISTER: &str = "등록";

impl View {
    fn new() -> View {
        View {
            page: PanelPage::default(),
            theme: Theme::LIGHT,
            fonts: Fonts::new(1.0),
            zones: Vec::new(),
            slots: Vec::new(),
            foot_slots: Vec::new(),
            width: 0,
            height: 0,
            top: 0,
            bottom: 0,
            content_height: 0,
            scroll: 0,
            hot: None,
            pressed: None,
            focus: None,
            rounded: rounds_windows(),
        }
    }

    fn s(&self, value: i32) -> i32 {
        (value as f32 * self.fonts.scale).round_ties_even() as i32
    }

    /// 화면을 바꾸고, 항목마다 자리를 정하고, 누를 수 있는 자리를 모은다.
    fn set_page(&mut self, page: PanelPage, scale: f32, theme: Theme, go_home: Action) {
        if self.fonts.scale != scale {
            self.fonts = Fonts::new(scale);
        }
        self.theme = theme;
        self.zones.clear();
        self.width = self.s(PANEL_WIDTH);

        // #01. 머리줄의 버튼
        let size = self.s(BUTTON_SIZE);
        let y = (self.s(HEADER_HEIGHT) - size) / 2;
        let button = |x, click, tip, glyph| Zone {
            bounds: Rect::new(x, y, size, size),
            click: Some(click),
            area: Area::Header,
            owner: 0,
            inner: false,
            tip,
            glyph,
        };
        let mut x = self.width - self.s(PAD);
        if page.can_go_back {
            self.zones.push(button(self.s(PAD), go_home, "뒤로", glyph::BACK));
        }
        for b in page.buttons.iter().rev() {
            x -= size;
            self.zones.push(button(x, b.click.clone(), b.tip, b.glyph));
        }
        self.top = self.s(HEADER_HEIGHT) + if page.status.is_some() { self.s(STATUS_HEIGHT) } else { 0 };

        // #02. 본문과 아래 고정 영역
        let (slots, height) = self.stack(&page.items, Area::Body);
        self.slots = slots;
        self.content_height = height + self.s(PAD);
        let (slots, height) = self.stack(&page.footer, Area::Footer);
        self.foot_slots = slots;
        self.bottom = if page.footer.is_empty() { 0 } else { height + self.s(PAD) };
        self.page = page;

        // 자리가 줄었으면 사라진 자리를 가리키지 않게 한다
        let count = self.zones.len();
        for index in [&mut self.hot, &mut self.pressed, &mut self.focus] {
            *index = index.filter(|i| *i < count);
        }
    }

    // 항목을 위에서부터 쌓고, 자리들과 쌓은 높이를 돌려준다
    fn stack(&mut self, items: &[PanelItem], area: Area) -> (Vec<Rect>, i32) {
        let (pad, inner) = (self.s(PAD), self.s(PANEL_WIDTH) - self.s(PAD) * 2);
        let mut slots = Vec::new();
        let mut y = 0;
        for (owner, item) in items.iter().enumerate() {
            let zone = |bounds, click, inner, tip| Zone { bounds, click, area, owner, inner, tip, glyph: "" };
            let (rect, gap) = match item {
                PanelItem::Card(card) => {
                    let rect = Rect::new(pad, y, inner, self.card_height(card));
                    if card.click.is_some() || card.more.is_some() {
                        self.zones.push(zone(rect, card.click.clone(), false, ""));
                    }
                    if card.more.is_some() {
                        let more = self.more_box(card, rect);
                        self.zones.push(zone(more, card.more.clone(), true, "이름 바꾸기 · 삭제"));
                    }
                    (rect, self.s(CARD_GAP))
                }
                PanelItem::Login { register, .. } => {
                    let rect = Rect::new(pad, y, inner, self.s(CARD_PAD) * 2 + self.s(NAME_LINE + DETAIL_LINE));
                    if register.is_some() {
                        self.zones.push(zone(self.register_box(rect), register.clone(), true, ""));
                    }
                    (rect, self.s(CARD_GAP))
                }
                PanelItem::Row(row) => {
                    let rect = Rect::new(pad, y, inner, self.s(ROW_HEIGHT));
                    if row.click.is_some() {
                        self.zones.push(zone(rect, row.click.clone(), false, ""));
                    }
                    (rect, 0)
                }
                PanelItem::Note(text) => {
                    let width = inner - pad * 2;
                    let lines = self.fonts.sub.wrap(text, width).len() as i32;
                    (Rect::new(pad * 2, y + self.s(4), width, lines * self.s(NOTE_LINE)), self.s(8))
                }
                PanelItem::Heading(_) => (Rect::new(pad * 2, y, inner - pad * 2, self.s(HEADING_HEIGHT)), 0),
                PanelItem::Divider => (Rect::new(pad, y, inner, self.s(DIVIDER_HEIGHT)), 0),
            };
            y = rect.bottom() + gap;
            slots.push(rect);
        }
        (slots, y)
    }

    fn top_height(&self, card: &PanelCard) -> i32 {
        self.s(if card.detail.is_none() { AVATAR_SIZE } else { NAME_LINE + DETAIL_LINE })
    }

    fn card_height(&self, card: &PanelCard) -> i32 {
        let lines = card.bars.len().max(card.note.is_some() as usize) as i32;
        let usage = if lines == 0 { 0 } else { self.s(8) + lines * self.s(BAR_LINE) };
        self.s(CARD_PAD) * 2 + self.top_height(card) + usage
    }

    fn more_box(&self, card: &PanelCard, rect: Rect) -> Rect {
        let size = self.s(AVATAR_SIZE);
        let y = rect.y + self.s(CARD_PAD) + (self.top_height(card) - size) / 2;
        Rect::new(rect.right() - self.s(CARD_PAD) - size + self.s(4), y, size, size)
    }

    fn register_box(&self, rect: Rect) -> Rect {
        let (width, height) = (self.fonts.body.measure(REGISTER) + self.s(28), self.s(28));
        Rect::new(rect.right() - self.s(CARD_PAD) - width, rect.y + (rect.h - height) / 2, width, height)
    }

    fn full_height(&self) -> i32 {
        self.top + self.content_height + self.bottom
    }

    fn set_height(&mut self, height: i32) {
        self.height = height;
        self.scroll = self.scroll.clamp(0, self.max_scroll());
    }

    // 본문이 보이는 높이. 머리줄과 아래 고정 영역 사이다.
    fn body_height(&self) -> i32 {
        self.height - self.top - self.bottom
    }

    fn max_scroll(&self) -> i32 {
        (self.content_height - self.body_height()).max(0)
    }

    fn on_screen(&self, zone: &Zone) -> Rect {
        zone.bounds.moved(match zone.area {
            Area::Header => 0,
            Area::Body => self.top - self.scroll,
            Area::Footer => self.height - self.bottom,
        })
    }

    // 뒤에 넣은 자리(카드 안의 버튼)를 먼저 본다.
    // 본문의 자리는 머리줄과 아래 고정 영역에 가려진 곳에서는 잡히지 않는다.
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let in_body = y >= self.top && y < self.height - self.bottom;
        self.zones.iter().rposition(|z| (z.area != Area::Body || in_body) && self.on_screen(z).contains(x, y))
    }

    // 누를 수 있는 자리만 돌아가며 고른다. 화면 밖이면 보이게 스크롤한다.
    fn move_focus(&mut self, step: i32) {
        let count = self.zones.len() as i32;
        let start = self.focus.map_or(if step > 0 { -1 } else { 0 }, |f| f as i32);
        let next =
            (1..=count).map(|i| (start + step * i).rem_euclid(count) as usize).find(|i| self.zones[*i].click.is_some());
        let Some(index) = next else { return };
        self.focus = Some(index);
        let zone = &self.zones[index];
        if zone.area == Area::Body {
            let (top, bottom) = (zone.bounds.y, zone.bounds.bottom());
            if top < self.scroll {
                self.scroll = top;
            } else if bottom > self.scroll + self.body_height() {
                self.scroll = bottom - self.body_height();
            }
            self.scroll = self.scroll.clamp(0, self.max_scroll());
        }
    }

    // ───────────── 그리기 ─────────────

    fn draw(&self) -> Canvas {
        let c = Canvas::new(self.width.max(1), self.height.max(1));
        let t = &self.theme;
        c.fill(Rect::new(0, 0, self.width, self.height), t.back);
        let hot = self.hot.map(|i| &self.zones[i]);

        // #01. 본문. 스크롤한 만큼 올려 그린다.
        let foot_top = self.height - self.bottom;
        for (i, (item, slot)) in self.page.items.iter().zip(&self.slots).enumerate() {
            let rect = slot.moved(self.top - self.scroll);
            if rect.bottom() >= self.top && rect.y <= foot_top {
                self.draw_item(&c, item, rect, hot.filter(|z| z.area == Area::Body && z.owner == i));
            }
        }

        // #02. 머리줄과 아래 고정 영역. 넘어온 본문을 덮는다.
        self.draw_header(&c, hot);
        if self.bottom > 0 {
            c.fill(Rect::new(0, foot_top, self.width, self.bottom), t.back);
            for (i, (item, slot)) in self.page.footer.iter().zip(&self.foot_slots).enumerate() {
                self.draw_item(&c, item, slot.moved(foot_top), hot.filter(|z| z.area == Area::Footer && z.owner == i));
            }
        }

        // #03. 키보드로 고른 자리
        if let Some(focus) = self.focus {
            c.stroke(self.on_screen(&self.zones[focus]), self.s(6), t.accent, self.s(2), false);
        }

        // #04. 스크롤 위치
        if self.max_scroll() > 0 {
            let track = self.body_height() - self.s(8);
            let length = (track * self.body_height() / self.content_height).max(self.s(24));
            let y = self.top + self.s(4) + (track - length) * self.scroll / self.max_scroll();
            c.fill_round(Rect::new(self.width - self.s(5), y, self.s(3), length), self.s(2), t.sub);
        }

        // #05. Windows 10 은 창 테두리를 그려 주지 않는다
        if !self.rounded {
            c.stroke(Rect::new(0, 0, self.width, self.height), 0, t.border, 1, false);
        }
        c
    }

    // hot 은 마우스가 이 항목 위에 있을 때 그 자리다
    fn draw_item(&self, c: &Canvas, item: &PanelItem, rect: Rect, hot: Option<&Zone>) {
        let t = &self.theme;
        match item {
            PanelItem::Card(card) => self.draw_card(c, card, rect, hot),
            PanelItem::Login { label, register } => self.draw_login(c, label, register.is_some(), rect, hot.is_some()),
            PanelItem::Row(row) => self.draw_row(c, row, rect, hot.is_some()),
            PanelItem::Note(text) => {
                let mut line = Rect { h: self.s(NOTE_LINE), ..rect };
                for text in self.fonts.sub.wrap(text, rect.w) {
                    c.text(&text, &self.fonts.sub, line, t.sub, Align::Left);
                    line.y += line.h;
                }
            }
            PanelItem::Heading(text) => {
                let rect = Rect { y: rect.y + self.s(6), h: rect.h - self.s(6), ..rect };
                c.text(text, &self.fonts.sub, rect, t.sub, Align::Left);
            }
            PanelItem::Divider => {
                c.fill(Rect::new(rect.x + self.s(4), rect.y + rect.h / 2, rect.w - self.s(8), 1), t.border)
            }
        }
    }

    fn draw_header(&self, c: &Canvas, hot: Option<&Zone>) {
        let (t, f, height) = (&self.theme, &self.fonts, self.s(HEADER_HEIGHT));
        c.fill(Rect::new(0, 0, self.width, self.top), t.back);

        let mut left = self.s(PAD) * 2;
        let mut right = self.width - self.s(PAD);
        for zone in self.zones.iter().filter(|z| z.area == Area::Header) {
            if hot.is_some_and(|h| std::ptr::eq(h, zone)) {
                c.fill_round(zone.bounds, self.s(6), t.hover);
            }
            c.text(zone.glyph, &f.icon, zone.bounds, t.text, Align::Center);
            if zone.bounds.x < self.width / 2 {
                left = zone.bounds.right() + self.s(6);
            } else {
                right = right.min(zone.bounds.x - self.s(4));
            }
        }

        if let Some(updated) = &self.page.updated {
            let width = f.sub.measure(updated);
            c.text(updated, &f.sub, Rect::new(right - width, 0, width, height), t.sub, Align::Left);
            right -= width + self.s(8);
        }
        c.text(&self.page.title, &f.title, Rect::new(left, 0, right - left, height), t.text, Align::Left);

        if let Some(status) = &self.page.status {
            let rect = Rect::new(self.s(PAD), height, self.width - self.s(PAD) * 2, self.s(STATUS_HEIGHT) - self.s(6));
            c.fill_round(rect, self.s(6), t.tag);
            let pad = self.s(CARD_PAD);
            c.text(status, &f.sub, Rect { x: rect.x + pad, w: rect.w - pad * 2, ..rect }, t.text, Align::Left);
        }
    }

    fn draw_card(&self, c: &Canvas, card: &PanelCard, rect: Rect, hot: Option<&Zone>) {
        let (t, f) = (&self.theme, &self.fonts);

        // #01. 바탕과 테두리. 지금 쓰는 계정은 굵은 강조색 테두리다.
        let lit = hot.is_some() && card.click.is_some();
        c.fill_round(rect, self.s(8), if lit { t.hover } else { t.card });
        let (border, width) = if card.active { (t.accent, self.s(2)) } else { (t.border, 1) };
        c.stroke(rect, self.s(8), border, width, false);

        // #02. 이름 첫 글자를 넣은 동그라미
        let (pad, top_height, size) = (self.s(CARD_PAD), self.top_height(card), self.s(AVATAR_SIZE));
        let avatar = Rect::new(rect.x + pad, rect.y + pad + (top_height - size) / 2, size, size);
        c.fill_ellipse(avatar, card.tint);
        c.text(&first_letter(&card.name), &f.avatar, avatar, 0xFFFFFF, Align::Center);

        // #03. 오른쪽: 더 보기 버튼 자리와 '사용 중'
        let mut right = rect.right() - pad;
        if card.more.is_some() {
            let more = self.more_box(card, rect);
            let over = hot.is_some_and(|z| z.inner);
            if over {
                c.fill_round(more, self.s(6), t.track);
            }
            c.text(glyph::MORE, &f.icon, more, if over { t.text } else { t.sub }, Align::Center);
            right = more.x - self.s(2);
        }

        let (x, y) = (avatar.right() + self.s(10), rect.y + pad);
        if card.active {
            let width = f.small.measure(USED);
            c.text(USED, &f.small, Rect::new(right - width, y, width, top_height), t.accent, Align::Left);
            right -= width + self.s(8);
        }

        // #04. 이름과 요금제 표, 그 아래 이메일
        let name_height = if card.detail.is_none() { top_height } else { self.s(NAME_LINE) };
        let tag_width = card.plan.as_ref().map(|p| f.small.measure(p) + self.s(12));
        let room = right - x - tag_width.map_or(0, |w| w + self.s(6));
        let name_width = f.body.measure(&card.name).min(room);
        c.text(&card.name, &f.body, Rect::new(x, y, name_width, name_height), t.text, Align::Left);
        if let (Some(plan), Some(width)) = (&card.plan, tag_width) {
            let tag = Rect::new(x + name_width + self.s(6), y + (name_height - self.s(16)) / 2, width, self.s(16));
            c.fill_round(tag, self.s(4), t.tag);
            c.text(plan, &f.small, tag, t.sub, Align::Center);
        }
        if let Some(detail) = &card.detail {
            let line = Rect::new(x, y + self.s(NAME_LINE), right - x, self.s(DETAIL_LINE));
            c.text(detail, &f.sub, line, t.sub, Align::Left);
        }

        // #05. 사용량 막대. 이름 칸과 숫자 칸은 가장 긴 글에 맞춘다.
        let mut line = Rect::new(rect.x + pad, y + top_height + self.s(8), rect.w - pad * 2, self.s(BAR_LINE));
        if card.bars.is_empty() {
            if let Some(note) = &card.note {
                c.text(note, &f.sub, line, t.sub, Align::Left);
            }
            return;
        }

        let value = |b: &UsageBar| match &b.reset {
            Some(reset) => format!("{}% · {reset}", b.percent),
            None => format!("{}%", b.percent),
        };
        let label_width = card.bars.iter().map(|b| f.sub.measure(&b.label)).max().unwrap_or(0);
        let value_width = card.bars.iter().map(|b| f.sub.measure(&value(b))).max().unwrap_or(0);
        for bar in &card.bars {
            c.text(&bar.label, &f.sub, Rect { w: label_width, ..line }, t.sub, Align::Left);
            let values = Rect { x: line.right() - value_width, w: value_width, ..line };
            c.text(&value(bar), &f.sub, values, t.sub, Align::Right);

            let track = Rect::new(
                line.x + label_width + self.s(10),
                line.y + (line.h - self.s(BAR_HEIGHT)) / 2,
                line.w - label_width - value_width - self.s(20),
                self.s(BAR_HEIGHT),
            );
            c.fill_round(track, self.s(2), t.track);
            if bar.percent > 0 {
                let width = (track.w * bar.percent / 100).max(track.h);
                c.fill_round(Rect { w: width, ..track }, self.s(2), t.bar(bar.percent));
            }
            line.y += line.h;
        }
    }

    fn draw_login(&self, c: &Canvas, label: &str, can_register: bool, rect: Rect, over: bool) {
        let (t, f, pad, size) = (&self.theme, &self.fonts, self.s(CARD_PAD), self.s(AVATAR_SIZE));
        c.stroke(rect, self.s(8), t.sub, 1, true);
        let icon = Rect::new(rect.x + pad, rect.y + (rect.h - size) / 2, size, size);
        c.text(glyph::PERSON, &f.icon, icon, t.sub, Align::Center);

        let mut right = rect.right() - pad;
        if can_register {
            let button = self.register_box(rect);
            c.fill_round(button, self.s(4), if over { t.hover } else { t.card });
            c.stroke(button, self.s(4), t.border, 1, false);
            c.text(REGISTER, &f.body, button, t.text, Align::Center);
            right = button.x - self.s(8);
        }

        let (x, y) = (icon.right() + self.s(10), rect.y + pad);
        c.text("등록 안 된 로그인", &f.body, Rect::new(x, y, right - x, self.s(NAME_LINE)), t.text, Align::Left);
        let line = Rect::new(x, y + self.s(NAME_LINE), right - x, self.s(DETAIL_LINE));
        c.text(label, &f.sub, line, t.sub, Align::Left);
    }

    fn draw_row(&self, c: &Canvas, row: &PanelRow, rect: Rect, over: bool) {
        let (t, f) = (&self.theme, &self.fonts);
        if over {
            c.fill_round(rect, self.s(6), t.hover);
        }

        let icon = Rect::new(rect.x + self.s(8), rect.y, self.s(AVATAR_SIZE), rect.h);
        c.text(row.glyph, &f.icon, icon, if row.danger { t.danger } else { t.sub }, Align::Center);

        let mut right = rect.right() - self.s(CARD_PAD);
        if let Some(on) = row.toggle {
            // 켜면 강조색 바탕에 손잡이가 오른쪽, 끄면 테두리만 있고 손잡이가 왼쪽이다
            let track = Rect::new(right - self.s(36), rect.y + (rect.h - self.s(18)) / 2, self.s(36), self.s(18));
            let knob = self.s(10);
            if on {
                c.fill_round(track, track.h / 2, t.accent);
            } else {
                c.stroke(track, track.h / 2, t.sub, 1, false);
            }
            let x = if on { track.right() - knob - self.s(4) } else { track.x + self.s(4) };
            let color = if on { t.on_accent } else { t.sub };
            c.fill_ellipse(Rect::new(x, track.y + (track.h - knob) / 2, knob, knob), color);
            right = track.x - self.s(8);
        } else if let Some(value) = &row.value {
            let width = f.sub.measure(value);
            c.text(value, &f.sub, Rect::new(right - width, rect.y, width, rect.h), t.sub, Align::Left);
            right -= width + self.s(8);
        }

        let x = icon.right() + self.s(6);
        let color = if row.danger { t.danger } else { t.text };
        c.text(&row.text, &f.body, Rect::new(x, rect.y, right - x, rect.h), color, Align::Left);
    }
}

// ───────────── 창 ─────────────

/// 패널을 붙일 화면과 자리.
#[derive(Clone, Copy, Default)]
struct Anchor {
    area: Rect,
    x: i32,
    from_bottom: bool,
}

pub struct Flyout {
    settings: Rc<PanelSettings>,
    hwnd: Cell<HWND>,
    tip: Cell<HWND>,
    view: RefCell<View>,
    home: RefCell<Option<PageSource>>,
    source: RefCell<Option<PageSource>>,
    anchor: Cell<Anchor>,
    scale: Cell<f32>,
    visible: Cell<bool>,
    tracking: Cell<bool>,

    /// 패널이 마지막으로 닫힌 때(GetTickCount64).
    hidden_at: Cell<u64>,
    me: std::rc::Weak<Flyout>,
}

impl Flyout {
    pub fn new(settings: Rc<PanelSettings>) -> Rc<Flyout> {
        Rc::new_cyclic(|me| Flyout {
            settings,
            hwnd: Cell::new(null_mut()),
            tip: Cell::new(null_mut()),
            view: RefCell::new(View::new()),
            home: RefCell::new(None),
            source: RefCell::new(None),
            anchor: Cell::default(),
            scale: Cell::new(1.0),
            visible: Cell::new(false),
            tracking: Cell::new(false),
            hidden_at: Cell::new(0),
            me: me.clone(),
        })
    }

    /// 만들어 둔 창에 붙인다. 이 창의 메시지는 handle 로 넘어와야 한다.
    pub fn attach(&self, hwnd: HWND) {
        self.hwnd.set(hwnd);
        unsafe {
            let tip = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                null_mut(),
                WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                hwnd,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            self.tip.set(tip);
        }
        self.set_tip(TTM_ADDTOOLW, "");
    }

    fn set_tip(&self, message: u32, text: &str) {
        let mut text = wide(text);
        unsafe {
            let mut tool: TTTOOLINFOW = std::mem::zeroed();
            tool.cbSize = size_of::<TTTOOLINFOW>() as u32;
            tool.uFlags = TTF_IDISHWND | TTF_SUBCLASS;
            tool.hwnd = self.hwnd.get();
            tool.uId = self.hwnd.get() as usize;
            tool.lpszText = text.as_mut_ptr();
            SendMessageW(self.tip.get(), message, 0, &raw const tool as LPARAM);
        }
    }

    // ───────────── 열기 · 바꾸기 ─────────────

    pub fn is_visible(&self) -> bool {
        self.visible.get()
    }

    /// 닫힌 지 몇 밀리초 됐는지.
    pub fn hidden_for(&self) -> u64 {
        unsafe { GetTickCount64() }.saturating_sub(self.hidden_at.get())
    }

    /// 마우스 곁에 첫 화면을 띄운다.
    pub fn show_at_cursor(&self, home: PageSource) {
        *self.home.borrow_mut() = Some(home.clone());
        *self.source.borrow_mut() = Some(home);
        self.reset_position();

        unsafe {
            let mut cursor = POINT { x: 0, y: 0 };
            GetCursorPos(&mut cursor);
            let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(monitor, &mut info);
            let area = Rect::from(info.rcWork);
            self.anchor.set(Anchor { area, x: cursor.x, from_bottom: cursor.y >= area.y + area.h / 2 });

            // 배율은 패널이 뜰 모니터를 따른다
            let (mut dpi, mut same) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            self.scale.set(dpi as f32 / 96.0);

            self.visible.set(true);
            self.fill();
            ShowWindow(self.hwnd.get(), SW_SHOW);
            SetForegroundWindow(self.hwnd.get());
        }
    }

    fn reset_position(&self) {
        let mut view = self.view.borrow_mut();
        view.scroll = 0;
        view.focus = None;
    }

    /// 같은 자리에서 다른 화면으로 바꾼다.
    pub fn go(&self, source: PageSource) {
        *self.source.borrow_mut() = Some(source);
        self.reset_position();
        self.reload();
    }

    /// 떠 있으면 지금 화면을 새 값으로 다시 그린다.
    pub fn reload(&self) {
        if self.visible.get() {
            self.fill();
        }
    }

    pub fn hide(&self) {
        if !self.visible.replace(false) {
            return;
        }
        self.hidden_at.set(unsafe { GetTickCount64() });
        {
            let mut view = self.view.borrow_mut();
            view.focus = None;
            view.pressed = None;
        }
        self.set_hot(None);
        unsafe { ShowWindow(self.hwnd.get(), SW_HIDE) };
    }

    fn go_home(&self) {
        let home = self.home.borrow().clone();
        if let Some(home) = home {
            self.go(home);
        }
    }

    fn set_page(&self, page: PanelPage, scale: f32, theme: Theme) {
        let me = self.me.clone();
        let go_home: Action = Rc::new(move || {
            if let Some(me) = me.upgrade() {
                me.go_home();
            }
        });
        self.view.borrow_mut().set_page(page, scale, theme, go_home);
    }

    fn fill(&self) {
        // #01. 내용을 만들어 배치한다
        let source = self.source.borrow().clone();
        let Some(source) = source else { return };
        let page = source();
        let theme = Theme::for_mode(self.settings.mode());
        self.set_page(page, self.scale.get(), theme);

        // #02. 화면 아래쪽 아이콘이면 아래 끝에, 위쪽이면 위 끝에 붙인다. 길면 화면 높이까지만 쓰고 스크롤한다.
        let anchor = self.anchor.get();
        let area = anchor.area;
        let (bounds, rounded) = {
            let mut view = self.view.borrow_mut();
            let (gap, width) = (view.s(SCREEN_GAP), view.width);
            let height = view.full_height().min(area.h - gap * 2);
            view.set_height(height);
            let left = area.x + gap;
            let x = (anchor.x - width / 2).clamp(left, left.max(area.right() - gap - width));
            let y = if anchor.from_bottom { area.bottom() - gap - height } else { area.y + gap };
            (Rect::new(x, y, width, height), view.rounded)
        };

        let hwnd = self.hwnd.get();
        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST, bounds.x, bounds.y, bounds.w, bounds.h, SWP_NOACTIVATE);
            if rounded {
                let (round, border) = (DWMWCP_ROUND, colorref(theme.border));
                DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &raw const round as _, 4);
                DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, &raw const border as _, 4);
            }
        }

        // #03. 자리가 달라졌을 수 있어 마우스 아래에 무엇이 있는지 다시 본다
        self.set_hot(self.hit_cursor());
        self.invalidate();
    }

    fn hit_cursor(&self) -> Option<usize> {
        let mut point = POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut point);
            ScreenToClient(self.hwnd.get(), &mut point);
        }
        self.view.borrow().hit(point.x, point.y)
    }

    fn invalidate(&self) {
        unsafe { InvalidateRect(self.hwnd.get(), std::ptr::null(), 0) };
    }

    /// 창을 띄우지 않고 그림으로 그린다. hot 은 마우스를 올린 것으로 칠 항목의 차례다.
    /// height 를 주면 그 높이(배율 100% 기준)까지만 쓰고, scroll 만큼 본문을 내린 모습을 그린다.
    #[cfg(test)]
    pub fn preview(
        &self,
        page: PanelPage,
        scale: f32,
        theme: Theme,
        hot: Option<usize>,
        height: Option<i32>,
        scroll: i32,
    ) -> Canvas {
        self.set_page(page, scale, theme);
        let mut view = self.view.borrow_mut();
        view.scroll = view.s(scroll);
        let full = view.full_height();
        let height = height.map_or(full, |limit| full.min(view.s(limit)));
        view.set_height(height);
        view.hot = hot.and_then(|i| view.zones.iter().position(|z| z.area == Area::Body && z.owner == i && !z.inner));
        view.draw()
    }

    // ───────────── 마우스 · 키보드 ─────────────

    fn set_hot(&self, index: Option<usize>) {
        let tip = {
            let mut view = self.view.borrow_mut();
            if view.hot == index {
                return;
            }
            view.hot = index;
            index.map_or("", |i| view.zones[i].tip)
        };
        self.set_tip(TTM_UPDATETIPTEXTW, tip);
        if tip.is_empty() {
            unsafe { SendMessageW(self.tip.get(), TTM_POP, 0, 0) };
        }
        self.invalidate();
    }

    fn click(&self, index: Option<usize>) {
        let click = index.and_then(|i| self.view.borrow().zones.get(i).and_then(|z| z.click.clone()));
        if let Some(click) = click {
            click();
        }
    }

    fn hit_at(&self, lparam: LPARAM) -> Option<usize> {
        self.view.borrow().hit(lparam as i16 as i32, (lparam >> 16) as i16 as i32)
    }

    fn key(&self, key: u16) {
        let step = match key {
            VK_ESCAPE => {
                let can_go_back = self.view.borrow().page.can_go_back;
                return if can_go_back { self.go_home() } else { self.hide() };
            }
            VK_RETURN | VK_SPACE => {
                let focus = self.view.borrow().focus;
                return self.click(focus);
            }
            VK_TAB if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 => -1,
            VK_DOWN | VK_TAB => 1,
            VK_UP => -1,
            _ => return,
        };
        self.view.borrow_mut().move_focus(step);
        self.invalidate();
    }

    fn wheel(&self, delta: i16) {
        let moved = {
            let mut view = self.view.borrow_mut();
            let next = (view.scroll - delta.signum() as i32 * view.s(WHEEL_STEP)).clamp(0, view.max_scroll());
            std::mem::replace(&mut view.scroll, next) != next
        };
        if moved {
            self.set_hot(self.hit_cursor());
            self.invalidate();
        }
    }

    fn paint(&self) {
        let canvas = self.view.borrow().draw();
        unsafe {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(self.hwnd.get(), &mut paint);
            canvas.copy_to(dc);
            EndPaint(self.hwnd.get(), &paint);
        }
    }

    /// 창의 메시지를 처리한다. 처리하지 않은 것은 None 이다.
    pub fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_PAINT => self.paint(),
            WM_ERASEBKGND => return Some(1),
            WM_ACTIVATE if wparam as u16 as u32 == WA_INACTIVE => self.hide(),
            WM_MOUSEMOVE => {
                if !self.tracking.replace(true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd.get(),
                        dwHoverTime: 0,
                    };
                    unsafe { TrackMouseEvent(&mut track) };
                }
                self.set_hot(self.hit_at(lparam));
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                self.set_hot(None);
            }
            WM_LBUTTONDOWN => {
                let hit = self.hit_at(lparam);
                self.view.borrow_mut().pressed = hit;
                unsafe { SetCapture(self.hwnd.get()) };
            }
            WM_LBUTTONUP => {
                unsafe { ReleaseCapture() };
                let hit = self.hit_at(lparam);
                let pressed = self.view.borrow_mut().pressed.take();
                if hit == pressed {
                    self.click(hit);
                }
            }
            WM_MOUSEWHEEL => self.wheel((wparam >> 16) as i16),
            WM_KEYDOWN => self.key(wparam as u16),
            WM_SETCURSOR if lparam as u16 as u32 == HTCLIENT => {
                let view = self.view.borrow();
                let hand = view.hot.is_some_and(|i| view.zones[i].click.is_some());
                drop(view);
                unsafe { SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW })) };
                return Some(1);
            }
            WM_DPICHANGED => {
                self.scale.set(wparam as u16 as f32 / 96.0);
                self.reload();
            }
            WM_CLOSE => self.hide(),
            _ => return None,
        }
        Some(0)
    }
}
