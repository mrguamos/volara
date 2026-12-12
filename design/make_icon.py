import os
import subprocess
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

body_png, out_png, out_icns = sys.argv[1:4]
canvas, inset, n = 1024, 100, 5.0
size = canvas - 2 * inset

def squircle(px, scale=4):
    big = px * scale
    mask = Image.new("L", (big, big), 0)
    r = big / 2
    pts = []
    for i in range(720):
        t = 2 * 3.141592653589793 * i / 720
        import math
        c, s = math.cos(t), math.sin(t)
        pts.append((r + r * abs(c) ** (2 / n) * (1 if c >= 0 else -1), r + r * abs(s) ** (2 / n) * (1 if s >= 0 else -1)))
    ImageDraw.Draw(mask).polygon(pts, fill=255)
    return mask.resize((px, px), Image.LANCZOS)

body = Image.open(body_png).convert("RGBA").resize((size, size), Image.LANCZOS)
mask = squircle(size)
inner = squircle(size - 4)
ring = Image.new("L", (size, size), 0)
ring.paste(inner, (2, 2))
edge = ImageChops.subtract(mask, ring)
highlight = Image.new("RGBA", (size, size), (255, 255, 255, 0))
highlight.putalpha(edge.point(lambda v: v * 32 // 255))
body = Image.alpha_composite(body, highlight)
body.putalpha(mask)

out = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
shadow = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
shadow_mask = Image.new("L", (canvas, canvas), 0)
shadow_mask.paste(mask, (inset, inset + 12))
shadow.putalpha(shadow_mask.point(lambda v: v * 90 // 255).filter(ImageFilter.GaussianBlur(22)))
out = Image.alpha_composite(out, shadow)
out.alpha_composite(body, (inset, inset))
out.save(out_png)

iconset = out_icns.replace(".icns", ".iconset")
os.makedirs(iconset, exist_ok=True)
for pt in (16, 32, 128, 256, 512):
    for scale in (1, 2):
        px = pt * scale
        name = f"icon_{pt}x{pt}{'@2x' if scale == 2 else ''}.png"
        out.resize((px, px), Image.LANCZOS).save(os.path.join(iconset, name))
subprocess.run(["iconutil", "-c", "icns", iconset, "-o", out_icns], check=True)
subprocess.run(["rm", "-rf", iconset], check=True)
