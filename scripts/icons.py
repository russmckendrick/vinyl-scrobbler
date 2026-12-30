#!/usr/bin/env python3
"""Draws the app's icon: the grooves of a record round a sun, in the app's own colours.

Writes packaging/macos/AppIcon.icns, and icon.png for the DMG.
It needs nothing but what comes with macOS and Xcode. The menu bar's icon is drawn by the
app itself, in src/tray.rs.
"""

import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Apple's grid: a square of 824 in the middle of 1024.
SIDE, EDGE, CORNER = 1024, 100, 185.4

# The same as the night sky in src/ui/look.rs, but for a lighter top to stand out in the Dock.
TOP, BOTTOM = "#35295f", "#17112c"
SUN = ("#ffd05c", "#ff9a4d", "#f0604f")
NEAR, FAR = (0xFF, 0x86, 0x5C), (0x78, 0x6E, 0xDC)


def square(inset=0.0):
    """A square with Apple's corners, which are gentler than a quarter of a circle."""
    a, b, r = EDGE + inset, SIDE - EDGE - inset, CORNER - inset
    far, mid, near, tight = 1.528665 * r, 1.088493 * r, 0.868407 * r, 0.631494 * r
    c, d, e = 0.372824 * r, 0.16906 * r, 0.074911 * r
    corners = [(b, a, -1, 1), (b, b, -1, -1), (a, b, 1, -1), (a, a, 1, 1)]
    path = []
    for turn, (x, y, h, v) in enumerate(corners):
        points = [(far, 0), (mid, 0), (near, 0), (tight, e), (c, d), (d, c), (e, tight)]
        points += [(0, near), (0, mid), (0, far)]
        if turn % 2:
            points.reverse()
        at = [f"{x + h * p:.2f} {y + v * q:.2f}" for p, q in points]
        path.append(f"{'L' if path else 'M'}{at[0]}")
        path += ["C" + " ".join(at[i : i + 3]) for i in (1, 4, 7)]
    return " ".join(path) + "Z"


def mix(t):
    return "#" + "".join(f"{round(n + (f - n) * t):02x}" for n, f in zip(NEAR, FAR))


def icon(sun, inside, corners, gap, thick, hole, shadow=True):
    """The fewer the pixels, the fewer and thicker the lines: some that are whole, and some
    that only the corners have. The square's sides go halfway between the two, so that no
    line runs along them."""
    middle, lines = SIDE / 2, inside + corners
    first = middle - EDGE - gap * (inside - 0.5)
    rings = []
    for line in range(lines):
        out = line / max(lines - 1, 1)
        radius = first + gap * line
        rings.append(
            f'<circle cx="{middle}" cy="{middle}" r="{radius:.1f}" fill="none" '
            f'stroke="{mix(out)}" stroke-width="{thick * (1 - 0.45 * out):.1f}" '
            f'stroke-opacity="{1 - 0.5 * out:.2f}"/>'
        )
    under = "".join(
        f'<path d="{square(12 - 4 * step)}" transform="translate(0 {8 + step})" '
        f'fill="#0b0618" fill-opacity="0.045"/>'
        for step in range(9)
    )
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}" viewBox="0 0 {SIDE} {SIDE}">
<defs>
<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{TOP}"/><stop offset="1" stop-color="{BOTTOM}"/></linearGradient>
<linearGradient id="sun" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{SUN[0]}"/><stop offset="0.5" stop-color="{SUN[1]}"/><stop offset="1" stop-color="{SUN[2]}"/></linearGradient>
<radialGradient id="glow"><stop offset="0.25" stop-color="#ff7a55" stop-opacity="0.26"/><stop offset="1" stop-color="#ff7a55" stop-opacity="0"/></radialGradient>
<linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.34"/><stop offset="0.4" stop-color="#fff" stop-opacity="0.06"/><stop offset="1" stop-color="#fff" stop-opacity="0.1"/></linearGradient>
<clipPath id="square"><path d="{square()}"/></clipPath>
</defs>
{under if shadow else ""}
<g clip-path="url(#square)">
<rect width="{SIDE}" height="{SIDE}" fill="url(#sky)"/>
<circle cx="{middle}" cy="{middle}" r="430" fill="url(#glow)"/>
{"".join(rings)}
<circle cx="{middle}" cy="{middle}" r="{sun}" fill="url(#sun)"/>
<circle cx="{middle}" cy="{middle}" r="{hole}" fill="{BOTTOM}"/>
</g>
<path d="{square(2)}" fill="none" stroke="url(#rim)" stroke-width="4"/>
</svg>"""


# The drawing for each size, by how many pixels wide it is at most.
DRAWINGS = [
    (16, icon(sun=196, inside=1, corners=0, gap=150, thick=66, hole=0, shadow=False)),
    (32, icon(sun=184, inside=1, corners=1, gap=210, thick=50, hole=0, shadow=False)),
    (64, icon(sun=170, inside=3, corners=2, gap=68, thick=30, hole=30)),
    (128, icon(sun=158, inside=5, corners=3, gap=46, thick=21, hole=24)),
    (1024, icon(sun=150, inside=8, corners=5, gap=31, thick=13.5, hole=20)),
]


def draw(size, to, work):
    svg = work / "icon.svg"
    svg.write_text(next(drawing for most, drawing in DRAWINGS if size <= most))
    # As it is, and then smaller, for smooth edges.
    whole = work / "whole.png"
    subprocess.run(["sips", "-s", "format", "png", svg, "--out", whole], check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["sips", "-z", str(size), str(size), whole, "--out", to], check=True, stdout=subprocess.DEVNULL)


def main():
    with tempfile.TemporaryDirectory() as folder:
        work = pathlib.Path(folder)
        iconset = work / "AppIcon.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            draw(size, iconset / f"icon_{size}x{size}.png", work)
            draw(size * 2, iconset / f"icon_{size}x{size}@2x.png", work)
        icns = ROOT / "packaging/macos/AppIcon.icns"
        subprocess.run(["iconutil", "-c", "icns", iconset, "-o", icns], check=True)
        draw(1024, ROOT / "icon.png", work)


if __name__ == "__main__":
    main()
