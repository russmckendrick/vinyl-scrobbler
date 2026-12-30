#!/usr/bin/env python3
"""Draws the app's icon, which is its logo: a record that is half the sun and half its grooves.

Writes, all in packaging/macos:

  AppIcon.icon  for macOS 26 and later. They show the light one, or the dark one where "Icon &
                widget style" is Dark in System Settings. Icon Composer opens it.
  Assets.car    that, as the app has it.
  AppIcon.icns  for macOS 15, which has only the one: the dark one.

icon.png for the DMG, and the logo and a padlock like it for the About page, in assets/icons, for
a light page and for a dark one. It needs nothing but what comes with macOS and Xcode. The menu bar's
icon is drawn by the app itself, in src/tray.rs.
"""

import json
import os
import pathlib
import shutil
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Apple's grid: a square of 824 in the middle of 1024.
SIDE, EDGE, CORNER = 1024, 100, 185.4

# By day and by night: the sky, the sun's half, and the grooves' half. These are the colours of
# src/ui/look.rs, with a deeper day and a lighter night, to stand out in the Dock.
SKIES = {
    "light": (("#fff4e6", "#fcc9a4"), ("#ff9d3c", "#ea5048", "#c9302f"), ("#2b2446", "#1d1a2c")),
    "dark": (("#3a3268", "#17112c"), ("#ffd05c", "#ff9a4d", "#f0604f"), ("#fffaf4", "#e9dcea")),
}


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


def shade(name, colours):
    stops = "".join(f'<stop offset="{at / (len(colours) - 1)}" stop-color="{c}"/>' for at, c in enumerate(colours))
    # In the picture's own measure, for all of the grooves to share the one.
    return f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="0" y1="{SIDE * 0.2}" x2="0" y2="{SIDE * 0.8}">{stops}</linearGradient>'


def halves(size, gap, arcs=((42, 8), (27, 8), (12, 8))):
    """The two halves of the logo, `size` from the middle to the edge and `gap` apart. The arcs
    are how far out each one is and how thick, where the edge is 46. The site has the same
    drawing, in src/components/Mark.astro."""
    middle, half = SIDE / 2, gap / 2
    left, right = middle - half, middle + half
    size -= half
    sun = f'<path d="M{left} {middle - size}a{size} {size} 0 0 0 0 {2 * size}z" fill="url(#sun)"/>'
    grooves = ""
    for out, thick in arcs:
        r, thick = size * out / 46, size * thick / 46
        grooves += (
            f'<path d="M{right} {middle - r:.1f}a{r:.1f} {r:.1f} 0 0 1 0 {2 * r:.1f}" '
            f'fill="none" stroke="url(#grooves)" stroke-width="{thick:.1f}"/>'
        )
    return sun, grooves


def padlock(gap):
    """Made in the same way: half the sun's, and half the grooves'."""
    both = ""
    for name, way in (("sun", -1), ("grooves", 1)):
        x, turn = SIDE / 2 + way * gap / 2, 1 if way > 0 else 0
        round_ = lambda h, v: f"a62 62 0 0 {turn} {h * way * 62} {v}"
        both += (
            f'<path d="M{x} 470h{way * 170}{round_(1, 62)}v176{round_(-1, 62)}h{-way * 170}z" fill="url(#{name})"/>'
            f'<path d="M{x} 262h{way * 8}a126 126 0 0 {turn} {way * 126} 126v82" fill="none" '
            f'stroke="url(#{name})" stroke-width="66"/>'
        )
    return both


def bare(theme, inside, up, reach):
    """Only the drawing, with nothing behind it: what is within `reach` of its middle, which is
    `up` from the top."""
    _, sun, grooves = SKIES[theme]
    box = f"{SIDE / 2 - reach} {up - reach} {2 * reach} {2 * reach}"
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}" viewBox="{box}">
<defs>{shade("sun", sun)}{shade("grooves", grooves)}</defs>
{inside}
</svg>'''


def icon(size, gap, shadow=True, theme="dark", **arcs):
    """The fewer the pixels, the fewer and thicker the lines."""
    sky, sun, grooves = SKIES[theme]
    under = "".join(
        f'<path d="{square(12 - 4 * step)}" transform="translate(0 {8 + step})" '
        f'fill="#0b0618" fill-opacity="0.045"/>'
        for step in range(9)
    )
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}" viewBox="0 0 {SIDE} {SIDE}">
<defs>
{shade("sun", sun)}{shade("grooves", grooves)}
<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{sky[0]}"/><stop offset="1" stop-color="{sky[1]}"/></linearGradient>
<linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0.34"/><stop offset="0.4" stop-color="#fff" stop-opacity="0.06"/><stop offset="1" stop-color="#fff" stop-opacity="0.1"/></linearGradient>
</defs>
{under if shadow else ""}
<path d="{square()}" fill="url(#sky)"/>
{"".join(halves(size, gap, **arcs))}
<path d="{square(2)}" fill="none" stroke="url(#rim)" stroke-width="4"/>
</svg>"""


# The drawing for each size, by how many pixels wide it is at most.
DRAWINGS = [
    (16, icon(size=320, gap=64, arcs=((39, 14), (9, 18)), shadow=False)),
    (32, icon(size=304, gap=48, arcs=((40, 12), (12, 16)), shadow=False)),
    (64, icon(size=284, gap=48, arcs=((41.5, 9), (26, 9), (10, 9)))),
    (1024, icon(size=272, gap=46)),
]


def draw(size, to, work, drawing=None):
    svg = work / "icon.svg"
    svg.write_text(drawing or next(drawing for most, drawing in DRAWINGS if size <= most))
    # As it is, and then smaller, for smooth edges.
    whole = work / "whole.png"
    subprocess.run(["sips", "-s", "format", "png", svg, "--out", whole], check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["sips", "-z", str(size), str(size), whole, "--out", to], check=True, stdout=subprocess.DEVNULL)


def layer(inside):
    """A layer of the icon that macOS puts together. The square is the whole of it, and macOS
    cuts the corners."""
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{SIDE}" height="{SIDE}" viewBox="0 0 {SIDE} {SIDE}">{inside}</svg>'


def layered(folder):
    """The icon for macOS 26 and later."""
    shutil.rmtree(folder, ignore_errors=True)
    (folder / "Assets").mkdir(parents=True)
    for theme, (_, sun, grooves) in SKIES.items():
        left, right = halves(size=338, gap=57)
        (folder / f"Assets/sun-{theme}.svg").write_text(layer(f'<defs>{shade("sun", sun)}</defs>{left}'))
        (folder / f"Assets/grooves-{theme}.svg").write_text(layer(f'<defs>{shade("grooves", grooves)}</defs>{right}'))

    def sky(theme):
        part = lambda c: "srgb:" + ",".join(f"{int(c[i : i + 2], 16) / 255:.5f}" for i in (1, 3, 5)) + ",1.00000"
        top, bottom = SKIES[theme][0]
        return {
            "linear-gradient": [part(top), part(bottom)],
            "orientation": {"start": {"x": 0.5, "y": 0}, "stop": {"x": 0.5, "y": 1}},
        }

    either = lambda light, dark: [{"value": light}, {"appearance": "dark", "value": dark}]
    icon = {
        "fill-specializations": either(sky("light"), sky("dark")),
        "groups": [
            {
                "name": name,
                "layers": [
                    {
                        "name": name,
                        "glass": True,
                        "image-name-specializations": either(f"{file}-light.svg", f"{file}-dark.svg")
                        # macOS colours this one itself, by how bright it is.
                        + [{"appearance": "tinted", "value": f"{file}-dark.svg"}],
                    }
                ],
                "shadow": {"kind": "layer-color", "opacity": 0.5},
                "translucency": {"enabled": False, "value": 0.5},
                "specular": True,
            }
            for name, file in (("Sun", "sun"), ("Grooves", "grooves"))
        ],
        "supported-platforms": {"squares": ["macOS"]},
    }
    (folder / "icon.json").write_text(json.dumps(icon, indent=2) + "\n")


def compiled(folder, to, work):
    """What the app has of it. Only the whole of Xcode has the tool for it, and not the command
    line tools, so what it makes is kept with the source."""
    xcode = {"DEVELOPER_DIR": "/Applications/Xcode.app/Contents/Developer", **os.environ}
    subprocess.run(
        ["xcrun", "actool", folder, "--compile", work, "--app-icon", "AppIcon", "--platform", "macosx",
         "--minimum-deployment-target", "15.0", "--target-device", "mac", "--errors", "--warnings",
         "--output-partial-info-plist", work / "partial.plist"],
        check=True, env=xcode,
    )  # fmt: skip
    shutil.copy(work / "Assets.car", to)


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
        # At 24 points, on a screen with two pixels to each.
        for page in SKIES:
            for name, drawing in (
                ("logo", bare(page, "".join(halves(size=312, gap=54)), up=512, reach=312)),
                ("padlock", bare(page, padlock(gap=54), up=500, reach=288)),
            ):
                draw(48, ROOT / f"assets/icons/{name}-{page}.png", work, drawing)
        layered(ROOT / "packaging/macos/AppIcon.icon")
        compiled(ROOT / "packaging/macos/AppIcon.icon", ROOT / "packaging/macos/Assets.car", work)


if __name__ == "__main__":
    main()
