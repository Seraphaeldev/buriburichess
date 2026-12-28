#!/usr/bin/env python3
"""Regenerate the app icon from the official user-designed logo SVG.

`buriburichess-logo.svg` is the source of truth, kept verbatim. The icon
replaces its full-bleed near-white backdrop with a rounded square and scales
the artwork to sit centred with comfortable padding at every desktop size.
The generated SVG feeds the Linux hicolor icons and the macOS iconset.

Requires ImageMagick (`magick`) with its SVG delegate. Run from anywhere:

    python3 assets/branding/regenerate.py
"""

import re
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ICON_SVG = ROOT / "packaging" / "icons" / "buriburichess.svg"
WINDOW_ICON = HERE / "window-icon.rgba"
HICOLOR = ROOT / "packaging" / "icons" / "hicolor"
ICONSET = ROOT / "packaging" / "icons" / "macos" / "buriburichess.iconset"

# Measured artwork bounds in the 1024x1024 source are x=296..690, y=190..848.
# Scaling by 1.15 and translating centres the figure at (512, 512).
BACKGROUND_FILL = "fill:rgb(99.607843%,99.607843%,99.607843%)"
TRANSFORM = "translate(-55 -85) scale(1.15)"


def rasterize(source: Path, target: Path, size: str) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [
            "magick",
            "-background",
            "none",
            str(source),
            "-resize",
            size,
            "-define",
            "png:exclude-chunks=date,tIME",
            str(target),
        ],
        check=True,
    )


def build_icon() -> None:
    source = (HERE / "buriburichess-logo.svg").read_text(encoding="utf-8")
    paths = re.findall(r"^<path\b.*?/>$", source, flags=re.M)
    total = len(re.findall(r"<path\b", source))
    if len(paths) != total:
        raise SystemExit(f"extracted {len(paths)} of {total} logo path elements")
    artwork = [path for path in paths if BACKGROUND_FILL not in path]
    if not artwork or len(artwork) == len(paths):
        raise SystemExit("could not separate the logo artwork from its backdrop")
    svg = (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" '
        'width="1024" height="1024" role="img" aria-label="buriburichess app icon">\n'
        '  <rect width="1024" height="1024" rx="220" fill="#FEFEFE"/>\n'
        f'  <g transform="{TRANSFORM}">\n'
        + "\n".join(f"    {path}" for path in artwork)
        + "\n  </g>\n</svg>\n"
    )
    ICON_SVG.write_text(svg, encoding="utf-8")

    for px in (16, 32, 48, 64, 128, 256, 512):
        rasterize(ICON_SVG, HICOLOR / f"{px}x{px}" / "apps" / "buriburichess.png", f"{px}x{px}")

    iconset = {
        "icon_16x16.png": 16,
        "icon_16x16@2x.png": 32,
        "icon_32x32.png": 32,
        "icon_32x32@2x.png": 64,
        "icon_128x128.png": 128,
        "icon_128x128@2x.png": 256,
        "icon_256x256.png": 256,
        "icon_256x256@2x.png": 512,
        "icon_512x512.png": 512,
        "icon_512x512@2x.png": 1024,
    }
    for name, px in iconset.items():
        rasterize(ICON_SVG, ICONSET / name, f"{px}x{px}")

    # miniquad's window icon takes three RGBA bitmaps in increasing size.
    rgba = bytearray()
    for px in (16, 32, 64):
        rgba.extend(
            subprocess.run(
                [
                    "magick",
                    str(HICOLOR / f"{px}x{px}" / "apps" / "buriburichess.png"),
                    "-depth",
                    "8",
                    "RGBA:-",
                ],
                check=True,
                stdout=subprocess.PIPE,
            ).stdout
        )
    WINDOW_ICON.write_bytes(rgba)


if __name__ == "__main__":
    build_icon()
    print("regenerated the app icon, window icon, Linux icons and macOS iconset")
