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
ARMS2 = ["inline", "subagent", "auto"]
TASKS2 = ["x1_triage", "x2_rollout"]
TASKS2B = ["x3_bugs", "x4_contracts"]  # amendment 5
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
        main = [a for a in agents if a.get("role") in ("solo", "main")]
        cost += m.get("nested_cost") or 0
        rows.append(dict(task=m["task"], kind=m["kind"], arm=m["arm"], rep=m["rep"], ok=m["check_ok"],
                         nested_runs=m.get("nested_runs", 0),
                         main_ctx_peak=max([a.get("ctx_peak", 0) for a in main] or [0]),
                         main_ctx_growth=max([a.get("ctx_growth", 0) for a in main] or [0]),
                         main_ctx_sum=sum(a.get("ctx_sum", 0) for a in main),
                         main_turns=sum(a.get("turns", 0) for a in main),
                         main_compactions=sum(a.get("compactions", 0) + a.get("microcompactions", 0) for a in main),
                         workers=len([a for a in agents if a.get("role") in ("sub", "worker")]),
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


def bootstrap_ci(rows, tasks, a, b, key, n=10000, seed=2, level=0.95):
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
    tail = (1 - level) / 2
    return draws[int(tail * n)], draws[int((1 - tail) * n) - 1]


MARGIN = 0.05  # amendment 3: equivalence margin, 5 percentage points of quality


def equivalence(rows, tasks, a, b):
    """Amendment 3: equivalent if the 90% CI of the difference lies within +-MARGIN (TOST at 0.05)."""
    lo, hi = bootstrap_ci(rows, tasks, a, b, "quality", level=0.90)
    return lo, hi, (lo > -MARGIN and hi < MARGIN)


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


def part2(L, rows2, tasks, title, hyp):
    """Part 2 tables and tests for one set of tasks (Part 2: x1, x2; Part 2b, amendment 5: x3, x4)."""
    L.append(f"# {title}\n")
    L.append("Main agent: the session that got the task (its context is what the arms differ in). Workers: subagents, or the agents of the auto runs it started. "
             "Compactions counts full and micro compactions of the main agent.\n")
    L.append("| Task | Arm | Runs | Quality (each run) | Full marks | Main peak context | Main growth | Main tokens re-read | Main turns | Main compactions | Workers | Cost per run | Wall |")
    L.append("|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for t in tasks:
        for a in ARMS2:
            rs = sorted([r for r in rows2 if r["task"] == t and r["arm"] == a], key=lambda r: r["rep"])
            if not rs: continue
            each = " ".join(f"{r['score']}/{r['score_max']}" for r in rs)
            k = lambda key: mean([r[key] for r in rs])
            L.append(f"| {t} | {a} | {len(rs)} | {pct(k('quality'))} ({each}) | {sum(r['ok'] for r in rs)}/{len(rs)} | "
                     f"{k('main_ctx_peak') / 1000:.1f}k | {k('main_ctx_growth') / 1000:.1f}k | {k('main_ctx_sum') / 1000:.0f}k | {k('main_turns'):.1f} | "
                     f"{k('main_compactions'):.1f} | {k('workers'):.1f} | {usd(k('cost'))} | {k('wall'):.0f} s |")
    L.append("")
    L.append(f"## {hyp}\n")
    L.append("Both tasks pooled, each weighing the same; same tests as Part 1. Holm: across the four primary comparisons below.\n")
    prim2 = [("auto", "inline", "quality"), ("auto", "inline", "main_ctx_peak"), ("auto", "subagent", "quality"), ("auto", "subagent", "main_ctx_peak")]
    ps2 = [permutation_p(rows2, tasks, a, b, k)[1] for a, b, k in prim2]
    adj2 = holm(ps2)
    L.append("| Comparison | Measure | Difference | 95% CI | p | Holm p |")
    L.append("|---|---|---|---|---|---|")
    for (a, b, k), p, h in zip(prim2, ps2, adj2):
        d = strat_diff(rows2, tasks, a, b, k); lo, hi = bootstrap_ci(rows2, tasks, a, b, k)
        if k == "quality":
            elo, ehi, eq = equivalence(rows2, tasks, a, b)
            L.append(f"| {a} vs {b} | quality | {sgn(d * 100, lambda x: f'{x:.1f}')} pp | {lo * 100:.1f} to {hi * 100:.1f} | {p:.3f} | {h:.3f} |")
            L.append(f"| {a} vs {b} | quality, 90% CI (equivalence, amendment 3) | | {elo * 100:.1f} to {ehi * 100:.1f} | | {'equivalent within ±5 pp' if eq else 'not shown equivalent'} |")
        else:
            L.append(f"| {a} vs {b} | main peak context | {sgn(d / 1000, lambda x: f'{x:.1f}')}k tokens | {lo / 1000:.1f} to {hi / 1000:.1f} | {p:.3f} | {h:.3f} |")
    for a, b in [("subagent", "inline")]:
        for k in ["quality", "main_ctx_peak", "cost"]:
            d, p = permutation_p(rows2, tasks, a, b, k); lo, hi = bootstrap_ci(rows2, tasks, a, b, k)
            L.append(f"| {a} vs {b} (secondary) | {k} | {d:.3f} | {lo:.3f} to {hi:.3f} | {p:.3f} | - |")
    for a, b in [("auto", "inline"), ("auto", "subagent")]:
        d, p = permutation_p(rows2, tasks, a, b, "cost"); lo, hi = bootstrap_ci(rows2, tasks, a, b, "cost")
        L.append(f"| {a} vs {b} (secondary) | cost | {sgn(d, lambda x: f'${x:.3f}')} | {lo:.3f} to {hi:.3f} | {p:.3f} | - |")
    L.append("")

def main():
    rows_all, skipped = load()
    rows = [r for r in rows_all if r["task"] in TASKS]
    rows2 = [r for r in rows_all if r["task"] in TASKS2]
    rows2b = [r for r in rows_all if r["task"] in TASKS2B]
    with open(os.path.join(res, "runs.jsonl"), "w") as f:
        for r in rows_all:
            f.write(json.dumps(r) + "\n")
    with open(os.path.join(res, "not-run.txt"), "w") as f:
        f.write("".join(s + "\n" for s in skipped))
    L = []
    L.append("# Work benchmark: results\n")
    L.append(f"Generated by analyze.py from results/runs/: {len(rows) if rows else len(rows_all)} runs"
             + (f"; {len(skipped)} stopped by a usage limit are left out (not-run.txt)." if skipped else ".") + "\n")
    L.append("Quality is the hidden check's score as a share of full marks. Full marks is the share of runs that got every point.\n")

    if rows:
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
            for a in ARMS + ["auto_batch"]:
                rs = sorted([r for r in rows if r["task"] == t and r["arm"] == a], key=lambda r: r["rep"])
                if not rs: continue
                each = " ".join(f"{r['score']}/{r['score_max']}" for r in rs)
                L.append(f"| {t} | {a} | {len(rs)} | {pct(mean([r['quality'] for r in rs]))} ({each}) | {sum(r['ok'] for r in rs)}/{len(rs)} | "
                         f"{usd(mean([r['cost'] for r in rs]))} | {mean([r['wall'] for r in rs]):.0f} s |")
        L.append("")

        if any(r["arm"] == "auto_batch" for r in rows):
            L.append("## Batches: ten files per agent (--batch 10), a1_configs\n")
            L.append("auto_batch gives each agent ten of the 40 files instead of one (`--each`, arm auto). "
                     "Differences are arm A minus arm B on a1_configs; p: permutation test, 95% CI: bootstrap.\n")
            L.append("| Comparison | Quality difference | Cost difference | 95% CI (cost) | p (cost) |")
            L.append("|---|---|---|---|---|")
            for a, b in [("auto_batch", "auto"), ("auto_batch", "single"), ("auto_batch", "auto_check")]:
                dq = strat_diff(rows, ["a1_configs"], a, b, "quality")
                dc, p = permutation_p(rows, ["a1_configs"], a, b, "cost")
                lo, hi = bootstrap_ci(rows, ["a1_configs"], a, b, "cost")
                L.append(f"| {a} vs {b} | {sgn(dq * 100, lambda x: f'{x:.1f}')} pp | {sgn(dc, lambda x: f'${x:.3f}')} | {lo:.3f} to {hi:.3f} | {p:.3f} |")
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
        L.append("Equivalent (amendment 3): the 90% CI lies within ±5 pp.\n")
        L.append("| Comparison | Difference | 95% CI | p | Holm p | 90% CI | Equivalent within ±5 pp |")
        L.append("|---|---|---|---|---|---|---|")
        for (a, b), p, h in zip(primary, prim_p, adj):
            d = strat_diff(rows, TASKS, a, b, "quality")
            lo, hi = bootstrap_ci(rows, TASKS, a, b, "quality")
            elo, ehi, eq = equivalence(rows, TASKS, a, b)
            L.append(f"| {a} vs {b} | {sgn(d * 100, lambda x: f'{x:.1f}')} pp | {lo * 100:.1f} to {hi * 100:.1f} | {p:.3f} | {h:.3f} | {elo * 100:.1f} to {ehi * 100:.1f} | {'yes' if eq else 'no'} |")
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

    if rows2:
        part2(L, rows2, TASKS2, "Part 2: the main agent's context", "Part 2 hypotheses (pre-registered in README.md)")
    if rows2b:
        part2(L, rows2b, TASKS2B, "Part 2b: the main agent's context, two more long jobs", "Part 2b hypotheses (pre-registered in README.md, amendment 5)")

    L.append("## Every run\n")
    L.append("| Run | Score | Cost | Wall | Agents | Turns | Attempts | auto exit |")
    L.append("|---|---|---|---|---|---|---|---|")
    order = TASKS + TASKS2 + TASKS2B
    arms_all = ARMS + ["inline"]
    for r in sorted(rows_all, key=lambda r: (order.index(r["task"]) if r["task"] in order else 99, arms_all.index(r["arm"]) if r["arm"] in arms_all else 99, r["rep"])):
        L.append(f"| {r['task']}.{r['arm']}.{r['rep']} | {r['score']}/{r['score_max']} | {usd(r['cost'])} | {r['wall']} s | {r['agents']} | {r['turns']} | {r['attempts']} | {r['auto_exit']} |")
    open(os.path.join(res, "summary.md"), "w").write("\n".join(L) + "\n")
    print(f"{len(rows_all)} runs -> {os.path.join(res, 'summary.md')}")


if __name__ == "__main__":
    main()
