#!/usr/bin/env python3
"""Summarise results/runs/*/ and test the pre-registered hypotheses.

    python3 analyze.py [results-dir]

Writes <results>/runs.jsonl (one line per run) and <results>/summary.md.
Standard library only; every random draw is seeded, so it is reproducible.

Quality is the hidden check's score as a fraction of full marks (0..1).
Comparisons (README, "Hypotheses") pool the tasks of a group and keep them
apart while testing: the permutation test shuffles arm labels only within a
task, and the bootstrap resamples runs only within a task and arm. p-values of
the four primary comparisons are Holm-corrected.
"""
import glob, json, os, random, re, statistics, sys

bench = os.path.dirname(os.path.abspath(__file__))
res = sys.argv[1] if len(sys.argv) > 1 else os.path.join(bench, "results")
ARMS = ["single", "subagent", "auto_check", "auto"]
TASKS = ["r1_vendor", "r2_decisions", "c1_discounts", "c2_ledger", "a1_configs"]
GROUPS = {"research": ["r1_vendor", "r2_decisions"], "code": ["c1_discounts", "c2_ledger"],
          "automation": ["a1_configs"], "all": TASKS}
LIMIT = re.compile(r"usage_limit_reached|hit your weekly limit|reached a usage limit")


def load():
    rows, skipped = [], []
    for d in sorted(glob.glob(os.path.join(res, "runs", "*"))):
        mp = os.path.join(d, "meta.json")
        if not os.path.isfile(mp):
            continue
        blob = "".join(open(os.path.join(d, f)).read() for f in ("report.json", "stderr.txt") if os.path.isfile(os.path.join(d, f)))
        if LIMIT.search(blob):
            skipped.append(os.path.basename(d)); continue
        m = json.load(open(mp))
        try:
            r = json.load(open(os.path.join(d, "report.json")))
        except Exception:
            r = {}
        if r.get("kind") == "chain":
            cost = sum((l.get("usage") or {}).get("cost_usd") or 0 for l in r.get("links", []))
            attempts = sum(len(u.get("attempts", [])) for l in r.get("links", []) for u in (l.get("report") or {}).get("units", []))
        else:
            cost = ((r.get("totals") or {}).get("usage") or {}).get("cost_usd") or 0
            attempts = sum(len(u.get("attempts", [])) for u in r.get("units", []))
        agents = [json.loads(l) for l in open(os.path.join(d, "agents.jsonl")) if l.strip()] if os.path.isfile(os.path.join(d, "agents.jsonl")) else []
        rows.append(dict(task=m["task"], kind=m["kind"], arm=m["arm"], rep=m["rep"], ok=m["check_ok"],
                         score=m["score"], score_max=m["score_max"], quality=m["score"] / m["score_max"],
                         cost=cost, wall=m["wall_s"], auto_exit=m["auto_exit"], attempts=attempts,
                         agents=len(agents), turns=sum(a.get("turns", 0) for a in agents),
                         tool_calls=sum(a.get("tool_calls", 0) for a in agents),
                         ctx_sum=sum(a.get("ctx_sum", 0) for a in agents),
                         ctx_peak=max([a.get("ctx_peak", 0) for a in agents] or [0])))
    return rows, skipped


def mean(xs):
    return statistics.fmean(xs) if xs else float("nan")


def cell(rows, task, arm, key):
    return [r[key] for r in rows if r["task"] == task and r["arm"] == arm]


def strat_diff(rows, tasks, a, b, key):
    """Mean over tasks of (mean of arm a - mean of arm b): each task weighs the same."""
    ds = []
    for t in tasks:
        xa, xb = cell(rows, t, a, key), cell(rows, t, b, key)
        if xa and xb:
            ds.append(mean(xa) - mean(xb))
    return mean(ds) if ds else float("nan")


def permutation_p(rows, tasks, a, b, key, n=20000, seed=1):
    """Two-sided p of the stratified difference, shuffling arm labels within each task."""
    rnd = random.Random(seed)
    obs = strat_diff(rows, tasks, a, b, key)
    pools = []
    for t in tasks:
        xa, xb = cell(rows, t, a, key), cell(rows, t, b, key)
        if xa and xb:
            pools.append((xa + xb, len(xa)))
    if not pools:
        return obs, float("nan")
    hits = 0
    for _ in range(n):
        ds = []
        for pool, na in pools:
            p = pool[:]
            rnd.shuffle(p)
            ds.append(mean(p[:na]) - mean(p[na:]))
        if abs(mean(ds)) >= abs(obs) - 1e-12:
            hits += 1
    return obs, (hits + 1) / (n + 1)


def bootstrap_ci(rows, tasks, a, b, key, n=10000, seed=2):
    rnd = random.Random(seed)
    cells = [(cell(rows, t, a, key), cell(rows, t, b, key)) for t in tasks]
    cells = [(x, y) for x, y in cells if x and y]
    if not cells:
        return float("nan"), float("nan")
    draws = []
    for _ in range(n):
        ds = [mean([rnd.choice(x) for _ in x]) - mean([rnd.choice(y) for _ in y]) for x, y in cells]
        draws.append(mean(ds))
    draws.sort()
    return draws[int(0.025 * n)], draws[int(0.975 * n) - 1]


def holm(ps):
    order = sorted(range(len(ps)), key=lambda i: ps[i])
    adj, running = [0.0] * len(ps), 0.0
    for rank, i in enumerate(order):
        running = max(running, min(1.0, (len(ps) - rank) * ps[i]))
        adj[i] = running
    return adj


def f2(x): return "-" if x != x else f"{x:.2f}"
def usd(x): return "-" if x != x else f"${x:.3f}"
def pct(x): return "-" if x != x else f"{x * 100:.0f}%"
def sgn(x, f): return "-" if x != x else ("+" if x > 0 else "") + f(x)


def main():
    rows, skipped = load()
    with open(os.path.join(res, "runs.jsonl"), "w") as f:
        for r in rows:
            f.write(json.dumps(r) + "\n")
    with open(os.path.join(res, "not-run.txt"), "w") as f:
        f.write("".join(s + "\n" for s in skipped))
    L = []
    L.append("# Work benchmark: results\n")
    L.append(f"Generated by analyze.py from results/runs/: {len(rows)} runs"
             + (f"; {len(skipped)} stopped by a usage limit are left out (not-run.txt)." if skipped else ".") + "\n")
    L.append("Quality is the hidden check's score as a share of full marks. Full marks is the share of runs that got every point.\n")

    L.append("## By arm, all tasks\n")
    L.append("| Arm | Runs | Quality | Full marks | Cost per run | Wall | Agents | Turns | Attempts |")
    L.append("|---|---|---|---|---|---|---|---|---|")
    for a in ARMS:
        rs = [r for r in rows if r["arm"] == a]
        if not rs: continue
        L.append(f"| {a} | {len(rs)} | {pct(mean([r['quality'] for r in rs]))} | {sum(r['ok'] for r in rs)}/{len(rs)} | "
                 f"{usd(mean([r['cost'] for r in rs]))} | {mean([r['wall'] for r in rs]):.0f} s | {mean([r['agents'] for r in rs]):.1f} | "
                 f"{mean([r['turns'] for r in rs]):.1f} | {mean([r['attempts'] for r in rs]):.1f} |")
    L.append("")

    L.append("## By task and arm\n")
    L.append("| Task | Arm | Runs | Quality (each run) | Full marks | Cost per run | Wall |")
    L.append("|---|---|---|---|---|---|---|")
    for t in TASKS:
        for a in ARMS:
            rs = sorted([r for r in rows if r["task"] == t and r["arm"] == a], key=lambda r: r["rep"])
            if not rs: continue
            each = " ".join(f"{r['score']}/{r['score_max']}" for r in rs)
            L.append(f"| {t} | {a} | {len(rs)} | {pct(mean([r['quality'] for r in rs]))} ({each}) | {sum(r['ok'] for r in rs)}/{len(rs)} | "
                     f"{usd(mean([r['cost'] for r in rs]))} | {mean([r['wall'] for r in rs]):.0f} s |")
    L.append("")

    L.append("## Hypotheses (pre-registered in README.md)\n")
    L.append("Differences are arm A minus arm B, in percentage points of quality (or dollars of cost), averaged over the tasks of a group so each task weighs the same. "
             "p: two-sided stratified permutation test (20,000 shuffles of arm labels within each task). 95% CI: stratified bootstrap (10,000 draws). "
             "Holm: p corrected across the four primary comparisons (all tasks).\n")
    primary = [("auto", "single"), ("auto", "subagent"), ("auto_check", "single"), ("auto", "auto_check")]
    prim_p = []
    for a, b in primary:
        _, p = permutation_p(rows, TASKS, a, b, "quality")
        prim_p.append(p)
    adj = holm(prim_p)
    L.append("### Primary: quality, all tasks\n")
    L.append("| Comparison | Difference | 95% CI | p | Holm p |")
    L.append("|---|---|---|---|---|")
    for (a, b), p, h in zip(primary, prim_p, adj):
        d = strat_diff(rows, TASKS, a, b, "quality")
        lo, hi = bootstrap_ci(rows, TASKS, a, b, "quality")
        L.append(f"| {a} vs {b} | {sgn(d * 100, lambda x: f'{x:.1f}')} pp | {lo * 100:.1f} to {hi * 100:.1f} | {p:.3f} | {h:.3f} |")
    L.append("")
    L.append("### By kind of work (quality)\n")
    L.append("| Group | Comparison | Difference | 95% CI | p |")
    L.append("|---|---|---|---|---|")
    for g in ["research", "code", "automation"]:
        for a, b in primary:
            d, p = permutation_p(rows, GROUPS[g], a, b, "quality")
            lo, hi = bootstrap_ci(rows, GROUPS[g], a, b, "quality")
            L.append(f"| {g} | {a} vs {b} | {sgn(d * 100, lambda x: f'{x:.1f}')} pp | {lo * 100:.1f} to {hi * 100:.1f} | {p:.3f} |")
    L.append("")
    L.append("### Cost\n")
    L.append("| Group | Comparison | Difference per run | 95% CI | p |")
    L.append("|---|---|---|---|---|")
    for g in ["all", "research", "code", "automation"]:
        for a, b in primary:
            d, p = permutation_p(rows, GROUPS[g], a, b, "cost")
            lo, hi = bootstrap_ci(rows, GROUPS[g], a, b, "cost")
            L.append(f"| {g} | {a} vs {b} | {sgn(d, lambda x: f'${x:.3f}')} | {lo:.3f} to {hi:.3f} | {p:.3f} |")
    L.append("")

    L.append("## Every run\n")
    L.append("| Run | Score | Cost | Wall | Agents | Turns | Attempts | auto exit |")
    L.append("|---|---|---|---|---|---|---|---|")
    for r in sorted(rows, key=lambda r: (TASKS.index(r["task"]) if r["task"] in TASKS else 99, ARMS.index(r["arm"]), r["rep"])):
        L.append(f"| {r['task']}.{r['arm']}.{r['rep']} | {r['score']}/{r['score_max']} | {usd(r['cost'])} | {r['wall']} s | {r['agents']} | {r['turns']} | {r['attempts']} | {r['auto_exit']} |")
    open(os.path.join(res, "summary.md"), "w").write("\n".join(L) + "\n")
    print(f"{len(rows)} runs -> {os.path.join(res, 'summary.md')}")


if __name__ == "__main__":
    main()
