#!/usr/bin/env python3
"""Draw assets/benchmark-cost-{light,dark}.svg: cost per run in the context
and KAT benchmarks, for each run of them. No dependencies.

    python3 scripts/make_benchmark_chart.py

The numbers are the benchmark READMEs' (docs/benchmarks/*/README.md); update
RUNS and PANELS here when a benchmark is rerun.
"""

from pathlib import Path

# One entry per run of the benchmarks, oldest first: (legend label, key).
RUNS = [
    ("Every tool loaded", "all"),
    ("Narrow tools (0.3.3)", "tools"),
    ("Engine fixes (0.3.4)", "engine"),
]

PANELS = [
    {
        "title": "Context benchmark",
        "sub": "Opus 5.5 at low effort · 72 runs per round",
        "rows": [
            ("One agent", {"all": 0.196, "tools": 0.113, "engine": 0.117}),
            ("Subagent", {"all": 0.345, "tools": 0.228, "engine": 0.231}),
            ("auto chain", {"all": 0.438, "tools": 0.311, "engine": 0.277}),
            ("auto + KAT", {"all": 0.373, "tools": 0.288, "engine": 0.235}),
        ],
    },
    {
        "title": "KAT benchmark",
        "sub": "Haiku and Sonnet · 171 runs · not rerun since 0.3.3",
        "rows": [
            ("Fixer alone", {"all": 0.090, "tools": 0.071}),
            ("Prose findings", {"all": 0.108, "tools": 0.063}),
            ("Subagent", {"all": 0.113, "tools": 0.058}),
            ("KAT findings", {"all": 0.094, "tools": 0.049}),
        ],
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
BAR_H = {"all": 9, "tools": 9, "engine": 12}
GAP = 3
ROW = 54
TOP = 150
FONT = '-apple-system, BlinkMacSystemFont, &quot;Segoe UI&quot;, Helvetica, Arial, sans-serif'


def bar(x, y, w, h, fill):
    r = min(4, h / 2)
    return (f'<path d="M{x:.1f},{y:.1f} h{w - r:.1f} a{r},{r} 0 0 1 {r},{r} v{h - 2 * r:.1f} '
            f'a{r},{r} 0 0 1 -{r},{r} h-{w - r:.1f} z" fill="{fill}"/>')


def draw(theme):
    t = THEMES[theme]
    n_rows = max(len(p["rows"]) for p in PANELS)
    height = TOP + n_rows * ROW + 40
    title = "Cost per run in each round of the benchmarks"
    desc = "; ".join(
        p["title"] + ": " + ", ".join(
            f"{name} " + " to ".join(f"${v[k]:.3f}" for _, k in RUNS if k in v)
            for name, v in p["rows"])
        for p in PANELS)
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{height}" viewBox="0 0 {W} {height}" '
        f'font-family="{FONT}" role="img" aria-labelledby="t d">',
        f'<title id="t">{title}</title>',
        f'<desc id="d">{desc}</desc>',
        f'<defs><linearGradient id="aurora" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="{t["grad"][0]}"/>'
        f'<stop offset="1" stop-color="{t["grad"][1]}"/></linearGradient></defs>',
        f'<rect x="0.5" y="0.5" width="{W - 1}" height="{height - 1}" rx="12" fill="{t["bg"]}" stroke="{t["border"]}"/>',
        f'<text x="28" y="38" font-size="17" font-weight="600" fill="{t["title"]}">{title}</text>',
    ]
    fill = lambda k: "url(#aurora)" if k == RUNS[-1][1] else t["series"][k]
    lx = 28
    for label, key in RUNS:
        out.append(f'<rect x="{lx}" y="54" width="12" height="12" rx="3" fill="{fill(key)}"/>')
        out.append(f'<text x="{lx + 18}" y="64.5" font-size="13" fill="{t["text"]}">{label}</text>')
        lx += 18 + int(len(label) * 7.1) + 26
    for pi, p in enumerate(PANELS):
        x0 = 28 + pi * 430
        axis = x0 + 112
        scale = BAR_W / max(v for _, vals in p["rows"] for v in vals.values())
        out.append(f'<text x="{x0}" y="104" font-size="14" font-weight="600" fill="{t["title"]}">{p["title"]}</text>')
        out.append(f'<text x="{x0}" y="122" font-size="12" fill="{t["muted"]}">{p["sub"]}</text>')
        out.append(f'<line x1="{axis}" y1="{TOP - 14}" x2="{axis}" y2="{TOP + len(p["rows"]) * ROW - 12}" '
                   f'stroke="{t["axis"]}" stroke-width="1"/>')
        for ri, (name, vals) in enumerate(p["rows"]):
            y = TOP - 8 + ri * ROW
            keys = [k for _, k in RUNS if k in vals]
            total = sum(BAR_H[k] for k in keys) + GAP * (len(keys) - 1)
            out.append(f'<text x="{x0}" y="{y + total / 2 + 4.5:.1f}" font-size="13" fill="{t["text"]}">{name}</text>')
            first = vals[keys[0]]
            for k in keys:
                h = BAR_H[k]
                w = vals[k] * scale
                out.append(bar(axis, y, w, h, fill(k)))
                last = k == keys[-1]
                if last and len(keys) > 1:
                    change = round((vals[k] - first) / first * 100)
                    sign = "−" if change < 0 else "+"
                    out.append(f'<text x="{axis + w + 10:.1f}" y="{y + h - 2:.1f}" font-size="12" font-weight="600" '
                               f'fill="{t["title"]}">${vals[k]:.3f} <tspan font-weight="400" fill="{t["muted"]}">'
                               f'{sign}{abs(change)}%</tspan></text>')
                else:
                    out.append(f'<text x="{axis + w + 10:.1f}" y="{y + h - 1:.1f}" font-size="11" '
                               f'fill="{t["muted"]}">${vals[k]:.3f}</text>')
                y += h + GAP
    out.append(f'<text x="28" y="{height - 18}" font-size="12" fill="{t["muted"]}">Same tasks, models and Claude Code '
               f'version in every round. Lower is better. Each panel has its own scale; % is against the first round.</text>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    for theme in THEMES:
        path = root / "assets" / f"benchmark-cost-{theme}.svg"
        path.write_text(draw(theme))
        print(f"wrote {path.relative_to(root)}")
