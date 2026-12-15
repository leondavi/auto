#!/usr/bin/env python3
"""Draw assets/benchmark-cost-{light,dark}.svg: cost per run in the context
and KAT benchmarks, from the latest round of each. No dependencies.

    python3 scripts/make_benchmark_chart.py

The numbers are the benchmark READMEs' (docs/benchmarks/*/README.md); update
PANELS here when a benchmark is rerun.
"""

from pathlib import Path

# The latest round of each benchmark only: one bar per way of working.
PANELS = [
    {
        "title": "Context benchmark",
        "sub": "Six bug fixes · Opus 5.5 at low effort · 72 runs",
        "rows": [("One agent", 0.117), ("Subagent", 0.231), ("auto chain", 0.277), ("auto + KAT", 0.235)],
        "auto": ["auto chain", "auto + KAT"],
    },
    {
        "title": "KAT benchmark",
        "sub": "Investigate, then fix · Haiku and Sonnet · 72 runs",
        "rows": [("Fixer alone", 0.071), ("Prose findings", 0.063), ("Subagent", 0.058), ("KAT findings", 0.049)],
        "auto": ["KAT findings"],
    },
]

THEMES = {
    "light": {
        "bg": "#ffffff", "border": "#e2e6f3", "title": "#0e1222", "text": "#2a2f42",
        "muted": "#5a6279", "axis": "#e2e6f3", "grad": ("#2563eb", "#7c3aed"),
        "series": {"all": "#b8c0d6", "tools": "#9db8f5"},
    },
    "dark": {
        "bg": "#121628", "border": "#262d4a", "title": "#f1f4fc", "text": "#c8cde0",
        "muted": "#8a92ad", "axis": "#1f2540", "grad": ("#60a5fa", "#a78bfa"),
        "series": {"all": "#46507a", "tools": "#3d5a9e"},
    },
}

W = 880
BAR_W = 240  # the widest bar of a panel
ROW = 40
TOP = 150
FONT = '-apple-system, BlinkMacSystemFont, &quot;Segoe UI&quot;, Helvetica, Arial, sans-serif'


def bar(x, y, w, h, fill):
    r = min(4, h / 2)
    return (f'<path d="M{x:.1f},{y:.1f} h{w - r:.1f} a{r},{r} 0 0 1 {r},{r} v{h - 2 * r:.1f} '
            f'a{r},{r} 0 0 1 -{r},{r} h-{w - r:.1f} z" fill="{fill}"/>')


def draw(theme):
    t = THEMES[theme]
    n_rows = max(len(p["rows"]) for p in PANELS)
    height = TOP + n_rows * ROW + 30
    title = "Cost per run"
    desc = "; ".join(p["title"] + ": " + ", ".join(f"{name} ${v:.3f}" for name, v in p["rows"]) for p in PANELS)
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{height}" viewBox="0 0 {W} {height}" '
        f'font-family="{FONT}" role="img" aria-labelledby="t d">',
        f'<title id="t">{title}</title>',
        f'<desc id="d">{desc}</desc>',
        f'<defs><linearGradient id="aurora" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="{t["grad"][0]}"/>'
        f'<stop offset="1" stop-color="{t["grad"][1]}"/></linearGradient></defs>',
        f'<rect x="0.5" y="0.5" width="{W - 1}" height="{height - 1}" rx="12" fill="{t["bg"]}" stroke="{t["border"]}"/>',
        f'<text x="28" y="38" font-size="17" font-weight="600" fill="{t["title"]}">{title}</text>',
        f'<text x="28" y="60" font-size="13" fill="{t["muted"]}">Mean agent spend per run, every run graded by a hidden check. Lower is better.</text>',
    ]
    for pi, p in enumerate(PANELS):
        x0 = 28 + pi * 430
        axis = x0 + 112
        scale = BAR_W / max(v for _, v in p["rows"])
        out.append(f'<text x="{x0}" y="104" font-size="14" font-weight="600" fill="{t["title"]}">{p["title"]}</text>')
        out.append(f'<text x="{x0}" y="122" font-size="12" fill="{t["muted"]}">{p["sub"]}</text>')
        out.append(f'<line x1="{axis}" y1="{TOP - 14}" x2="{axis}" y2="{TOP + len(p["rows"]) * ROW - 22}" '
                   f'stroke="{t["axis"]}" stroke-width="1"/>')
        for ri, (name, v) in enumerate(p["rows"]):
            y = TOP - 6 + ri * ROW
            h = 16
            best = name in p["auto"]
            out.append(f'<text x="{x0}" y="{y + h / 2 + 4.5:.1f}" font-size="13" fill="{t["text"]}">{name}</text>')
            out.append(bar(axis, y, v * scale, h, "url(#aurora)" if best else t["series"]["all"]))
            weight = ' font-weight="600"' if best else ""
            fill = t["title"] if best else t["muted"]
            out.append(f'<text x="{axis + v * scale + 10:.1f}" y="{y + h / 2 + 4.5:.1f}" font-size="12.5"{weight} '
                       f'fill="{fill}">${v:.3f}</text>')
    out.append(f'<text x="28" y="{height - 18}" font-size="12" fill="{t["muted"]}">auto\'s ways in colour. The latest round of each benchmark, '
               f'on Claude Code 2.1.319. Each panel has its own scale.</text>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    for theme in THEMES:
        path = root / "assets" / f"benchmark-cost-{theme}.svg"
        path.write_text(draw(theme))
        print(f"wrote {path.relative_to(root)}")
