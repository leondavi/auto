// Compare two runs side by side: time, cost, tokens and cache, retries and
// refused calls (A in slate, B in the brand gradient, with B's change
// against A), the options that differ, and each unit (or chain link)
// against its counterpart. `#/compare?a=<id>&b=<id>`; without `b`, the
// previous run of the same flow.

import { h, pill, badge, since, fmtDuration, fmtCost, compact, money, plural, basename, empty } from "./ui.js";
import { icon } from "./icons.js";
import { isTop, isChain, runDuration, runBrands } from "./metrics.js";
import { pageHead } from "./views-list.js";

/** The run to compare `a` with by default: the previous run of its flow. */
export function defaultPartner(runs, a) {
  const me = runs.find((r) => r.id === a);
  if (!me) return null;
  const same = runs.filter((r) => r.id !== a && r.flow === me.flow && r.kind === me.kind && r.status !== "running");
  return (same.find((r) => r.started_at < me.started_at) || same[0] || {}).id || null;
}

function label(r) {
  return `${r.flow} · ${new Date(r.started_at).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" })} · ${r.status}${r.usage && r.usage.cost_usd != null ? ` · ${money(r.usage.cost_usd)}` : ""}`;
}

function picker(ctx, side, id, other) {
  const runs = ctx.data.runs.filter((r) => isTop(r) || r.id === id);
  const me = runs.find((r) => r.id === (other || id));
  // Runs of the same flow first, then the rest, newest first.
  const same = me ? runs.filter((r) => r.flow === me.flow) : [];
  const rest = runs.filter((r) => !same.includes(r)).slice(0, 150);
  const opt = (r) => h("option", { value: r.id, selected: r.id === id }, label(r));
  return h("select", {
    class: "select cmp-pick", "aria-label": `Run ${side.toUpperCase()}`,
    onChange: (e) => ctx.setParams({ ...ctx.route.params, [side]: e.target.value }),
  }, id ? null : h("option", { value: "" }, "Pick a run…"),
  same.length ? h("optgroup", { label: `${me.flow}` }, same.map(opt)) : null,
  h("optgroup", { label: "Other runs" }, rest.map(opt)));
}

function sideCard(ctx, side, sum, other) {
  const tag = h("span", { class: `cmp-tag is-${side}`, "aria-hidden": "true" }, side.toUpperCase());
  if (!sum) {
    return h("article", { class: `card cmp-side is-${side}` }, h("div", { class: "cmp-side-head" }, tag, h("strong", {}, "Pick a run")), picker(ctx, side, "", other));
  }
  return h("article", { class: `card cmp-side is-${side}` },
    h("div", { class: "cmp-side-head" }, tag,
      h("a", { href: `#/runs/${sum.id}`, class: "cmp-name" }, h("strong", {}, sum.flow), isChain(sum) ? badge("chain", "accent") : null),
      pill(sum.status)),
    h("div", { class: "cmp-side-meta muted" }, since(sum.started_at), " · ", (isChain(sum) ? [...new Set((sum.chain || []).map((l) => l.brand).filter(Boolean))] : runBrands(sum)).join(", ") || sum.brand || "—",
      sum.meta && sum.meta.model ? ` · ${sum.meta.model}` : ""),
    picker(ctx, side, sum.id, other));
}

/** One metric row: A and B bars on the same scale, and B's change. */
function metric(name, a, b, fmt, better = "lower") {
  const max = Math.max(a || 0, b || 0, 1e-9);
  const delta = a != null && b != null && a !== 0 ? (b - a) / a : null;
  const good = delta == null || Math.abs(delta) < 0.005 ? "" : (delta < 0) === (better === "lower") ? "is-better" : "is-worse";
  const bar = (v, cls) => h("span", { class: "cmp-track" }, v != null ? h("span", { class: `cmp-fill ${cls}`, css: { width: `${Math.max(1.5, (100 * v) / max)}%` } }) : null);
  return h("div", { class: "cmp-row", role: "row" },
    h("span", { class: "cmp-metric", role: "rowheader" }, name),
    h("span", { class: "cmp-cell", role: "cell" }, bar(a, "is-a"), h("span", { class: "num" }, a == null ? "—" : fmt(a))),
    h("span", { class: "cmp-cell", role: "cell" }, bar(b, "is-b"), h("span", { class: "num" }, b == null ? "—" : fmt(b))),
    h("span", { class: `cmp-delta num ${good}`, role: "cell" }, delta == null ? "—" : Math.abs(delta) < 0.005 ? "same" : `${delta > 0 ? "+" : "−"}${Math.round(Math.abs(delta) * 100)}%`));
}

const OPTIONS = [
  ["brand", "Agent"], ["model", "Model"], ["autonomy", "Autonomy"], ["jobs", "Parallel jobs"], ["batch", "Batch"], ["retries", "Retries"],
  ["fallback", "Fallback"], ["timeout", "Timeout"], ["check", "Check"], ["max_cost", "Cost cap"], ["note", "Note"], ["paths", "Targets"],
];

function optionText(k, v) {
  if (v == null || (Array.isArray(v) && !v.length)) return "—";
  if (k === "paths") return plural(v.length, "target");
  if (k === "fallback") return v.join(" → ");
  if (k === "max_cost") return money(Number(v));
  if (k === "timeout") return `${v}s`;
  return String(v);
}

export function compareView(ctx) {
  const p = ctx.route.params;
  const runs = ctx.data.runs;
  const a = runs.find((r) => r.id === p.a) || null;
  const b = runs.find((r) => r.id === p.b) || null;
  const head = pageHead("Compare runs", "Two runs side by side: what changed, and what it cost.", null, "Runs");
  const crumbs = h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/runs" }, "Runs"), h("span", { class: "sep", "aria-hidden": "true" }, "/"), h("span", {}, "Compare"));
  const sides = h("div", { class: "cmp-sides" }, sideCard(ctx, "a", a, p.b),
    h("button", {
      class: "icon-btn cmp-swap", type: "button", title: "Swap A and B", "aria-label": "Swap A and B",
      onClick: () => ctx.setParams({ ...p, a: p.b, b: p.a }),
    }, icon("retry", { size: 16 })),
    sideCard(ctx, "b", b, p.a));
  if (!a || !b) {
    return h("div", {}, crumbs, head, sides,
      h("div", { class: "section" }, empty("Pick two runs", "Choose a run on each side, or open a run and press Compare: it starts with the previous run of the same flow.", null, "compare")));
  }
  const fa = ctx.cmp && ctx.cmp.a && ctx.cmp.a.id === a.id ? ctx.cmp.a : null;
  const fb = ctx.cmp && ctx.cmp.b && ctx.cmp.b.id === b.id ? ctx.cmp.b : null;
  const now = ctx.data.now;
  const ua = a.usage || {}, ub = b.usage || {};
  const share = (u) => (u.cache_read_tokens != null && u.input_tokens ? u.cache_read_tokens / u.input_tokens : null);
  const pct = (v) => `${Math.round(v * 100)}%`;
  const okShare = (r) => (r.units_total || r.units_done ? (r.units_ok || 0) / (r.units_total || r.units_done) : null);
  const metrics = h("section", { class: "section card cmp-metrics", role: "table", "aria-label": "A against B" },
    h("div", { class: "cmp-row cmp-head", role: "row" }, h("span", { role: "columnheader" }, ""),
      h("span", { role: "columnheader" }, h("span", { class: "cmp-tag is-a" }, "A")), h("span", { role: "columnheader" }, h("span", { class: "cmp-tag is-b" }, "B")),
      h("span", { role: "columnheader", class: "cmp-delta" }, "B vs A")),
    metric("Duration", runDuration(a, now), runDuration(b, now), fmtDuration),
    metric("Cost", ua.cost_usd, ub.cost_usd, (v) => fmtCost({ cost_usd: v })),
    metric("Input tokens", ua.input_tokens, ub.input_tokens, compact),
    metric("Served from cache", share(ua), share(ub), pct, "higher"),
    metric("Written to cache", ua.cache_write_tokens, ub.cache_write_tokens, compact),
    metric("Output tokens", ua.output_tokens, ub.output_tokens, compact),
    metric(isChain(a) ? "Links ok" : "Units ok", okShare(a), okShare(b), pct, "higher"),
    isChain(a) ? null : metric("Retries", a.retries || 0, b.retries || 0, String),
    isChain(a) ? null : metric("Refused calls", a.refused || 0, b.refused || 0, String));

  const ma = a.meta || {}, mb = b.meta || {};
  const diffs = OPTIONS.filter(([k]) => JSON.stringify(ma[k] ?? null) !== JSON.stringify(mb[k] ?? null) && !(k === "brand" && !ma[k] && !mb[k]));
  const options = h("section", { class: "section card" },
    h("div", { class: "section-head" }, h("h2", {}, icon("filter", { size: 17, class: "ic-lead" }), "Options that differ")),
    a.flow !== b.flow ? h("p", { class: "alert info" }, icon("info", { size: 15 }), `Different flows: ${a.flow} and ${b.flow}.`) : null,
    diffs.length ? h("dl", { class: "cmp-opts" }, diffs.map(([k, name]) => [h("dt", {}, name),
      h("dd", {}, h("span", { class: "cmp-tag is-a" }, "A"), optionText(k, ma[k])), h("dd", {}, h("span", { class: "cmp-tag is-b" }, "B"), optionText(k, mb[k]))]))
      : h("p", { class: "muted" }, "Same options (agent, model, jobs, retries, check, cap and targets)."));

  return h("div", {}, crumbs, head, sides, metrics, options, parts(a, b, fa, fb));
}

/** Units (or chain links) against their counterparts. */
function parts(a, b, fa, fb) {
  let rows;
  if (isChain(a) && isChain(b)) {
    const n = Math.max((a.chain || []).length, (b.chain || []).length);
    rows = Array.from({ length: n }, (_, i) => {
      const la = (a.chain || [])[i], lb = (b.chain || [])[i];
      return { name: `${i + 1}. ${(la || lb).flow}`, a: la && { ok: la.status === "ok" || la.status === "reused", state: la.reused ? "reused" : la.status, ms: la.duration_ms, usage: la.usage },
        b: lb && { ok: lb.status === "ok" || lb.status === "reused", state: lb.reused ? "reused" : lb.status, ms: lb.duration_ms, usage: lb.usage } };
    });
  } else {
    if (!fa || !fb) return h("div", { class: "section" }, h("div", { class: "skeleton sk-row" }), h("div", { class: "skeleton sk-row" }));
    const key = (u) => (u.targets || []).map(basename).join(", ") || "(the run)";
    const map = new Map();
    for (const [side, rec] of [["a", fa], ["b", fb]]) {
      for (const u of rec.units || []) {
        const k = key(u);
        if (!map.has(k)) map.set(k, { name: k });
        map.get(k)[side] = { ok: u.ok, state: u.ok ? "ok" : "failed", ms: u.duration_ms, usage: u.usage, tries: (u.attempts || []).length };
      }
    }
    rows = [...map.values()];
  }
  if (!rows.length) return null;
  const cell = (x) => (x && x.state === "reused" ? h("td", { class: "muted" }, "reused from an earlier run")
    : x && (x.state === "skipped" || x.state === "pending") ? h("td", { class: "faint" }, "not run")
    : x ? h("td", {}, h("span", { class: "cmp-unit" }, h("span", { class: `dot-state is-${x.ok ? "ok" : "err"}`, "aria-hidden": "true" }),
    h("span", { class: "num" }, fmtDuration(x.ms || 0)), h("span", { class: "num muted" }, fmtCost(x.usage)),
    x.tries > 1 ? badge(`${x.tries} tries`, "warn") : null)) : h("td", { class: "faint" }, "—"));
  return h("section", { class: "section" },
    h("div", { class: "section-head" }, h("h2", {}, icon(isChain(a) ? "link" : "layers", { size: 17, class: "ic-lead" }), isChain(a) ? "Links" : "Units"),
      h("span", { class: "faint" }, "matched by position for links, by files for units")),
    h("div", { class: "panel table-wrap" }, h("table", { class: "data cmp-units" },
      h("thead", {}, h("tr", {}, h("th", { scope: "col" }, isChain(a) ? "Link" : "Files"), h("th", { scope: "col" }, "A"), h("th", { scope: "col" }, "B"))),
      h("tbody", {}, rows.map((r) => h("tr", {}, h("td", { class: "mono cmp-unit-name", title: r.name }, r.name), cell(r.a), cell(r.b)))))));
}
