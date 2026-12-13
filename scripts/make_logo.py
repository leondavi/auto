#!/usr/bin/env python3
"""Generate auto's logo SVGs: a premium alloy wheel on a midnight tile.

    python3 scripts/make_logo.py        # writes assets/logo.svg and assets/logo-wordmark.svg
    ./scripts/make_icons.sh             # then refresh the platform icons

The tile artwork is generated once and embedded in the wordmark with its ids
prefixed, so the two files never drift apart. Geometry (tread blocks, spokes,
lug nuts, brake-disc holes) is computed here rather than hand-written.
"""

from math import cos, radians, sin
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CX = CY = 256.0          # wheel centre
TIRE_R = 190.0           # outer tyre radius
RIM_R = 128.0            # chrome rim lip radius
BARREL_R = 118.0         # inside of the rim
HUB_R = 34.0             # centre cap radius
SPOKES = 5


def pt(r: float, deg: float) -> tuple[float, float]:
    """Point at radius r and angle deg (0 = up, clockwise)."""
    a = radians(deg)
    return CX + r * sin(a), CY - r * cos(a)


def poly(points) -> str:
    return "M" + " L".join(f"{x:.2f} {y:.2f}" for x, y in points) + " Z"


def defs(p: str) -> str:
    """Gradients and filters; every id is prefixed with p."""
    return f"""
    <linearGradient id="{p}tile" x1="0" y1="0" x2="0.35" y2="1">
      <stop offset="0" stop-color="#1f2748"/>
      <stop offset="0.55" stop-color="#11152b"/>
      <stop offset="1" stop-color="#070810"/>
    </linearGradient>
    <radialGradient id="{p}glow" cx="0.5" cy="0.16" r="0.75">
      <stop offset="0" stop-color="#6366f1" stop-opacity="0.42"/>
      <stop offset="0.6" stop-color="#6366f1" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="{p}edge" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.35"/>
      <stop offset="0.35" stop-color="#ffffff" stop-opacity="0.06"/>
      <stop offset="1" stop-color="#000000" stop-opacity="0.5"/>
    </linearGradient>
    <radialGradient id="{p}rubber" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0.62" stop-color="#202329"/>
      <stop offset="0.86" stop-color="#14161b"/>
      <stop offset="1" stop-color="#08090c"/>
    </radialGradient>
    <linearGradient id="{p}sheen" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.22"/>
      <stop offset="0.45" stop-color="#ffffff" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="{p}chrome" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff"/>
      <stop offset="0.25" stop-color="#d9dee5"/>
      <stop offset="0.5" stop-color="#7f8895"/>
      <stop offset="0.55" stop-color="#5d6572"/>
      <stop offset="0.78" stop-color="#c3c9d2"/>
      <stop offset="1" stop-color="#eef1f5"/>
    </linearGradient>
    <linearGradient id="{p}silver" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#f7f9fb"/>
      <stop offset="0.45" stop-color="#c4cbd4"/>
      <stop offset="0.7" stop-color="#8a93a0"/>
      <stop offset="1" stop-color="#dfe3e9"/>
    </linearGradient>
    <linearGradient id="{p}accent" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#bfdbfe"/>
      <stop offset="0.45" stop-color="#60a5fa"/>
      <stop offset="1" stop-color="#8b5cf6"/>
    </linearGradient>
    <radialGradient id="{p}disc" cx="0.45" cy="0.4" r="0.6">
      <stop offset="0" stop-color="#5a616d"/>
      <stop offset="1" stop-color="#2a2f38"/>
    </radialGradient>
    <radialGradient id="{p}barrel" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0.7" stop-color="#0d1016"/>
      <stop offset="1" stop-color="#1d222c"/>
    </radialGradient>
    <radialGradient id="{p}cap" cx="0.4" cy="0.35" r="0.7">
      <stop offset="0" stop-color="#2b3444"/>
      <stop offset="1" stop-color="#0b0e14"/>
    </radialGradient>
    <filter id="{p}shadow" x="-20%" y="-20%" width="140%" height="150%">
      <feGaussianBlur in="SourceAlpha" stdDeviation="9"/>
      <feOffset dy="10"/>
      <feComponentTransfer><feFuncA type="linear" slope="0.6"/></feComponentTransfer>
      <feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge>
    </filter>
    <clipPath id="{p}tile-clip">
      <rect x="16" y="16" width="480" height="480" rx="108"/>
    </clipPath>"""


def tread(p: str) -> str:
    """Tread grooves around the tyre's shoulder."""
    # Grooves cut *into* a smooth tyre: a protruding tread reads as a gear.
    grooves = []
    for i in range(40):
        a = i * 9
        outer, inner = TIRE_R - 4, TIRE_R - 14
        grooves.append(poly([pt(inner, a - 0.9), pt(outer, a - 1.5), pt(outer, a + 1.5), pt(inner, a + 0.9)]))
    return (f'<path d="{" ".join(grooves)}" fill="#07080a" opacity="0.85"/>'
            f'<circle cx="{CX}" cy="{CY}" r="{TIRE_R - 1}" fill="none" stroke="#3a3f49" stroke-opacity="0.6" stroke-width="2"/>')


def spokes(p: str) -> str:
    """Five split spokes (ten arms) from hub to rim."""
    arms = []
    for k in range(SPOKES):
        base = k * 360 / SPOKES
        for side in (-1, 1):
            # Each arm: narrow at the hub, flaring towards the rim.
            arms.append(poly([
                pt(HUB_R + 6, base + side * 3.5),
                pt(HUB_R + 6, base + side * 13),
                pt(BARREL_R + 2, base + side * 11.5),
                pt(BARREL_R + 2, base + side * 2.2),
            ]))
    shade = []
    for k in range(SPOKES):
        base = k * 360 / SPOKES
        # A darker inner face on one arm of each pair gives depth.
        shade.append(poly([
            pt(HUB_R + 6, base + 3.5), pt(HUB_R + 6, base + 7),
            pt(BARREL_R + 2, base + 5.5), pt(BARREL_R + 2, base + 2.2),
        ]))
    return (f'<path d="{" ".join(arms)}" fill="url(#{p}silver)" stroke="#ffffff" stroke-opacity="0.25" stroke-width="0.8"/>'
            f'<path d="{" ".join(shade)}" fill="#000000" opacity="0.22"/>')


def brake(p: str) -> str:
    """Drilled disc and a blue-violet caliper peeking between the spokes."""
    holes = " ".join(
        f'<circle cx="{x:.2f}" cy="{y:.2f}" r="2.6"/>'
        for ring, offset in ((92, 0), (104, 6))
        for i in range(30)
        for x, y in [pt(ring, i * 12 + offset)]
    )
    # Caliper: an arc segment between radii 86–116, centred at 300° (upper left).
    a0, a1 = 278, 322
    outer = [pt(116, a) for a in range(a0, a1 + 1, 4)]
    inner = [pt(84, a) for a in range(a1, a0 - 1, -4)]
    return (f'<circle cx="{CX}" cy="{CY}" r="{BARREL_R}" fill="url(#{p}disc)"/>'
            f'<circle cx="{CX}" cy="{CY}" r="{BARREL_R - 4}" fill="none" stroke="#000" stroke-opacity="0.35" stroke-width="2"/>'
            f'<g fill="#161a21">{holes}</g>'
            f'<path d="{poly(outer + inner)}" fill="url(#{p}accent)" stroke="#312e81" stroke-width="1"/>')


def hub(p: str) -> str:
    """Centre cap with a blue-violet ring, an 'A' monogram and five lug nuts."""
    lugs = "".join(
        f'<circle cx="{x:.2f}" cy="{y:.2f}" r="5.2" fill="url(#{p}chrome)" stroke="#2a2f38" stroke-width="1"/>'
        for k in range(SPOKES) for x, y in [pt(HUB_R + 14, k * 360 / SPOKES + 36)]
    )
    # Monogram: a sleek 'A' whose crossbar is a road lane dash.
    a = poly([(CX, CY - 19), (CX + 14, CY + 15), (CX + 7.5, CY + 15), (CX, CY - 4), (CX - 7.5, CY + 15), (CX - 14, CY + 15)])
    return (f'<circle cx="{CX}" cy="{CY}" r="{HUB_R + 22}" fill="#0f1218" opacity="0.55"/>'
            f'{lugs}'
            f'<circle cx="{CX}" cy="{CY}" r="{HUB_R}" fill="url(#{p}chrome)"/>'
            f'<circle cx="{CX}" cy="{CY}" r="{HUB_R - 4}" fill="url(#{p}cap)"/>'
            f'<circle cx="{CX}" cy="{CY}" r="{HUB_R - 7}" fill="none" stroke="url(#{p}accent)" stroke-width="1.6"/>'
            f'<path d="{a}" fill="url(#{p}accent)"/>'
            f'<rect x="{CX - 1.6}" y="{CY + 5}" width="3.2" height="6" rx="1" fill="url(#{p}accent)"/>')


def tile(p: str) -> str:
    """The full 512×512 tile artwork (without the outer <svg>)."""
    return f"""
  <defs>{defs(p)}
  </defs>

  <!-- Tile -->
  <rect x="16" y="16" width="480" height="480" rx="108" fill="url(#{p}tile)"/>
  <g clip-path="url(#{p}tile-clip)">
    <rect x="16" y="16" width="480" height="480" fill="url(#{p}glow)"/>
  </g>
  <rect x="17.5" y="17.5" width="477" height="477" rx="106.5" fill="none" stroke="url(#{p}edge)" stroke-width="3"/>

  <!-- Wheel -->
  <g filter="url(#{p}shadow)">
    <!-- tyre -->
    <circle cx="{CX}" cy="{CY}" r="{TIRE_R}" fill="url(#{p}rubber)"/>
    {tread(p)}
    <circle cx="{CX}" cy="{CY}" r="{TIRE_R - 15}" fill="none" stroke="#000" stroke-opacity="0.5" stroke-width="2"/>
    <!-- blue-violet sidewall pinstripe -->
    <circle cx="{CX}" cy="{CY}" r="{(TIRE_R + RIM_R) / 2 + 4}" fill="none" stroke="url(#{p}accent)" stroke-width="2.2" opacity="0.9"/>
    <!-- glossy highlight on the top of the tyre -->
    <path d="M{CX - 150} {CY - 112} A{TIRE_R - 4} {TIRE_R - 4} 0 0 1 {CX + 150} {CY - 112}"
          fill="none" stroke="url(#{p}sheen)" stroke-width="14" stroke-linecap="round"/>
    <!-- rim lip -->
    <circle cx="{CX}" cy="{CY}" r="{RIM_R + 6}" fill="url(#{p}chrome)"/>
    <circle cx="{CX}" cy="{CY}" r="{RIM_R}" fill="url(#{p}barrel)"/>
    {brake(p)}
    {spokes(p)}
    <circle cx="{CX}" cy="{CY}" r="{BARREL_R + 2}" fill="none" stroke="url(#{p}chrome)" stroke-width="3"/>
    {hub(p)}
  </g>"""


def logo() -> str:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!-- Generated by scripts/make_logo.py — edit that script, not this file. -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512" role="img" aria-labelledby="auto-title">
  <title id="auto-title">auto</title>{tile("auto-")}
</svg>
"""


def wordmark() -> str:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!-- Generated by scripts/make_logo.py — edit that script, not this file. -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 360" width="1200" height="360" role="img" aria-labelledby="auto-wm-title">
  <title id="auto-wm-title">auto - Set the route once. auto drives the distance.</title>
  <defs>
    <linearGradient id="auto-wm-text" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#d6dbe2"/>
      <stop offset="0.5" stop-color="#a3abb7"/>
      <stop offset="1" stop-color="#7c8594"/>
    </linearGradient>
    <linearGradient id="auto-wm-rule" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="#60a5fa" stop-opacity="0.95"/>
      <stop offset="0.55" stop-color="#a78bfa" stop-opacity="0.7"/>
      <stop offset="1" stop-color="#a78bfa" stop-opacity="0"/>
    </linearGradient>
  </defs>

  <!-- Tile icon (same artwork as logo.svg) -->
  <g transform="translate(24 24) scale(0.609375)">{tile("auto-wm-")}
  </g>

  <!-- Wordmark -->
  <text x="384" y="212" font-family="'Helvetica Neue', Helvetica, Arial, sans-serif" font-weight="300"
        font-size="168" letter-spacing="34" fill="url(#auto-wm-text)" stroke="#5f6876" stroke-width="1.2"
        stroke-opacity="0.6">auto</text>
  <rect x="390" y="244" width="420" height="2" fill="url(#auto-wm-rule)"/>
  <text x="390" y="290" font-family="'Helvetica Neue', Helvetica, Arial, sans-serif" font-weight="400"
        font-size="27" letter-spacing="2.5" fill="#8fa9f6">Set the route once. auto drives the distance.</text>
</svg>
"""


if __name__ == "__main__":
    (ROOT / "assets" / "logo.svg").write_text(logo())
    (ROOT / "assets" / "logo-wordmark.svg").write_text(wordmark())
    print("wrote assets/logo.svg and assets/logo-wordmark.svg")
