//! 그리기 도구. 도형은 GDI+ 로 매끈하게, 글자는 GDI 로 그린다.

use std::ptr::{null, null_mut};
use std::sync::Once;

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HICON, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SystemParametersInfoW,
};

use crate::settings::Rgb;
use crate::util::{from_wide, wide};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn moved(self, dy: i32) -> Self {
        Rect { y: self.y + dy, ..self }
    }

    fn native(&self) -> RECT {
        RECT { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}

/// 0xRRGGBB 를 Windows 의 0xBBGGRR 로 바꾼다.
pub fn colorref(color: Rgb) -> u32 {
    (color & 0xFF) << 16 | color & 0xFF00 | color >> 16 & 0xFF
}

fn argb(color: Rgb) -> u32 {
    0xFF00_0000 | color
}

// GDI+ 는 프로그램이 끝날 때까지 켜 둔다
fn start_gdiplus() {
    static START: Once = Once::new();
    START.call_once(|| unsafe {
        let mut input: GdiplusStartupInput = std::mem::zeroed();
        input.GdiplusVersion = 1;
        let mut token = 0;
        GdiplusStartup(&mut token, &input, null_mut());
    });
}

// ───────────── 글꼴 ─────────────

/// 글꼴 하나와, 글의 너비를 재는 데 쓰는 화면.
pub struct Font {
    font: HFONT,
    dc: HDC,
}

impl Font {
    /// pixels 는 글자 높이다.
    pub fn new(family: &str, pixels: f32, bold: bool) -> Font {
        let family = wide(family);
        let weight = if bold { FW_BOLD } else { FW_NORMAL } as i32;
        unsafe {
            let font = CreateFontW(
                -(pixels.round() as i32),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                DEFAULT_QUALITY as u32,
                0,
                family.as_ptr(),
            );
            let dc = CreateCompatibleDC(null_mut());
            SelectObject(dc, font as _);
            Font { font, dc }
        }
    }

    /// 한 줄로 적었을 때의 너비.
    pub fn measure(&self, text: &str) -> i32 {
        let mut text = wide(text);
        let mut rect = RECT { left: 0, top: 0, right: i32::MAX, bottom: i32::MAX };
        unsafe {
            DrawTextW(self.dc, text.as_mut_ptr(), -1, &mut rect, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        }
        rect.right - rect.left
    }

    /// 낱말 사이에서만 줄을 바꾼다. Windows 의 줄바꿈은 한글을 글자 중간에서 자른다.
    pub fn wrap(&self, text: &str, width: i32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            match lines.last_mut() {
                Some(line) if self.measure(&format!("{line} {word}")) <= width => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.into()),
            }
        }
        lines
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.font as _);
        }
    }
}

/// Windows 가 메시지 창에 쓰는 글꼴의 이름.
pub fn message_font_family() -> String {
    unsafe {
        let mut metrics: NONCLIENTMETRICSW = std::mem::zeroed();
        metrics.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, metrics.cbSize, &raw mut metrics as _, 0);
        let name = from_wide(&metrics.lfMessageFont.lfFaceName);
        if ok == 0 || name.is_empty() { "Segoe UI".into() } else { name }
    }
}

/// 아이콘 글꼴. Windows 11 에는 Fluent, 10 에는 MDL2 가 있다.
pub fn icon_font_family() -> &'static str {
    const FLUENT: &str = "Segoe Fluent Icons";
    unsafe extern "system" fn found(_: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, hit: isize) -> i32 {
        unsafe { *(hit as *mut bool) = true };
        0
    }
    let mut hit = false;
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut query: LOGFONTW = std::mem::zeroed();
        query.lfCharSet = DEFAULT_CHARSET;
        for (slot, c) in query.lfFaceName.iter_mut().zip(wide(FLUENT)) {
            *slot = c;
        }
        EnumFontFamiliesExW(dc, &query, Some(found), &raw mut hit as isize, 0);
        DeleteDC(dc);
    }
    if hit { FLUENT } else { "Segoe MDL2 Assets" }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Right,
    Center,
}

// ───────────── 그림 ─────────────

/// 메모리에 있는 그림. 여기에 다 그린 뒤 창으로 한 번에 옮긴다.
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    #[cfg(test)]
    bits: *const u32,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Canvas {
        start_gdiplus();
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, bitmap as _);
            SetBkMode(dc, TRANSPARENT as i32);
            Canvas {
                width,
                height,
                dc,
                bitmap,
                old,
                #[cfg(test)]
                bits: bits as _,
            }
        }
    }

    /// 창의 화면으로 옮긴다.
    pub fn copy_to(&self, target: HDC) {
        unsafe { BitBlt(target, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY) };
    }

    /// 그 자리의 색(0xRRGGBB).
    #[cfg(test)]
    pub fn pixel(&self, x: i32, y: i32) -> Rgb {
        assert!(!self.bits.is_null() && x >= 0 && x < self.width && y >= 0 && y < self.height);
        unsafe {
            GdiFlush();
            *self.bits.add((y * self.width + x) as usize) & 0xFF_FFFF
        }
    }

    pub fn fill(&self, rect: Rect, color: Rgb) {
        unsafe {
            let brush = CreateSolidBrush(colorref(color));
            FillRect(self.dc, &rect.native(), brush);
            DeleteObject(brush as _);
        }
    }

    // GDI 의 글자와 순서가 섞이지 않게, 도형 하나를 그릴 때마다 GDI+ 를 열고 닫는다
    fn smooth(&self, draw: impl FnOnce(*mut GpGraphics)) {
        unsafe {
            let mut g = null_mut();
            if GdipCreateFromHDC(self.dc, &mut g) == Ok {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                draw(g);
                GdipDeleteGraphics(g);
            }
        }
    }

    pub fn fill_round(&self, rect: Rect, radius: i32, color: Rgb) {
        self.smooth(|g| fill_round(g, rect, radius, argb(color)));
    }

    pub fn fill_ellipse(&self, rect: Rect, color: Rgb) {
        self.smooth(|g| unsafe {
            let brush = solid(argb(color));
            GdipFillEllipseI(g, brush as _, rect.x, rect.y, rect.w, rect.h);
            GdipDeleteBrush(brush as _);
        });
    }

    /// 선이 칸 밖으로 나가지 않게 굵기만큼 안쪽에 그린다.
    pub fn stroke(&self, rect: Rect, radius: i32, color: Rgb, width: i32, dashed: bool) {
        let width = width.max(1);
        let inside = Rect::new(rect.x + width / 2, rect.y + width / 2, rect.w - width, rect.h - width);
        self.smooth(|g| unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(argb(color), width as f32, UnitWorld, &mut pen);
            if dashed {
                GdipSetPenDashArray(pen, [4.0f32, 3.0].as_ptr(), 2);
            }
            let path = round_path(inside, radius);
            GdipDrawPath(g, pen, path);
            GdipDeletePath(path);
            GdipDeletePen(pen);
        });
    }

    /// 한 줄을 칸의 세로 가운데에 적는다. 넘치면 말줄임표로 줄인다.
    pub fn text(&self, text: &str, font: &Font, rect: Rect, color: Rgb, align: Align) {
        let align = match align {
            Align::Left => DT_LEFT | DT_END_ELLIPSIS,
            Align::Right => DT_RIGHT | DT_END_ELLIPSIS,
            Align::Center => DT_CENTER,
        };
        let mut text = wide(text);
        unsafe {
            let old = SelectObject(self.dc, font.font as _);
            SetTextColor(self.dc, colorref(color));
            let mut rect = rect.native();
            DrawTextW(self.dc, text.as_mut_ptr(), -1, &mut rect, align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap as _);
            DeleteDC(self.dc);
        }
    }
}

fn solid(argb: u32) -> *mut GpSolidFill {
    let mut brush = null_mut();
    unsafe { GdipCreateSolidFill(argb, &mut brush) };
    brush
}

fn round_path(r: Rect, radius: i32) -> *mut GpPath {
    let mut path = null_mut();
    unsafe {
        GdipCreatePath(FillModeAlternate, &mut path);
        let d = (radius * 2).min(r.w).min(r.h);
        if d <= 0 {
            GdipAddPathRectangleI(path, r.x, r.y, r.w, r.h);
            return path;
        }
        GdipAddPathArcI(path, r.x, r.y, d, d, 180.0, 90.0);
        GdipAddPathArcI(path, r.right() - d, r.y, d, d, 270.0, 90.0);
        GdipAddPathArcI(path, r.right() - d, r.bottom() - d, d, d, 0.0, 90.0);
        GdipAddPathArcI(path, r.x, r.bottom() - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
    }
    path
}

fn fill_round(g: *mut GpGraphics, rect: Rect, radius: i32, argb: u32) {
    unsafe {
        let (path, brush) = (round_path(rect, radius), solid(argb));
        GdipFillPath(g, brush as _, path);
        GdipDeleteBrush(brush as _);
        GdipDeletePath(path);
    }
}

// ───────────── 알림 영역 아이콘 ─────────────

// 원본 크기. Windows 가 배율에 맞춰 줄여 쓴다.
const ICON_SIZE: i32 = 32;

// 사용률이 이 값을 넘으면 아이콘 막대를 경고색으로 그린다
const ICON_WARN_PERCENT: i32 = 90;
const ICON_WARN: Rgb = 0xFFE04D;

/// 바탕색 둥근 네모에 계정 이름 첫 글자를 그린다. 사용률이 있으면 아래에 막대로 채운다.
/// 다 쓴 아이콘은 부른 쪽이 DestroyIcon 으로 지운다.
pub fn make_icon(letter: &str, back: Rgb, percent: Option<i32>) -> HICON {
    const BAR_HEIGHT: i32 = 6;
    const BAR_MARGIN: i32 = 4;
    const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x26200A;

    start_gdiplus();
    unsafe {
        let mut bitmap = null_mut();
        GdipCreateBitmapFromScan0(ICON_SIZE, ICON_SIZE, 0, PIXEL_FORMAT_32BPP_ARGB, null(), &mut bitmap);
        let mut g = null_mut();
        GdipGetImageGraphicsContext(bitmap as _, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
        GdipGraphicsClear(g, 0);
        fill_round(g, Rect::new(1, 1, ICON_SIZE - 2, ICON_SIZE - 2), 8, argb(back));

        // 막대가 있으면 글자를 그만큼 위로 올린다
        let (font_size, text_height) =
            if percent.is_some() { (17.0, ICON_SIZE - BAR_HEIGHT - 1) } else { (19.0, ICON_SIZE) };
        let (name, letter) = (wide("Segoe UI"), wide(letter));
        let (mut family, mut font, mut format) = (null_mut(), null_mut(), null_mut());
        GdipCreateFontFamilyFromName(name.as_ptr(), null_mut(), &mut family);
        GdipCreateFont(family, font_size, FontStyleBold, UnitPixel, &mut font);
        GdipCreateStringFormat(0, 0, &mut format);
        GdipSetStringFormatAlign(format, StringAlignmentCenter);
        GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
        let area = RectF { X: 0.0, Y: 0.0, Width: ICON_SIZE as f32, Height: text_height as f32 };
        let white = solid(argb(0xFFFFFF));
        GdipDrawString(g, letter.as_ptr(), -1, font, &area, format, white as _);
        GdipDeleteStringFormat(format);
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);

        if let Some(used) = percent {
            let (y, width) = (ICON_SIZE - BAR_HEIGHT - 3, ICON_SIZE - BAR_MARGIN * 2);
            let track = solid(110 << 24);
            GdipFillRectangleI(g, track as _, BAR_MARGIN, y, width, BAR_HEIGHT);
            GdipDeleteBrush(track as _);
            let filled = (width as f64 * used as f64 / 100.0).round_ties_even() as i32;
            let fill = solid(argb(if used >= ICON_WARN_PERCENT { ICON_WARN } else { 0xFFFFFF }));
            GdipFillRectangleI(g, fill as _, BAR_MARGIN, y, filled, BAR_HEIGHT);
            GdipDeleteBrush(fill as _);
        }

        let mut icon = null_mut();
        GdipCreateHICONFromBitmap(bitmap, &mut icon);
        GdipDeleteBrush(white as _);
        GdipDeleteGraphics(g);
        GdipDisposeImage(bitmap as _);
        icon
    }
}
