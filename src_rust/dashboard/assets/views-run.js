// Run detail view: hero, re-run command, totals, and the Units / Raw tabs
// (attempt ladder with retries and fallbacks, steps, outputs, checks).
// Compare runs also show a side-by-side table.

import {
  h, pill, badge, progress, since, code, copyButton, fmtDuration, fmtTokens, fmtCost, fmtAbs,
  plural, basename, tagChips, copy,
} from "./ui.js";
import { chainView, chainRail, chainState, resumeCommand, capGauge, capCallout } from "./views-chain.js";

/** Shell-quote one argument for the re-run command. */
function q(arg) {
  return /^[\w@%+=:,./-]+$/.test(arg) ? arg : `'${String(arg).replace(/'/g, "'\\''")}'`;
}

/** Rebuild the command that started this run (template vars aren't recorded). */
export function rerunCommand(run) {
  const m = run.meta || {};
  if (run.kind === "compare") {
    const brands = (run.compare && run.compare.entries || []).map((e) => e.brand).join(",");
    return ["auto", "compare", run.flow, "-b", brands, ...(m.paths || []).flatMap((p) => ["-p", q(p)])].join(" ");
  }
  // A one-off chain (`a --then b`) is re-run the same way; a saved chain by name.
  const oneOff = run.kind === "chain" && (m.then || []).length && run.chain && run.chain.length;
  const parts = ["auto", q(oneOff ? run.chain[0].flow : run.flow)];
  for (const p of m.paths || []) parts.push("-p", q(p));
  for (const [k, v] of m.vars || []) parts.push("--var", q(`${k}=${v}`));
  if (oneOff) for (const t of m.then) parts.push("--then", q(t));
  if (m.max_cost != null) parts.push("--max-cost", String(m.max_cost));
  if (m.brand) parts.push("--brand", m.brand);
  if (m.model) parts.push("--model", q(m.model));
  if (m.autonomy) parts.push("--autonomy", m.autonomy);
  if (m.each) parts.push("--each");
  if (m.jobs > 1) parts.push("-j", String(m.jobs));
  if (m.retries != null) parts.push("--retries", String(m.retries));
  if (m.fallback && m.fallback.length) parts.push("--fallback", m.fallback.join(","));
  if (m.timeout) parts.push("--timeout", String(m.timeout));
  if (m.check) parts.push("--check", q(m.check));
  return parts.join(" ");
}

export function runView(ctx, run) {
  if (!run) {
    return h("div", {}, h("div", { class: "skeleton sk-hero" }), h("div", { class: "skeleton sk-row" }), h("div", { class: "skeleton sk-row" }));
  }
  if (run.missing) {
    return h("div", { class: "card empty" },
      h("div", { class: "empty-mark", "aria-hidden": "true" }, h("img", { src: "/assets/logo.svg", alt: "" })),
      h("h2", {}, "This run isn't in history"),
      h("p", {}, "auto keeps the newest 500 runs. It may have been pruned, or the link is wrong."),
      h("a", { class: "btn", href: "#/runs" }, "Back to runs"));
  }

  if (run.kind === "chain") return chainView(ctx, run, rerunCommand(run), fact);

  const now = ctx.data.now;
  const status = run.status;
  const duration = (run.finished_at || now) - run.started_at;
  const meta = run.meta || {};
  const units = run.units || [];
  const retries = units.reduce((n, u) => n + (u.attempts || []).filter((a) => a.attempt > 1).length, 0);
  const fallbacks = units.filter((u) => u.ok && u.attempts && u.attempts[0] && u.brand !== u.attempts[0].brand).length;
  const tab = ctx.route.params.tab || "units";

  const hero = h("section", { class: "card hero" },
    h("div", { class: "hero-top" },
      h("div", {},
        h("span", { class: "eyebrow" }, run.kind === "compare" ? "Compare run" : "Run"),
        h("h1", {}, run.flow || "—", pill(status, true), run.kind === "compare" ? badge("compare", "info") : null),
        run.description ? h("p", { class: "desc" }, run.description) : null,
        tagChips(run.tags, { large: true })),
      h("div", { class: "chips" },
        h("a", { class: "btn", href: `/api/runs/${run.id}/raw`, download: `auto-run-${run.id}.json` }, "Download JSON"),
        copyButton(run.id, "Copy id"))),
    status === "running" ? h("div", { class: "hero-progress" }, progress(run, true)) : null,
    h("div", { class: "facts" },
      fact("Started", h("span", { title: fmtAbs(run.started_at) }, since(run.started_at))),
      fact(status === "running" ? "Running for" : "Duration", status === "running" ? since(run.started_at, "elapsed") : fmtDuration(duration)),
      fact("Agent", run.brand || meta.brand
        || ((run.compare && run.compare.entries) || []).map((e) => e.brand).join(" vs ") || "—"),
      fact("Source", badge(run.source || "cli")),
      fact("Units", `${run.units_ok || 0} ok / ${run.units_total || run.units_done || 0}`),
      // A link's cap is its chain's (shared by every link): shown there.
      !run.parent && capGauge(run) ? fact("Spend / cap", capGauge(run)) : null,
      fact("Folder", run.cwd ? h("span", { class: "chips" }, h("span", { class: "mono", title: run.cwd }, shortPath(run.cwd)), copyButton(run.cwd, "Copy")) : "—"),
      run.home ? fact("auto home", h("span", { class: "mono", title: run.home }, shortPath(run.home))) : null),
    chipsFromMeta(meta),
    h("div", { class: "cmd" }, h("span", { class: "prompt" }, "$"), h("code", {}, rerunCommand(run)), copyButton(rerunCommand(run), "Copy")),
    run.error ? errorAlert(run, units) : null,
    capCallout(run, rerunCommand(run), run.parent ? ctx.data.runs.find((r) => r.id === run.parent) : null),
    status === "interrupted" ? h("div", { class: "alert warn" },
      "The process stopped reporting before the run finished (closed terminal, crash or Ctrl+C).") : null);

  const totals = h("div", { class: "totals" },
    total("Units ok", `${run.units_ok || 0}/${run.units_total || run.units_done || 0}`),
    total("Retries", String(retries)),
    total("Fallbacks", String(fallbacks)),
    total("Tokens in / out", fmtTokens(run.usage)),
    total("Cost", fmtCost(run.usage)),
    total("Avg per unit", units.length ? fmtDuration(units.reduce((n, u) => n + (u.duration_ms || 0), 0) / Math.max(1, units.length)) : "—"));

  const entrants = run.kind === "compare" && !units.length && run.compare ? (run.compare.entries || []).length : null;
  const tabs = [["units", entrants != null ? `Results (${entrants})` : `Units (${units.length}${(run.current || []).length ? ` + ${run.current.length} running` : ""})`], ["timeline", "Timeline"], ["raw", "Raw JSON"]];
  const subtabs = h("div", { class: "subtabs", role: "tablist" }, tabs.map(([key, label]) =>
    h("button", { type: "button", role: "tab", "aria-selected": String(tab === key), onClick: () => ctx.setParams({ ...ctx.route.params, tab: key === "units" ? undefined : key }) }, label)));

  const body = tab === "raw"
    ? code(JSON.stringify(run, null, 2), { wrap: false, key: `${run.id}:raw` })
    : tab === "timeline" ? timeline(run, now)
    : h("div", {},
      run.kind === "compare" && run.compare ? compareTable(run.compare) : null,
      (run.current || []).map((c) => liveUnit(c)),
      units.length || (run.current || []).length ? units.map((u, i) => unitCard(ctx, run, u, i))
        : run.kind === "compare" && run.compare ? null
          : h("div", { class: "card muted" }, status === "running" ? "Starting…" : run.error ? "The run stopped before any unit started." : "No units were recorded."));

  return h("div", {},
    h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/runs" }, "Runs"), h("span", { class: "sep", "aria-hidden": "true" }, "/"),
      run.parent ? [h("a", { href: `#/runs/${run.parent}` }, `chain · link ${(run.link || 0) + 1}`), h("span", { class: "sep", "aria-hidden": "true" }, "/")] : null,
      h("span", {}, run.flow || "—"), h("span", { class: "faint mono crumb-id" }, run.id)),
    chainContext(ctx, run), hero, totals, subtabs, body);
}

/** The run's error, plus which units failed and why (their last attempt). */
function errorAlert(run, units) {
  const why = (u) => {
    if (u.reason) return String(u.reason).split("\n")[0];
    // Records from before 0.2.0 have no reason: find it in the last attempt.
    const a = (u.attempts || [])[u.attempts.length - 1] || {};
    const step = (a.steps || []).find((st) => st.error || st.ok === false);
    const text = a.error || (step && step.error) || (a.check && !a.check.ok ? `check failed: ${a.check.command}` : "");
    return String(text).split("\n")[0];
  };
  // Units the cost cap stopped are explained by the callout below.
  const capped = /cost limit reached/i;
  const failed = units.filter((u) => !u.ok && !capped.test(why(u)));
  if (!failed.length && units.some((u) => !u.ok && capped.test(why(u)))) return null;
  return h("div", { class: "alert err", role: "alert" },
    h("div", { class: "alert-body" },
      h("div", {}, h("strong", {}, "Error"), " ", h("span", {}, headline(run.error, failed.length))),
      failed.length ? h("ul", { class: "failed-units" }, failed.slice(0, 4).map((u) => h("li", {},
        h("span", { class: "mono" }, (u.targets && u.targets.length) ? u.targets.map(basename).join(", ") : run.flow),
        why(u) ? h("span", {}, ` — ${why(u)}`) : null)),
      failed.length > 4 ? h("li", { class: "faint" }, `and ${failed.length - 4} more below`) : null) : null));
}

/** The run's error, without the first unit's reason when the list below
 *  already gives every failed unit's reason. */
function headline(error, listed) {
  const m = listed ? /^\d+ of \d+ runs? failed/.exec(String(error || "")) : null;
  return m ? m[0] : error;
}

/** A chain's link: where it sits in its chain, and how to resume that. */
function chainContext(ctx, run) {
  if (!run.parent) return null;
  const chain = ctx.data.runs.find((r) => r.id === run.parent);
  const n = chain && (chain.chain || []).length;
  const resume = chain && resumeCommand(chain);
  return h("div", { class: "card chain-context" },
    h("div", { class: "row" },
      h("div", { class: "chain-context-main" },
        h("span", { class: "label" }, `Link ${(run.link || 0) + 1}${n ? ` of ${n}` : ""} of a chain`),
        h("a", { href: `#/runs/${run.parent}` }, h("strong", {}, chain ? chain.flow : "Open the chain"), " →")),
      chain ? h("span", { class: "chips" }, chainRail(chain), h("span", { class: "muted" }, chainState(chain))) : null),
    resume ? h("div", { class: "cmd" }, h("span", { class: "prompt" }, "$"), h("code", {}, resume), copyButton(resume, "Copy")) : null);
}

/** Last three segments of a path ("…/docs/site/work"); the full path is in the title. */
function shortPath(p) {
  const parts = String(p).split(/[\\/]/).filter(Boolean);
  return parts.length > 3 ? `…/${parts.slice(-3).join("/")}` : p;
}

function fact(label, value) {
  return h("div", { class: "fact" }, h("span", { class: "label" }, label), h("div", { class: "v" }, value));
}

function total(label, value) {
  return h("div", {}, h("div", { class: "label" }, label), h("div", { class: "v" }, value));
}

function chipsFromMeta(m) {
  const chips = [];
  if (m.each) chips.push(badge("one run per file"));
  if (m.jobs > 1) chips.push(badge(`${m.jobs} in parallel`));
  if (m.retries != null) chips.push(badge(`retries ${m.retries}`));
  if (m.fallback && m.fallback.length) chips.push(badge(`fallback → ${m.fallback.join(" → ")}`, "warn"));
  if (m.check) chips.push(badge(`check: ${m.check}`, "info"));
  if (m.model) chips.push(badge(`model ${m.model}`));
  if (m.autonomy) chips.push(badge(m.autonomy));
  if (m.timeout) chips.push(badge(`timeout ${m.timeout}s`));
  return chips.length ? h("div", { class: "chips section" }, chips) : null;
}

function liveUnit(c) {
  return h("div", { class: "card unit" },
    h("div", { class: "unit-summary-live" },
      h("div", { class: "row" },
        h("span", { class: "chips" }, pill("running"), h("strong", {}, basename(c.label))),
        h("span", { class: "muted num" }, c.brand ? `${c.brand}${c.attempt > 1 ? ` · attempt ${c.attempt}` : ""} · ` : "", since(c.started_at, "elapsed")))));
}

function unitCard(ctx, run, u, i) {
  const key = `${run.id}:${u.index ?? i}`;
  const open = ctx.state.expanded.has(key) || (!u.ok && !ctx.state.collapsed.has(key));
  const details = h("details", { class: "card unit", open: open || null });
  details.addEventListener("toggle", () => {
    if (details.open) { ctx.state.expanded.add(key); ctx.state.collapsed.delete(key); } else { ctx.state.expanded.delete(key); ctx.state.collapsed.add(key); }
  });
  const label = (u.targets && u.targets.length) ? u.targets.map(basename).join(", ") : run.flow;
  const first = u.attempts && u.attempts[0];
  const rescued = u.ok && first && u.brand !== first.brand;
  details.append(
    h("summary", {},
      pill(u.ok ? "done" : "error"),
      h("div", { class: "u-title" }, h("strong", { title: (u.targets || []).join("\n") }, label),
        h("span", { class: "chips" }, u.brand ? badge(u.brand) : null, rescued ? badge(`rescued by ${u.brand}`, "warn") : null,
          (u.attempts || []).length > 1 ? badge(plural(u.attempts.length, "attempt")) : null)),
      h("div", { class: "u-meta" }, h("span", {}, fmtDuration(u.duration_ms)), h("span", {}, fmtTokens(u.usage)), h("span", {}, fmtCost(u.usage)))),
    h("div", { class: "unit-body" }, (u.attempts || []).length ? u.attempts.map((a, j) => attempt(a, run, `${key}:${j}`))
      : h("p", { class: "faint" }, "No attempts recorded.")));
  return details;
}

function attempt(a, run, key) {
  const kind = a.attempt > 1 ? badge(`retry ${a.attempt - 1}`, "warn") : null;
  return h("div", { class: `attempt ${a.ok ? "ok" : "fail"}` },
    h("div", { class: "attempt-head" },
      h("strong", {}, a.brand), badge(`attempt ${a.attempt}`), kind,
      a.ok ? badge("ok", "ok") : badge("failed", "err"),
      h("span", { class: "muted num" }, fmtDuration(a.duration_ms))),
    a.error ? code(a.error, { error: true, wrap: true, key: `${key}:err` }) : null,
    (a.steps || []).map((s, k) => h("div", { class: "step" },
      h("div", { class: "step-head" },
        h("strong", {}, s.label), s.ok ? badge("ok", "ok") : badge("failed", "err"),
        s.timed_out ? badge("timed out", "warn") : null,
        s.exit_code != null ? h("span", {}, `exit ${s.exit_code}`) : null,
        h("span", {}, fmtDuration(s.duration_ms)), s.usage ? h("span", {}, `${fmtTokens(s.usage)} · ${fmtCost(s.usage)}`) : null,
        s.resume ? conversation(s) : null),
      s.output != null ? [code(s.output, { wrap: true, key: `${key}:${k}:out` }), s.output_truncated ? h("p", { class: "muted" }, "Output truncated — download the JSON for all of it.") : null]
        : h("p", { class: "faint" }, run.source === "ui" || run.units_total === 1
          ? "Output streamed to the terminal (this run predates output capture)." : "No output captured."),
      s.error ? code(s.error, { error: true, wrap: true, key: `${key}:${k}:err` }) : null)),
    a.check ? h("div", { class: "step" },
      h("div", { class: "step-head" }, h("strong", {}, "check"), h("code", {}, a.check.command),
        a.check.ok ? badge("passed", "ok") : badge("failed", "err"), a.check.exit_code != null ? h("span", {}, `exit ${a.check.exit_code}`) : null),
      a.check.output ? code(a.check.output, { error: !a.check.ok, wrap: true, key: `${key}:check` }) : null) : null);
}

/** The agent conversation a step ran in, and the command that reopens it. */
function conversation(s) {
  return h("span", { class: "convo", title: s.resume },
    h("span", { class: "convo-mark", "aria-hidden": "true" }),
    "conversation", s.session ? h("span", { class: "mono convo-id" }, String(s.session).slice(0, 8)) : null,
    h("button", {
      class: "btn small ghost convo-copy", type: "button", "aria-label": "Copy the command that reopens this conversation",
      onClick: () => copy(s.resume, "Copied — paste it in a terminal to reopen the conversation"),
    }, "Copy"));
}

/** One bar per unit across the run's time span, split into attempts. */
function timeline(run, now) {
  const start = run.started_at;
  const end = run.finished_at || now;
  const span = Math.max(1, end - start);
  const pct = (t) => `${Math.max(0, Math.min(100, ((t - start) / span) * 100))}%`;
  const rows = [
    ...(run.units || []).filter((u) => u.started_at).map((u) => ({
      label: (u.targets && u.targets.length) ? u.targets.map(basename).join(", ") : run.flow,
      from: u.started_at, to: u.finished_at || u.started_at + (u.duration_ms || 0),
      ok: u.ok, attempts: u.attempts || [], running: false,
    })),
    ...(run.current || []).map((c) => ({
      label: basename(c.label), from: c.started_at, to: now, ok: null,
      attempts: [{ brand: c.brand || "…", attempt: c.attempt || 1, duration_ms: now - c.started_at }], running: true,
    })),
  ].sort((a, b) => a.from - b.from);
  if (!rows.length) {
    return h("div", { class: "card muted" }, "No timing recorded for this run (it may predate the timeline).");
  }

  // Peak parallelism: sweep over start/end events.
  const events = rows.flatMap((r) => [[r.from, 1], [r.to, -1]]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  let live = 0, peak = 0;
  for (const [, d] of events) { live += d; peak = Math.max(peak, live); }

  const axis = h("div", { class: "tl-row tl-axis", "aria-hidden": "true" }, h("span", {}),
    h("div", { class: "tl-track" }, [0, 0.25, 0.5, 0.75, 1].map((f) =>
      h("span", { class: "tl-tick", css: { left: `${f * 100}%` } }, f ? fmtDuration(f * span) : "0s"))));

  const bars = rows.map((r) => {
    const total = r.attempts.reduce((n, a) => n + (a.duration_ms || 0), 0) || 1;
    const bar = h("div", {
      class: `tl-bar${r.running ? " running" : ""}`, css: { left: pct(r.from), width: `calc(${pct(r.to)} - ${pct(r.from)})` },
      title: `${r.label}: ${fmtDuration(r.to - r.from)}${r.running ? " so far" : ""}`,
    }, r.attempts.map((a) => h("span", {
      class: `tl-seg ${r.running ? "run" : a.ok ? "ok" : "fail"}`,
      css: { flex: String(Math.max(0.02, (a.duration_ms || 0) / total)) },
      title: `${a.brand} · attempt ${a.attempt} · ${fmtDuration(a.duration_ms)}${a.ok === false ? " · failed" : ""}`,
    }, (r.attempts.length > 1 || r.running) && ((a.duration_ms || 0) / total) * ((r.to - r.from) / span) > 0.06 ? a.brand : "")));
    return h("div", { class: "tl-row" }, h("span", { class: "tl-label", title: r.label }, r.label), h("div", { class: "tl-track" }, bar));
  });

  return h("div", { class: "card timeline" },
    h("div", { class: "row tl-head" },
      h("span", { class: "muted" }, `${plural(rows.length, "unit")} over ${fmtDuration(span)} · up to ${peak} at once`),
      h("div", { class: "legend" }, h("span", {}, h("i", { class: "l-done" }), "ok"), h("span", {}, h("i", { class: "l-error" }), "failed attempt"),
        h("span", {}, h("i", { class: "l-running" }), "running"))),
    axis, bars);
}

function compareTable(cmp) {
  const rows = (cmp.entries || []).map((e) => h("tr", {},
    h("td", {}, h("strong", {}, e.brand), cmp.best === e.brand ? [" ", badge("★ best", "accent")] : null),
    h("td", {}, pill(e.ok ? "done" : "error")),
    h("td", { class: "num" }, e.score != null ? `${e.score}/10` : "—"),
    h("td", { class: "num" }, fmtDuration(e.duration_ms)),
    h("td", { class: "num" }, fmtTokens(e.usage)),
    h("td", { class: "num" }, fmtCost(e.usage)),
    h("td", { class: "num" }, e.files_changed == null ? "—" : `${plural(e.files_changed, "file")} +${e.lines_added || 0} −${e.lines_removed || 0}`),
    h("td", {}, e.check_ok == null ? "—" : e.check_ok ? badge("pass", "ok") : badge("fail", "err")),
    h("td", { class: "muted" }, e.reason || e.error || "")));
  return h("div", { class: "panel table-wrap section" },
    h("table", { class: "data" },
      h("thead", {}, h("tr", {}, ["Agent", "Result", "Score", "Time", "Tokens", "Cost", "Changes", "Check", "Notes"].map((x) => h("th", { scope: "col" }, x)))),
      h("tbody", {}, rows)),
    cmp.dir ? h("p", { class: "muted table-note" }, `Results kept in ${cmp.dir}`) : null);
}
