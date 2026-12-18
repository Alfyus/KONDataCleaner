"""Draws the app icon: a highlighter-yellow sheet with redaction bars."""
from pathlib import Path
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
S = 1024

img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle((64, 64, S - 64, S - 64), radius=200, fill="#FFE45C")
left = 220
for top, width in [(290, 560), (468, 380), (646, 500)]:
    d.rounded_rectangle((left, top, left + width, top + 104), radius=14, fill="#000000")

OUT.mkdir(parents=True, exist_ok=True)
small = lambda n: img.resize((n, n), Image.LANCZOS)
small(32).save(OUT / "32x32.png")
small(128).save(OUT / "128x128.png")
small(256).save(OUT / "128x128@2x.png")
small(512).save(OUT / "icon.png")
img.save(OUT / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (256, 256)])
img.save(OUT / "icon.icns")
