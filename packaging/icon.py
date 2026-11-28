#!/usr/bin/env python3
"""Draws the Pc4 icon: a graphite tile with the blue target mark from the GUI.

Run it from the repository root to regenerate `assets/`: the PNG is embedded in
the binary as the window icon and used by the AppImage, the .exe and the .dmg.

    python3 packaging/icon.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

BG_DARK = (16, 17, 20, 255)
BG_PANEL = (21, 23, 27, 255)
ACCENT = (56, 124, 232, 255)
ACCENT_BRIGHT = (126, 174, 250, 255)
BORDER = (58, 64, 75, 255)

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"


def draw(size: int) -> Image.Image:
    scale = 4  # drawn large, then downsampled for clean edges
    side = size * scale
    image = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    margin = round(side * 0.04)
    radius = round(side * 0.22)
    draw.rounded_rectangle(
        (margin, margin, side - margin, side - margin),
        radius=radius,
        fill=BG_PANEL,
        outline=BORDER,
        width=max(1, round(side * 0.01)),
    )

    centre = side / 2
    # Two rings and a dot: the same mark the title bar uses.
    for ratio, width_ratio, colour in (
        (0.34, 0.055, ACCENT),
        (0.19, 0.045, ACCENT_BRIGHT),
    ):
        outer = side * ratio
        inner = outer - side * width_ratio
        draw.ellipse(
            (centre - outer, centre - outer, centre + outer, centre + outer),
            outline=colour,
            width=round(side * width_ratio),
        )

    dot = side * 0.085
    draw.ellipse((centre - dot, centre - dot, centre + dot, centre + dot), fill=ACCENT)

    return image.resize((size, size), Image.LANCZOS)


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)
    master = draw(512)
    master.save(ASSETS / "icon.png")

    # Windows icon: every size Explorer and the taskbar ask for.
    master.save(
        ASSETS / "icon.ico",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    # macOS iconset, converted to .icns by the release job with iconutil.
    iconset = ASSETS / "icon.iconset"
    iconset.mkdir(exist_ok=True)
    for points in (16, 32, 128, 256, 512):
        draw(points).save(iconset / f"icon_{points}x{points}.png")
        draw(points * 2).save(iconset / f"icon_{points}x{points}@2x.png")

    print(f"wrote {ASSETS / 'icon.png'}, icon.ico and icon.iconset/")


if __name__ == "__main__":
    main()
