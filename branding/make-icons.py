"""Build Textaudible's icon masters from the supplied logo.

The supplied files have no real transparency: the PNG's checkerboard is
painted into its pixels, and JPEG cannot carry alpha. So the mark is lifted
from the blue app-square version by brightness, the wordmark is dropped (it
cannot be read at 32 px), and it is composited onto a freshly drawn rounded
square matched to the original gradient.

    python3 branding/make-icons.py      # writes branding/build/*.png
"""

from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).parent
SRC = HERE / "source" / "logo-app-square.jpg"
OUT = HERE / "build"
SIZE = 1024

# Measured from the supplied square: rows holding the mark, not the wordmark.
MARK_ROWS = (188, 700)
MARK_COLS = (90, 935)

TOP = np.array([4, 108, 196], float)
BOTTOM = np.array([2, 15, 76], float)
BRAND_BLUE = (11, 77, 162)


def rounded_mask(size: int, inset: int, radius: int) -> Image.Image:
    m = Image.new("L", (size * 4, size * 4), 0)
    ImageDraw.Draw(m).rounded_rectangle(
        [inset * 4, inset * 4, (size - inset) * 4 - 1, (size - inset) * 4 - 1],
        radius=radius * 4,
        fill=255,
    )
    return m.resize((size, size), Image.LANCZOS)


def background(size: int) -> np.ndarray:
    y = np.linspace(0, 1, size)[:, None, None]
    bg = TOP * (1 - y) + BOTTOM * y
    bg = np.repeat(bg, size, axis=1)
    # Soft highlight near the top centre, as in the original.
    yy, xx = np.mgrid[0:size, 0:size]
    d = np.hypot((xx - size / 2) / (size * 0.55), (yy - size * 0.12) / (size * 0.35))
    glow = np.clip(1 - d, 0, 1)[..., None] ** 2 * 38
    return np.clip(bg + glow, 0, 255)


def lift_mark() -> Image.Image:
    """The mark as RGBA: colour from the original, alpha from brightness."""
    src = np.array(Image.open(SRC).convert("RGB")).astype(float)
    r0, r1 = MARK_ROWS
    c0, c1 = MARK_COLS
    crop = src[r0:r1, c0:c1]
    # The blue ground has almost no red; the white mark is nearly all red.
    alpha = np.clip((crop[..., 0] - 25) / (215 - 25), 0, 1)
    rgba = np.dstack([crop, alpha * 255]).astype(np.uint8)
    img = Image.fromarray(rgba, "RGBA")
    return img.crop(img.getbbox())


def main() -> None:
    OUT.mkdir(exist_ok=True)
    mark = lift_mark()

    # App icon: rounded square with a little margin, mark centred in it.
    inset, radius = 56, 184
    bg = Image.fromarray(background(SIZE).astype(np.uint8), "RGB").convert("RGBA")
    icon = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    icon.paste(bg, (0, 0), rounded_mask(SIZE, inset, radius))

    target_w = int((SIZE - 2 * inset) * 0.78)
    scale = target_w / mark.width
    m = mark.resize((target_w, int(mark.height * scale)), Image.LANCZOS)
    x = (SIZE - m.width) // 2
    y = (SIZE - m.height) // 2
    icon.alpha_composite(m, (x, y))
    icon.save(OUT / "icon-1024.png")

    # Mark alone, for the interface: brand blue on transparent, and white.
    a = np.array(mark)[..., 3]
    for name, colour in (("mark-blue", BRAND_BLUE), ("mark-white", (255, 255, 255))):
        solid = np.zeros((*a.shape, 4), np.uint8)
        solid[..., :3] = colour
        solid[..., 3] = a
        Image.fromarray(solid, "RGBA").save(OUT / f"{name}.png")

    # A small preview sheet, to judge legibility at real sizes.
    sheet = Image.new("RGBA", (16 + 256 + 16 + 128 + 16 + 64 + 16 + 32 + 16, 288), (255, 255, 255, 255))
    xo = 16
    for s in (256, 128, 64, 32):
        sheet.alpha_composite(icon.resize((s, s), Image.LANCZOS), (xo, 16))
        xo += s + 16
    sheet.save(OUT / "preview-sizes.png")


if __name__ == "__main__":
    main()
