"""Asteria 5.8 の夜のマーク: 黒い角丸の板に虹色の三日月(設定画面・インストーラー・候補の窓と同じ配色)。

設定画面の左上の月(gui/config_dialog/web/index.html の brandSpec)と同じ形・同じ 4 色で描く。
PIL だけで描く(skia は要らない)。

使い方: python mozc/tools/night_mark.py [<Mozc の src/data/images/win>]
  - docs/design/2026-12-night/asteria-icon.png   アプリのアイコンの元(1024px)
  - mozc/bundle/ui/moon.png                      インストーラーの月(板なし、透明)
  - mozc/bundle/asteria-setup.ico                インストーラー(Setup.exe)のアイコン
  - <Mozc の src/data/images/win> を渡すと product_icon.ico と product_icon_langbar.ico、
    その親の product_icon_32bpp-128.png(バージョン情報の窓)も書き換える
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
ICON_OUT = ROOT / "docs/design/2026-12-night/asteria-icon.png"
MOON_OUT = ROOT / "mozc/bundle/ui/moon.png"
SETUP_ICO = ROOT / "mozc/bundle/asteria-setup.ico"
SIZES = [16, 20, 24, 32, 48, 64, 128, 256]
SS = 4  # 縁をなめらかにするため、4 倍で描いて縮める

# 虹色(左上 → 右下)。設定画面の brandSpec と同じ。
STOPS = [(0.0, (0x29, 0x97, 0xFF)), (0.4, (0x8E, 0x7B, 0xFF)), (0.7, (0xBF, 0x5A, 0xF2)), (1.0, (0xFF, 0x37, 0x5F))]
BOARD = (0, 0, 0)
BOARD_EDGE = (0x2C, 0x2C, 0x2E)


def arc_center(p1, p2, r, large, sweep):
    """SVG の円弧(端点・半径・旗)から円の中心を求める。"""
    (x1, y1), (x2, y2) = p1, p2
    mx, my = (x1 + x2) / 2, (y1 + y2) / 2
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    d2 = dx * dx + dy * dy
    k = math.sqrt(max(r * r / d2 - 1, 0))
    if large == sweep:
        k = -k
    return mx + k * dy, my - k * dx


# index.html の月: M27.22 20.25 A12 12 0 1 1 13.77 4.21 A10.6 10.6 0 1 0 27.22 20.25Z(32 の枠)
P1, P2 = (27.22, 20.25), (13.77, 4.21)
OUTER = (*arc_center(P1, P2, 12, 1, 1), 12.0)
INNER = (*arc_center(P2, P1, 10.6, 1, 0), 10.6)
BBOX = (OUTER[0] - OUTER[2], OUTER[1] - OUTER[2], OUTER[0] + OUTER[2], OUTER[1] + OUTER[2])


def spectrum(t):
    t = min(max(t, 0.0), 1.0)
    for (t0, c0), (t1, c1) in zip(STOPS, STOPS[1:]):
        if t <= t1:
            f = (t - t0) / (t1 - t0)
            return tuple(round(a + (b - a) * f) for a, b in zip(c0, c1))
    return STOPS[-1][1]


def moon(size, scale):
    """size px の透明な画像の中央に、外の円の直径が size*scale の三日月を描く。"""
    n = size * SS
    unit = n * scale / (2 * OUTER[2])  # 32 の枠の 1 が何 px か
    # 外の円を中央に置く(三日月の見た目の重心は左寄りなので、少し右へずらす)
    ox = n / 2 - OUTER[0] * unit + n * scale * 0.03
    oy = n / 2 - OUTER[1] * unit
    to_px = lambda x, y: (ox + x * unit, oy + y * unit)
    mask = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(mask)
    cx, cy = to_px(OUTER[0], OUTER[1])
    r = OUTER[2] * unit
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=255)
    cx, cy = to_px(INNER[0], INNER[1])
    r = INNER[2] * unit
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=0)
    # 虹色(図形の外接枠の左上 → 右下)。小さく作って引き伸ばす。
    g = 256
    grad = Image.new("RGB", (g, g))
    grad.putdata([spectrum((x + y) / (2 * (g - 1))) for y in range(g) for x in range(g)])
    x0, y0 = to_px(BBOX[0], BBOX[1])
    x1, y1 = to_px(BBOX[2], BBOX[3])
    color = Image.new("RGB", (n, n), STOPS[0][1])
    color.paste(grad.resize((round(x1 - x0), round(y1 - y0)), Image.Resampling.BILINEAR), (round(x0), round(y0)))
    out = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    out.paste(color, (0, 0), mask)
    return out.resize((size, size), Image.Resampling.LANCZOS)


def app_icon(size=1024):
    """黒い角丸の板(細い灰色の縁)に虹色の三日月。"""
    n = size * SS
    board = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(board)
    pad = n * 0.04
    edge = max(n * 0.012, SS)
    d.rounded_rectangle((pad, pad, n - pad, n - pad), radius=n * 0.225, fill=BOARD_EDGE)
    d.rounded_rectangle((pad + edge, pad + edge, n - pad - edge, n - pad - edge), radius=n * 0.225 - edge, fill=BOARD)
    board = board.resize((size, size), Image.Resampling.LANCZOS)
    board.alpha_composite(moon(size, 0.62))
    return board


def main():
    icon = app_icon()
    ICON_OUT.parent.mkdir(parents=True, exist_ok=True)
    icon.save(ICON_OUT)
    moon(256, 0.92).save(MOON_OUT)
    imgs = [icon.resize((s, s), Image.Resampling.LANCZOS) for s in SIZES]
    imgs[-1].save(SETUP_ICO, format="ICO", sizes=[(s, s) for s in SIZES], append_images=imgs[:-1])
    print(ICON_OUT)
    print(MOON_OUT)
    print(SETUP_ICO)
    if len(sys.argv) > 1:
        out = Path(sys.argv[1])
        for name in ("product_icon.ico", "product_icon_langbar.ico"):
            # 古い Windows SDK の rc.exe は PNG 入りの .ico を受け付けない(RC2176)ので、BMP で入れる(gen_icons.py と同じ)。
            imgs[-1].save(out / name, format="ICO", sizes=[(s, s) for s in SIZES], append_images=imgs[:-1],
                          bitmap_format="bmp")
            print(out / name)
        # バージョン情報の窓のマーク(gui/about_dialog/about_dialog.qrc の product_logo.png)。
        logo = out.parent / "product_icon_32bpp-128.png"
        icon.resize((128, 128), Image.Resampling.LANCZOS).save(logo)
        print(logo)


if __name__ == "__main__":
    main()
