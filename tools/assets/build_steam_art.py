#!/usr/bin/env python3
"""Builds the Steam library art for the launcher's non-Steam shortcut.

Steam shows a non-Steam game with blank tiles unless its grid folder holds art named by the
shortcut's app id. The launcher copies these files there (bins/vox-launcher/src/steam_art.rs).
Backdrops are the README's screenshots (docs/screenshots); the wordmark is the site's "VOX" in
Press Start 2P (OFL), drawn at the font's own pixel size and scaled up without smoothing so it
stays crisp. Run it again when the screenshots change:

    python3 tools/assets/build_steam_art.py

Outputs (bins/vox-launcher/steam-art/):
    capsule.jpg  600 x 900    the portrait tile in the library grid
    wide.jpg     920 x 430    the landscape tile (recent games, Big Picture)
    hero.jpg     3840 x 1240  the banner behind the game's page
    logo.png     1280 x 480   transparent wordmark laid over the hero
    icon.png     256 x 256    the list icon
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageEnhance, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
SHOTS = ROOT / "docs" / "screenshots"
FONT = ROOT / "apps" / "site" / "src" / "styles" / "fonts" / "PressStart2P-Regular.ttf"
ICON = ROOT / "bins" / "vox-launcher" / "icons" / "source.png"
OUT = ROOT / "bins" / "vox-launcher" / "steam-art"

# The site's palette (apps/site/src/styles): slate text with a veil shadow, on fog.
SLATE = (38, 44, 58, 255)
VEIL = (201, 208, 222, 255)
PEARL = (251, 252, 254, 255)


def wordmark(scale: int, fill=PEARL, shadow=SLATE) -> Image.Image:
    """'VOX' at the font's 8 px grid, scaled by a whole number with no smoothing."""
    font = ImageFont.truetype(str(FONT), 8)
    # 0.08em letter spacing, as on the site; at 8 px that rounds to one pixel.
    gap = 1
    widths = [round(font.getlength(c)) for c in "VOX"]
    w = sum(widths) + gap * 2 + 1
    h = 9
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for layer, (dx, colour) in enumerate(((1, shadow), (0, fill))):
        x = 0
        for c, cw in zip("VOX", widths):
            d.text((x + dx, dx), c, font=font, fill=colour)
            x += cw + gap
    # The font is a pixel font: threshold away its anti-aliasing so edges stay hard.
    alpha = img.getchannel("A").point(lambda a: 255 if a >= 128 else 0)
    img.putalpha(alpha)
    return img.resize((w * scale, h * scale), Image.NEAREST)


def cover(src: Image.Image, size: tuple[int, int], focus=(0.5, 0.5)) -> Image.Image:
    """Scale to fill `size`, cropping around `focus` (fractions of the source)."""
    tw, th = size
    s = max(tw / src.width, th / src.height)
    img = src.resize((round(src.width * s), round(src.height * s)), Image.LANCZOS)
    left = min(max(round(img.width * focus[0] - tw / 2), 0), img.width - tw)
    top = min(max(round(img.height * focus[1] - th / 2), 0), img.height - th)
    return img.crop((left, top, left + tw, top + th))


def grade(img: Image.Image) -> Image.Image:
    """A little contrast and a soft sharpen, since the shots are upscaled."""
    img = ImageEnhance.Contrast(img).enhance(1.06)
    return img.filter(ImageFilter.UnsharpMask(radius=2, percent=60, threshold=2))


def fade(img: Image.Image, top: float, bottom: float, colour=(20, 24, 34)) -> Image.Image:
    """Darken toward the top and bottom edges so the wordmark and Steam's text read."""
    w, h = img.size
    mask = Image.new("L", (1, h))
    for y in range(h):
        t = y / (h - 1)
        a = max(top * (1 - t / 0.35) if t < 0.35 else 0, bottom * ((t - 0.6) / 0.4) if t > 0.6 else 0)
        mask.putpixel((0, y), round(255 * a))
    shade = Image.new("RGB", (w, h), colour)
    return Image.composite(shade, img, mask.resize((w, h)))


def place(base: Image.Image, mark: Image.Image, cx: float, cy: float) -> Image.Image:
    out = base.convert("RGBA")
    out.alpha_composite(mark, (round(base.width * cx - mark.width / 2), round(base.height * cy - mark.height / 2)))
    return out.convert("RGB")


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    yard = Image.open(SHOTS / "yard.png").convert("RGB")
    home = Image.open(SHOTS / "home.png").convert("RGB")

    capsule = fade(grade(cover(yard, (600, 900), (0.5, 0.5))), 0.55, 0.0)
    place(capsule, wordmark(18), 0.5, 0.14).save(OUT / "capsule.jpg", quality=88, optimize=True)

    wide = fade(grade(cover(yard, (920, 430), (0.5, 0.55))), 0.0, 0.0)
    # The wordmark sits on a band at the left, where the yard shot is sky.
    place(wide, wordmark(14), 0.27, 0.22).save(OUT / "wide.jpg", quality=88, optimize=True)

    # The hero carries no text: Steam lays the logo over it.
    grade(cover(home, (3840, 1240), (0.5, 0.3))).save(OUT / "hero.jpg", quality=84, optimize=True)

    logo = Image.new("RGBA", (1280, 480), (0, 0, 0, 0))
    mark = wordmark(36)
    logo.alpha_composite(mark, ((logo.width - mark.width) // 2, (logo.height - mark.height) // 2))
    logo.save(OUT / "logo.png", optimize=True)

    Image.open(ICON).convert("RGBA").resize((256, 256), Image.LANCZOS).save(OUT / "icon.png", optimize=True)

    for f in sorted(OUT.iterdir()):
        print(f"{f.relative_to(ROOT)}  {f.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
