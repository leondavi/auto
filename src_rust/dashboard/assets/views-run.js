// Run detail view: hero, re-run command, totals, and the Units / Raw tabs
// (attempt ladder with retries and fallbacks, steps, outputs, checks).
// Compare runs also show a side-by-side table.

import {
  h, pill, badge, progress, since, code, copyButton, fmtDuration, fmtTokens, fmtCost, fmtAbs,
  plural, basename,
} from "./ui.js";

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
  const parts = ["auto", q(run.flow)];
  for (const p of m.paths || []) parts.push("-p", q(p));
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
    return h("div", { class: "card empty" }, h("h2", {}, "Loading run…"));
  }
  if (run.missing) {
    return h("div", { class: "card empty" },
      h("h2", {}, "This run isn't in history"),
      h("p", {}, "auto keeps the newest 500 runs. It may have been pruned, or the link is wrong."),
      h("a", { class: "btn", href: "#/runs" }, "Back to runs"));
  }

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
        h("h1", {}, run.flow, pill(status, true), run.kind === "compare" ? badge("compare", "info") : null),
        run.description ? h("p", { class: "desc" }, run.description) : null),
      h("div", { class: "chips" },
        h("a", { class: "btn", href: `/api/runs/${run.id}/raw`, download: `auto-run-${run.id}.json` }, "Download JSON"),
        copyButton(run.id, "Copy id"))),
    status === "running" ? h("div", { class: "section" }, progress(run, true)) : null,
    h("div", { class: "facts" },
      fact("Started", h("span", { title: fmtAbs(run.started_at) }, since(run.started_at))),
      fact(status === "running" ? "Running for" : "Duration", status === "running" ? since(run.started_at, "elapsed") : fmtDuration(duration)),
      fact("Agent", run.brand || meta.brand || "—"),
      fact("Source", badge(run.source || "cli")),
      fact("Units", `${run.units_ok} ok / ${run.units_total || run.units_done}`),
      fact("Folder", run.cwd ? h("span", { class: "chips" }, h("span", { class: "mono", title: run.cwd }, shortPath(run.cwd)), copyButton(run.cwd, "Copy")) : "—")),
    chipsFromMeta(meta),
    h("div", { class: "cmd" }, h("span", { class: "prompt" }, "$"), h("code", {}, rerunCommand(run)), copyButton(rerunCommand(run), "Copy")),
    run.error ? h("div", { class: "alert err", role: "alert" }, h("strong", {}, "Error"), h("span", {}, run.error)) : null,
    status === "interrupted" ? h("div", { class: "alert warn" },
      "The process stopped reporting before the run finished (closed terminal, crash or Ctrl+C).") : null);

  const totals = h("div", { class: "totals" },
    total("Units ok", `${run.units_ok}/${run.units_total || run.units_done}`),
    total("Retries", String(retries)),
    total("Fallbacks", String(fallbacks)),
    total("Tokens in / out", fmtTokens(run.usage)),
    total("Cost", fmtCost(run.usage)),
    total("Avg per unit", run.units_done ? fmtDuration(units.reduce((n, u) => n + (u.duration_ms || 0), 0) / Math.max(1, units.length)) : "—"));

  const tabs = [["units", `Units (${units.length}${(run.current || []).length ? ` + ${run.current.length} running` : ""})`], ["raw", "Raw JSON"]];
  const subtabs = h("div", { class: "subtabs", role: "tablist" }, tabs.map(([key, label]) =>
    h("button", { type: "button", role: "tab", "aria-selected": String(tab === key), onClick: () => ctx.setParams({ ...ctx.route.params, tab: key === "units" ? undefined : key }) }, label)));

  const body = tab === "raw"
    ? code(JSON.stringify(run, null, 2), { wrap: false })
    : h("div", {},
      run.kind === "compare" && run.compare ? compareTable(run.compare) : null,
      (run.current || []).map((c) => liveUnit(c)),
      units.length || (run.current || []).length ? units.map((u, i) => unitCard(ctx, run, u, i))
        : h("div", { class: "card muted" }, status === "running" ? "Starting…" : "No units were recorded."));

  return h("div", {},
    h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/runs" }, "Runs"), "/", h("span", {}, run.flow), h("span", { class: "faint mono" }, run.id)),
    hero, totals, subtabs, body);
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
    h("div", { class: "unit-body" }, (u.attempts || []).map((a) => attempt(a, run))));
  return details;
}

function attempt(a, run) {
  const kind = a.attempt > 1 ? badge(`retry ${a.attempt - 1}`, "warn") : null;
  return h("div", { class: `attempt ${a.ok ? "ok" : "fail"}` },
    h("div", { class: "attempt-head" },
      h("strong", {}, a.brand), badge(`attempt ${a.attempt}`), kind,
      a.ok ? badge("ok", "ok") : badge("failed", "err"),
      h("span", { class: "muted num" }, fmtDuration(a.duration_ms))),
    a.error ? code(a.error, { error: true, wrap: true }) : null,
    (a.steps || []).map((s) => h("div", { class: "step" },
      h("div", { class: "step-head" },
        h("strong", {}, s.label), s.ok ? badge("ok", "ok") : badge("failed", "err"),
        s.timed_out ? badge("timed out", "warn") : null,
        s.exit_code != null ? h("span", {}, `exit ${s.exit_code}`) : null,
        h("span", {}, fmtDuration(s.duration_ms)), s.usage ? h("span", {}, `${fmtTokens(s.usage)} · ${fmtCost(s.usage)}`) : null),
      s.output != null ? [code(s.output, { wrap: true }), s.output_truncated ? h("p", { class: "muted" }, "Output truncated — download the JSON for all of it.") : null]
        : h("p", { class: "faint" }, run.source === "ui" || run.units_total === 1
          ? "Output streamed to the terminal (not captured)." : "No output captured."),
      s.error ? code(s.error, { error: true, wrap: true }) : null)),
    a.check ? h("div", { class: "step" },
      h("div", { class: "step-head" }, h("strong", {}, "check"), h("code", {}, a.check.command),
        a.check.ok ? badge("passed", "ok") : badge("failed", "err"), a.check.exit_code != null ? h("span", {}, `exit ${a.check.exit_code}`) : null),
      a.check.output ? code(a.check.output, { error: !a.check.ok, wrap: true }) : null) : null);
}

function compareTable(cmp) {
  const rows = (cmp.entries || []).map((e) => h("tr", {},
    h("td", {}, h("strong", {}, e.brand), cmp.best === e.brand ? [" ", badge("★ best", "accent")] : null),
    h("td", {}, pill(e.ok ? "done" : "error")),
    h("td", { class: "num" }, e.score != null ? `${e.score}/10` : "—"),
    h("td", { class: "num" }, fmtDuration(e.duration_ms)),
    h("td", { class: "num" }, fmtTokens(e.usage)),
    h("td", { class: "num" }, fmtCost(e.usage)),
    h("td", { class: "num" }, `${e.files_changed} files +${e.lines_added} −${e.lines_removed}`),
    h("td", {}, e.check_ok == null ? "—" : e.check_ok ? badge("pass", "ok") : badge("fail", "err")),
    h("td", { class: "muted" }, e.reason || e.error || "")));
  return h("div", { class: "panel table-wrap section" },
    h("table", { class: "data" },
      h("thead", {}, h("tr", {}, ["Agent", "Result", "Score", "Time", "Tokens", "Cost", "Changes", "Check", "Notes"].map((x) => h("th", { scope: "col" }, x)))),
      h("tbody", {}, rows)),
    cmp.dir ? h("p", { class: "muted", css: { padding: "0 14px 12px" } }, `Results kept in ${cmp.dir}`) : null);
}
