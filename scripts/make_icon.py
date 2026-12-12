"""R.S AllDir 아이콘을 만든다. 사용법: python scripts/make_icon.py
붉은 둥근 사각형 안에 두 개의 패널(좌우 분할)과 흰 별을 그린다.
출력: assets/icon-256.png, assets/icon.ico (16·24·32·48·64·128·256)"""
import math
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

S = 1024  # 큰 그림으로 그린 뒤 줄여서 가장자리를 부드럽게 한다.


def star_points(cx, cy, r_out, r_in, rotate=-90):
    pts = []
    for i in range(10):
        r = r_out if i % 2 == 0 else r_in
        a = math.radians(rotate + i * 36)
        pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def build():
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # 배경: 위에서 아래로 짙어지는 붉은색
    grad = Image.new("RGBA", (S, S))
    gp = grad.load()
    for y in range(S):
        t = y / (S - 1)
        c = (int(222 - 70 * t), int(52 - 26 * t), int(60 - 22 * t), 255)
        for x in range(S):
            gp[x, y] = c
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([40, 40, S - 40, S - 40], radius=210, fill=255)
    img.paste(grad, (0, 0), mask)

    # 두 패널: 반투명 흰색 카드 (투명 레이어에 그려 합성한다)
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    d.rounded_rectangle([128, 176, 480, 848], radius=56, fill=(255, 255, 255, 46))
    d.rounded_rectangle([544, 176, 896, 848], radius=56, fill=(255, 255, 255, 46))
    for x0 in (176, 592):
        for k in range(5):
            y = 252 + k * 74
            d.rounded_rectangle([x0, y, x0 + 256 - (k % 2) * 60, y + 30], radius=15, fill=(255, 255, 255, 64))
    img = Image.alpha_composite(img, layer)
    # 별: 그림자 후 흰색 본체
    shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).polygon(star_points(512, 548, 330, 138), fill=(60, 0, 10, 140))
    shadow = shadow.filter(ImageFilter.GaussianBlur(18)).transform((S, S), Image.AFFINE, (1, 0, -6, 0, 1, -14))
    img = Image.alpha_composite(img, shadow)
    star = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(star).polygon(star_points(512, 528, 330, 138), fill=(255, 255, 255, 255))
    return Image.alpha_composite(img, star)


def main():
    out = Path(__file__).resolve().parent.parent / "assets"
    out.mkdir(exist_ok=True)
    big = build()
    big.resize((256, 256), Image.LANCZOS).save(out / "icon-256.png")
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    big.save(out / "icon.ico", sizes=sizes)
    print("만들었습니다:", out / "icon-256.png", out / "icon.ico")


if __name__ == "__main__":
    main()
