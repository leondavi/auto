// List views: Runs, Flows and Agents, plus the run table the Overview
// shares. Each takes the app context and returns a DOM node; all data comes
// from /api/runs (plus /api/flows and /api/agents), filtered and aggregated
// here in the browser (counting rules: metrics.js).

import {
  h, pill, badge, progress, empty, since, fmtDuration, fmtTokens, fmtCost, fmtAbs, plural, basename,
  copyButton, cmdLine, tagChips, cacheShare,
} from "./ui.js";
import {
  DAY, isChain, isTop, runDuration, median, sumUsage, runBrands, linkRunsByChain, tagsOf, allTags,
  costLimitMessage, dayRange, ISSUES, chainTraits,
} from "./metrics.js";
import { icon } from "./icons.js";
import { chainRail, chainState, linkState, brokenAt, resumeCommand } from "./views-chain.js";

// ---------- the run table ----------

function targetsCell(run) {
  const meta = run.meta || {};
  const first = meta.paths && meta.paths[0];
  if (!first) return h("span", { class: "faint" }, "—");
  const more = meta.paths.length > 1 ? ` +${meta.paths.length - 1}` : "";
  return h("span", { class: "mono", title: meta.paths.join("\n") }, basename(first) + more);
}

function agentCell(run, links) {
  // A chain's agents are its links' agents.
  const brands = isChain(run) ? [...new Set((links || []).map((r) => r.brand).filter(Boolean))] : null;
  const name = run.kind === "compare"
    ? runBrands(run).join(" vs ") || "—"
    : brands ? brands.join(", ") || "—"
      : run.brand || (run.meta && run.meta.brand) || ((run.current || []).find((c) => c.brand) || {}).brand || "—";
  // Long lists ("claude vs codex vs gemini") may wrap; the table must fit.
  return h("span", { class: "agent-cell" }, name,
    run.fallbacks > 0 ? [" ", badge("↪ fallback", "warn", `${plural(run.fallbacks, "unit")} rescued by a fallback agent`)] : null,
    run.refused > 0 ? [" ", badge(`refused ${run.refused}`, "warn", `${plural(run.refused, "tool call")} refused for want of an approval, in ${plural(run.refused_units, "unit")} — see allow_commands`)] : null);
}

function flowCell(ctx, run, opts) {
  const tags = tagChips(tagsOf(run), { max: opts.compact ? 2 : 4, active: ctx.route.params.tag, onPick: opts.onTag });
  const capped = costLimitMessage(run);
  const capBadge = capped ? [" ", badge("cost cap", "warn", capped)] : null;
  const fromBadge = resumedBadge(run);
  if (isChain(run)) {
    const open = ctx.state.open.has(run.id);
    return h("div", { class: "cell-flow is-chain" },
      opts.expandable ? h("button", {
        class: "disclose", type: "button", "aria-expanded": String(open),
        "aria-label": `${open ? "Hide" : "Show"} the ${plural((run.chain || []).length, "link")} of ${run.flow}`,
        title: `${open ? "Hide" : "Show"} links (→ / ←)`,
        onClick: (e) => { e.stopPropagation(); toggleChain(ctx, run.id); },
      }) : null,
      h("div", { class: "cell-main" },
        h("div", { class: "cell-title" }, h("strong", {}, run.flow || "—"), " ", badge("chain", "accent"), fromBadge, capBadge, traitBadges(run)),
        h("span", { class: "desc chain-desc" }, chainRail(run), h("span", {}, chainState(run)),
          run.resumed_by ? h("span", { class: "faint" }, "· resumed") : null),
        tags));
  }
  return h("div", { class: "cell-flow" },
    h("div", { class: "cell-title" }, h("strong", {}, run.flow || "—"), run.kind === "compare" ? [" ", badge("compare", "info")] : null,
      run.parent ? [" ", badge(`link ${(run.link || 0) + 1}`, "", "part of a chain")] : null, fromBadge, capBadge,
      run.meta && run.meta.batch > 1 ? [" ", badge(`batch ${run.meta.batch}`, "", `--batch ${run.meta.batch}: each agent got up to ${run.meta.batch} files`)] : null,
      // Like a chain's "· resumed": taken care of by a later run.
      run.resumed_by ? h("span", { class: "faint", title: `Resumed by run ${run.resumed_by}` }, "· resumed") : null),
    run.description ? h("span", { class: "desc" }, run.description) : null,
    tags);
}

/** A chain's findings (KAT) and shared conversations, as small badges. */
function traitBadges(run) {
  const t = chainTraits(run);
  return [
    t.kat ? [" ", h("span", { class: `badge${t.refused ? " err" : " info"}`, title: t.refused ? "Findings (KAT) were refused at a link" : "Links hand on checked findings (KAT)" }, icon("packet", { size: 11 }), "findings")] : null,
    t.continued ? [" ", h("span", { class: "badge thread-badge", title: `${plural(t.continued, "link")} continued the previous link's conversation` }, icon("thread", { size: 11 }), `${t.continued + 1} share a conversation`)] : null,
  ];
}

/** "resume" on a run `auto resume` made, with what it kept and redid. */
function resumedBadge(run) {
  if (!run.resumed_from) return null;
  const r = (run.meta || {}).resume;
  const how = r ? `: ${r.kept} kept, ${r.redone} ${r.recheck ? "rechecked" : "run again"}` : "";
  return [" ", badge("resume", "info", `Continues run ${run.resumed_from}${how}`)];
}

function toggleChain(ctx, id) {
  if (ctx.state.open.has(id)) ctx.state.open.delete(id); else ctx.state.open.add(id);
  ctx.rerender();
}

function runRow(ctx, run, i, opts, links) {
  const open = () => ctx.navigate(`#/runs/${run.id}`);
  const compactRow = opts.compact;
  const chain = opts.expandable && isChain(run);
  return h("tr", {
    class: `${opts.selectedId === run.id ? "selected" : ""}${chain && ctx.state.open.has(run.id) ? " is-open" : ""}${ctx.state.marked.includes(run.id) ? " is-marked" : ""}`,
    tabindex: "0", dataset: { index: String(i), id: run.id },
    onClick: open,
    onKeydown: (e) => {
      if (e.target !== e.currentTarget) return; // a tag or button inside the row
      if (e.key === "Enter") open();
      else if (chain && (e.key === "ArrowRight" || e.key === "ArrowLeft")) {
        if ((e.key === "ArrowRight") !== ctx.state.open.has(run.id)) toggleChain(ctx, run.id);
        e.preventDefault();
      }
    },
    "aria-label": `${run.flow}, ${isChain(run) ? `chain, ${chainState(run)}` : run.status}${run.resumed_from ? ", a resume" : ""}${run.resumed_by ? ", resumed" : ""}${tagsOf(run).length ? `, tags ${tagsOf(run).join(", ")}` : ""}`,
  },
    h("td", { class: "c-status" }, pill(run.status)),
    h("td", { class: "c-flow" }, flowCell(ctx, run, opts)),
    compactRow ? null : h("td", { class: "c-targets hide-md" }, targetsCell(run)),
    h("td", { class: "c-agent" }, agentCell(run, links)),
    compactRow ? null : h("td", { class: "c-source hide-md" }, badge(run.source || "cli")),
    compactRow ? null : h("td", { class: "c-progress" }, h("div", { class: "progress-cell" }, progress(run),
      h("span", { class: "num faint" }, `${run.units_ok || 0}/${run.units_total || run.units_done || 0}`))),
    h("td", { class: "c-started nowrap", title: fmtAbs(run.started_at) }, since(run.started_at)),
    h("td", { class: "c-dur num" }, run.status === "running" ? since(run.started_at, "elapsed") : fmtDuration(runDuration(run, ctx.data.now))),
    compactRow ? null : h("td", { class: "c-tokens num hide-sm" }, fmtTokens(run.usage),
      cacheShare(run.usage) != null ? h("span", { class: "cell-sub", title: "Share of input tokens served from the prompt cache" }, `${Math.round(cacheShare(run.usage) * 100)}% cached`) : null),
    compactRow ? null : h("td", { class: "c-cost num hide-sm" }, fmtCost(run.usage)));
}

/** One row per link under an expanded chain row. */
function linkRows(ctx, chain, links, cols) {
  const byId = new Map(links.map((r) => [r.id, r]));
  const LABEL = { ok: "ok", failed: "flow failed", broken: "handover refused", skipped: "not run", pending: "waiting", running: "running", reused: "reused" };
  return (chain.chain || []).map((l, i) => {
    const s = linkState(chain, l);
    const lr = l.run_id ? byId.get(l.run_id) : null;
    const go = l.run_id ? () => ctx.navigate(`#/runs/${l.run_id}`) : null;
    const problem = (l.problems || [])[0];
    return h("tr", {
      class: `link-row is-${s}${ctx.state.selId && ctx.state.selId === l.run_id ? " selected" : ""}`,
      tabindex: go ? "0" : null, dataset: go ? { id: l.run_id } : null,
      onClick: go, "aria-label": `link ${i + 1} of ${chain.chain.length}: ${l.flow}, ${LABEL[s] || s}`,
      onKeydown: (e) => {
        if (e.target !== e.currentTarget) return;
        if (e.key === "Enter" && go) go();
        if (e.key === "ArrowLeft") {
          const parent = document.querySelector(`table.data tbody tr[data-id="${CSS.escape(chain.id)}"]`);
          if (parent) {
            ctx.state.selId = chain.id;
            for (const r of document.querySelectorAll("table.data tbody tr.selected")) r.classList.remove("selected");
            parent.classList.add("selected");
            parent.focus();
            e.preventDefault();
          }
        }
      },
    }, h("td", { class: "link-pad", "aria-hidden": "true" }), h("td", { colspan: String(cols - 1) },
      h("div", { class: "link-line" },
        h("span", { class: "link-dot", "aria-hidden": "true" }),
        h("span", { class: "link-num num" }, String(i + 1)),
        h("strong", {}, l.flow),
        h("span", { class: `link-state is-${s}` }, LABEL[s] || s),
        lr && lr.brand ? h("span", { class: "muted" }, lr.brand) : l.brand ? h("span", { class: "muted" }, l.brand) : null,
        problem && (s === "failed" || s === "broken") ? h("span", { class: "link-problem", title: (l.problems || []).join("\n") }, problem) : h("span", { class: "link-gap" }),
        h("span", { class: "num muted link-figs" },
          s === "reused" ? "from the earlier run"
            : s === "running" && lr ? since(lr.started_at, "elapsed")
              : s === "skipped" || s === "pending" ? "—" : `${fmtDuration(l.duration_ms || 0)} · ${fmtCost(l.usage)}`),
        go ? h("span", { class: "link-open", "aria-hidden": "true" }, "→") : null)));
  });
}

export function runsTable(ctx, runs, opts = {}) {
  const sortKey = opts.sort || "";
  const children = linkRunsByChain(ctx.data.runs);
  const cols = opts.compact ? 5 : 10;
  const header = (label, key, cls = "") => {
    if (!opts.sortable || !key) return h("th", { class: cls, scope: "col" }, label);
    const active = sortKey.replace("-", "") === key;
    const desc = sortKey.startsWith("-");
    return h("th", { class: cls, scope: "col", "aria-sort": active ? (desc ? "descending" : "ascending") : "none" },
      h("button", { type: "button", onClick: () => opts.onSort(active && desc ? key : `-${key}`) }, label, active ? (desc ? " ↓" : " ↑") : ""));
  };
  const rows = [];
  runs.forEach((r, i) => {
    const links = children.get(r.id) || [];
    rows.push(runRow(ctx, r, i, opts, links));
    if (opts.expandable && isChain(r) && ctx.state.open.has(r.id)) rows.push(...linkRows(ctx, r, links, cols));
  });
  return h("div", { class: "panel table-wrap" },
    h("table", { class: `data cards${opts.compact ? " compact" : ""}` },
      h("thead", {}, h("tr", {},
        header("Status", "status"), header("Flow", "flow"), opts.compact ? null : header("Targets", "", "hide-md"), header("Agent", ""),
        opts.compact ? null : header("Source", "", "hide-md c-source"), opts.compact ? null : header("Progress", ""), header("Started", "started"),
        header("Duration", "duration", "num"), opts.compact ? null : header("Tokens", "tokens", "num hide-sm"),
        opts.compact ? null : header("Cost", "cost", "num hide-sm"))),
      h("tbody", {}, rows)));
}

export function firstRun() {
  return empty("No runs yet", "Set the route once. auto drives the distance. Runs you start from the terminal, the UI or CI show up here live.",
    h("div", { class: "starter" }, ...["auto ui", "auto <flow> --path <file>", "auto --list"].map((c) => cmdLine(c))));
}

export function pageHead(title, subtitle, extra, eyebrow) {
  return h("div", { class: "page-head" },
    h("div", {}, eyebrow ? h("span", { class: "eyebrow" }, eyebrow) : null, h("h1", {}, title), subtitle ? h("p", {}, subtitle) : null), extra || null);
}

// ---------- Runs ----------

const RANGES = { "24h": DAY, "7d": 7 * DAY, "30d": 30 * DAY, all: Infinity };

export function filterRuns(runs, p, now) {
  const q = (p.q || "").toLowerCase();
  const range = RANGES[p.range || "all"] || Infinity;
  const day = dayRange(p.day);
  let out = runs.filter((r) =>
    (!p.status || r.status === p.status)
    && (!p.source || r.source === p.source)
    && (!p.flow || r.flow === p.flow)
    && (!p.agent || r.brand === p.agent || runBrands(r).includes(p.agent))
    && (!p.tag || tagsOf(r).includes(p.tag))
    && (range === Infinity || r.started_at >= now - range)
    && (!day || (r.started_at >= day[0] && r.started_at < day[1]))
    && (!p.issue || (ISSUES[p.issue] && ISSUES[p.issue][1](r)))
    && (!p.cost || (r.usage && r.usage.cost_usd != null && r.usage.cost_usd >= Number(p.cost)))
    && (!q || [r.flow, r.id, r.resumed_from, r.cwd, r.error, r.description, ...tagsOf(r), ...((r.meta && r.meta.paths) || [])]
      .some((v) => v && String(v).toLowerCase().includes(q))));
  const sort = p.sort || "-started";
  const key = sort.replace("-", "");
  const dir = sort.startsWith("-") ? -1 : 1;
  const val = (r) => ({
    started: r.started_at, duration: runDuration(r, now), cost: r.usage ? r.usage.cost_usd : null,
    flow: r.flow, status: r.status, tokens: r.usage ? r.usage.input_tokens : null,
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

  const seg = (key, label, options) => h("div", { class: "segmented", role: "group", "aria-label": label }, options.map(([value, text, n]) =>
    h("button", { type: "button", "aria-pressed": String((p[key] || "") === value), onClick: () => set(key, value) },
      text, n != null ? h("span", { class: "n" }, String(n)) : null)));
  const select = (key, label, values) => h("select", { class: `select${p[key] ? " is-set" : ""}`, "aria-label": label, onChange: (e) => set(key, e.target.value) },
    h("option", { value: "" }, label), values.map((v) => h("option", { value: v, selected: p[key] === v }, key === "tag" ? `#${v}` : v)));

  const flows = [...new Set(ctx.data.runs.filter((r) => !isChain(r)).map((r) => r.flow))].sort();
  const agents = [...new Set(runs.flatMap(runBrands))].sort();
  const tags = allTags(ctx.data.runs);
  if (p.tag && !tags.includes(p.tag)) tags.unshift(p.tag); // a deep link to a tag no run has (any more)
  const anyFilter = ["status", "source", "flow", "agent", "range", "q", "kind", "tag", "day", "issue", "cost"].some((k) => p[k]);

  const search = h("input", {
    class: "input", id: "search", type: "search", placeholder: "Search flow, file, tag, error…  ( / )",
    value: p.q || "", "aria-label": "Search runs",
    onInput: (e) => { clearTimeout(ctx.state.searchTimer); ctx.state.searchTimer = setTimeout(() => set("q", e.target.value), 160); },
  });

  const filters = h("div", { class: "filters", role: "search", "aria-label": "Filter runs" },
    seg("status", "Status", [["", "All", counts.total], ["running", "Running", counts.running], ["done", "Done", counts.done],
      ["error", "Error", counts.error], ["interrupted", "Interrupted", counts.interrupted]]),
    h("div", { class: "search-wrap" }, h("span", { class: "glyph", "aria-hidden": "true" }, icon("search", { size: 15 })), search),
    seg("source", "Source", [["", "Any source"], ["cli", "CLI"], ["ui", "UI"], ["ci", "CI"]]),
    ctx.data.runs.some(isChain) ? seg("kind", "Kind", [["", "Flows & chains"], ["chain", "Chains"]]) : null,
    select("flow", "All flows", flows),
    select("agent", "All agents", agents),
    tags.length ? select("tag", "All tags", tags) : null,
    h("select", { class: `select${p.issue ? " is-set" : ""}`, "aria-label": "Issue", onChange: (e) => set("issue", e.target.value) },
      h("option", { value: "" }, "Any issue"), Object.entries(ISSUES).map(([k, [text]]) => h("option", { value: k, selected: p.issue === k }, text))),
    h("select", { class: `select${p.cost ? " is-set" : ""}`, "aria-label": "Cost", onChange: (e) => set("cost", e.target.value) },
      h("option", { value: "" }, "Any cost"), [["0.1", "≥ $0.10"], ["1", "≥ $1"], ["5", "≥ $5"], ["10", "≥ $10"]].map(([v, t]) => h("option", { value: v, selected: p.cost === v }, t))),
    p.day ? h("button", { class: "tag is-active day-chip", type: "button", title: "Clear the day", onClick: () => set("day", "") },
      icon("clock", { size: 12 }), new Date(dayRange(p.day) ? dayRange(p.day)[0] : 0).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" }), " ✗") : null,
    p.day ? null : seg("range", "Time range", [["", "All time"], ["24h", "24h"], ["7d", "7d"], ["30d", "30d"]]),
    anyFilter ? h("button", { class: "btn ghost", type: "button", onClick: () => ctx.setParams({}) }, "Clear filters") : null);

  const opts = {
    sortable: true, sort: p.sort || "-started", onSort: (v) => set("sort", v), selectedId: ctx.state.selId,
    expandable: true, onTag: (t) => set("tag", p.tag === t ? "" : t),
  };
  const body = !runs.length ? firstRun()
    : !filtered.length ? empty("No runs match", p.tag ? `No run tagged “${p.tag}” matches these filters.` : "Try a different filter or search.",
      h("button", { class: "btn", type: "button", onClick: () => ctx.setParams({}) }, "Clear filters"), "search")
      : h("div", {},
        runsTable(ctx, shown, opts),
        filtered.length > shown.length ? h("div", { class: "section" },
          h("button", { class: "btn", type: "button", onClick: () => { ctx.state.limit += 50; ctx.rerender(); } },
            `Show ${Math.min(50, filtered.length - shown.length)} more of ${filtered.length - shown.length}`)) : null);

  const what = p.tag ? [`${plural(filtered.length, "run")} tagged `, tagChips([p.tag], { active: p.tag, onPick: () => set("tag", "") })]
    : `${plural(filtered.length, "run")}${anyFilter ? " match" : ""}`;
  // Spend of what's listed: flow runs only (a chain sums its links).
  const spend = sumUsage(filtered.filter((r) => !isChain(r)).map((r) => r.usage)).cost_usd;
  const marked = ctx.state.marked.filter((id) => ctx.data.runs.some((r) => r.id === id));
  const actions = h("div", { class: "chips" },
    marked.length ? h("span", { class: "muted" }, "1 marked · press x on another") : null,
    h("a", { class: "btn", href: marked.length ? `#/compare?a=${encodeURIComponent(marked[0])}` : "#/compare", title: "Compare two runs (x marks a row)" }, icon("compare", { size: 15 }), "Compare"));
  return h("div", {}, pageHead("Runs", [what, spend != null ? ` · ${fmtCost({ cost_usd: spend })} spent` : "", " · ", h("kbd", {}, "x"), " marks two to compare", ctx.data.runs.some(isChain) ? [" · ", h("kbd", {}, "→"), " expands a chain"] : ""], actions), filters, body);
}

// ---------- Flows ----------

export function flowsView(ctx) {
  const { runs, now } = ctx.data;
  const catalog = ctx.flows;
  if (!catalog) return h("div", {}, pageHead("Flows"), h("div", { class: "grid grid-cards section" }, [0, 1, 2].map(() => h("div", { class: "skeleton sk-card" }))));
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
    return (f ? f.kind === "chain" : rs.some(isChain)) ? chainCard(ctx, name, f, rs.filter(isChain), now) : flowCard(name, f, rs, now);
  });
  const nChains = catalog.flows.filter((f) => f.kind === "chain").length;

  return h("div", {},
    pageHead("Flows", `${plural(catalog.flows.length - nChains, "flow")}${nChains ? ` and ${plural(nChains, "saved chain")}` : ""} in your folders`),
    catalog.issues && catalog.issues.length ? h("div", { class: "alert warn" },
      `${plural(catalog.issues.length, "file")} could not be loaded: `, catalog.issues.map((i) => `${basename(i.path)} (${i.message})`).join("; ")) : null,
    cards.length ? h("div", { class: "grid grid-cards section" }, cards) : empty("No flows yet", "Create one with `auto create \"…\"` or in auto ui → Create.", null, "flows"));
}

function flowCard(name, f, rs, now) {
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
      stat("Refused", finished.length ? `${finished.filter((r) => r.refused > 0).length} of ${finished.length}` : "—"),
      stat("Median", med == null ? "—" : fmtDuration(med)),
      stat("Cost", fmtCost(usage)),
      stat("Tokens", fmtTokens(usage)),
      stat("Last run", last ? since(last.started_at) : "—")) : null,
    strip(rs),
    f ? h("div", { class: "chips" },
      f.prompts.map((x) => badge(x)), f.skills.map((x) => badge(x, "accent")),
      f.fallback && f.fallback.length ? badge(`fallback → ${f.fallback.join(" → ")}`, "warn") : null) : null,
    h("div", { class: "row entity-foot" },
      rs.length ? h("a", { class: "btn small", href: `#/runs?flow=${encodeURIComponent(name)}` }, "View runs →") : h("span", {}),
      copyButton(`auto ${name} --path <file>`, "Copy command")));
}

/** A saved chain: its links, how its runs went, and what waits for a resume. */
function chainCard(ctx, name, f, rs, now) {
  const finished = rs.filter((r) => r.status !== "running");
  const complete = finished.filter((r) => r.status === "done").length;
  const broken = finished.filter((r) => brokenAt(r)).length;
  const waiting = rs.filter((r) => resumeCommand(r));
  const med = median(finished.map((r) => runDuration(r, now)));
  const last = rs[0];
  const links = f ? f.links || [] : (last && (last.chain || []).map((l) => l.flow)) || [];
  return h("article", { class: "card entity chain-entity" },
    h("div", { class: "entity-head" },
      h("div", {}, h("h3", {}, name, " ", badge("chain", "accent")), h("p", { class: "muted" }, f ? f.description : "not in the catalog any more")),
      last ? pill(last.status) : badge("never run")),
    h("ol", { class: "pipeline", "aria-label": `Links: ${links.join(", then ")}` }, links.map((l, i) => h("li", {}, h("span", { class: "num" }, String(i + 1)), l))),
    rs.length ? h("div", { class: "stats" },
      stat("Runs", String(rs.length)),
      stat("Complete", finished.length ? `${Math.round((100 * complete) / finished.length)}%` : "—"),
      stat("Broken", String(broken)),
      stat("Median", med == null ? "—" : fmtDuration(med)),
      stat("Cost", fmtCost(sumUsage(rs.map((r) => r.usage)))),
      stat("Last run", last ? since(last.started_at) : "—")) : null,
    last ? h("div", { class: "last-chain" }, h("span", { class: "label" }, "Last run"), h("a", { href: `#/runs/${last.id}` }, chainRail(last), " ", chainState(last))) : null,
    strip(rs),
    waiting.length ? h("div", { class: "alert warn compact-alert" },
      h("span", {}, `${plural(waiting.length, "broken run")} waiting for a resume: `,
        h("a", { href: `#/runs/${waiting[0].id}` }, waiting.length > 1 ? "the latest →" : "open it →"))) : null,
    h("div", { class: "row entity-foot" },
      rs.length ? h("a", { class: "btn small", href: `#/runs?kind=chain&flow=${encodeURIComponent(name)}` }, "View runs →") : h("span", {}),
      copyButton(`auto ${name} --path <file>`, "Copy command")));
}

function strip(rs) {
  return rs.length ? h("div", { class: "strip", role: "img", "aria-label": `Last ${Math.min(20, rs.length)} runs, newest last` },
    rs.slice(0, 20).reverse().map((r) => h("span", { class: r.status, title: `${r.status} · ${fmtAbs(r.started_at)}` }))) : null;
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
        stat("Tokens", fmtTokens(usage)), stat("Cost", fmtCost(usage)),
        cacheShare(usage) != null ? stat("From cache", `${Math.round(cacheShare(usage) * 100)}%`) : null)
        : h("p", { class: "muted" }, "No runs with this agent yet."),
      h("div", { class: "entity-foot muted" }, `model: ${a.model || "CLI default"} · ${a.reports_usage ? "reports tokens/cost" : "no usage reporting"}`));
  });
  return h("div", {}, pageHead("Agents", "Who did the driving, how often, how well, and at what cost."),
    cards.length ? h("div", { class: "grid grid-cards" }, cards) : empty("No agents configured", "Install an agent CLI (Claude Code, Codex, Gemini CLI…) and it appears here.", null, "agents"));
}

