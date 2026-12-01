// UI toolkit for the auto dashboard: a tiny DOM builder, formatters and
// components. Rules (enforced by the CSP): never innerHTML, never inline
// style attributes — all text goes through textContent, styles via CSSOM.

const SVG_NS = "http://www.w3.org/2000/svg";

/** Build an element: h("a", { class: "x", href: "#", onClick: fn }, "text", child, [more]) */
export function h(tag, attrs, ...children) {
  const el = document.createElement(tag);
  applyAttrs(el, attrs);
  append(el, children);
  return el;
}

/** Same as h() for SVG elements. */
export function s(tag, attrs, ...children) {
  const el = document.createElementNS(SVG_NS, tag);
  applyAttrs(el, attrs, true);
  append(el, children);
  return el;
}

function applyAttrs(el, attrs, isSvg = false) {
  if (!attrs) return;
  for (const [key, value] of Object.entries(attrs)) {
    if (value === null || value === undefined || value === false) continue;
    if (key.startsWith("on") && typeof value === "function") {
      el.addEventListener(key.slice(2).toLowerCase(), value);
    } else if (key === "class") {
      if (isSvg) el.setAttribute("class", value); else el.className = value;
    } else if (key === "dataset") {
      Object.assign(el.dataset, value);
    } else if (key === "text") {
      el.textContent = value;
    } else if (key === "css") {
      for (const [p, v] of Object.entries(value)) el.style.setProperty(p, v); // CSSOM: allowed by CSP
    } else {
      el.setAttribute(key, value === true ? "" : String(value));
    }
  }
}

function append(el, children) {
  for (const child of children.flat(Infinity)) {
    if (child === null || child === undefined || child === false) continue;
    el.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
}

// ---------- formatting ----------

export function fmtDuration(ms) {
  if (ms === null || ms === undefined || Number.isNaN(ms)) return "—";
  if (ms < 1000) return `${Math.max(0, Math.round(ms))}ms`;
  const s = ms / 1000;
  if (s < 9.95) return `${s.toFixed(1)}s`;
  if (s < 59.5) return `${Math.round(s)}s`;
  // Round once, then split, so 119.6s reads "2m 00s", never "1m 60s".
  const total = Math.round(s);
  const m = Math.floor(total / 60), r = total % 60;
  if (m < 60) return `${m}m ${String(r).padStart(2, "0")}s`;
  const mins = Math.round(s / 60);
  return `${Math.floor(mins / 60)}h ${String(mins % 60).padStart(2, "0")}m`;
}

export function fmtRel(ts, now = Date.now()) {
  if (!ts) return "—";
  const d = Math.round((now - ts) / 1000);
  if (d < 5) return "just now";
  if (d < 60) return `${d}s ago`;
  if (d < 3600) return `${Math.floor(d / 60)}m ago`;
  if (d < 86400) return `${Math.floor(d / 3600)}h ago`;
  if (d < 7 * 86400) return `${Math.floor(d / 86400)}d ago`;
  return new Date(ts).toLocaleDateString();
}

export function fmtAbs(ts) {
  return ts ? new Date(ts).toLocaleString() : "—";
}

export function fmtTokens(usage) {
  if (!usage || (usage.input_tokens == null && usage.output_tokens == null)) return "—";
  return `${compact(usage.input_tokens)} / ${compact(usage.output_tokens)}`;
}

export function compact(n) {
  if (n === null || n === undefined) return "?";
  if (n >= 1e6) return `${(n / 1e6).toFixed(1).replace(/\.0$/, "")}M`;
  if (n >= 1e4) return `${(n / 1e3).toFixed(1).replace(/\.0$/, "")}k`;
  return String(n);
}

export function fmtCost(usage) {
  const c = usage && usage.cost_usd;
  if (c === null || c === undefined) return "—";
  return c < 0.01 && c > 0 ? `$${c.toFixed(4)}` : `$${c.toFixed(2)}`;
}

export function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

export function basename(path) {
  if (!path) return "";
  const parts = String(path).split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

// ---------- status ----------

export const STATUS = {
  running: { label: "Running", icon: "●" },
  done: { label: "Done", icon: "✓" },
  error: { label: "Error", icon: "✕" },
  interrupted: { label: "Interrupted", icon: "‖" },
};

export function pill(status, large = false) {
  const meta = STATUS[status] || STATUS.interrupted;
  const title = status === "interrupted"
    ? "The process stopped reporting (closed terminal, crash or Ctrl+C)"
    : meta.label;
  return h("span", { class: `pill ${status}${large ? " lg" : ""}`, title },
    h("span", { class: "dot", "aria-hidden": "true" }), meta.label);
}

export function badge(text, kind = "", title) {
  return h("span", { class: `badge ${kind}`, title }, text);
}

/** Segmented progress: ok | failed | running (remaining). */
export function progress(run, large = false) {
  const total = Math.max(run.units_total || 0, run.units_done || 0, 1);
  const ok = run.units_ok || 0;
  const failed = Math.max(0, (run.units_done || 0) - ok);
  const running = run.status === "running" ? Math.max(0, total - ok - failed) : 0;
  const bar = h("div", {
    class: `progress${large ? " lg" : ""}`, role: "img",
    "aria-label": `${ok} ok, ${failed} failed, ${run.units_total || 0} total`,
  });
  for (const [cls, n] of [["ok", ok], ["err", failed], ["run", running]]) {
    if (n > 0) bar.append(h("span", { class: cls, css: { width: `${(100 * n) / total}%` } }));
  }
  return bar;
}

export function kpi(label, value, sub, accent = false, extra = null) {
  return h("div", { class: `card kpi${accent ? " is-accent" : ""}` },
    h("span", { class: "label" }, label),
    h("div", { class: "value" }, value),
    extra,
    sub ? h("div", { class: "sub" }, sub) : null);
}

/** A thin two-part gauge (e.g. ok vs failed) under a KPI value. */
export function meter(parts, label) {
  const total = parts.reduce((n, [, v]) => n + v, 0);
  const bar = h("div", { class: "meter", role: "img", "aria-label": label });
  if (!total) return bar;
  for (const [cls, v] of parts) if (v > 0) bar.append(h("span", { class: cls, css: { width: `${(100 * v) / total}%` } }));
  return bar;
}

export function empty(title, text, extra) {
  return h("div", { class: "card empty" },
    h("div", { class: "empty-mark", "aria-hidden": "true" }, h("img", { src: "/assets/logo.svg", alt: "" })),
    h("h2", {}, title),
    text ? h("p", {}, text) : null,
    extra || null);
}

export function skeleton(kind = "rows", n = 6) {
  if (kind === "kpi") {
    return h("div", { class: "grid grid-kpi" }, Array.from({ length: n }, () => h("div", { class: "skeleton sk-kpi" })));
  }
  return h("div", {}, Array.from({ length: n }, () => h("div", { class: "skeleton sk-row" })));
}

// ---------- copy, code, toast ----------

export async function copy(text, what = "Copied") {
  try {
    await navigator.clipboard.writeText(text);
    toast(what, "ok");
  } catch {
    toast("Copy failed — select and copy manually", "err");
  }
}

export function copyButton(text, label = "Copy") {
  return h("button", { class: "btn small ghost", type: "button", title: label, onClick: (e) => { e.stopPropagation(); copy(text); } }, label);
}

// Wrap / Expand choices per code block (opts.key), so a live run's re-render
// every few seconds doesn't undo them.
const codeState = new Map();

/** A code block with Copy / Wrap / Expand. */
export function code(text, opts = {}) {
  const st = (opts.key && codeState.get(opts.key)) || { wrap: !!opts.wrap, expanded: false };
  const remember = () => { if (opts.key) codeState.set(opts.key, st); };
  const pre = h("pre", { tabindex: "0" }, text);
  const box = h("div", { class: `code${opts.error ? " err" : ""}${st.wrap ? " wrap" : ""}${st.expanded ? " expanded" : ""}` }, pre);
  const lines = String(text).split("\n").length;
  const tools = h("div", { class: "code-tools" },
    h("button", { class: "btn small", type: "button", onClick: () => { st.wrap = box.classList.toggle("wrap"); remember(); } }, "Wrap"),
    lines > 14 ? h("button", { class: "btn small", type: "button", onClick: (e) => {
      st.expanded = box.classList.toggle("expanded"); remember();
      e.currentTarget.textContent = st.expanded ? "Collapse" : "Expand";
    } }, st.expanded ? "Collapse" : "Expand") : null,
    h("button", { class: "btn small", type: "button", onClick: () => copy(text) }, "Copy"));
  box.append(tools);
  return box;
}

export function toast(message, kind = "info", timeout = 4200) {
  const host = document.getElementById("toasts");
  if (!host) return;
  const el = h("div", { class: `toast ${kind}`, role: "status" }, h("span", { class: "toast-mark", "aria-hidden": "true" }), h("span", {}, message));
  host.append(el);
  while (host.children.length > 4) host.firstElementChild.remove();
  setTimeout(() => el.remove(), timeout);
}

/** Live-updating relative/elapsed text: refreshed every second by app.js. */
export function since(ts, mode = "rel") {
  return h("span", { class: "tabular", dataset: { since: String(ts), mode } }, mode === "elapsed" ? fmtDuration(Date.now() - ts) : fmtRel(ts));
}

export function tickTimes(root = document) {
  const now = Date.now();
  for (const el of root.querySelectorAll("[data-since]")) {
    const ts = Number(el.dataset.since);
    el.textContent = el.dataset.mode === "elapsed" ? fmtDuration(now - ts) : fmtRel(ts, now);
  }
}

// ---------- tiny charts ----------

/** Stacked daily bars: days = [{ label, short, done, error, interrupted }].
 *  Plain HTML columns (heights in %), so corners, labels and focus rings
 *  stay crisp at any width. */
export function stackedBars(days) {
  const totals = days.map((d) => d.done + d.error + d.interrupted);
  const max = Math.max(1, ...totals);
  const plot = h("div", { class: "bars", role: "list", "aria-label": "Runs per day for the last 14 days" });
  days.forEach((d, i) => {
    const n = totals[i];
    const desc = `${d.label}: ${plural(n, "run")}${n ? ` (${d.done} done, ${d.error} error, ${d.interrupted} interrupted)` : ""}`;
    const stack = h("div", { class: "stack", css: { height: n ? `${Math.max(3, (100 * n) / max)}%` : "0" } },
      ["error", "interrupted", "done"].map((key) => (d[key]
        ? h("span", { class: `seg seg-${key}`, css: { flex: String(d[key]) } }) : null)));
    plot.append(h("div", { class: `col${n ? "" : " is-empty"}${i === days.length - 1 ? " is-today" : ""}`, role: "listitem", tabindex: "0", title: desc, "aria-label": desc },
      h("span", { class: "col-n", "aria-hidden": "true" }, n ? String(n) : ""), stack));
  });
  const labels = h("div", { class: "chart-days", "aria-hidden": "true" },
    days.map((d, i) => h("span", { class: i === days.length - 1 ? "is-today" : "" }, (days.length - 1 - i) % 2 === 0 ? d.short : "")));
  return h("div", { class: "chart" }, h("div", { class: "plot" }, h("div", { class: "plot-grid", "aria-hidden": "true" }, h("span", {}), h("span", {}), h("span", {})), plot), labels);
}

/** One bar per day for a single amount (e.g. spend): days = [{ label,
 *  short, value }] where value is null when nothing was reported that day. */
export function valueBars(days, { fmt, what, aria }) {
  const max = Math.max(0, ...days.map((d) => d.value || 0));
  const plot = h("div", { class: "bars", role: "list", "aria-label": aria });
  days.forEach((d, i) => {
    const has = d.value != null;
    const desc = `${d.label}: ${has ? `${fmt(d.value)} ${what}` : `no ${what} reported`}`;
    const pct = has && max > 0 ? Math.max(3, (100 * d.value) / max) : 0;
    plot.append(h("div", { class: `col${pct ? "" : " is-empty"}${i === days.length - 1 ? " is-today" : ""}`, role: "listitem", tabindex: "0", title: desc, "aria-label": desc },
      h("span", { class: "col-n", "aria-hidden": "true" }, has && d.value > 0 ? fmt(d.value) : ""),
      h("div", { class: "stack", css: { height: pct ? `${pct}%` : "0" } }, pct ? h("span", { class: "seg seg-spend", css: { flex: "1" } }) : null)));
  });
  const labels = h("div", { class: "chart-days", "aria-hidden": "true" },
    days.map((d, i) => h("span", { class: i === days.length - 1 ? "is-today" : "" }, (days.length - 1 - i) % 2 === 0 ? d.short : "")));
  return h("div", { class: "chart" }, h("div", { class: "plot" }, h("div", { class: "plot-grid", "aria-hidden": "true" }, h("span", {}), h("span", {}), h("span", {})), plot), labels);
}

// ---------- tags ----------

/** A `handover:<id>` tag (runs the handover driver made): its handover id. */
export function handoverOfTag(t) {
  const m = /^handover:([A-Za-z0-9][A-Za-z0-9-]{0,63})$/.exec(t);
  return m ? m[1] : null;
}

/** A `handover:<id>` chip: opens the handover itself. */
function handoverChip(t, id, isStatic) {
  const text = [h("span", { class: "tag-mark", "aria-hidden": "true" }, "⇄"), "handover", h("span", { class: "tag-id" }, id.slice(-4))];
  if (isStatic) return h("span", { class: "tag is-handover", title: t }, text);
  return h("a", {
    class: "tag is-handover", href: `#/handovers/${id}`, title: `Open handover ${id}`, "aria-label": `Tag ${t}: open this handover`,
    onClick: (e) => e.stopPropagation(),
  }, text);
}

/** Tag chips. Each one links to the Runs list filtered by it (a
 *  `handover:<id>` tag to that handover); `onPick` (in Runs) applies the
 *  tag in place, keeping the other filters; `static` draws plain chips
 *  (inside a card that is itself a link). */
export function tagChips(tags, opts = {}) {
  const list = (tags || []).filter(Boolean);
  if (!list.length) return null;
  const max = opts.max || list.length;
  const shown = list.slice(0, max);
  const rest = list.slice(max);
  return h("span", { class: `tags${opts.large ? " lg" : ""}` },
    shown.map((t) => handoverOfTag(t) && opts.active !== t ? handoverChip(t, handoverOfTag(t), opts.static)
      : opts.static ? h("span", { class: "tag" }, h("span", { class: "tag-mark", "aria-hidden": "true" }, "#"), t) : h("a", {
      class: `tag${opts.active === t ? " is-active" : ""}`, href: `#/runs?tag=${encodeURIComponent(t)}`,
      title: opts.active === t ? `Filtering by tag ${t}` : `Show runs tagged ${t}`,
      "aria-label": `Tag ${t}: show runs with this tag`,
      // A chip sits inside a clickable row: don't open the run as well.
      onClick: (e) => { e.stopPropagation(); if (opts.onPick) { e.preventDefault(); opts.onPick(t); } },
    }, h("span", { class: "tag-mark", "aria-hidden": "true" }, "#"), t)),
    rest.length ? h("span", { class: "tag more", title: rest.join(", ") }, `+${rest.length}`) : null);
}
