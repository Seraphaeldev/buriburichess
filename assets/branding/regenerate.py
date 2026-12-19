#!/usr/bin/env python3
"""Regenerate every logo asset used by the game from the official brand SVGs.

The five SVGs in this directory are the source of truth and are kept verbatim.
The splash animates the mascot and its shake lines separately, so the official
dark mark is split into two SVGs whose paths are copied unchanged (they share
one 200x200 coordinate space, so the lines still sit exactly beside the head).
The wordmark is lifted out of the full dark logo. The app icon becomes the
source for the Linux and macOS bundle icons.

Requires ImageMagick (`magick`) with its SVG delegate. Run from anywhere:

    python3 assets/branding/regenerate.py
"""

import re
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SPLASH = ROOT / "assets" / "splash"
HICOLOR = ROOT / "packaging" / "icons" / "hicolor"
ICONSET = ROOT / "packaging" / "icons" / "macos" / "buriburichess.iconset"

# Glyph bounds measured on the full logo's 798x240 canvas, plus a 2px margin.
WORDMARK_VIEWBOX = "272 85 519 71"
WORDMARK_PX = (1038, 142)


def stripped(name: str) -> str:
    """Returns an official SVG without its embedded C2PA manifest block."""
    text = (HERE / name).read_text(encoding="utf-8")
    text = re.sub(r"<metadata>.*?</metadata>", "", text, flags=re.S)
    return re.sub(r'\s+xmlns:c2pa="[^"]*"', "", text).strip() + "\n"


def root(viewbox: str, width: int, height: int, label: str) -> str:
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" '
        f'viewBox="{viewbox}" width="{width}" height="{height}" '
        f'role="img" aria-label="{label}">'
    )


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


def build_splash() -> None:
    mark = stripped("buriburichess-mark-dark.svg")
    body = mark.split(">", 1)[1].split("</svg>", 1)[0].strip()
    # The first group holds all four coral shake-line paths; everything after
    # it is the mascot itself. Both halves keep the official path data intact.
    match = re.match(r"(<g\b[^>]*>.*?</g>)\s*", body, flags=re.S)
    if match is None:
        raise SystemExit("could not find the shake-line group in the dark mark")
    shake_group, mascot_body = match.group(1), body[match.end() :].strip()

    mascot_svg = SPLASH / "pawn-mascot.svg"
    mascot_svg.write_text(
        root("0 0 200 200", 200, 200, "buriburichess mascot")
        + "\n"
        + "\n".join(f"  {line}" for line in mascot_body.splitlines())
        + "\n</svg>\n",
        encoding="utf-8",
    )

    shake_svg = SPLASH / "shake-lines.svg"
    shake_svg.write_text(
        root("0 0 200 200", 200, 200, "buriburichess shake lines")
        + "\n  "
        + shake_group
        + "\n</svg>\n",
        encoding="utf-8",
    )

    logo = stripped("buriburichess-logo-dark.svg")
    word_paths = re.findall(r'^  (<path d="[^"]+"[^>]*/>)\s*$', logo, flags=re.M)
    if len(word_paths) != 2:
        raise SystemExit(f"expected 2 wordmark paths, found {len(word_paths)}")
    wordmark_svg = SPLASH / "wordmark.svg"
    wordmark_svg.write_text(
        root(
            WORDMARK_VIEWBOX,
            WORDMARK_PX[0],
            WORDMARK_PX[1],
            "buriburichess wordmark",
        )
        + "\n"
        + "\n".join(f"  {path}" for path in word_paths)
        + "\n</svg>\n",
        encoding="utf-8",
    )

    rasterize(mascot_svg, SPLASH / "pawn-mascot.png", "256x256")
    rasterize(shake_svg, SPLASH / "shake-lines.png", "256x256")
    rasterize(wordmark_svg, SPLASH / "wordmark.png", f"{WORDMARK_PX[0]}x{WORDMARK_PX[1]}")


def build_icons() -> None:
    icon_svg = ROOT / "packaging" / "icons" / "buriburichess.svg"
    icon_svg.write_text(stripped("buriburichess-app-icon.svg"), encoding="utf-8")

    for px in (16, 32, 48, 64, 128, 256, 512):
        rasterize(
            icon_svg,
            HICOLOR / f"{px}x{px}" / "apps" / "buriburichess.png",
            f"{px}x{px}",
        )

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
        rasterize(icon_svg, ICONSET / name, f"{px}x{px}")


if __name__ == "__main__":
    build_splash()
    build_icons()
    print("regenerated splash logos, Linux icons and macOS iconset")
