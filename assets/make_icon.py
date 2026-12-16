# 아이콘(icon.ico, icon-256.png)을 다시 만든다: python assets/make_icon.py  (Pillow 필요)
import os
from PIL import Image, ImageDraw

BG, RED, HOLE = "#1d2027", "#ee2a4c", "#15171c"
STAR = [(50,7),(57.5,32),(76,24),(68,42.5),(93,50),(68,57.5),(76,76),(57.5,68),
        (50,93),(42.5,68),(24,76),(32,57.5),(7,50),(32,42.5),(24,24),(42.5,32)]
CORE = [(50,34),(55,45),(66,50),(55,55),(50,66),(45,55),(34,50),(45,45)]

def draw(size):
    big = size * 8
    im = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([big*.02, big*.02, big*.98, big*.98], radius=big*.22, fill=BG)
    # 작은 크기에서는 별을 조금 키워야 알아보기 쉽다.
    grow = 1.08 if size <= 24 else 1.0
    pts = lambda p: [((50 + (x-50)*grow)*big/100, (50 + (y-50)*grow)*big/100) for x, y in p]
    d.polygon(pts(STAR), fill=RED)
    d.polygon(pts(CORE), fill=HOLE)
    return im.resize((size, size), Image.LANCZOS)

here = os.path.dirname(os.path.abspath(__file__))
sizes = [256, 64, 48, 40, 32, 24, 20, 16]
images = [draw(s) for s in sizes]
images[0].save(os.path.join(here, "icon-256.png"))
images[0].save(os.path.join(here, "icon.ico"), sizes=[(s, s) for s in sizes], append_images=images[1:])
