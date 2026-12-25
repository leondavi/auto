// Timers: flows that run on a timer (`auto <flow> --every 15m …`), active
// and ended — how far each got, what it spent, when it runs next, and why
// it ended (flushed ones included) — and one timer's page: its schedule,
// what stops it, its last check, each run with why it failed, and the
// commands that pause, resume or stop it. Read-only, like the rest of the
// dashboard: stop or flush timers with `auto timer stop|flush` or in
// `auto ui` (Runs tab, t).

import { h, badge, empty, since, cmdLine, code, fmtAbs, plural, copyButton } from "./ui.js";
import { icon } from "./icons.js";
import { pageHead } from "./views-list.js";

const END_KIND = { done: "ok", until: "ok", stopped: "info", flushed: "info", expired: "warn", cost: "warn", failures: "err", flow_changed: "warn", restarted: "warn", lost: "err", error: "err" };
const END_LABEL = { done: "Done", until: "Until met", stopped: "Stopped", flushed: "Flushed", expired: "Expired", cost: "Cost cap", failures: "Runs failed", flow_changed: "Flow changed", restarted: "Computer restarted", lost: "Timer process gone", error: "Error" };
/** Who asked (a stop, a flush, a pause), in words. */
const BY = { terminal: "a person at a terminal", ui: "a person in auto ui", yes: "the --yes flag", folder: "a request from the timer's folder" };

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

/** A stop or flush asked for while the timer is still active. */
function stopping(t) {
  return !t.end && t.stop ? t.stop : null;
}

/** Waiting · Running · Paused · Stopping · ended, as a badge. */
function stateBadge(t) {
  if (t.end) return badge(END_LABEL[t.end.reason] || t.end.reason, END_KIND[t.end.reason] || "", t.end.detail);
  const stop = stopping(t);
  if (stop) {
    const what = stop.reason === "flushed" ? "Flushing" : "Stopping";
    return badge(stop.now ? `${what} now` : `${what} after its run`, "warn", `Asked for ${fmtAbs(stop.at)} (${BY[stop.by] || stop.by})`);
  }
  if (t.not_responding) return badge("Not responding", "warn", "Its process is alive but silent: the computer may be asleep");
  if (t.status === "paused") return badge("Paused", "warn", "No run starts until it is resumed; its lifetime keeps counting");
  return t.status === "running" ? badge("Running", "accent") : badge("Waiting", "info");
}

/** When the next run is (summaries carry `time.next_at`; records `next_at`). */
function nextAt(t) {
  return (t.time && t.time.next_at) || (t.status !== "paused" && !t.end ? t.next_at : null) || null;
}

function when(t) {
  if (t.end) return h("span", { title: fmtAbs(t.end.at) }, "ended ", since(t.end.at));
  if (t.status === "running") return h("span", {}, "a run is in progress");
  if (t.status === "paused") {
    const at = t.paused_since || ((t.pauses || []).slice(-1)[0] || {}).paused_at;
    return at ? h("span", { title: fmtAbs(at) }, "paused ", since(at)) : h("span", {}, "paused");
  }
  const next = nextAt(t);
  if (next) {
    const secs = Math.max(0, Math.round((next - Date.now()) / 1000));
    return h("span", { title: fmtAbs(next) }, secs ? `next run in ${dur(secs)}` : "next run now");
  }
  return h("span", { class: "faint" }, "—");
}

/** The run counts of a summary, or counted from a record's runs. */
function counts(t) {
  if (t.runs && !Array.isArray(t.runs)) return t.runs;
  const runs = t.runs || [];
  return { times: t.times || 0, done: runs.length, ok: runs.filter((r) => r.ok).length, failed: runs.filter((r) => !r.ok).length, skipped: t.skipped || 0 };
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
    const href = `#/timers/${encodeURIComponent(t.id)}`;
    const open = () => ctx.navigate(href);
    const r = t.runs || {};
    const cost = t.cost || {};
    return h("tr", { tabindex: "0", dataset: { id: t.id, href }, onClick: open, onKeydown: (e) => { if (e.target === e.currentTarget && e.key === "Enter") open(); },
      "aria-label": `Timer for ${t.flow}: ${r.done || 0} of ${r.times || 0} runs${t.end ? `, ended: ${END_LABEL[t.end.reason] || t.end.reason}` : ""}` },
      h("td", { class: "tm-c-flow" }, h("div", { class: "tm-title" }, h("strong", {}, t.flow), " ", h("span", { class: "faint mono tm-id", title: t.id }, t.id.slice(-4))),
        h("div", { class: "faint mono tm-path", title: t.cwd }, t.cwd),
        t.end ? h("div", { class: "faint tm-detail" }, t.end.detail) : null),
      h("td", { class: "tm-c-state" }, stateBadge(t)),
      h("td", { class: "tm-c-runs nowrap" }, `${r.done || 0} of ${r.times || 0} runs`,
        r.failed ? h("span", { class: "faint" }, ` · ${r.failed} failed`) : null,
        r.skipped ? h("span", { class: "faint" }, ` · ${r.skipped} skipped`) : null),
      h("td", { class: "tm-c-sched nowrap" }, t.every_s ? `every ${dur(t.every_s)}` : "once", h("div", { class: "faint" }, `within ${dur(t.lifetime_s)}`)),
      h("td", { class: "tm-c-cost nowrap" }, `${spent(cost.spent)} of ${cap(cost.cap)}`, cost.partial ? h("span", { class: "faint", title: "Some runs' agent reports no cost" }, " (partial)") : null),
      h("td", { class: "tm-c-when nowrap" }, when(t)));
  });
  const th = (label) => h("th", { scope: "col" }, label);
  const table = h("div", { class: "panel table-wrap" },
    h("table", { class: "data cards tm-table" },
      h("thead", {}, h("tr", {}, th("Timer"), th("State"), th("Runs"), th("Schedule"), th("Spent"), th("When"))),
      h("tbody", {}, rows)));
  const flushes = (data.flushes || []).slice(0, 5);
  const flushList = flushes.length ? h("div", { class: "section" }, h("h2", {}, "Recent flushes"),
    h("ul", { class: "tm-flushes" }, flushes.map((f) => h("li", {}, `${plural(f.timers.length, "timer")} flushed${f.now ? " now" : ""} by ${BY[f.by] || f.by} (${f.scope}) `, since(f.at),
      h("span", { class: "faint mono tm-path" }, ` ${f.from}`))))) : null;
  return h("div", {}, head,
    h("p", { class: "faint" }, active.length ? `${plural(active.length, "timer")} active. ` : "No timer is active. ",
      "Open one for its runs and what stops it. Pause, resume or stop one with ", h("code", {}, "auto timer pause|resume|stop <id>"), " (or in auto ui: Runs tab, t)."),
    table, flushList);
}

// ---------- one timer ----------

function kv(label, value) {
  return value == null || value === "" ? null : h("div", { class: "kv" }, h("span", { class: "label" }, label), h("div", { class: "v" }, value));
}

/** The commands that act on it, ready to copy: none once it has ended. */
function commands(t) {
  if (t.end) return [`auto timer show ${t.id}`];
  return [
    `auto timer status ${t.id}`,
    t.status === "paused" ? `auto timer resume ${t.id}` : `auto timer pause ${t.id}`,
    `auto timer stop ${t.id}`,
    `auto timer wait ${t.id} --next`,
  ];
}

export function timerView(ctx, t) {
  const crumbs = (name, id) => h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/timers" }, "Timers"), h("span", { class: "sep", "aria-hidden": "true" }, "/"),
    h("span", {}, name), id ? h("span", { class: "faint mono crumb-id" }, id) : null);
  if (!t) return h("div", {}, h("div", { class: "skeleton sk-hero" }), h("div", { class: "skeleton sk-row" }));
  if (t.missing) {
    return h("div", {}, crumbs("Not found"), h("div", { class: "card empty" },
      h("div", { class: "empty-mark", "aria-hidden": "true" }, icon("clock", { size: 30 })),
      h("h2", {}, "This timer isn't recorded here"),
      h("p", {}, "auto keeps ended timers for a while, then forgets them. It may have been pruned, or the link is wrong."),
      h("a", { class: "btn", href: "#/timers" }, "Back to timers")));
  }
  const c = counts(t);
  const runs = t.runs || [];
  const stop = stopping(t);
  const tag = `timer:${t.id}`;
  const runsHref = `#/runs?tag=${encodeURIComponent(tag)}`;
  const pct = t.max_cost > 0 ? Math.min(100, (100 * (t.spent || 0)) / t.max_cost) : null;
  const probe = t.last_probe;

  const hero = h("section", { class: "card hero" },
    h("div", { class: "hero-top" },
      h("div", {},
        h("span", { class: "eyebrow" }, "Timer"),
        h("h1", {}, t.flow, stateBadge(t)),
        t.description ? h("p", { class: "desc" }, t.description) : null),
      h("div", { class: "chips hero-actions" },
        h("a", { class: "btn", href: runsHref, title: `Runs tagged ${tag}` }, icon("runs", { size: 15 }), "Its runs"),
        copyButton(t.id, "Copy id"))),
    h("div", { class: "facts" },
      h("div", { class: "fact" }, h("span", { class: "label" }, "Runs"), h("div", { class: "v" }, `${c.done} of ${c.times}`, h("span", { class: "fact-sub" }, `${c.ok} ok · ${c.failed} failed${c.skipped ? ` · ${c.skipped} skipped` : ""}`))),
      h("div", { class: "fact" }, h("span", { class: "label" }, "Schedule"), h("div", { class: "v" }, t.every_s ? `every ${dur(t.every_s)}` : "once",
        h("span", { class: "fact-sub" }, `within ${dur(t.lifetime_s)}${t.delay_s ? ` · first after ${dur(t.delay_s)}` : ""}`))),
      h("div", { class: "fact" }, h("span", { class: "label" }, "Spent / cap"), h("div", { class: "v" },
        h("div", { class: `cap${pct == null ? "" : pct >= 100 ? " is-over" : pct >= 80 ? " is-near" : ""}` },
          h("span", { class: "cap-text" }, spent(t.spent), h("span", { class: "faint" }, ` of ${cap(t.max_cost)}`), t.cost_partial ? h("span", { class: "faint", title: "Some runs' agent reports no cost" }, " (partial)") : null),
          pct != null ? h("span", { class: "cap-bar", role: "img", "aria-label": `${Math.round(pct)}% of the cap spent` }, h("span", { css: { width: `${pct}%` } })) : null))),
      h("div", { class: "fact" }, h("span", { class: "label" }, t.end ? "Ended" : "Next"), h("div", { class: "v" }, t.end ? h("span", { title: fmtAbs(t.end.at) }, since(t.end.at)) : when(t))),
      h("div", { class: "fact" }, h("span", { class: "label" }, "Started"), h("div", { class: "v" }, h("span", { title: fmtAbs(t.created_at) }, since(t.created_at)))),
      h("div", { class: "fact" }, h("span", { class: "label" }, "Folder"), h("div", { class: "v" }, h("span", { class: "chips" }, h("span", { class: "mono", title: t.cwd }, t.cwd), copyButton(t.cwd, "Copy"))))),
    t.end ? h("div", { class: `alert ${END_KIND[t.end.reason] === "err" ? "err" : END_KIND[t.end.reason] === "warn" ? "warn" : "info"}` }, icon("info", { size: 16 }),
      h("span", {}, h("strong", {}, `${END_LABEL[t.end.reason] || t.end.reason}: `), t.end.detail)) : null,
    stop ? h("div", { class: "alert warn" }, icon("clock", { size: 16 }),
      h("span", {}, `${stop.reason === "flushed" ? "A flush" : "A stop"} was asked for `, since(stop.at), ` (${BY[stop.by] || stop.by})`,
        stop.now ? ": the run in progress is being interrupted." : ": it ends after the run in progress, and starts no other.")) : null,
    t.not_responding && !t.end ? h("div", { class: "alert warn" }, icon("alert", { size: 16 }),
      h("span", {}, "Its process is alive but hasn't reported for a while. The computer may have been asleep; it goes on by itself.")) : null,
    h("div", { class: "starter tm-cmds" }, commands(t).map((cmd) => cmdLine(cmd, { mini: true }))));

  const stops = h("section", { class: "section card" },
    h("div", { class: "section-head" }, h("h2", {}, icon("flag", { size: 17, class: "ic-lead" }), "What ends it")),
    h("div", { class: "kv-grid" },
      kv("Runs", `after ${plural(c.times, "run")}`),
      kv("Lifetime", h("span", { title: fmtAbs(t.deadline) }, `${dur(t.lifetime_s)}, until ${fmtAbs(t.deadline)}`)),
      kv("Cost cap", `${cap(t.max_cost)}${t.flow_max_cost != null ? ` (at most ${cap(t.flow_max_cost)} a run)` : ""}`),
      kv("Failures", t.max_failures ? `${plural(t.max_failures, "failed run")} in a row${t.fails_in_a_row ? ` (${t.fails_in_a_row} so far)` : ""}` : null),
      kv("Until", t.until ? h("code", {}, t.until) : null),
      kv("Only if", t.if ? h("code", {}, t.if) : null),
      kv("Then", (t.then || []).length ? t.then.join(" → ") : null)),
    probe ? h("p", { class: `tm-probe${probe.passed ? "" : " is-fail"}` }, icon(probe.passed ? "check" : "x", { size: 14 }),
      h("span", {}, "Last check ", h("code", {}, probe.cmd), probe.passed ? " passed " : ` didn't pass${probe.timed_out ? " (timed out)" : probe.exit_code != null ? ` (exit ${probe.exit_code})` : ""} `, since(probe.at))) : null,
    probe && !probe.passed && probe.output ? code(probe.output, { error: true, wrap: true, key: `${t.id}:probe` }) : null);

  const runList = h("section", { class: "section" },
    h("div", { class: "section-head" }, h("h2", {}, icon("runs", { size: 17, class: "ic-lead" }), "Runs"),
      h("a", { href: runsHref }, "In the Runs list →")),
    runs.length ? h("ol", { class: "card tm-runs" }, runs.map((r, i) => h("li", { class: r.ok ? "is-ok" : "is-err" },
      h("span", { class: `dot-state is-${r.ok ? "ok" : "err"}`, "aria-hidden": "true" }),
      h("div", { class: "tm-run-main" },
        h("div", { class: "tm-run-line" },
          h("strong", {}, `Run ${i + 1}`),
          r.run_id ? h("a", { class: "mono", href: `#/runs/${r.run_id}` }, r.run_id) : h("span", { class: "faint" }, "not recorded"),
          r.timed_out ? badge("timed out", "warn") : null, r.interrupted ? badge("interrupted", "warn") : null),
        r.reason ? h("p", { class: "tm-run-why" }, r.reason) : null,
        r.output ? h("p", { class: "tm-run-out muted", title: r.output }, r.output) : null),
      h("span", { class: "num muted tm-run-figs" }, r.cost_usd != null ? spent(r.cost_usd) : "—", " · ", h("span", { title: fmtAbs(r.started_at) }, since(r.started_at))))))
      : h("div", { class: "card muted" }, t.end ? "It ended before its first run." : "No run yet: the first one starts at its next tick."));

  const pauses = (t.pauses || []).length ? h("section", { class: "section" },
    h("h2", {}, "Pauses"),
    h("ul", { class: "plain-list" }, t.pauses.map((p) => h("li", {}, "paused by ", BY[p.by] || p.by, " ", h("span", { title: fmtAbs(p.paused_at) }, since(p.paused_at)),
      p.resumed_at ? [", resumed ", h("span", { title: fmtAbs(p.resumed_at) }, since(p.resumed_at))] : " · still paused")))) : null;

  return h("div", {}, crumbs(t.flow, t.id), hero, stops, runList, pauses);
}
