#!/usr/bin/env python3
"""Build deterministic 12-frame sprite atlases from the generated character sheet."""

from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "assets" / "character-pack.png"
OUTPUT = ROOT / "assets" / "characters"
FRAME = 96

GROUPS = {
    "handsome": [
        (0, 20, 255, 330),
        (250, 20, 505, 330),
        (500, 20, 760, 330),
        (750, 20, 1010, 330),
        (995, 20, 1254, 330),
    ],
    "beautiful": [
        (0, 360, 255, 690),
        (245, 360, 510, 690),
        (490, 360, 770, 690),
        (745, 360, 1020, 690),
        (995, 360, 1254, 690),
    ],
    "cats": [
        (115, 700, 430, 950),
        (455, 700, 790, 950),
        (805, 700, 1115, 950),
    ],
    "dogs": [
        (85, 955, 445, 1245),
        (445, 955, 805, 1245),
        (805, 945, 1155, 1245),
    ],
}


def trim(image: Image.Image) -> Image.Image:
    alpha = image.getchannel("A")
    bounds = alpha.getbbox()
    if not bounds:
        raise RuntimeError("empty character crop")
    return image.crop(bounds)


def fit(image: Image.Image, max_width: int = 86, max_height: int = 82) -> Image.Image:
    scale = min(max_width / image.width, max_height / image.height)
    size = (max(1, round(image.width * scale)), max(1, round(image.height * scale)))
    return image.resize(size, Image.Resampling.LANCZOS)


def frame_image(base: Image.Image, index: int) -> Image.Image:
    # Eight movement frames bob and lean; two idle frames breathe; two call frames pop.
    if index < 8:
        offsets = [(0, 3), (1, 1), (2, 0), (1, 1), (0, 3), (-1, 1), (-2, 0), (-1, 1)]
        angles = [-2, -1, 0, 1, 2, 1, 0, -1]
        xoff, yoff = offsets[index]
        sprite = base.rotate(angles[index], Image.Resampling.BICUBIC, expand=True)
    elif index < 10:
        factor = 1.0 if index == 8 else 1.025
        sprite = base.resize(
            (round(base.width * factor), round(base.height * factor)),
            Image.Resampling.LANCZOS,
        )
        xoff, yoff = 0, 2 if index == 8 else 0
    else:
        factor = 1.05 if index == 10 else 0.98
        sprite = base.resize(
            (round(base.width * factor), round(base.height * factor)),
            Image.Resampling.LANCZOS,
        )
        xoff, yoff = 0, -3 if index == 10 else 1

    canvas = Image.new("RGBA", (FRAME, FRAME), (0, 0, 0, 0))
    x = (FRAME - sprite.width) // 2 + xoff
    y = FRAME - sprite.height - 3 + yoff
    canvas.alpha_composite(sprite, (x, y))
    return canvas


def main() -> None:
    OUTPUT.mkdir(parents=True, exist_ok=True)
    source = Image.open(SOURCE).convert("RGBA")
    for group, boxes in GROUPS.items():
        for index, box in enumerate(boxes, start=1):
            base = fit(trim(source.crop(box)))
            atlas = Image.new("RGBA", (FRAME * 4, FRAME * 3), (0, 0, 0, 0))
            for frame_index in range(12):
                frame = frame_image(base, frame_index)
                x = (frame_index % 4) * FRAME
                y = (frame_index // 4) * FRAME
                atlas.alpha_composite(frame, (x, y))
            atlas.save(OUTPUT / f"{group}_{index}.png", optimize=True)

    # Derive application icons from the first cat.
    cat = fit(trim(source.crop(GROUPS["cats"][0])), 180, 180)
    icons = {}
    for size in (16, 32, 64, 128, 256, 512):
        icon = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        resized = cat.copy()
        resized.thumbnail((round(size * 0.88), round(size * 0.88)), Image.Resampling.LANCZOS)
        icon.alpha_composite(
            resized, ((size - resized.width) // 2, (size - resized.height) // 2)
        )
        icons[size] = icon
        icon.save(ROOT / "assets" / "icons" / f"{size}x{size}.png")
    icons[256].save(
        ROOT / "assets" / "icons" / "icon.ico",
        sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
    icons[512].save(
        ROOT / "assets" / "icons" / "icon.icns",
        append_images=[icons[16], icons[32], icons[64], icons[128], icons[256]],
    )


if __name__ == "__main__":
    main()
