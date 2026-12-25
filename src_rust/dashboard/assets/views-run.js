// Run detail view: hero, re-run command, totals, and the Units / Raw tabs
// (attempt ladder with retries and fallbacks, steps, outputs, checks).
// Compare runs also show a side-by-side table.

import {
  h, pill, badge, progress, since, code, copyButton, cmdLine, fmtDuration, fmtTokens, fmtCost, fmtCache, fmtAbs,
  plural, basename, tagChips, copy, money, hbars, compact,
} from "./ui.js";
import { icon } from "./icons.js";
import {
  chainView, chainRail, chainState, resumeCommand, flowResumeCommand, runLink, capGauge, capCallout, liveNotes,
} from "./views-chain.js";

/** Agents whose conversation `auto resume --continue` can reopen. */
const CONVERSATION_BRANDS = ["claude", "gemini", "copilot", "codex"];

/** Shell-quote one argument for the re-run command. */
function q(arg) {
  return /^[\w@%+=:,./-]+$/.test(arg) ? arg : `'${String(arg).replace(/'/g, "'\\''")}'`;
}

/** Tags a person gave (`--tag`, `AUTO_TAGS`): not the ones auto adds to a
 *  timer's or a handover's runs, which a re-run by hand isn't part of. */
function ownTags(run) {
  return (run.tags || []).filter((t) => typeof t === "string" && t && !/^(timer|handover):/.test(t));
}

/** Rebuild the command that started this run (template vars aren't recorded).
 *  With `{ split: true }`: [the command without --max-cost, its "-- …" tail],
 *  so a new cap can go before the arguments for the agent. */
export function rerunCommand(run, opts = {}) {
  const m = run.meta || {};
  if (run.kind === "compare") {
    const brands = (run.compare && run.compare.entries || []).map((e) => e.brand).join(",");
    const cmd = ["auto", "compare", run.flow, "-b", brands, ...(m.paths || []).flatMap((p) => ["-p", q(p)])].join(" ");
    return opts.split ? [cmd, ""] : cmd;
  }
  // A one-off chain (`a --then b`) is re-run the same way; a saved chain by name.
  const oneOff = run.kind === "chain" && (m.then || []).length && run.chain && run.chain.length;
  const parts = ["auto", q(oneOff ? run.chain[0].flow : run.flow)];
  for (const p of m.paths || []) parts.push("-p", q(p));
  for (const [k, v] of m.vars || []) parts.push("--var", q(`${k}=${v}`));
  if (oneOff) for (const t of m.then) parts.push("--then", q(t));
  for (const t of ownTags(run)) parts.push("--tag", q(t));
  if (m.max_cost != null && !opts.split) parts.push("--max-cost", String(m.max_cost));
  if (m.brand) parts.push("--brand", m.brand);
  if (m.model) parts.push("--model", q(m.model));
  if (m.autonomy) parts.push("--autonomy", m.autonomy);
  if (m.each) parts.push("--each");
  if (m.batch) parts.push("--batch", String(m.batch));
  if (m.jobs > 1) parts.push("-j", String(m.jobs));
  if (m.retries != null) parts.push("--retries", String(m.retries));
  if (m.fallback && m.fallback.length) parts.push("--fallback", m.fallback.join(","));
  if (m.timeout) parts.push("--timeout", String(m.timeout));
  if (m.check) parts.push("--check", q(m.check));
  // Extra folders: "path", or { path, read_only } for one the agent only reads.
  for (const d of m.dirs || []) {
    const dir = typeof d === "string" ? { path: d } : d || {};
    if (dir.path) parts.push(dir.read_only ? "--read-dir" : "--dir", q(dir.path));
  }
  if (m.note) parts.push("--note", q(m.note));
  // Arguments for the agent CLI come last, after `--`.
  const tail = (m.passthrough || []).length ? ` -- ${m.passthrough.map(q).join(" ")}` : "";
  return opts.split ? [parts.join(" "), tail] : parts.join(" ") + tail;
}

/** Units this run did itself: not kept from the run it resumed, not only
 *  rechecked (no agent ran). The same rule as the server's per-agent totals. */
function workedUnits(units) {
  return units.filter((u) => !u.reused && !((u.attempts || []).length && u.attempts.every((a) => a.rechecked)));
}

/** What `auto resume` would do with a failed run: keep the units that
 *  succeeded, run the rest again (failed, interrupted or never started). */
function resumePlan(run) {
  const units = run.units || [];
  const kept = units.filter((u) => u.ok).length;
  const total = Math.max((run.planned || []).length || run.units_total || 0, units.length);
  return { kept, redo: Math.max(0, total - kept), known: total > 0 };
}

/** Whether a failed unit recorded an agent conversation `--continue` can
 *  reopen (the first step of an attempt, with an agent that can). */
function canContinue(run) {
  return (run.units || []).some((u) => !u.ok && (u.attempts || []).some((a) =>
    CONVERSATION_BRANDS.includes(a.brand) && a.steps && a.steps[0] && a.steps[0].session));
}

/** "Continue this run": `auto resume <id>` and its variants, for a failed
 *  or interrupted flow run nobody resumed yet. */
function resumePanel(run) {
  const cmd = flowResumeCommand(run);
  if (!cmd) return null;
  const { kept, redo, known } = resumePlan(run);
  const what = !known ? "Runs it again, told what went wrong last time."
    : kept ? `Keeps the ${plural(kept, "unit")} that succeeded and runs ${redo === 1 ? "the other one" : `the other ${redo}`} again, each told what went wrong.`
      : `Runs ${redo === 1 ? "its unit" : `all ${redo} units`} again, each told what went wrong.`;
  const variants = [
    ["--note \"what to do differently\"", "adds a note for every unit that runs again"],
    ["--recheck", "you fixed the files by hand: checks them again without running an agent"],
    canContinue(run) ? ["--continue", "reopens each failed unit's own agent conversation, so the agent keeps what it already read"] : null,
  ].filter(Boolean);
  return h("div", { class: "resume flow-resume", role: "region", "aria-label": "Continue this run" },
    h("p", {}, h("strong", {}, "Continue this run"), h("span", { class: "muted" }, ` — ${what}`)),
    cmdLine(cmd),
    h("ul", { class: "resume-variants" }, variants.map(([flag, why]) => {
      const full = `${cmd} ${flag}`;
      const note = flag.startsWith("--note");
      return h("li", {},
        h("code", {}, flag),
        h("span", { class: "muted" }, why),
        h("button", {
          class: "btn small ghost", type: "button", "aria-label": `Copy ${full}`, title: full,
          onClick: () => copy(full, note ? "Copied — write your note in the quotes, then run it" : "Copied"),
        }, "Copy"));
    })));
}

/** A run made by `auto resume`: where it came from, how, and what it kept;
 *  and, on a run that was resumed, where it went. Ids no longer in history
 *  show as plain text. */
function resumeLinks(ctx, run) {
  const runs = ctx.data.runs;
  const r = (run.meta || {}).resume;
  const how = r && r.recheck ? "rechecked (no agent)" : r && r.continue ? "continued in their conversations" : "run again";
  return [
    run.resumed_from ? h("div", { class: "alert info resumed" },
      h("div", { class: "alert-body" },
        h("div", {}, h("strong", {}, "Resumed"), " from run ", runLink(runs, run.resumed_from),
          r ? ` — ${r.kept} kept, ${r.redone} ${how}` : "",
          run.root && run.root !== run.resumed_from ? [" · first run ", runLink(runs, run.root)] : null),
        r && r.note ? h("p", { class: "resumed-note" }, h("span", { class: "label" }, "Note"), h("span", {}, r.note)) : null,
        (r ? r.kept : (run.units || []).some((u) => u.reused))
          ? h("p", { class: "resumed-sub" }, "Kept units weren't run (or paid for) again: their time and cost count on the run they came from.") : null)) : null,
    run.resumed_by ? h("div", { class: "alert info" },
      h("span", {}, "This run was resumed: ", runLink(runs, run.resumed_by, "see how it went →"))) : null,
  ];
}

export function runView(ctx, run) {
  if (!run) {
    return h("div", {}, h("div", { class: "skeleton sk-hero" }), h("div", { class: "skeleton sk-row" }), h("div", { class: "skeleton sk-row" }));
  }
  if (run.missing) {
    return h("div", { class: "card empty" },
      h("div", { class: "empty-mark", "aria-hidden": "true" }, icon("search", { size: 30 })),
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
  // Units kept from the run this one resumed, and attempts that only
  // rechecked the files, aren't this run's agent work: not counted here.
  const worked = workedUnits(units);
  const retries = worked.reduce((n, u) => n + (u.attempts || []).filter((a) => a.attempt > 1 && !a.rechecked).length, 0);
  const fallbacks = worked.filter((u) => u.ok && u.attempts && u.attempts[0] && u.brand !== u.attempts[0].brand).length;
  const ran = units.filter((u) => !u.reused);
  const kept = units.length - ran.length;
  const tab = ctx.route.params.tab || "units";
  const rerun = rerunCommand(run);

  const hero = h("section", { class: "card hero" },
    h("div", { class: "hero-top" },
      h("div", {},
        h("span", { class: "eyebrow" }, run.kind === "compare" ? "Compare run" : run.resumed_from ? "Resumed run" : "Run"),
        h("h1", {}, run.flow || "—", pill(status, true), run.kind === "compare" ? badge("compare", "info") : null),
        run.description ? h("p", { class: "desc" }, run.description) : null,
        tagChips(run.tags, { large: true })),
      h("div", { class: "chips hero-actions" },
        h("a", { class: "btn", href: `#/compare?a=${encodeURIComponent(run.id)}`, title: "Compare with another run (x)" }, icon("compare", { size: 15 }), "Compare"),
        h("a", { class: "btn", href: `/api/runs/${run.id}/raw`, download: `auto-run-${run.id}.json` }, icon("download", { size: 15 }), "JSON"),
        copyButton(run.id, "Copy id"))),
    status === "running" ? h("div", { class: "hero-progress" }, progress(run, true)) : null,
    h("div", { class: "facts" },
      fact("Started", h("span", { title: fmtAbs(run.started_at) }, since(run.started_at))),
      fact(status === "running" ? "Running for" : "Duration", status === "running" ? since(run.started_at, "elapsed") : fmtDuration(duration)),
      fact("Agent", [run.brand || meta.brand
        || ((run.compare && run.compare.entries) || []).map((e) => e.brand).join(" vs ") || "—", meta.model ? h("span", { class: "fact-sub" }, meta.model) : null]),
      fact("Source", badge(run.source || "cli")),
      fact("Units", `${run.units_ok || 0} ok / ${run.units_total || run.units_done || 0}`),
      // A link's cap is its chain's (shared by every link): shown there.
      !run.parent && capGauge(run) ? fact("Spend / cap", capGauge(run)) : null,
      fact("Folder", run.cwd ? h("span", { class: "chips" }, h("span", { class: "mono", title: run.cwd }, shortPath(run.cwd)), copyButton(run.cwd, "Copy")) : "—"),
      run.home ? fact("auto home", h("span", { class: "mono", title: run.home }, shortPath(run.home))) : null),
    chipsFromMeta(meta),
    cmdLine(rerun),
    resumeLinks(ctx, run),
    run.error ? errorAlert(run, units) : null,
    capCallout(run, rerunCommand(run, { split: true }), run.parent ? ctx.data.runs.find((r) => r.id === run.parent) : null),
    status === "interrupted" ? h("div", { class: "alert warn" },
      "The process stopped reporting before the run finished (closed terminal, crash or Ctrl+C).") : null,
    resumePanel(run));

  // Tokens and cost: the record's own totals, which leave kept units out.
  const why = retryReasons(worked);
  const refused = worked.reduce((n, u) => n + new Set((u.attempts || []).flatMap((a) => (a.steps || []).flatMap((st) => st.denied || []))).size, 0);
  const cache = fmtCache(run.usage);
  const totals = h("div", { class: "totals" },
    total("Units ok", `${run.units_ok || 0}/${run.units_total || run.units_done || 0}`, meta.batch > 1 ? `batches of up to ${meta.batch} files` : null),
    kept ? total("Kept from earlier", String(kept)) : null,
    total("Retries", String(retries), why || (retries ? null : "none needed")),
    total("Fallbacks", String(fallbacks), retryReasons(worked, true)),
    refused ? total("Refused calls", String(refused), "need an approval · allow_commands", "warn") : null,
    total("Tokens in / out", fmtTokens(run.usage), cache),
    total("Cost", fmtCost(run.usage)),
    total("Avg per unit", ran.length ? fmtDuration(ran.reduce((n, u) => n + (u.duration_ms || 0), 0) / ran.length) : "—"));

  const entrants = run.kind === "compare" && !units.length && run.compare ? (run.compare.entries || []).length : null;
  const tabs = [["units", entrants != null ? `Results (${entrants})` : `Units (${units.length}${(run.current || []).length ? ` + ${run.current.length} running` : ""})`], ["timeline", "Timeline"], ["raw", "Raw JSON"]];
  const subtabs = h("div", { class: "subtabs", role: "tablist" }, tabs.map(([key, label]) =>
    h("button", { type: "button", role: "tab", "aria-selected": String(tab === key), onClick: () => ctx.setParams({ ...ctx.route.params, tab: key === "units" ? undefined : key }) }, label)));

  const body = tab === "raw"
    ? code(JSON.stringify(run, null, 2), { wrap: false, key: `${run.id}:raw` })
    : tab === "timeline" ? timeline(run, now)
    : h("div", {},
      run.kind === "compare" && run.compare ? compareTable(run.compare) : null,
      costByAgent(worked),
      (run.current || []).map((c) => liveUnit(c)),
      units.length || (run.current || []).length ? units.map((u, i) => unitCard(ctx, run, u, i))
        : run.kind === "compare" && run.compare ? null
          : h("div", { class: "card muted" }, status === "running" ? "Starting…" : run.error ? "The run stopped before any unit started." : "No units were recorded."));

  return h("div", {},
    h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/runs" }, "Runs"), h("span", { class: "sep", "aria-hidden": "true" }, "/"),
      run.parent ? [h("a", { href: `#/runs/${run.parent}` }, `chain · link ${(run.link || 0) + 1}`), h("span", { class: "sep", "aria-hidden": "true" }, "/")] : null,
      h("span", {}, run.flow || "—"), h("span", { class: "faint mono crumb-id" }, run.id)),
    chainContext(ctx, run), hero, liveNotes(run), totals, subtabs, body);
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
      h("div", {}, h("strong", {}, "Error"), " ", h("span", {}, withCode(headline(run.error, failed.length)))),
      failed.length ? h("ul", { class: "failed-units" }, failed.slice(0, 4).map((u) => h("li", {},
        h("span", { class: "mono" }, (u.targets && u.targets.length) ? u.targets.map(basename).join(", ") : run.flow),
        why(u) ? h("span", {}, " — ", withCode(why(u))) : null)),
      failed.length > 4 ? h("li", { class: "faint" }, `and ${failed.length - 4} more below`) : null) : null));
}

/** Text whose `backticked` parts (a check's command) are drawn as code. */
function withCode(text) {
  const parts = String(text || "").split("`");
  if (parts.length % 2 === 0) return String(text || ""); // an unpaired backtick: plain text
  return parts.map((part, i) => (i % 2 && part ? h("code", {}, part) : part));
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
    resume ? cmdLine(resume) : null);
}

/** Last three segments of a path ("…/docs/site/work"); the full path is in the title. */
function shortPath(p) {
  const parts = String(p).split(/[\\/]/).filter(Boolean);
  return parts.length > 3 ? `…/${parts.slice(-3).join("/")}` : p;
}

function fact(label, value) {
  return h("div", { class: "fact" }, h("span", { class: "label" }, label), h("div", { class: "v" }, value));
}

function total(label, value, sub, tone) {
  return h("div", { class: tone ? `is-${tone}` : null }, h("div", { class: "label" }, label), h("div", { class: "v" }, value), sub ? h("div", { class: "sub" }, sub) : null);
}

/** "2 after a failed check, 1 timed out": why the retries happened (each
 *  failed attempt that another attempt followed). */
function retryReasons(units, fallback = false) {
  const n = new Map();
  for (const u of units) {
    const as = u.attempts || [];
    as.forEach((a, i) => { if (!a.ok && !a.rechecked && i + 1 < as.length && (as[i + 1].brand !== a.brand) === fallback) n.set(a.failure || "failed", (n.get(a.failure || "failed") || 0) + 1); });
  }
  const why = [...n.entries()].sort((a, b) => b[1] - a[1]).map(([k, v]) => `${v} ${k}`).join(" · ");
  return why ? `after ${why}` : null;
}

/** Cost per agent across the attempts, when more than one agent spent. */
function costByAgent(units) {
  const by = new Map();
  for (const u of units) for (const a of u.attempts || []) {
    for (const st of a.steps || []) if (st.usage && st.usage.cost_usd != null) by.set(a.brand, (by.get(a.brand) || 0) + st.usage.cost_usd);
  }
  if (by.size < 2) return null;
  const total = [...by.values()].reduce((x, y) => x + y, 0);
  return h("section", { class: "section card side-card" },
    h("div", { class: "section-head" }, h("div", {}, h("h2", {}, icon("agents", { size: 17, class: "ic-lead" }), "Cost by agent"),
      h("p", { class: "section-sub" }, "each agent's own attempts, retries and fallbacks included"))),
    hbars([...by.entries()].sort((a, b) => b[1] - a[1]).map(([b, v]) => ({ label: b, value: v, text: `${money(v)} · ${Math.round((100 * v) / (total || 1))}%` }))));
}

function chipsFromMeta(m) {
  const chips = [];
  if (m.each && m.batch > 1) chips.push(badge(`batches of ${m.batch} files`, "accent", "--batch: each agent got up to this many files"));
  else if (m.each) chips.push(badge("one run per file"));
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
  // Failed units open by default, and so do retried ones in a short run:
  // what went wrong, and why it was tried again, is the interesting part.
  const tried = (u.attempts || []).length > 1 && (run.units || []).length <= 10;
  const open = ctx.state.expanded.has(key) || ((!u.ok || tried) && !ctx.state.collapsed.has(key));
  const details = h("details", { class: `card unit${u.reused ? " is-kept" : ""}`, open: open || null });
  details.addEventListener("toggle", () => {
    if (details.open) { ctx.state.expanded.add(key); ctx.state.collapsed.delete(key); } else { ctx.state.expanded.delete(key); ctx.state.collapsed.add(key); }
  });
  const batch = (run.meta || {}).batch > 1 && (u.targets || []).length > 1;
  const label = batch ? `Batch ${(u.index ?? i) + 1} · ${plural(u.targets.length, "file")}`
    : (u.targets && u.targets.length) ? u.targets.map(basename).join(", ") : run.flow;
  const first = u.attempts && u.attempts[0];
  const rescued = u.ok && first && u.brand !== first.brand;
  const rechecked = (u.attempts || []).some((a) => a.rechecked);
  // A kept unit's time and cost belong to the run it came from.
  const from = run.resumed_from || "an earlier run";
  details.append(
    h("summary", {},
      pill(u.ok ? "done" : "error"),
      h("div", { class: "u-title" }, h("strong", { title: (u.targets || []).join("\n") }, label),
        batch ? h("span", { class: "u-files mono" }, u.targets.map(basename).join(", ")) : null,
        h("span", { class: "chips" },
          u.reused ? badge(`kept from ${from}`, "kept", "It succeeded in the run this one resumed: not run (or paid for) again") : null,
          rechecked ? badge("rechecked, no agent", "info", "auto resume --recheck: its files were checked as they were, no agent ran") : null,
          u.brand ? badge(u.brand) : null, rescued ? badge(`rescued by ${u.brand}`, "warn") : null,
          (u.attempts || []).length > 1 ? badge(plural(u.attempts.length, "attempt")) : null)),
      u.reused ? h("div", { class: "u-meta" }, h("span", { title: `${fmtDuration(u.duration_ms)} · ${fmtCost(u.usage)} in ${from}` }, "counted in the earlier run"))
        : h("div", { class: "u-meta" }, h("span", {}, fmtDuration(u.duration_ms)), h("span", {}, fmtTokens(u.usage)), h("span", {}, fmtCost(u.usage)))),
    h("div", { class: "unit-body" }, (u.attempts || []).length ? u.attempts.map((a, j) => attempt(a, run, `${key}:${j}`, u.attempts[j - 1]))
      : h("p", { class: "faint" }, "No attempts recorded.")));
  return details;
}

function attempt(a, run, key, prev) {
  // Why this try happened: the one before it failed (a retry of the same
  // agent, or a fallback agent taking over).
  const after = prev && !prev.ok ? (prev.failure || "a failure") : null;
  const kind = a.rechecked ? badge("rechecked, no agent", "info", "auto resume --recheck: the files were checked as they were")
    : a.attempt > 1 ? badge(`retry ${a.attempt - 1}${after ? ` · after ${after}` : ""}`, "warn")
      : prev && prev.brand !== a.brand ? badge(`fallback${after ? ` · after ${after}` : ""}`, "warn", `${a.brand} took over from ${prev.brand}`) : null;
  return h("div", { class: `attempt ${a.ok ? "ok" : "fail"}` },
    h("div", { class: "attempt-head" },
      a.rechecked ? h("strong", {}, "recheck") : [h("strong", {}, a.brand), badge(`attempt ${a.attempt}`)], kind,
      a.ok ? badge("ok", "ok") : badge(a.failure ? `failed · ${a.failure}` : "failed", "err"),
      h("span", { class: "muted num" }, fmtDuration(a.duration_ms))),
    a.error ? code(a.error, { error: true, wrap: true, key: `${key}:err` }) : null,
    (a.read_only_changed || []).length ? h("div", { class: "alert warn ro-changed" }, icon("lock", { size: 16 }),
      h("div", { class: "alert-body" }, h("strong", {}, `Changed ${plural(a.read_only_changed.length, "file")} in a read-only folder`),
        h("span", { class: "muted" }, " — not retried, and no fallback agent ran"),
        h("ul", { class: "mono ro-list" }, a.read_only_changed.slice(0, 12).map((f) => h("li", {}, f)),
          a.read_only_changed.length > 12 ? h("li", { class: "faint" }, `and ${a.read_only_changed.length - 12} more`) : null))) : null,
    (a.steps || []).map((s, k) => h("div", { class: "step" },
      h("div", { class: "step-head" },
        h("strong", {}, s.label), s.stopped_for_note ? badge("stopped for a note", "info", "auto note --hard stopped the agent here; the step went on with the note")
          : s.ok ? badge("ok", "ok") : badge("failed", "err"),
        s.timed_out ? badge("timed out", "warn") : null,
        s.denied && s.denied.length ? badge(`refused ${s.denied.length}`, "warn", `Refused for want of an approval:\n${s.denied.join("\n")}`) : null,
        s.exit_code != null ? h("span", {}, `exit ${s.exit_code}`) : null,
        h("span", {}, fmtDuration(s.duration_ms)), s.usage ? h("span", {}, `${fmtTokens(s.usage)} · ${fmtCost(s.usage)}`) : null,
        s.usage && fmtCache(s.usage) ? h("span", { class: "cache-chip", title: `Prompt cache: ${compact(s.usage.cache_read_tokens || 0)} read, ${compact(s.usage.cache_write_tokens || 0)} written` }, icon("cache", { size: 12 }), fmtCache(s.usage)) : null,
        s.session_cost_usd != null ? h("span", { class: "faint", title: "The agent reported the whole conversation's cost; only what this step added is counted" }, `conversation total ${fmtCost({ cost_usd: s.session_cost_usd })}`) : null,
        s.model ? h("span", { class: "faint" }, s.model) : null,
        s.stopped_for_cost ? badge("stopped at the cost cap", "warn") : null,
        s.resume ? conversation(s) : null),
      s.output != null ? [code(s.output, { wrap: true, key: `${key}:${k}:out` }), s.output_truncated ? h("p", { class: "muted" }, "Output truncated — download the JSON for all of it.") : null]
        : h("p", { class: "faint" }, run.source === "ui" || run.units_total === 1
          ? "Output streamed to the terminal (this run predates output capture)." : "No output captured."),
      s.error ? code(s.error, { error: true, wrap: true, key: `${key}:${k}:err` }) : null)),
    a.check ? checkBlock(a.check, key) : null);
}

/** A check's result. A long failing output keeps only its end: its size,
 *  the first line that reported a failure, and where the whole log is. */
function checkBlock(c, key) {
  const size = c.size ? `${sizeText(c.size.bytes)} in ${c.size.lines.toLocaleString()} lines` : null;
  return h("div", { class: "step" },
    h("div", { class: "step-head" }, h("strong", {}, "check"), h("code", {}, c.command),
      c.ok ? badge("passed", "ok") : badge("failed", "err"), c.exit_code != null ? h("span", {}, `exit ${c.exit_code}`) : null,
      size ? h("span", { title: "The whole output's size; the end of it is shown below" }, size) : null),
    c.first_failure ? h("div", { class: "first-failure" }, h("span", { class: "label" }, "First failure"), h("code", {}, c.first_failure)) : null,
    c.output ? code(c.output, { error: !c.ok, wrap: true, key: `${key}:check` }) : null,
    c.log ? h("div", { class: "check-log" }, icon("file", { size: 14 }), h("span", { class: "muted" }, size ? "Only the end is kept here. The whole output:" : "The whole output:"),
      h("code", { title: c.log }, c.log), copyButton(c.log, "Copy path"),
      h("span", { class: "faint" }, "the retry was told all three")) : null);
}

function sizeText(b) {
  return b < 1024 ? `${b} bytes` : b < 1024 * 1024 ? `${Math.ceil(b / 1024)} KB` : `${(b / 1048576).toFixed(1)} MB`;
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
    // Kept units ran in the earlier run, outside this run's time span.
    ...(run.units || []).filter((u) => u.started_at && !u.reused).map((u) => ({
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
    h("td", {}, h("strong", {}, e.brand), cmp.best === e.brand ? [" ", badge("◆ best", "accent")] : null),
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
      h("thead", {}, h("tr", {}, ["Agent", "Result", "Score", "Time", "Tokens", "Cost", "Changes", "Check", "Why"].map((x) => h("th", { scope: "col" }, x)))),
      h("tbody", {}, rows)),
    cmp.dir ? h("p", { class: "muted table-note" }, `Results kept in ${cmp.dir}`) : null);
}
