// List views: Overview, Runs, Flows and Agents. Each takes the app context
// and returns a DOM node; all data comes from /api/runs (plus /api/flows and
// /api/agents), filtered and aggregated here in the browser.

import {
  h, pill, badge, progress, kpi, meter, empty, since, stackedBars, fmtDuration, fmtTokens, fmtCost,
  fmtAbs, compact, plural, basename, copyButton,
} from "./ui.js";
import { isChain, isTop, chainRail, chainState } from "./views-chain.js";

const DAY = 86400000;

// ---------- shared helpers ----------

function runDuration(run, now) {
  if (run.finished_at) return run.finished_at - run.started_at;
  // Only a live run is still going; anything else ended at its last update.
  return (run.status === "running" ? now : run.updated_at || now) - run.started_at;
}

function median(values) {
  if (!values.length) return null;
  const v = [...values].sort((a, b) => a - b);
  const m = Math.floor(v.length / 2);
  return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2;
}

function sumUsage(items) {
  const out = { input_tokens: null, output_tokens: null, cost_usd: null };
  for (const u of items) {
    if (!u) continue;
    for (const k of Object.keys(out)) if (u[k] != null) out[k] = (out[k] || 0) + u[k];
  }
  return out;
}

/** Agents a run used: its per-agent totals, or a comparison's entrants. */
function runBrands(run) {
  const names = Object.keys(run.by_brand || {});
  if (names.length || run.kind !== "compare") return names;
  return ((run.compare && run.compare.entries) || []).map((e) => e.brand).filter(Boolean);
}

function targetsCell(run) {
  const meta = run.meta || {};
  const first = meta.paths && meta.paths[0];
  if (!first) return h("span", { class: "faint" }, "—");
  const more = meta.paths.length > 1 ? ` +${meta.paths.length - 1}` : "";
  return h("span", { class: "mono", title: meta.paths.join("\n") }, basename(first) + more);
}

function agentCell(run) {
  const name = run.kind === "compare"
    ? runBrands(run).join(" vs ") || "—"
    : run.brand || (run.meta && run.meta.brand) || ((run.current || []).find((c) => c.brand) || {}).brand || "—";
  return h("span", { class: "nowrap" }, name,
    run.fallbacks > 0 ? [" ", badge("↪ fallback", "warn", `${plural(run.fallbacks, "unit")} rescued by a fallback agent`)] : null);
}

function flowCell(run) {
  if (isChain(run)) {
    return h("div", { class: "cell-flow" },
      h("strong", {}, run.flow || "—"), " ", badge("chain", "accent"),
      h("span", { class: "desc chain-desc" }, chainRail(run), h("span", {}, chainState(run))));
  }
  return h("div", { class: "cell-flow" },
    h("strong", {}, run.flow || "—"), run.kind === "compare" ? [" ", badge("compare", "info")] : null,
    run.parent ? [" ", badge(`link ${(run.link || 0) + 1}`, "", "part of a chain")] : null,
    run.description ? h("span", { class: "desc" }, run.description) : null);
}

function runRow(ctx, run, i, selected, compactRow = false) {
  const open = () => ctx.navigate(`#/runs/${run.id}`);
  return h("tr", {
    class: selected ? "selected" : "", tabindex: "0", dataset: { index: String(i), id: run.id },
    onClick: open, onKeydown: (e) => { if (e.key === "Enter") open(); },
    "aria-label": `${run.flow}, ${run.status}`,
  },
    h("td", { class: "c-status" }, pill(run.status)),
    h("td", { class: "c-flow" }, flowCell(run)),
    compactRow ? null : h("td", { class: "c-targets hide-md" }, targetsCell(run)),
    h("td", { class: "c-agent" }, agentCell(run)),
    compactRow ? null : h("td", { class: "c-source hide-md" }, badge(run.source || "cli")),
    compactRow ? null : h("td", { class: "c-progress" }, h("div", { class: "progress-cell" }, progress(run),
      h("span", { class: "num faint" }, `${run.units_ok || 0}/${run.units_total || run.units_done || 0}`))),
    h("td", { class: "c-started nowrap", title: fmtAbs(run.started_at) }, since(run.started_at)),
    h("td", { class: "c-dur num" }, run.status === "running" ? since(run.started_at, "elapsed") : fmtDuration(runDuration(run, ctx.data.now))),
    compactRow ? null : h("td", { class: "c-tokens num hide-sm" }, fmtTokens(run.usage)),
    compactRow ? null : h("td", { class: "c-cost num hide-sm" }, fmtCost(run.usage)));
}

function runsTable(ctx, runs, opts = {}) {
  const sortKey = opts.sort || "";
  const header = (label, key, cls = "") => {
    if (!opts.sortable || !key) return h("th", { class: cls, scope: "col" }, label);
    const active = sortKey.replace("-", "") === key;
    const desc = sortKey.startsWith("-");
    return h("th", { class: cls, scope: "col", "aria-sort": active ? (desc ? "descending" : "ascending") : "none" },
      h("button", { type: "button", onClick: () => opts.onSort(active && desc ? key : `-${key}`) }, label, active ? (desc ? " ↓" : " ↑") : ""));
  };
  return h("div", { class: "panel table-wrap" },
    h("table", { class: `data cards${opts.compact ? " compact" : ""}` },
      h("thead", {}, h("tr", {},
        header("Status", "status"), header("Flow", "flow"), opts.compact ? null : header("Targets", "", "hide-md"), header("Agent", ""),
        opts.compact ? null : header("Source", "", "hide-md c-source"), opts.compact ? null : header("Progress", ""), header("Started", "started"),
        header("Duration", "duration", "num"), opts.compact ? null : header("Tokens", "", "num hide-sm"),
        opts.compact ? null : header("Cost", "cost", "num hide-sm"))),
      h("tbody", {}, runs.map((r, i) => runRow(ctx, r, i, opts.selected === i, opts.compact)))));
}

// ---------- Overview ----------

export function overview(ctx) {
  const all = ctx.data.runs, now = ctx.data.now;
  if (!all.length) return firstRun();
  // A chain and its links are one run; spend is counted where it happened
  // (the flow runs), never again on the chain that sums them.
  const runs = all.filter(isTop);
  const week = runs.filter((r) => r.started_at >= now - 7 * DAY);
  const finished = week.filter((r) => r.status !== "running");
  const ok = finished.filter((r) => r.status === "done").length;
  const running = runs.filter((r) => r.status === "running");
  const usage = sumUsage(all.filter((r) => !isChain(r) && r.started_at >= now - 7 * DAY).map((r) => r.usage));
  const med = median(finished.map((r) => runDuration(r, now)));

  const failedWeek = finished.filter((r) => r.status === "error").length;
  const tokens = usage.input_tokens == null && usage.output_tokens == null ? "—"
    : [compact(usage.input_tokens), h("span", { class: "suffix" }, " in")];
  const kpis = h("div", { class: "grid grid-kpi" },
    kpi("Running now", String(running.length), running.length ? plural(running.reduce((n, r) => n + (r.current || []).length, 0), "unit") + " in progress" : "all quiet", running.length > 0),
    kpi("Runs · 7 days", String(week.length), `${plural(runs.length, "run")} in history`),
    kpi("Success · 7 days", finished.length ? [String(Math.round((100 * ok) / finished.length)), h("span", { class: "suffix" }, "%")] : "—", `${ok} of ${finished.length} finished`, false,
      finished.length ? meter([["ok", ok], ["err", failedWeek], ["warn", finished.length - ok - failedWeek]], `${ok} done, ${failedWeek} error, ${finished.length - ok - failedWeek} interrupted`) : null),
    kpi("Spend · 7 days", fmtCost(usage), "captured runs only"),
    kpi("Tokens · 7 days", tokens, usage.output_tokens == null ? "in / out" : `${compact(usage.output_tokens)} out`),
    kpi("Median duration", med == null ? "—" : fmtDuration(med), "finished runs, 7 days"));

  const live = h("section", { class: "section" },
    h("div", { class: "section-head" }, h("h2", {}, "Running now"), running.length ? h("span", { class: "live-tag" }, h("span", { class: "live-dot", "aria-hidden": "true" }), `${running.length} live`) : null),
    running.length
      ? h("div", { class: "grid grid-cards" }, running.map((r) => runningCard(ctx, r)))
      : h("div", { class: "card quiet" }, h("span", { class: "quiet-dot", "aria-hidden": "true" }),
        h("span", {}, "Nothing on the road right now. Start a flow and it appears here within seconds.")));

  const days = [];
  for (let i = 13; i >= 0; i--) {
    // Calendar days in local time: step dates, not 24-hour blocks, so days
    // around a daylight-saving change (23 or 25 hours) stay exact.
    const start = new Date(now); start.setHours(0, 0, 0, 0); start.setDate(start.getDate() - i);
    const next = new Date(start); next.setDate(next.getDate() + 1);
    const end = next.getTime();
    const inDay = runs.filter((r) => r.started_at >= start.getTime() && r.started_at < end);
    days.push({
      label: start.toLocaleDateString(), short: start.toLocaleDateString(undefined, { day: "numeric", month: "short" }),
      done: inDay.filter((r) => r.status === "done").length,
      error: inDay.filter((r) => r.status === "error").length,
      interrupted: inDay.filter((r) => r.status === "interrupted").length,
    });
  }
  const fortnight = days.reduce((n, d) => n + d.done + d.error + d.interrupted, 0);
  const fortnightBad = days.reduce((n, d) => n + d.error + d.interrupted, 0);
  const activity = h("section", { class: "section card chart-card" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Activity"), h("p", { class: "section-sub" },
        `Last 14 days · ${plural(fortnight, "run")}${fortnightBad ? ` · ${fortnightBad} not done` : ""}`)),
      h("div", { class: "legend" }, h("span", {}, h("i", { class: "l-done" }), "Done"),
        h("span", {}, h("i", { class: "l-error" }), "Error"), h("span", {}, h("i", { class: "l-interrupted" }), "Interrupted"))),
    stackedBars(days));

  const attention = runs.filter((r) => r.status === "error" || r.status === "interrupted").slice(0, 5);
  const split = h("section", { class: "section split" },
    h("div", {},
      h("div", { class: "section-head" }, h("h2", {}, "Recent runs"), h("a", { href: "#/runs" }, "View all runs →")),
      runsTable(ctx, runs.slice(0, 8), { compact: true })),
    h("div", {},
      h("div", { class: "section-head" }, h("h2", {}, "Needs attention"), attention.length ? h("span", { class: "faint" }, "latest 5") : null),
      h("div", { class: "card attention" }, attention.length
        ? h("ul", { class: "list" }, attention.map((r) => h("li", { class: `is-${r.status}` },
          h("div", { class: "main" },
            h("div", { class: "line" }, h("a", { href: `#/runs/${r.id}` }, h("strong", {}, r.flow || "—")), h("span", { class: "faint" }, since(r.started_at))),
            h("span", { class: "err-line", title: r.error || "" }, r.error || "interrupted before it finished")),
          pill(r.status))))
        : h("div", { class: "all-clear" }, h("span", { class: "ok-mark", "aria-hidden": "true" }, "✓"), h("p", {}, "No failures. Smooth roads.")))));

  return h("div", {}, pageHead("Overview", "Every auto run on this computer — live.", null, "Dashboard"), kpis, live, activity, split);
}

function runningCard(ctx, run) {
  const current = (run.current || []).slice(0, 6);
  const done = run.units_done || 0, total = run.units_total || 0;
  let eta = null;
  if (done > 0 && total > done) {
    // Wall-clock time per finished unit already reflects parallel jobs.
    const per = (ctx.data.now - run.started_at) / done;
    eta = per * (total - done);
  }
  return h("a", { class: "card hoverable run-card", href: `#/runs/${run.id}` },
    h("div", { class: "row" },
      h("div", { class: "rc-name" }, h("span", { class: "title" }, run.flow || "—"),
        run.description ? h("span", { class: "rc-desc" }, run.description) : null),
      h("span", { class: "chips" }, badge(run.source || "cli"), pill("running"))),
    h("div", { class: "rc-gauge" },
      h("div", { class: "rc-units" }, h("span", { class: "big num" }, String(done)), h("span", { class: "of num" }, `/ ${total || "?"}`),
        h("span", { class: "rc-cap" }, `units · ${run.units_ok || 0} ok`)),
      h("div", { class: "rc-time" }, h("span", { class: "big num" }, since(run.started_at, "elapsed")),
        h("span", { class: "rc-cap" }, eta ? `~${fmtDuration(eta)} left (estimate)` : "elapsed"))),
    progress(run, true),
    current.length ? h("div", { class: "chips" }, current.map((u) => h("span", { class: "unit-chip" },
      h("span", { class: "spin", "aria-hidden": "true" }), basename(u.label),
      u.brand ? h("span", { class: "faint" }, ` · ${u.brand}${u.attempt > 1 ? ` (attempt ${u.attempt})` : ""}`) : null,
      " · ", since(u.started_at, "elapsed")))) : null);
}

function firstRun() {
  return empty("No runs yet", "Set the route once. auto drives the distance. Runs you start from the terminal, the UI or CI show up here live.",
    h("div", { class: "starter" },
      ...["auto ui", "auto <flow> --path <file>", "auto --list"].map((c) =>
        h("div", { class: "cmd" }, h("span", { class: "prompt" }, "$"), h("code", {}, c), copyButton(c)))));
}

function pageHead(title, subtitle, extra, eyebrow) {
  return h("div", { class: "page-head" },
    h("div", {}, eyebrow ? h("span", { class: "eyebrow" }, eyebrow) : null, h("h1", {}, title), subtitle ? h("p", {}, subtitle) : null), extra || null);
}

// ---------- Runs ----------

const RANGES = { "24h": DAY, "7d": 7 * DAY, "30d": 30 * DAY, all: Infinity };

export function filterRuns(runs, p, now) {
  const q = (p.q || "").toLowerCase();
  const range = RANGES[p.range || "all"] || Infinity;
  let out = runs.filter((r) =>
    (!p.status || r.status === p.status)
    && (!p.source || r.source === p.source)
    && (!p.flow || r.flow === p.flow)
    && (!p.agent || r.brand === p.agent || runBrands(r).includes(p.agent))
    && (range === Infinity || r.started_at >= now - range)
    && (!q || [r.flow, r.id, r.cwd, r.error, r.description, ...((r.meta && r.meta.paths) || [])]
      .some((v) => v && String(v).toLowerCase().includes(q))));
  const sort = p.sort || "-started";
  const key = sort.replace("-", "");
  const dir = sort.startsWith("-") ? -1 : 1;
  const val = (r) => ({
    started: r.started_at, duration: runDuration(r, now), cost: r.usage ? r.usage.cost_usd : null,
    flow: r.flow, status: r.status,
  })[key];
  // Unknown values (no cost reported) sort last in either direction.
  out = [...out].sort((a, b) => {
    const x = val(a), y = val(b);
    if (x == null || y == null) return (x == null) - (y == null);
    return (x > y ? 1 : x < y ? -1 : 0) * dir;
  });
  return out;
}

export function runsView(ctx) {
  const { counts, now } = ctx.data;
  const p = ctx.route.params;
  const set = (k, v) => ctx.setParams({ ...p, [k]: v || undefined });
  // A chain's links live on the chain's page — unless you look for a flow.
  const runs = ctx.data.runs.filter((r) => (p.flow ? !isChain(r) || r.flow === p.flow : isTop(r))
    && (!p.kind || (p.kind === "chain") === isChain(r)));
  const filtered = filterRuns(runs, p, now);
  ctx.state.visible = filtered;
  const shown = filtered.slice(0, ctx.state.limit);

  const seg = (key, options) => h("div", { class: "segmented", role: "group" }, options.map(([value, label, n]) =>
    h("button", { type: "button", "aria-pressed": String((p[key] || "") === value), onClick: () => set(key, value) },
      label, n != null ? h("span", { class: "n" }, String(n)) : null)));
  const select = (key, label, values) => h("select", { class: "select", "aria-label": label, onChange: (e) => set(key, e.target.value) },
    h("option", { value: "" }, label), values.map((v) => h("option", { value: v, selected: p[key] === v }, v)));

  const flows = [...new Set(ctx.data.runs.filter((r) => !isChain(r)).map((r) => r.flow))].sort();
  const agents = [...new Set(runs.flatMap(runBrands))].sort();
  const anyFilter = ["status", "source", "flow", "agent", "range", "q", "kind"].some((k) => p[k]);

  const search = h("input", {
    class: "input", id: "search", type: "search", placeholder: "Search flow, file, folder, error…  ( / )",
    value: p.q || "", "aria-label": "Search runs",
    onInput: (e) => { clearTimeout(ctx.state.searchTimer); ctx.state.searchTimer = setTimeout(() => set("q", e.target.value), 160); },
  });

  const filters = h("div", { class: "filters" },
    seg("status", [["", "All", counts.total], ["running", "Running", counts.running], ["done", "Done", counts.done],
      ["error", "Error", counts.error], ["interrupted", "Interrupted", counts.interrupted]]),
    h("div", { class: "search-wrap" }, h("span", { class: "glyph", "aria-hidden": "true" }, "⌕"), search),
    seg("source", [["", "Any source"], ["cli", "CLI"], ["ui", "UI"], ["ci", "CI"]]),
    ctx.data.runs.some(isChain) ? seg("kind", [["", "Flows & chains"], ["chain", "Chains"]]) : null,
    select("flow", "All flows", flows),
    select("agent", "All agents", agents),
    seg("range", [["", "All time"], ["24h", "24h"], ["7d", "7d"], ["30d", "30d"]]),
    anyFilter ? h("button", { class: "btn ghost", type: "button", onClick: () => ctx.setParams({}) }, "Clear filters") : null);

  const body = !runs.length ? firstRun()
    : !filtered.length ? empty("No runs match", "Try a different filter or search.", h("button", { class: "btn", type: "button", onClick: () => ctx.setParams({}) }, "Clear filters"))
      : h("div", {},
        runsTable(ctx, shown, { sortable: true, sort: p.sort || "-started", onSort: (v) => set("sort", v), selected: ctx.state.sel }),
        filtered.length > shown.length ? h("div", { class: "section" },
          h("button", { class: "btn", type: "button", onClick: () => { ctx.state.limit += 50; ctx.rerender(); } },
            `Show ${Math.min(50, filtered.length - shown.length)} more of ${filtered.length - shown.length}`)) : null);

  return h("div", {}, pageHead("Runs", `${plural(filtered.length, "run")}${anyFilter ? " match" : ""} · newest first by default`), filters, body);
}

// ---------- Flows ----------

export function flowsView(ctx) {
  const { runs, now } = ctx.data;
  const catalog = ctx.flows;
  if (!catalog) return h("div", {}, pageHead("Flows"), h("div", { class: "skeleton sk-kpi" }));
  const byFlow = new Map();
  for (const r of runs) {
    // One-off chains (`a --then b`) aren't flows; saved chains are.
    if (isChain(r) && !catalog.flows.some((f) => f.name === r.flow)) continue;
    if (!byFlow.has(r.flow)) byFlow.set(r.flow, []);
    byFlow.get(r.flow).push(r);
  }
  const names = [...new Set([...catalog.flows.map((f) => f.name), ...byFlow.keys()])];
  names.sort((a, b) => ((byFlow.get(b) || [])[0]?.started_at || 0) - ((byFlow.get(a) || [])[0]?.started_at || 0) || a.localeCompare(b));

  const cards = names.map((name) => {
    const f = catalog.flows.find((x) => x.name === name);
    const rs = byFlow.get(name) || [];
    const finished = rs.filter((r) => r.status !== "running");
    const ok = finished.filter((r) => r.status === "done").length;
    const usage = sumUsage(rs.map((r) => r.usage));
    const med = median(finished.map((r) => runDuration(r, now)));
    const last = rs[0];
    return h("article", { class: "card entity" },
      h("div", { class: "entity-head" },
        h("div", {}, h("h3", {}, name), h("p", { class: "muted" }, f ? f.description : "not in the catalog any more")),
        last ? pill(last.status) : badge("never run")),
      rs.length ? h("div", { class: "stats" },
        stat("Runs", String(rs.length)),
        stat("Success", finished.length ? `${Math.round((100 * ok) / finished.length)}%` : "—"),
        stat("Median", med == null ? "—" : fmtDuration(med)),
        stat("Cost", fmtCost(usage)),
        stat("Tokens", fmtTokens(usage)),
        stat("Last run", last ? since(last.started_at) : "—")) : null,
      rs.length ? h("div", { class: "strip", role: "img", "aria-label": `Last ${Math.min(20, rs.length)} runs, newest last` },
        rs.slice(0, 20).reverse().map((r) => h("span", { class: r.status, title: `${r.status} · ${fmtAbs(r.started_at)}` }))) : null,
      f && f.kind === "chain" ? h("div", { class: "chips" }, badge("chain", "accent"), h("span", { class: "muted" }, (f.links || []).join(" → "))) : null,
      f && f.kind !== "chain" ? h("div", { class: "chips" },
        f.prompts.map((x) => badge(x)), f.skills.map((x) => badge(x, "accent")),
        f.fallback && f.fallback.length ? badge(`fallback → ${f.fallback.join(" → ")}`, "warn") : null) : null,
      h("div", { class: "row entity-foot" },
        rs.length ? h("a", { class: "btn small", href: `#/runs?flow=${encodeURIComponent(name)}` }, "View runs →") : h("span", {}),
        copyButton(`auto ${name} --path <file>`, "Copy command")));
  });

  return h("div", {},
    pageHead("Flows", `${plural(catalog.flows.length, "flow")} in your folders`),
    catalog.issues && catalog.issues.length ? h("div", { class: "alert warn" },
      `${plural(catalog.issues.length, "file")} could not be loaded: `, catalog.issues.map((i) => `${basename(i.path)} (${i.message})`).join("; ")) : null,
    cards.length ? h("div", { class: "grid grid-cards section" }, cards) : empty("No flows yet", "Create one with `auto create \"…\"` or in auto ui → Create."));
}

function stat(label, value) {
  return h("div", {}, h("div", { class: "label" }, label), h("div", { class: "v" }, value));
}

// ---------- Agents ----------

export function agentsView(ctx) {
  const { runs } = ctx.data;
  const info = ctx.agents;
  if (!info) return h("div", {}, pageHead("Agents"), h("div", { class: "skeleton sk-kpi" }));
  const agg = new Map();
  for (const r of runs) {
    for (const [brand, a] of Object.entries(r.by_brand || {})) {
      // Per attempt: each agent is credited with its own tries, time and
      // spend (a fallback agent doesn't inherit the first agent's cost).
      const tries = a.attempts ?? a.units, triesOk = a.attempts_ok ?? a.ok;
      const cur = agg.get(brand) || { runs: 0, units: 0, attempts: 0, attemptsOk: 0, ms: 0, usage: [] };
      cur.runs += 1; cur.units += a.units; cur.attempts += tries; cur.attemptsOk += triesOk;
      cur.ms += a.duration_ms; cur.usage.push(a.usage);
      agg.set(brand, cur);
    }
  }
  const agents = [...info.agents].sort((a, b) => (agg.get(b.id)?.attempts || 0) - (agg.get(a.id)?.attempts || 0));
  const cards = agents.map((a) => {
    const s = agg.get(a.id);
    const usage = s ? sumUsage(s.usage) : null;
    return h("article", { class: `card entity${s ? "" : " dim"}` },
      h("div", { class: "entity-head" },
        h("div", { class: "row" },
          h("div", { class: `monogram${a.installed ? "" : " off"}`, "aria-hidden": "true" }, a.name.charAt(0).toUpperCase()),
          h("div", {}, h("h3", {}, a.name), h("div", { class: "muted mono" }, a.id))),
        h("div", { class: "chips" },
          a.id === info.default_brand ? badge("default", "accent") : null,
          a.installed ? badge("installed", "ok") : badge("not found", "err"),
          a.custom ? badge("custom") : null)),
      s ? h("div", { class: "stats" },
        stat("Runs", String(s.runs)), stat("Units finished", String(s.units)),
        stat("Attempts ok", s.attempts ? `${Math.round((100 * s.attemptsOk) / s.attempts)}% of ${s.attempts}` : "—"),
        stat("Avg / attempt", s.attempts ? fmtDuration(s.ms / s.attempts) : "—"),
        stat("Tokens", fmtTokens(usage)), stat("Cost", fmtCost(usage)))
        : h("p", { class: "muted" }, "No runs with this agent yet."),
      h("div", { class: "entity-foot muted" }, `model: ${a.model || "CLI default"} · ${a.reports_usage ? "reports tokens/cost" : "no usage reporting"}`));
  });
  return h("div", {}, pageHead("Agents", "Who did the driving, how often, how well, and at what cost."),
    cards.length ? h("div", { class: "grid grid-cards" }, cards) : empty("No agents configured", "Install an agent CLI (Claude Code, Codex, Gemini CLI…) and it appears here."));
}

export { compact };
