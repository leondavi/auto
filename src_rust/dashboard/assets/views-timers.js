// Timers: flows that run on a timer (`auto <flow> --every 15m …`), active
// and ended — how far each got, what it spent, when it runs next, and why
// it ended (flushed ones included). Read-only, like the rest of the
// dashboard: stop or flush timers with `auto timer stop|flush` or in
// `auto ui` (Runs tab, t).

import { h, badge, empty, since, cmdLine, fmtAbs, plural } from "./ui.js";
import { pageHead } from "./views-list.js";

const END_KIND = { done: "ok", until: "ok", stopped: "info", flushed: "info", expired: "warn", cost: "warn", failures: "err", flow_changed: "warn", restarted: "warn", lost: "err", error: "err" };
const END_LABEL = { done: "Done", until: "Until met", stopped: "Stopped", flushed: "Flushed", expired: "Expired", cost: "Cost cap", failures: "Runs failed", flow_changed: "Flow changed", restarted: "Computer restarted", lost: "Timer process gone", error: "Error" };

function dur(s) {
  if (!s) return "—";
  const hh = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), ss = s % 60;
  if (!hh && !m) return `${ss}s`;
  if (!hh) return ss ? `${m}m ${ss}s` : `${m}m`;
  return m ? `${hh}h ${m}m` : `${hh}h`;
}

// Spent: 4 decimals under 10 cents, so a cheap timer doesn't read "$0.00"
// (the same rule as `auto timer status`).
function spent(v) {
  const n = v || 0;
  return n > 0 && n < 0.1 ? `$${n.toFixed(4)}` : `$${n.toFixed(2)}`;
}

// The cap as it was set: "$2", "$0.5".
function cap(v) {
  return `$${Number((v || 0).toFixed(2))}`;
}

/** Waiting · Running · ended, as a badge. */
function stateBadge(t) {
  if (t.end) return badge(END_LABEL[t.end.reason] || t.end.reason, END_KIND[t.end.reason] || "", t.end.detail);
  if (t.not_responding) return badge("Not responding", "warn", "Its process is alive but silent: the computer may be asleep");
  if (t.status === "paused") return badge("Paused", "warn", "No run starts until it is resumed; its lifetime keeps counting");
  return t.status === "running" ? badge("Running", "accent") : badge("Waiting", "info");
}

function when(t) {
  if (t.end) return h("span", { title: fmtAbs(t.end.at) }, "ended ", since(t.end.at));
  if (t.status === "running") return h("span", {}, "a run is in progress");
  if (t.status === "paused") return h("span", {}, "paused");
  const next = t.time && t.time.next_at;
  if (next) {
    const secs = Math.max(0, Math.round((next - Date.now()) / 1000));
    return h("span", { title: fmtAbs(next) }, secs ? `next run in ${dur(secs)}` : "next run now");
  }
  return h("span", { class: "faint" }, "—");
}

export function timersView(ctx) {
  const data = ctx.timers;
  const head = pageHead("Timers", "Flows that run again and again on a timer, bounded by a count, a lifetime and a spending cap.", null, "Timers");
  if (!data) return h("div", {}, head, h("div", { class: "skeleton sk-row" }), h("div", { class: "skeleton sk-row" }));
  const all = data.timers || [];
  if (!all.length) {
    return h("div", {}, head, empty("No timers yet",
      "Start one from a flow: auto runs it, checks it and runs it again, so no agent has to wait in between.",
      h("div", { class: "starter" }, ...["auto triage --every 15m --times 8 --max-cost 2 --until 'test -f DONE'", "auto timer list", "auto timer wait <id>"].map((c) => cmdLine(c, { label: "Copied" }))), "clock"));
  }
  const active = all.filter((t) => !t.end);
  const rows = all.map((t) => {
    const href = `#/runs?tag=${encodeURIComponent(`timer:${t.id}`)}`;
    const open = () => ctx.navigate(href);
    const r = t.runs || {};
    const cost = t.cost || {};
    return h("tr", { tabindex: "0", dataset: { id: t.id, href }, onClick: open, onKeydown: (e) => { if (e.target === e.currentTarget && e.key === "Enter") open(); },
      "aria-label": `Timer for ${t.flow}: ${r.done || 0} of ${r.times || 0} runs${t.end ? `, ended: ${END_LABEL[t.end.reason] || t.end.reason}` : ""}` },
      h("td", {}, h("div", {}, h("strong", {}, t.flow), " ", h("span", { class: "faint mono", title: t.id }, t.id)),
        h("div", { class: "faint mono", title: t.cwd }, t.cwd),
        t.end ? h("div", { class: "faint" }, t.end.detail) : null),
      h("td", {}, stateBadge(t)),
      h("td", { class: "nowrap" }, `${r.done || 0} of ${r.times || 0}`,
        r.failed ? h("span", { class: "faint" }, ` · ${r.failed} failed`) : null,
        r.skipped ? h("span", { class: "faint" }, ` · ${r.skipped} skipped`) : null),
      h("td", { class: "nowrap" }, t.every_s ? `every ${dur(t.every_s)}` : "once", h("div", { class: "faint" }, `within ${dur(t.lifetime_s)}`)),
      h("td", { class: "nowrap" }, `${spent(cost.spent)} of ${cap(cost.cap)}`, cost.partial ? h("span", { class: "faint", title: "Some runs' agent reports no cost" }, " (partial)") : null),
      h("td", { class: "nowrap" }, when(t)));
  });
  const th = (label) => h("th", { scope: "col" }, label);
  const table = h("div", { class: "panel table-wrap" },
    h("table", { class: "data cards" },
      h("thead", {}, h("tr", {}, th("Timer"), th("State"), th("Runs"), th("Schedule"), th("Spent"), th("When"))),
      h("tbody", {}, rows)));
  const flushes = (data.flushes || []).slice(0, 5);
  const flushList = flushes.length ? h("div", { class: "section" }, h("h2", {}, "Recent flushes"),
    h("ul", {}, flushes.map((f) => h("li", {}, `${plural(f.timers.length, "timer")} flushed by ${f.by === "ui" ? "a person in auto ui" : "a person at a terminal"} (${f.scope}) `, since(f.at), h("span", { class: "faint mono" }, ` ${f.from}`))))) : null;
  return h("div", {}, head,
    h("p", { class: "faint" }, active.length ? `${plural(active.length, "timer")} active. ` : "No timer is active. ",
      "Open one to see its runs. Pause, resume or stop one with ", h("code", {}, "auto timer pause|resume|stop <id>"), " (or in auto ui: Runs tab, t)."),
    table, flushList);
}
