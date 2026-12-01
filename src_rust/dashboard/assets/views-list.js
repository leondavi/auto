// List views: Overview, Runs, Flows and Agents. Each takes the app context
// and returns a DOM node; all data comes from /api/runs (plus /api/flows and
// /api/agents), filtered and aggregated here in the browser.

import {
  h, pill, badge, progress, kpi, empty, since, stackedBars, fmtDuration, fmtTokens, fmtCost,
  fmtAbs, compact, plural, basename, copyButton,
} from "./ui.js";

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

function targetsCell(run) {
  const meta = run.meta || {};
  const first = (meta.paths && meta.paths[0]) || (run.kind === "compare" ? "" : "");
  if (!first) return h("span", { class: "faint" }, "—");
  const more = meta.paths.length > 1 ? ` +${meta.paths.length - 1}` : "";
  return h("span", { class: "mono", title: meta.paths.join("\n") }, basename(first) + more);
}

function agentCell(run) {
  const name = run.kind === "compare"
    ? Object.keys(run.by_brand || {}).join(" vs ") || "—"
    : run.brand || (run.meta && run.meta.brand) || ((run.current || []).find((c) => c.brand) || {}).brand || "—";
  return h("span", { class: "nowrap" }, name,
    run.fallbacks > 0 ? [" ", badge("↪ fallback", "warn", `${plural(run.fallbacks, "unit")} rescued by a fallback agent`)] : null);
}

function flowCell(run) {
  return h("div", { class: "cell-flow" },
    h("strong", {}, run.flow), run.kind === "compare" ? [" ", badge("compare", "info")] : null,
    run.description ? h("span", { class: "desc" }, run.description) : null);
}

function runRow(ctx, run, i, selected, compactRow = false) {
  const open = () => ctx.navigate(`#/runs/${run.id}`);
  return h("tr", {
    class: selected ? "selected" : "", tabindex: "0", dataset: { index: String(i), id: run.id },
    onClick: open, onKeydown: (e) => { if (e.key === "Enter") open(); },
    "aria-label": `${run.flow}, ${run.status}`,
  },
    h("td", {}, pill(run.status)),
    h("td", {}, flowCell(run)),
    compactRow ? null : h("td", { class: "hide-md" }, targetsCell(run)),
    h("td", {}, agentCell(run)),
    compactRow ? null : h("td", { class: "hide-md" }, badge(run.source || "cli")),
    compactRow ? null : h("td", {}, h("div", { class: "progress-cell" }, progress(run),
      h("span", { class: "num faint" }, `${run.units_ok}/${run.units_total || run.units_done}`))),
    h("td", { class: "nowrap", title: fmtAbs(run.started_at) }, since(run.started_at)),
    h("td", { class: "num" }, run.status === "running" ? since(run.started_at, "elapsed") : fmtDuration(runDuration(run, ctx.data.now))),
    compactRow ? null : h("td", { class: "num hide-sm" }, fmtTokens(run.usage)),
    compactRow ? null : h("td", { class: "num hide-sm" }, fmtCost(run.usage)));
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
    h("table", { class: "data cards" },
      h("thead", {}, h("tr", {},
        header("Status", "status"), header("Flow", "flow"), opts.compact ? null : header("Targets", "", "hide-md"), header("Agent", ""),
        opts.compact ? null : header("Source", "", "hide-md"), opts.compact ? null : header("Progress", ""), header("Started", "started"),
        header("Duration", "duration", "num"), opts.compact ? null : header("Tokens", "", "num hide-sm"),
        opts.compact ? null : header("Cost", "cost", "num hide-sm"))),
      h("tbody", {}, runs.map((r, i) => runRow(ctx, r, i, opts.selected === i, opts.compact)))));
}

// ---------- Overview ----------

export function overview(ctx) {
  const { runs, now } = ctx.data;
  if (!runs.length) return firstRun();

  const week = runs.filter((r) => r.started_at >= now - 7 * DAY);
  const finished = week.filter((r) => r.status !== "running");
  const ok = finished.filter((r) => r.status === "done").length;
  const running = runs.filter((r) => r.status === "running");
  const usage = sumUsage(week.map((r) => r.usage));
  const med = median(finished.map((r) => runDuration(r, now)));

  const kpis = h("div", { class: "grid grid-kpi" },
    kpi("Running now", String(running.length), running.length ? plural(running.reduce((n, r) => n + (r.current || []).length, 0), "unit") + " in progress" : "all quiet", running.length > 0),
    kpi("Runs · 7 days", String(week.length), `${plural(runs.length, "run")} in history`),
    kpi("Success · 7 days", finished.length ? `${Math.round((100 * ok) / finished.length)}%` : "—", `${ok} of ${finished.length} finished`),
    kpi("Spend · 7 days", fmtCost(usage), "captured runs only"),
    kpi("Tokens · 7 days", fmtTokens(usage), "in / out"),
    kpi("Median duration", med == null ? "—" : fmtDuration(med), "finished runs, 7 days"));

  const live = h("section", { class: "section" },
    h("div", { class: "section-head" }, h("h2", {}, "Running now"), running.length ? badge(`${running.length} live`, "accent") : null),
    running.length
      ? h("div", { class: "grid grid-cards" }, running.map((r) => runningCard(ctx, r)))
      : h("div", { class: "card muted" }, "Nothing on the road right now. Start a flow and it appears here within seconds."));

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
  const activity = h("section", { class: "section card" },
    h("div", { class: "section-head" }, h("h2", {}, "Activity · last 14 days"),
      h("div", { class: "legend" }, h("span", {}, h("i", { class: "l-done" }), "Done"),
        h("span", {}, h("i", { class: "l-error" }), "Error"), h("span", {}, h("i", { class: "l-interrupted" }), "Interrupted"))),
    stackedBars(days));

  const attention = runs.filter((r) => r.status === "error" || r.status === "interrupted").slice(0, 5);
  const split = h("section", { class: "section split" },
    h("div", {},
      h("div", { class: "section-head" }, h("h2", {}, "Recent runs"), h("a", { href: "#/runs" }, "View all runs →")),
      runsTable(ctx, runs.slice(0, 8), { compact: true })),
    h("div", {},
      h("div", { class: "section-head" }, h("h2", {}, "Needs attention")),
      h("div", { class: "card" }, attention.length
        ? h("ul", { class: "list" }, attention.map((r) => h("li", {},
          h("div", { class: "main" },
            h("a", { href: `#/runs/${r.id}` }, h("strong", {}, r.flow)), " ", since(r.started_at),
            h("span", { class: "err-line", title: r.error || "" }, r.error || "interrupted before it finished")),
          pill(r.status))))
        : h("p", { class: "muted" }, "No failures. Smooth roads."))));

  return h("div", {}, pageHead("Overview", "Every auto run on this computer — live."), kpis, live, activity, split);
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
    h("div", { class: "row" }, h("span", { class: "title" }, run.flow), h("span", { class: "chips" }, badge(run.source || "cli"), pill("running"))),
    progress(run, true),
    h("div", { class: "row muted" },
      h("span", { class: "num" }, `${done}/${total || "?"} units · ${run.units_ok} ok`),
      h("span", { class: "num" }, since(run.started_at, "elapsed"), eta ? ` · ~${fmtDuration(eta)} left (estimate)` : "")),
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

function pageHead(title, subtitle, extra) {
  return h("div", { class: "page-head" }, h("div", {}, h("h1", {}, title), subtitle ? h("p", {}, subtitle) : null), extra || null);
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
    && (!p.agent || r.brand === p.agent || (r.by_brand && p.agent in r.by_brand))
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
  const { runs, counts, now } = ctx.data;
  const p = ctx.route.params;
  const set = (k, v) => ctx.setParams({ ...p, [k]: v || undefined });
  const filtered = filterRuns(runs, p, now);
  ctx.state.visible = filtered;
  const shown = filtered.slice(0, ctx.state.limit);

  const seg = (key, options) => h("div", { class: "segmented", role: "group" }, options.map(([value, label, n]) =>
    h("button", { type: "button", "aria-pressed": String((p[key] || "") === value), onClick: () => set(key, value) },
      label, n != null ? h("span", { class: "n" }, String(n)) : null)));
  const select = (key, label, values) => h("select", { class: "select", "aria-label": label, onChange: (e) => set(key, e.target.value) },
    h("option", { value: "" }, label), values.map((v) => h("option", { value: v, selected: p[key] === v }, v)));

  const flows = [...new Set(runs.map((r) => r.flow))].sort();
  const agents = [...new Set(runs.flatMap((r) => Object.keys(r.by_brand || {})))].sort();
  const anyFilter = ["status", "source", "flow", "agent", "range", "q"].some((k) => p[k]);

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
    return h("article", { class: `card entity hoverable${rs.length ? "" : " "}` },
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
      rs.length ? h("div", { class: "strip", "aria-label": "Last 20 runs, newest last" },
        rs.slice(0, 20).reverse().map((r) => h("span", { class: r.status, title: `${r.status} · ${fmtAbs(r.started_at)}` }))) : null,
      f ? h("div", { class: "chips" },
        f.prompts.map((x) => badge(x)), f.skills.map((x) => badge(x, "accent")),
        f.fallback && f.fallback.length ? badge(`fallback → ${f.fallback.join(" → ")}`, "warn") : null) : null,
      h("div", { class: "row" },
        rs.length ? h("a", { class: "btn small", href: `#/runs?flow=${encodeURIComponent(name)}` }, "View runs →") : null,
        h("span", {}, " "),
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
      h("div", { class: "muted" }, `model: ${a.model || "CLI default"} · ${a.reports_usage ? "reports tokens/cost" : "no usage reporting"}`));
  });
  return h("div", {}, pageHead("Agents", "Who did the driving, how often, how well, and at what cost."), h("div", { class: "grid grid-cards" }, cards));
}

export { compact };
