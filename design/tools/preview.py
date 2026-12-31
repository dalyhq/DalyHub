#!/usr/bin/env python3
# Собирает картинки витрины из design/shots (сами снимки в репозиторий не идут): python3 design/tools/preview.py
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SCREENS = ["home", "search", "login", "tv", "apps", "services", "people", "agent", "storage"]
SIZES = {"desktop": (1440, 900, 1440), "phone": (390, 844, 520)}
out = ROOT / "preview"
out.mkdir(exist_ok=True)

for d in "abcd":
    for s in SCREENS:
        for size, (w, h, to) in SIZES.items():
            im = Image.open(ROOT / "shots" / d / f"{s}-{size}.png").convert("RGB")
            # Страницы сняты целиком, витрине нужен первый экран.
            im = im.crop((0, 0, im.width, min(im.height, round(im.width * h / w))))
            im.resize((to, round(to * im.height / im.width)), Image.LANCZOS).save(out / f"{d}-{s}-{size}.jpg", quality=84, optimize=True)

# Листы сравнения: три направления рядом, компьютер над телефоном.
for s in ["home", "search", "services"]:
    W, G = 1000, 40
    sheet = Image.new("RGB", (W * 3 + G * 4, 625 + 780 + G * 3), "#1b1a18")
    for i, d in enumerate("abc"):
        x = G + i * (W + G)
        sheet.paste(Image.open(out / f"{d}-{s}-desktop.jpg").resize((W, 625), Image.LANCZOS), (x, G))
        p = Image.open(out / f"{d}-{s}-phone.jpg")
        p = p.resize((round(p.width * 780 / p.height), 780), Image.LANCZOS)
        sheet.paste(p, (x + (W - p.width) // 2, 625 + G * 2))
    sheet.save(ROOT / f"compare-{s}.jpg", quality=86, optimize=True)

# Вариант Г отдельно: гостиная, выбранный сервис и «Управление».
W, G = 1000, 40
sheet = Image.new("RGB", (W * 3 + G * 4, 625 + 900 + G * 3), "#1b1a18")
for i, s in enumerate(["home", "home-cinema", "services"]):
    x = G + i * (W + G)
    for size, w, h, y in [("desktop", W, 625, G), ("phone", 416, 900, 625 + G * 2)]:
        im = Image.open(ROOT / "shots" / "d" / f"{s}-{size}.png").convert("RGB")
        im = im.crop((0, 0, im.width, round(im.width * h / w))).resize((w, h), Image.LANCZOS)
        sheet.paste(im, (x + (W - w) // 2, y))
sheet.save(ROOT / "compare-d.jpg", quality=86, optimize=True)
