"""Original launcher artwork: a dusk skyline background and an "L" icon.
Everything is drawn procedurally (no external images)."""
import math
import random
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

OUT = Path(sys.argv[1])
OUT.mkdir(parents=True, exist_ok=True)
FONT = "C:/Windows/Fonts/seguibl.ttf"
S = 2  # supersampling


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))


def gradient(draw, w, y0, y1, stops):
    for y in range(y0, y1):
        t = (y - y0) / max(1, y1 - y0 - 1)
        for i in range(len(stops) - 1):
            p0, c0 = stops[i]
            p1, c1 = stops[i + 1]
            if p0 <= t <= p1:
                draw.line([(0, y), (w, y)], fill=lerp(c0, c1, (t - p0) / (p1 - p0)))
                break


def palm(draw, x, base, h, lean, color, s):
    # tapered curved trunk with ring bands
    pts = []
    for i in range(31):
        t = i / 30
        pts.append((x + lean * t * t * h * 0.30, base - h * t))
    for i in range(30):
        wdt = int((26 - 12 * i / 30) * s)
        draw.line([pts[i], pts[i + 1]], fill=color, width=wdt)
        cx, cy = pts[i]
        draw.ellipse([cx - wdt / 2, cy - wdt / 2, cx + wdt / 2, cy + wdt / 2], fill=color)
    tx, ty = pts[-1]
    # fronds: a spine arching out and drooping, lined with thin leaflets on both sides
    for ang, ln in ((-175, 0.42), (-150, 0.46), (-120, 0.36), (-95, 0.26), (-70, 0.34), (-40, 0.46), (-12, 0.44), (160, 0.28), (25, 0.26), (110, 0.18), (70, 0.18)):
        a = math.radians(ang + random.uniform(-6, 6))
        length = h * ln * random.uniform(0.92, 1.05)
        spine = []
        n = 40
        for k in range(n + 1):
            t = k / n
            px = tx + math.cos(a) * length * t
            py = ty + math.sin(a) * length * t * (1 - 0.6 * t) + length * 0.42 * t * t
            spine.append((px, py))
        for k in range(n):
            draw.line([spine[k], spine[k + 1]], fill=color, width=max(1, int((6 - 4 * k / n) * s)))
        for k in range(2, n + 1):
            t = k / n
            px, py = spine[k]
            dx, dy = px - spine[k - 1][0], py - spine[k - 1][1]
            d = math.hypot(dx, dy) or 1
            dx, dy = dx / d, dy / d
            ll = length * 0.20 * math.sin(math.pi * min(1.0, 0.15 + t * 0.95)) + 2 * s
            for side in (-1, 1):
                # leaflets point forward along the spine and hang down
                lx = dx * 0.55 + (-dy) * side * 0.8
                ly = dy * 0.55 + dx * side * 0.8 + 0.9
                ln_ = math.hypot(lx, ly) or 1
                ex, ey = px + lx / ln_ * ll, py + ly / ln_ * ll
                draw.line([(px, py), (ex, ey)], fill=color, width=max(1, int(2.6 * s)))
    draw.ellipse([tx - 14 * s, ty - 10 * s, tx + 14 * s, ty + 12 * s], fill=color)


def background():
    random.seed(7)
    W, H = 1024 * S, 576 * S
    horizon = int(H * 0.60)
    img = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(img)
    # sky: night blue -> violet -> magenta -> amber
    gradient(d, W, 0, horizon, [(0, (18, 14, 48)), (0.45, (74, 32, 104)), (0.78, (196, 66, 120)), (1, (255, 150, 92))])
    # stars
    for _ in range(140):
        x, y = random.randrange(W), random.randrange(int(horizon * 0.45))
        r = random.choice((1, 1, 2)) * S // 2 + 1
        d.ellipse([x - r, y - r, x + r, y + r], fill=lerp((255, 255, 255), (120, 90, 160), random.random() * 0.6))
    # sun with stripes
    sun = Image.new("L", (W, H), 0)
    sd = ImageDraw.Draw(sun)
    cx, cy, R = int(W * 0.62), int(horizon - 20 * S), int(150 * S)
    sd.ellipse([cx - R, cy - R, cx + R, cy + R], fill=255)
    for i in range(7):
        y = cy + int(R * (0.08 + i * 0.13))
        sd.rectangle([0, y, W, y + int((3 + i * 2.2) * S)], fill=0)
    sun_col = Image.new("RGB", (W, H))
    gradient(ImageDraw.Draw(sun_col), W, cy - R, cy + R, [(0, (255, 226, 120)), (1, (255, 92, 132))])
    glow = sun.filter(ImageFilter.GaussianBlur(60 * S))
    img = Image.composite(Image.new("RGB", (W, H), (255, 120, 140)), img, glow.point(lambda v: v * 0.45))
    img.paste(sun_col, (0, 0), sun)
    d = ImageDraw.Draw(img)
    # distant skyline
    def skyline(color, base, min_h, max_h, x0, x1, step):
        x = x0
        while x < x1:
            w = random.randint(*step) * S
            h = random.randint(min_h, max_h) * S
            d.rectangle([x, base - h, x + w, base], fill=color)
            if random.random() < 0.25:
                d.rectangle([x + w // 2 - S, base - h - 18 * S, x + w // 2 + S, base - h], fill=color)
            x += w + random.randint(0, 4) * S
    skyline((70, 30, 90), horizon, 30, 110, int(W * 0.05), int(W * 0.98), (14, 34))
    skyline((44, 20, 66), horizon, 20, 70, 0, W, (20, 46))
    # lit windows
    for _ in range(260):
        x = random.randrange(int(W * 0.05), int(W * 0.98))
        y = random.randrange(horizon - 100 * S, horizon - 6 * S)
        if img.getpixel((x, y)) in ((70, 30, 90), (44, 20, 66)):
            d.rectangle([x, y, x + 2 * S, y + 2 * S], fill=random.choice([(255, 196, 120), (255, 140, 170), (140, 220, 255)]))
    # water
    gradient(d, W, horizon, H, [(0, (120, 46, 110)), (0.5, (40, 20, 70)), (1, (12, 10, 32))])
    # reflection of the sun and skyline lights
    for i in range(46):
        y = horizon + int((i ** 1.5) * 1.4 * S) + 4 * S
        if y >= H:
            break
        half = int(R * (1 - i / 60) * random.uniform(0.5, 1.0))
        a = max(0.0, 1 - i / 46)
        col = lerp((40, 20, 70), (255, 170, 130), a)
        d.line([(cx - half, y), (cx + half, y)], fill=col, width=max(1, int((2 + i * 0.12) * S)))
    for _ in range(120):
        x = random.randrange(W)
        y = random.randrange(horizon + 4 * S, H)
        ww = random.randint(8, 40) * S
        d.line([(x, y), (x + ww, y)], fill=lerp((60, 30, 90), (200, 110, 170), random.random() * (1 - (y - horizon) / (H - horizon))), width=S)
    # foreground palms
    dark = (14, 8, 26)
    palm(d, int(W * 0.06), H + 20 * S, int(H * 0.86), 0.8, dark, S)
    palm(d, int(W * 0.20), H + 20 * S, int(H * 0.62), 0.5, dark, S)
    palm(d, int(W * 0.95), H + 20 * S, int(H * 0.80), -0.9, dark, S)
    # shore
    d.polygon([(0, H), (0, H - 40 * S), (W * 0.3, H - 18 * S), (W * 0.42, H)], fill=dark)
    d.polygon([(W, H), (W, H - 50 * S), (W * 0.78, H - 14 * S), (W * 0.7, H)], fill=dark)
    img = img.resize((1024, 576), Image.LANCZOS)
    img.save(OUT / "background.jpg", quality=92)
    return img


def icon(size=1024):
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    m = int(size * 0.04)
    r = int(size * 0.22)
    # body gradient
    body = Image.new("RGB", (size, size))
    gradient(ImageDraw.Draw(body), size, 0, size, [(0, (44, 22, 78)), (1, (16, 10, 34))])
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle([m, m, size - m, size - m], r, fill=255)
    img.paste(body, (0, 0), mask)
    d = ImageDraw.Draw(img)
    # sun disc behind the letter
    sun = Image.new("L", (size, size), 0)
    sd = ImageDraw.Draw(sun)
    cx, cy, R = int(size * 0.62), int(size * 0.44), int(size * 0.28)
    sd.ellipse([cx - R, cy - R, cx + R, cy + R], fill=255)
    for i in range(4):
        y = cy + int(R * (0.15 + i * 0.22))
        sd.rectangle([0, y, size, y + int(size * (0.012 + i * 0.01))], fill=0)
    sun = Image.composite(sun, Image.new("L", (size, size), 0), mask)
    sun_col = Image.new("RGB", (size, size))
    gradient(ImageDraw.Draw(sun_col), size, cy - R, cy + R, [(0, (255, 214, 110)), (1, (255, 70, 130))])
    img.paste(sun_col, (0, 0), sun.point(lambda v: int(v * 0.9)))
    # the letter L
    font = ImageFont.truetype(FONT, int(size * 0.74))
    txt = Image.new("L", (size, size), 0)
    td = ImageDraw.Draw(txt)
    bbox = td.textbbox((0, 0), "L", font=font)
    tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
    pos = (int(size * 0.30) - bbox[0] - tw // 2 + int(size * 0.06), (size - th) // 2 - bbox[1] + int(size * 0.02))
    td.text(pos, "L", font=font, fill=255)
    shadow = txt.filter(ImageFilter.GaussianBlur(size * 0.02))
    img.paste((8, 4, 18), (int(size * 0.012), int(size * 0.02)), shadow)
    img.paste((250, 246, 255), (0, 0), txt)
    # subtle rim
    d.rounded_rectangle([m, m, size - m, size - m], r, outline=(255, 120, 170), width=max(2, size // 90))
    img.save(OUT / "icon-preview.png")
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    img.resize((256, 256), Image.LANCZOS).save(OUT / "icon.ico", sizes=sizes)
    return img


background()
icon()
print("ok", OUT)
