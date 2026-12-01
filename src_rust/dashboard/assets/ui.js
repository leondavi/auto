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
  if (s < 60) return `${s.toFixed(s < 10 ? 1 : 0)}s`;
  const m = Math.floor(s / 60), r = Math.round(s % 60);
  if (m < 60) return `${m}m ${String(r).padStart(2, "0")}s`;
  const hr = Math.floor(m / 60);
  return `${hr}h ${String(m % 60).padStart(2, "0")}m`;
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

export function kpi(label, value, sub, accent = false) {
  return h("div", { class: `card kpi${accent ? " is-accent" : ""}` },
    h("span", { class: "label" }, label),
    h("div", { class: "value" }, value),
    sub ? h("div", { class: "sub" }, sub) : null);
}

export function empty(title, text, extra) {
  return h("div", { class: "card empty" },
    h("img", { src: "/assets/logo.svg", alt: "" }),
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

/** A code block with Copy / Wrap / Expand. */
export function code(text, opts = {}) {
  const pre = h("pre", { tabindex: "0" }, text);
  const box = h("div", { class: `code${opts.error ? " err" : ""}${opts.wrap ? " wrap" : ""}` }, pre);
  const lines = String(text).split("\n").length;
  const tools = h("div", { class: "code-tools" },
    h("button", { class: "btn small", type: "button", onClick: () => box.classList.toggle("wrap") }, "Wrap"),
    lines > 14 ? h("button", { class: "btn small", type: "button", onClick: (e) => {
      box.classList.toggle("expanded");
      e.currentTarget.textContent = box.classList.contains("expanded") ? "Collapse" : "Expand";
    } }, "Expand") : null,
    h("button", { class: "btn small", type: "button", onClick: () => copy(text) }, "Copy"));
  box.append(tools);
  return box;
}

export function toast(message, kind = "info", timeout = 4200) {
  const host = document.getElementById("toasts");
  if (!host) return;
  const el = h("div", { class: `toast ${kind}`, role: "status" }, message);
  host.append(el);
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
 *  Bars are SVG (stretched to the width); day labels are HTML so their text
 *  never scales with the chart. */
export function stackedBars(days, height = 150) {
  const width = 700, gap = 6;
  const max = Math.max(1, ...days.map((d) => d.done + d.error + d.interrupted));
  const bw = (width - gap * (days.length - 1)) / days.length;
  const svg = s("svg", {
    viewBox: `0 0 ${width} ${height}`, preserveAspectRatio: "none", class: "bars",
    role: "img", "aria-label": "Runs per day for the last 14 days",
  });
  for (const frac of [0.5, 1]) {
    const y = height - frac * height;
    svg.append(s("line", { class: "grid-line", x1: 0, x2: width, y1: y, y2: y }));
  }
  days.forEach((d, i) => {
    const x = i * (bw + gap);
    const g = s("g", { class: "col", tabindex: "0" },
      s("title", {}, `${d.label}: ${d.done} done, ${d.error} error, ${d.interrupted} interrupted`));
    let y = height;
    for (const key of ["done", "interrupted", "error"]) {
      const v = d[key];
      if (!v) continue;
      const hgt = Math.max(2, (v / max) * (height - 6));
      y -= hgt;
      g.append(s("rect", { class: `bar-${key}`, x, y, width: bw, height: hgt, rx: 3 }));
    }
    if (d.done + d.error + d.interrupted === 0) {
      g.append(s("rect", { class: "bar-empty", x, y: height - 3, width: bw, height: 3, rx: 1.5 }));
    }
    svg.append(g);
  });
  const labels = h("div", { class: "chart-days", "aria-hidden": "true" },
    days.map((d, i) => h("span", {}, i % 2 === 0 || i === days.length - 1 ? d.short : "")));
  return h("div", { class: "chart" }, svg, labels);
}
