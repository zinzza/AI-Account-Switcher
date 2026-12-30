"""English version of the intro video.

Usage: python scripts/make-intro-en.py assets/intro.mp4 <work dir> assets/intro.en.mp4 [--still t1,t2,...]

Needs Pillow, NumPy, ffmpeg on PATH, and the Segoe UI fonts that ship with Windows.
The README preview is made from the result:
  ffmpeg -i assets/intro.en.mp4 -an -vf fps=15,scale=896:504:flags=lanczos -c:v libwebp -q:v 70 -loop 0 assets/intro.en.webp

Background and music come from the original video. Everything else is redrawn.
"""
import subprocess
import sys
from functools import lru_cache

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

SRC, WORK, OUT = sys.argv[1], sys.argv[2], sys.argv[3]
STILLS = None
if len(sys.argv) > 5 and sys.argv[4] == "--still":
    STILLS = [float(v) for v in sys.argv[5].split(",")]

W, H, FPS, DUR = 1920, 1080, 30, 16.0
S = 2  # sprites are drawn at 2x and scaled down

FONTS = "C:/Windows/Fonts/"
WHITE = (255, 255, 255)
GREEN = (62, 214, 160)
CORAL = (242, 105, 92)
BLUE = (76, 184, 242)
ACCENT = (96, 205, 255)
YELLOW = (245, 185, 66)

I_REFRESH, I_GEAR, I_ADD, I_MORE = "\ue72c", "\ue713", "\ue710", "\ue712"
I_BACK, I_UP, I_WIFI, I_VOL, I_CLOCK = "\ue72b", "\ue70e", "\ue701", "\ue767", "\ue823"


@lru_cache(None)
def font(name, size):
    return ImageFont.truetype(FONTS + name, int(round(size * S)))


def R(size):
    return font("segoeui.ttf", size)


def B(size):
    return font("segoeuib.ttf", size)


def HB(size):
    return font("seguibl.ttf", size)


def IC(size):
    return font("SegoeIcons.ttf", size)


class Cv:
    """Drawing surface in base pixels, stored at S times the size."""

    def __init__(self, w, h):
        self.im = Image.new("RGBA", (int(w * S), int(h * S)), (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.im)

    def rect(self, x0, y0, x1, y1, r=0, fill=None, outline=None, width=0):
        self.d.rounded_rectangle(
            [x0 * S, y0 * S, x1 * S - 1, y1 * S - 1], radius=r * S, fill=fill, outline=outline, width=int(width * S)
        )

    def circle(self, cx, cy, r, fill):
        self.d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=fill)

    def text(self, x, y, s, f, fill, anchor="lm"):
        self.d.text((x * S, y * S), s, font=f, fill=fill, anchor=anchor)

    def width(self, s, f):
        return self.d.textlength(s, font=f) / S

    def bar(self, x0, x1, y, frac, color, track=(72, 72, 72), t=8):
        self.rect(x0, y - t / 2, x1, y + t / 2, r=t / 2, fill=track)
        if frac > 0:
            self.rect(x0, y - t / 2, x0 + (x1 - x0) * frac, y + t / 2, r=t / 2, fill=color)


# ---------------------------------------------------------------- sprites

CARD_W, CARD_H = 838, 230


def card(letter, color, name, plan, rows, active=False, hover=False):
    c = Cv(CARD_W, CARD_H)
    c.rect(0, 0, CARD_W, CARD_H, r=16, fill=(56, 56, 56) if hover else (38, 38, 38))
    if active:
        c.rect(0, 0, CARD_W, CARD_H, r=16, outline=ACCENT, width=4)
    c.circle(61, 61, 34, color)
    c.text(61, 59, letter, B(33), WHITE, "mm")
    c.text(121, 59, name, R(36), (236, 236, 236))
    bx = 121 + c.width(name, R(36)) + 18
    bw = c.width(plan, R(27)) + 28
    c.rect(bx, 41, bx + bw, 81, r=8, fill=(60, 60, 60))
    c.text(bx + 14, 60, plan, R(27), (172, 172, 172))
    if active:
        c.text(746, 60, "In use", R(28), ACCENT, "rm")
    c.text(786, 62, I_MORE, IC(30), (222, 222, 222), "mm")
    for y, (label, frac, color, right) in zip((138, 182), rows):
        c.text(28, y - 2, label, R(31), (172, 172, 172))
        c.bar(130, 556, y, frac, color)
        c.text(810, y - 2, right, R(31), (204, 204, 204), "rm")
    return c.im


P_ROWS = [("5 hr", 1.0, CORAL, "100% · 19:00"), ("Week", 0.47, BLUE, "47% · 6/12 09:00")]
W_ROWS = [("5 hr", 0.42, BLUE, "42% · 14:30"), ("Week", 0.18, BLUE, "18% · 6/14 10:00")]
P_COLOR, W_COLOR = (26, 166, 126), (59, 130, 246)

C1_ACTIVE = card("P", P_COLOR, "Personal", "plus", P_ROWS, active=True)
C1_PLAIN = card("P", P_COLOR, "Personal", "plus", P_ROWS)
C2_PLAIN = card("W", W_COLOR, "Work", "team", W_ROWS)
C2_HOVER = card("W", W_COLOR, "Work", "team", W_ROWS, hover=True)
C2_ACTIVE = card("W", W_COLOR, "Work", "team", W_ROWS, active=True)
C2_ACTIVE_HOVER = card("W", W_COLOR, "Work", "team", W_ROWS, active=True, hover=True)

PANEL_X, PANEL_Y, PANEL_W, PANEL_H = 930, 48, 882, 832


def panel_chrome():
    c = Cv(PANEL_W, PANEL_H)
    c.rect(0, 0, PANEL_W, PANEL_H, r=22, fill=(30, 30, 30), outline=(64, 64, 64), width=2)
    c.text(40, 54, "AI Account Switcher", B(35), WHITE)
    c.text(696, 54, "Just updated", R(29), (150, 150, 150), "rm")
    c.text(745, 56, I_REFRESH, IC(38), (226, 226, 226), "mm")
    c.text(823, 56, I_GEAR, IC(38), (226, 226, 226), "mm")
    c.text(40, 154, "Codex", R(30), (164, 164, 164))
    c.rect(30, 713, 852, 715, fill=(52, 52, 52))
    c.text(72, 768, I_ADD, IC(32), (226, 226, 226), "mm")
    c.text(125, 766, "Add account", R(34), (228, 228, 228))
    return c.im


SUB_X, SUB_Y, SUB_W, SUB_H = 945, 291, 870, 393


def submenu():
    c = Cv(SUB_W, SUB_H)
    c.rect(0, 0, SUB_W, SUB_H, r=22, fill=(30, 30, 30), outline=(64, 64, 64), width=2)
    c.text(60, 64, I_BACK, IC(32), (226, 226, 226), "mm")
    c.text(115, 62, "Add account", B(34), WHITE)
    for y, name, note in ((152, "Codex", ""), (242, "Claude", "Desktop app"), (332, "Claude Code", "Terminal")):
        c.text(72, y + 2, I_ADD, IC(30), (226, 226, 226), "mm")
        c.text(125, y, name, R(33), (228, 228, 228))
        if note:
            c.text(822, y, note, R(28), (150, 150, 150), "rm")
    return c.im


TRAY_X, TRAY_Y, TRAY_W, TRAY_H = 1125, 907, 683, 104


def tray(letter, color, bar_color, frac):
    c = Cv(TRAY_W, TRAY_H)
    c.rect(0, 0, TRAY_W, TRAY_H, r=22, fill=(255, 255, 255, 18), outline=(255, 255, 255, 46), width=2)
    # the left end fades into the background
    a = np.asarray(c.im).copy()
    ramp = np.clip(np.arange(a.shape[1]) / (240 * S), 0, 1) ** 1.5
    a[..., 3] = (a[..., 3] * ramp[None, :]).astype(np.uint8)
    c.im = Image.fromarray(a, "RGBA")
    c.d = ImageDraw.Draw(c.im)
    c.text(163, 53, I_UP, IC(28), (236, 236, 236), "mm")
    c.rect(240, 20, 302, 82, r=12, fill=color)
    c.text(271, 43, letter, B(32), WHITE, "mm")
    c.rect(248, 66, 294, 73, r=3, fill=(255, 255, 255, 70))
    c.rect(248, 66, 248 + 46 * frac, 73, r=3, fill=bar_color)
    c.text(378, 53, I_WIFI, IC(34), (236, 236, 236), "mm")
    c.text(476, 53, I_VOL, IC(34), (236, 236, 236), "mm")
    c.text(552, 52, "13:25", B(32), WHITE)
    return c.im


TEXT_X, TEXT_Y = 112, 360


def headline(parts1, parts2, sub, limit=740):
    """Two heavy lines and a small one. Each line is a list of (text, color)."""
    c = Cv(820, 440)
    size = 96
    while max(sum(c.width(t, HB(size)) for t, _ in p) for p in (parts1, parts2)) > limit:
        size -= 2
    for y, parts in ((85, parts1), (85 + size * 1.24, parts2)):
        x = 0
        for t, col in parts:
            c.text(x, y, t, HB(size), col)
            x += c.width(t, HB(size))
    c.text(2, 85 + size * 1.24 + size * 0.5 + 78, sub, R(38), (204, 208, 216))
    return c.im


def stat(label, number, color, frac, reset):
    c = Cv(820, 460)
    c.text(0, 36, label, B(40), WHITE)
    c.text(-6, 292, number, HB(196), color, "ls")
    c.text(-6 + c.width(number, HB(196)) + 6, 292, "%", HB(124), color, "ls")
    c.bar(0, 540, 342, frac, color, track=(60, 72, 88))
    c.text(18, 416, I_CLOCK, IC(34), color, "mm")
    c.text(50, 414, reset, R(36), (224, 226, 232))
    return c.im


def cursor():
    c = Cv(60, 80)
    pts = [(4, 4), (4, 58), (16, 46), (25, 66), (34, 62), (25, 43), (42, 43)]
    c.d.polygon([(x * S, y * S) for x, y in pts], fill=WHITE, outline=(0, 0, 0), width=int(2.5 * S))
    shadow = Image.new("RGBA", c.im.size, (0, 0, 0, 0))
    ImageDraw.Draw(shadow).polygon([((x + 3) * S, (y + 5) * S) for x, y in pts], fill=(0, 0, 0, 120))
    shadow = shadow.filter(ImageFilter.GaussianBlur(4 * S))
    shadow.alpha_composite(c.im)
    return shadow


def shadow_for(w, h, r, pad=70, strength=130):
    c = Cv(w + pad * 2, h + pad * 2)
    c.rect(pad, pad + 14, pad + w, pad + h + 14, r=r, fill=(0, 0, 0, strength))
    return c.im.filter(ImageFilter.GaussianBlur(24 * S)), pad


CHROME = panel_chrome()
SUBMENU = submenu()
TRAY_P = tray("P", P_COLOR, YELLOW, 1.0)
TRAY_W_ = tray("W", W_COLOR, WHITE, 0.42)
CURSOR = cursor()
PANEL_SHADOW, PANEL_PAD = shadow_for(PANEL_W, PANEL_H, 22)
SUB_SHADOW, SUB_PAD = shadow_for(SUB_W, SUB_H, 22)
CARD_SHADOW, CARD_PAD = shadow_for(CARD_W, CARD_H, 16, strength=150)

T_SWITCH = headline([("Switch accounts", WHITE)], [("without logging in", GREEN)], "Codex · Claude · Claude Code")
T_DONE = headline([("Switched to", WHITE)], [("Work", BLUE), (" account", WHITE)], "The tray icon changes too.", limit=610)
T_ADD = headline([("Add more accounts", WHITE)], [("from the tray", GREEN)], "Log in just once per account.")
T_STAT_P = stat("Personal · 5-hour usage", "100", CORAL, 1.0, "Resets 19:00")
T_STAT_W = stat("Work · 5-hour usage", "42", BLUE, 0.42, "Resets 14:30")


# ---------------------------------------------------------------- background

def grab(t, name):
    path = f"{WORK}/{name}.png"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", str(t), "-i", SRC, "-frames:v", "1", path], check=True)
    return np.asarray(Image.open(path).convert("RGB")).astype(np.float32)


def background():
    base = grab(14.5, "bg_a")  # no panel on screen
    low = grab(5.0, "bg_b")  # no tray on screen
    # tray and cursor: take that part from the other frame, feathered
    mask = Image.new("L", (W, H), 0)
    ImageDraw.Draw(mask).rectangle([1085, 880, 1850, 1050], fill=255)
    m = np.asarray(mask.filter(ImageFilter.GaussianBlur(14))).astype(np.float32)[..., None] / 255
    base = base * (1 - m) + low * m
    # headline: the background there is a smooth gradient, so interpolate over it
    x0, x1, y0, y1 = 96, 716, 386, 730
    top = base[y0 - 6:y0, x0:x1].mean(axis=0)
    bot = base[y1:y1 + 6, x0:x1].mean(axis=0)
    k = np.linspace(0, 1, y1 - y0)[:, None, None]
    fill = top[None] * (1 - k) + bot[None] * k
    fm = Image.new("L", (W, H), 0)
    ImageDraw.Draw(fm).rectangle([x0 + 6, y0 + 6, x1 - 6, y1 - 6], fill=255)
    fmask = np.asarray(fm.filter(ImageFilter.GaussianBlur(5))).astype(np.float32)[y0:y1, x0:x1, None] / 255
    base[y0:y1, x0:x1] = base[y0:y1, x0:x1] * (1 - fmask) + fill * fmask
    return Image.fromarray(base.clip(0, 255).astype(np.uint8), "RGB").convert("RGBA")


# ---------------------------------------------------------------- animation helpers

def ease(v):
    v = min(1.0, max(0.0, v))
    return 4 * v * v * v if v < 0.5 else 1 - (-2 * v + 2) ** 3 / 2


def ramp(t, a, b):
    return ease((t - a) / (b - a))


def window(t, i0, i1, o0, o1):
    """0 → 1 between i0 and i1, back to 0 between o0 and o1."""
    return ramp(t, i0, i1) * (1 - ramp(t, o0, o1))


def track(t, keys):
    """Eased interpolation through (time, value...) keys."""
    if t <= keys[0][0]:
        return keys[0][1:]
    for a, b in zip(keys, keys[1:]):
        if t <= b[0]:
            k = ease((t - a[0]) / (b[0] - a[0]))
            return tuple(p + (q - p) * k for p, q in zip(a[1:], b[1:]))
    return keys[-1][1:]


@lru_cache(maxsize=256)
def scaled(key, w, h):
    return SPRITES[key].resize((w, h), Image.LANCZOS)


SPRITES = {}


def put(frame, key, spr, x, y, alpha=1.0, scale=1.0):
    if alpha <= 0.003:
        return
    SPRITES[key] = spr
    w = max(1, int(round(spr.width / S * scale)))
    h = max(1, int(round(spr.height / S * scale)))
    im = scaled(key, w, h)
    if alpha < 0.997:
        im = im.copy()
        im.putalpha(im.getchannel("A").point(lambda v: int(v * alpha)))
    x, y = int(round(x)), int(round(y))
    cx0, cy0 = max(0, -x), max(0, -y)
    cx1, cy1 = min(w, W - x), min(h, H - y)
    if cx1 <= cx0 or cy1 <= cy0:
        return
    frame.alpha_composite(im.crop((cx0, cy0, cx1, cy1)), (x + cx0, y + cy0))


# card layouts: (x, y, scale, alpha)
IN_PANEL_1, IN_PANEL_2 = (952, 233, 1.0, 1.0), (952, 483, 1.0, 1.0)
CARD1 = [(0, *IN_PANEL_1), (2.0, *IN_PANEL_1), (2.5, 772, 323, 1.296, 1.0), (4.0, 772, 323, 1.296, 1.0),
         (4.5, 873, 220, 1.05, 0.5), (7.0, 873, 220, 1.05, 0.5), (7.6, *IN_PANEL_1)]
CARD2 = [(0, *IN_PANEL_2), (2.0, *IN_PANEL_2), (2.5, 875, 693, 1.05, 0.45), (4.0, 875, 693, 1.05, 0.45),
         (4.5, 767, 531, 1.304, 1.0), (7.0, 767, 531, 1.304, 1.0), (7.6, *IN_PANEL_2)]
MOUSE = [(0, 1440, 1085), (0.6, 1396, 978), (1.3, 1500, 760), (2.0, 1540, 560), (2.6, 1470, 440),
         (4.0, 1478, 448), (4.6, 1500, 650), (5.8, 1356, 660), (6.6, 1356, 660), (7.6, 1600, 834),
         (9.5, 1650, 870), (10.0, 1410, 855), (10.6, 1150, 824), (11.3, 1150, 824), (11.9, 1240, 850),
         (13.6, 1260, 860), (14.4, 1404, 962), (14.9, 1404, 962), (16.0, 1440, 1085)]
CLICKS = [6.0, 11.0, 14.45]


def render(t, bg):
    f = bg.copy()

    # left column
    switch_a = max(1 - ramp(t, 1.85, 2.1), ramp(t, 14.7, 15.1))
    for key, spr, a in (
        ("t_switch", T_SWITCH, switch_a),
        ("t_stat_p", T_STAT_P, window(t, 2.1, 2.45, 3.9, 4.15)),
        ("t_stat_w", T_STAT_W, window(t, 4.2, 4.5, 5.95, 6.3)),
        ("t_done", T_DONE, window(t, 6.4, 6.75, 9.45, 9.75)),
        ("t_add", T_ADD, window(t, 9.8, 10.15, 14.2, 14.6)),
    ):
        put(f, key, spr, TEXT_X + (1 - a) * 22, TEXT_Y, a)

    # tray
    tray_a = max(1 - ramp(t, 2.0, 2.3), ramp(t, 7.3, 7.8))
    work = ramp(t, 7.0, 7.2) * (1 - ramp(t, 14.45, 14.6))
    put(f, "tray_p", TRAY_P, TRAY_X, TRAY_Y, tray_a * (1 - work))
    put(f, "tray_w", TRAY_W_, TRAY_X, TRAY_Y, tray_a * work)

    # panel
    panel_a = max(1 - ramp(t, 2.0, 2.3), window(t, 7.15, 7.6, 11.25, 11.5), ramp(t, 14.6, 15.0))
    lift = (1 - panel_a) * 14 if (t > 11.2 or t < 2.4) else 0
    put(f, "panel_shadow", PANEL_SHADOW, PANEL_X - PANEL_PAD, PANEL_Y - PANEL_PAD + lift, panel_a)
    put(f, "chrome", CHROME, PANEL_X, PANEL_Y + lift, panel_a)

    # cards
    cards_a = 1.0 if t < 11.25 else max(1 - ramp(t, 11.25, 11.5), ramp(t, 14.6, 15.0))
    back_to_personal = 1.0 if t > 14.5 else 0.0
    to_work = ramp(t, 6.0, 6.25) * (1 - back_to_personal)
    hover = window(t, 4.3, 4.6, 7.0, 7.4)
    x1, y1, s1, a1 = track(t, CARD1)
    x2, y2, s2, a2 = track(t, CARD2)
    zoomed = window(t, 2.0, 2.5, 7.0, 7.6)

    def one(key, plain, active, k_active, x, y, s, a, extra=None, k_extra=0.0):
        a *= cards_a
        if zoomed > 0:
            put(f, key + "_sh", CARD_SHADOW, x - CARD_PAD * s, y - CARD_PAD * s + lift, a * zoomed, s)
        put(f, key + "_p", plain, x, y + lift, a, s)
        if extra is not None:
            put(f, key + "_x", extra, x, y + lift, a * k_extra, s)
        put(f, key + "_a", active, x, y + lift, a * k_active, s)

    first, second = (one, 1), (one, 2)
    order = [1, 2] if s1 <= s2 else [2, 1]  # the larger card goes on top
    for n in order:
        if n == 1:
            one("c1", C1_PLAIN, C1_ACTIVE, 1 - to_work, x1, y1, s1, a1)
        else:
            one("c2", C2_PLAIN, C2_ACTIVE_HOVER if hover > 0.5 else C2_ACTIVE, to_work, x2, y2, s2, a2, C2_HOVER, hover)

    # add-account page
    sub_a = window(t, 11.4, 11.7, 13.8, 14.15)
    if sub_a > 0:
        s = 0.94 + 0.06 * sub_a
        sx = SUB_X + SUB_W * (1 - s) / 2
        sy = SUB_Y + SUB_H * (1 - s) / 2 + (1 - sub_a) * 40
        put(f, "sub_shadow", SUB_SHADOW, sx - SUB_PAD * s, sy - SUB_PAD * s, sub_a, s)
        put(f, "submenu", SUBMENU, sx, sy, sub_a, s)

    # clicks and cursor
    mx, my = track(t, MOUSE)
    for ct in CLICKS:
        k = (t - ct) / 0.4
        if 0 <= k <= 1:
            cx, cy = track(ct, MOUSE)
            r = 14 + 34 * k
            ring = Image.new("RGBA", (int(r * 2 + 12) * S,) * 2, (0, 0, 0, 0))
            ImageDraw.Draw(ring).ellipse(
                [4 * S, 4 * S, ring.width - 4 * S, ring.height - 4 * S],
                outline=(255, 255, 255, int(200 * (1 - k))), width=3 * S,
            )
            put(f, f"ring{ct}{int(k * 100)}", ring, cx - ring.width / S / 2, cy - ring.height / S / 2)
    mouse_a = min(ramp(t, 0.0, 0.3), 1 - ramp(t, 15.6, 16.0))
    put(f, "cursor", CURSOR, mx - 4, my - 4, mouse_a, 1.2)
    return f.convert("RGB")


def main():
    bg = background()
    if STILLS:
        for t in STILLS:
            render(t, bg).save(f"{WORK}/still_{t:05.2f}.png")
        return
    enc = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS),
         "-i", "-", "-i", SRC, "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-preset", "slow", "-crf", "18",
         "-pix_fmt", "yuv420p", "-c:a", "copy", "-movflags", "+faststart", "-metadata", "title=AI Account Switcher",
         "-t", str(DUR), OUT],
        stdin=subprocess.PIPE,
    )
    for i in range(int(DUR * FPS)):
        enc.stdin.write(render(i / FPS, bg).tobytes())
    enc.stdin.close()
    enc.wait()
    print("done", enc.returncode)


main()
