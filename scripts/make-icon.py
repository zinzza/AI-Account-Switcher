"""프로그램 아이콘(assets/icon.ico, assets/icon.png)을 그린다. Pillow 가 필요하다.

python scripts/make-icon.py
"""
import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw

ASSETS = Path(__file__).resolve().parent.parent / "assets"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
TOP, BOTTOM = (45, 140, 255), (72, 61, 214)
WHITE, YELLOW = (255, 255, 255, 255), (255, 224, 77, 255)


def draw(size: int) -> Image.Image:
    scale = 8 if size <= 128 else 4
    n = size * scale
    small = size <= 24

    def px(v):  # 0~100 좌표. 작은 크기는 화소 경계에 맞춰 또렷하게 한다
        return round(v * size / 100) * scale if small else v * n / 100

    # 위에서 아래로 파랑 → 남보라
    column = Image.new("RGBA", (1, n))
    for y in range(n):
        t = y / (n - 1)
        column.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM)) + (255,))
    mask = Image.new("L", (n, n), 0)
    edge = 0 if small else px(3)
    ImageDraw.Draw(mask).rounded_rectangle((edge, edge, n - 1 - edge, n - 1 - edge), n * 0.22, fill=255)
    image = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    image.paste(column.resize((n, n)), (0, 0), mask)

    # 계정을 맞바꾸는 화살표 둘
    d = ImageDraw.Draw(image)
    half = scale if small else px(4.2)
    head = 2.5 * scale if small else px(11.5)
    left, right = px(19), px(81)
    for y, tip, tail in ((px(31), right, left), (px(56), left, right)):
        way = 1 if tip > tail else -1
        base = tip - way * head * 1.15
        d.rounded_rectangle((min(tail, base + way), y - half, max(tail, base + way), y + half), half * 0.8, fill=WHITE)
        d.polygon([(tip, y), (base, y - head), (base, y + head)], fill=WHITE)

    # 사용량 막대
    top, bottom = px(75), px(75) + (2 * scale if small else px(9))
    radius = (bottom - top) / 2
    track = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    ImageDraw.Draw(track).rounded_rectangle((left, top, right, bottom), radius, fill=(255, 255, 255, 90))
    image = Image.alpha_composite(image, track)
    ImageDraw.Draw(image).rounded_rectangle((left, top, px(60), bottom), radius, fill=YELLOW)
    return image.resize((size, size), Image.Resampling.LANCZOS)


def main():
    images = [draw(size) for size in SIZES]
    blobs = []
    for image in images:
        out = io.BytesIO()
        image.save(out, "PNG", optimize=True)
        blobs.append(out.getvalue())
    # 크기마다 따로 그린 그림을 그대로 담는다
    header, offset = struct.pack("<HHH", 0, 1, len(SIZES)), 6 + 16 * len(SIZES)
    for size, blob in zip(SIZES, blobs):
        header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    (ASSETS / "icon.ico").write_bytes(header + b"".join(blobs))
    images[-1].save(ASSETS / "icon.png", optimize=True)


if __name__ == "__main__":
    main()
