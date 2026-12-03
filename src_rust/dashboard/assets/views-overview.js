// Overview: headline numbers, live runs, the 14-day activity (runs or
// spend), chains that need a resume, agent handovers, tags, recent runs
// and what needs attention (failures, stuck handovers).
// Counting rules live in metrics.js: top-level runs for counts, flow runs
// for spend.

import {
  h, pill, badge, progress, kpi, meter, since, stackedBars, valueBars, fmtDuration, fmtCost,
  compact, plural, basename, copyButton, tagChips,
} from "./ui.js";
import {
  DAY, isChain, isTop, runDuration, median, sumUsage, tagStats, lastDays, costLimitMessage,
} from "./metrics.js";
import { chainRail, chainState, resumeCommand } from "./views-chain.js";
import { runsTable, pageHead, firstRun } from "./views-list.js";
import { handoversCard, handoverAttentionItem, needingAttention } from "./views-handover.js";

export function overview(ctx) {
  const all = ctx.data.runs, now = ctx.data.now;
  if (!all.length) {
    const hoCard = handoversCard(ctx);
    return h("div", {}, pageHead("Overview", "Every auto run on this computer — live.", null, "Dashboard"),
      hoCard ? h("section", { class: "section duo is-single" }, hoCard) : null, firstRun());
  }
  // A chain and its links are one run; spend is counted where it happened
  // (the flow runs), never again on the chain that sums them.
  const runs = all.filter(isTop);
  const week = runs.filter((r) => r.started_at >= now - 7 * DAY);
  const finished = week.filter((r) => r.status !== "running");
  const ok = finished.filter((r) => r.status === "done").length;
  const running = runs.filter((r) => r.status === "running");
  const usage = sumUsage(all.filter((r) => !isChain(r) && r.started_at >= now - 7 * DAY).map((r) => r.usage));
  const med = median(finished.map((r) => runDuration(r, now)));

  const failedWeek = finished.filter((r) => r.status === "error").length;
  const tokens = usage.input_tokens == null && usage.output_tokens == null ? "—"
    : [compact(usage.input_tokens), h("span", { class: "suffix" }, " in")];
  const kpis = h("div", { class: "grid grid-kpi" },
    kpi("Running now", String(running.length), running.length ? plural(running.reduce((n, r) => n + (r.current || []).length, 0), "unit") + " in progress" : "all quiet", running.length > 0),
    kpi("Runs · 7 days", String(week.length), `${plural(runs.length, "run")} in history`),
    kpi("Success · 7 days", finished.length ? [String(Math.round((100 * ok) / finished.length)), h("span", { class: "suffix" }, "%")] : "—", `${ok} of ${finished.length} finished`, false,
      finished.length ? meter([["ok", ok], ["err", failedWeek], ["warn", finished.length - ok - failedWeek]], `${ok} done, ${failedWeek} error, ${finished.length - ok - failedWeek} interrupted`) : null),
    kpi("Spend · 7 days", fmtCost(usage), "captured runs only"),
    kpi("Tokens · 7 days", tokens, usage.output_tokens == null ? "in / out" : `${compact(usage.output_tokens)} out`),
    kpi("Median duration", med == null ? "—" : fmtDuration(med), "finished runs, 7 days"));

  const live = h("section", { class: "section" },
    h("div", { class: "section-head" }, h("h2", {}, "Running now"), running.length ? h("span", { class: "live-tag" }, h("span", { class: "live-dot", "aria-hidden": "true" }), `${running.length} live`) : null),
    running.length
      ? h("div", { class: "grid grid-cards" }, running.map((r) => runningCard(ctx, r)))
      : h("div", { class: "card quiet" }, h("span", { class: "quiet-dot", "aria-hidden": "true" }),
        h("span", {}, "Nothing on the road right now. Start a flow and it appears here within seconds.")));

  const side = [chainsCard(ctx, runs, now), handoversCard(ctx), tagsCard(all, now)].filter(Boolean);
  // A broken chain that was resumed is taken care of: its resume shows instead.
  const attention = runs.filter((r) => (r.status === "error" || r.status === "interrupted") && !r.resumed_by).slice(0, 5);
  const hoAttention = needingAttention(ctx).slice(0, 3);
  const split = h("section", { class: "section split" },
    h("div", {},
      h("div", { class: "section-head" }, h("h2", {}, "Recent runs"), h("a", { href: "#/runs" }, "View all runs →")),
      runsTable(ctx, runs.slice(0, 8), { compact: true, selectedId: ctx.state.selId })),
    h("div", {},
      h("div", { class: "section-head" }, h("h2", {}, "Needs attention"), attention.length ? h("a", { href: "#/runs?status=error" }, "All errors →")
        : hoAttention.length ? h("a", { href: "#/handovers?attention=1" }, "All handovers →") : null),

      h("div", { class: "card attention" }, attention.length || hoAttention.length
        ? h("ul", { class: "list" }, hoAttention.map(handoverAttentionItem), attention.map((r) => attentionItem(r)))
        : h("div", { class: "all-clear" }, h("span", { class: "ok-mark", "aria-hidden": "true" }, "✓"), h("p", {}, "No failures. Smooth roads.")))));

  return h("div", {}, pageHead("Overview", "Every auto run on this computer — live.", null, "Dashboard"), kpis, live,
    activity(ctx, all, runs, now),
    side.length ? h("section", { class: `section duo${side.length === 1 ? " is-single" : ""}` }, side) : null,
    split);
}

function attentionItem(r) {
  const capped = costLimitMessage(r);
  return h("li", { class: `is-${r.status}` },
    h("div", { class: "main" },
      h("div", { class: "line" }, h("a", { href: `#/runs/${r.id}` }, h("strong", {}, r.flow || "—")), h("span", { class: "faint" }, since(r.started_at)),
        isChain(r) ? chainRail(r) : null,
        capped ? badge("cost cap", "warn", capped) : null),
      h("span", { class: "err-line", title: r.error || "" }, r.error || "interrupted before it finished")),
    pill(r.status));
}

// ---------- activity: runs or spend per day ----------

function activity(ctx, all, runs, now) {
  const mode = ctx.state.chart === "spend" ? "spend" : "runs";
  const days = lastDays(now, 14);
  let chart, sub, legend;
  if (mode === "runs") {
    const rows = days.map((d) => {
      const inDay = runs.filter((r) => r.started_at >= d.start && r.started_at < d.end);
      return {
        ...d,
        done: inDay.filter((r) => r.status === "done").length,
        error: inDay.filter((r) => r.status === "error").length,
        interrupted: inDay.filter((r) => r.status === "interrupted").length,
      };
    });
    const total = rows.reduce((n, d) => n + d.done + d.error + d.interrupted, 0);
    const bad = rows.reduce((n, d) => n + d.error + d.interrupted, 0);
    chart = stackedBars(rows);
    sub = `Last 14 days · ${plural(total, "run")}${bad ? ` · ${bad} not done` : ""}`;
    legend = h("div", { class: "legend" }, h("span", {}, h("i", { class: "l-done" }), "Done"),
      h("span", {}, h("i", { class: "l-error" }), "Error"), h("span", {}, h("i", { class: "l-interrupted" }), "Interrupted"));
  } else {
    const flowRuns = all.filter((r) => !isChain(r));
    const rows = days.map((d) => {
      const u = sumUsage(flowRuns.filter((r) => r.started_at >= d.start && r.started_at < d.end).map((r) => r.usage));
      return { ...d, value: u.cost_usd };
    });
    const total = rows.reduce((n, d) => n + (d.value || 0), 0);
    const any = rows.some((d) => d.value != null);
    const money = (v) => (v >= 100 ? `$${Math.round(v)}` : v >= 10 ? `$${v.toFixed(1)}` : `$${v.toFixed(2)}`);
    chart = valueBars(rows, { fmt: money, what: "spent", aria: "Spend per day for the last 14 days" });
    sub = any ? `Last 14 days · $${total.toFixed(2)} reported by the agents` : "Last 14 days · no agent reported a cost";
    legend = h("div", { class: "legend" }, h("span", {}, h("i", { class: "l-spend" }), "Spend (USD, as reported)"));
  }
  const toggle = h("div", { class: "segmented", role: "group", "aria-label": "Chart" },
    [["runs", "Runs"], ["spend", "Spend"]].map(([key, label]) => h("button", {
      type: "button", "aria-pressed": String(mode === key),
      onClick: () => { ctx.state.chart = key; ctx.rerender(); },
    }, label)));
  return h("section", { class: "section card chart-card" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Activity"), h("p", { class: "section-sub" }, sub)),
      h("div", { class: "chart-tools" }, legend, toggle)),
    chart);
}

// ---------- chains ----------

function chainsCard(ctx, runs, now) {
  const chains = runs.filter(isChain);
  if (!chains.length) return null;
  const week = chains.filter((r) => r.started_at >= now - 7 * DAY);
  const tally = { done: 0, error: 0, interrupted: 0, running: 0 };
  for (const r of week) if (r.status in tally) tally[r.status] += 1;
  const resumed = week.filter((r) => r.status !== "done" && r.resumed_by).length;
  const waiting = chains.filter((r) => resumeCommand(r));
  const stat = (key, label, n, cls, note) => h("a", { class: `chain-stat is-${cls}`, href: `#/runs?kind=chain&range=7d${key ? `&status=${key}` : ""}` },
    h("span", { class: "chain-stat-n num" }, String(n)), h("span", { class: "chain-stat-l" }, label), note ? h("span", { class: "faint chain-stat-note" }, note) : null);

  return h("article", { class: "card side-card chains-card" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Chains"), h("p", { class: "section-sub" }, `Last 7 days · ${plural(week.length, "chain")}`)),
      h("a", { href: "#/runs?kind=chain" }, "All chains →")),
    h("div", { class: "chain-stats" },
      stat("done", "complete", tally.done, "ok"),
      stat("error", "broken", tally.error, "err", resumed ? `${resumed} resumed` : null),
      stat("interrupted", "interrupted", tally.interrupted, "warn"),
      stat("running", "running", tally.running, "run")),
    week.length ? meter([["ok", tally.done], ["err", tally.error], ["warn", tally.interrupted]], `${tally.done} complete, ${tally.error} broken, ${tally.interrupted} interrupted`) : null,
    h("div", { class: "side-sub" },
      h("span", { class: "label" }, "Waiting for a resume"),
      waiting.length ? h("span", { class: "faint" }, plural(waiting.length, "chain")) : null),
    waiting.length
      ? h("ul", { class: "list resume-list" }, waiting.slice(0, 3).map((r) => {
        const cmd = resumeCommand(r);
        return h("li", {},
          h("div", { class: "main" },
            h("div", { class: "line" }, h("a", { href: `#/runs/${r.id}` }, h("strong", {}, r.flow || "—")), chainRail(r),
              h("span", { class: "faint" }, chainState(r), " · ", since(r.started_at))),
            h("div", { class: "cmd mini" }, h("span", { class: "prompt" }, "$"), h("code", {}, cmd), copyButton(cmd, "Copy"))));
      }))
      : h("div", { class: "all-clear" }, h("span", { class: "ok-mark", "aria-hidden": "true" }, "✓"),
        h("p", {}, tally.error || chains.some((r) => r.status === "error") ? "Every broken chain has been resumed." : "No broken chains.")),
    waiting.length > 3 ? h("a", { class: "side-more", href: "#/runs?kind=chain&status=error" }, `${waiting.length - 3} more →`) : null);
}

// ---------- tags ----------

function tagsCard(all, now) {
  if (!all.some((r) => Array.isArray(r.tags) && r.tags.length)) return null;
  const stats = tagStats(all, now - 7 * DAY);
  const shown = stats.slice(0, 8);
  const max = Math.max(1, ...shown.map((s) => s.runs));
  return h("article", { class: "card side-card tags-card" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Tags"), h("p", { class: "section-sub" }, `Last 7 days · ${plural(stats.length, "tag")} in use`)),
      h("span", { class: "faint" }, "runs · success · spend")),
    shown.length
      ? h("ul", { class: "tag-table" }, shown.map((s) => h("li", {},
        h("a", { href: `#/runs?tag=${encodeURIComponent(s.tag)}&range=7d`, "aria-label": `${s.tag}: ${plural(s.runs, "run")}, ${s.finished ? `${Math.round((100 * s.ok) / s.finished)}% success` : "none finished"}, ${fmtCost(s.usage)} spent — show these runs` },
          h("span", { class: "tag-name" }, h("span", { class: "tag-mark", "aria-hidden": "true" }, "#"), s.tag),
          h("span", { class: "tag-bar", "aria-hidden": "true" }, h("span", { css: { width: `${(100 * s.runs) / max}%` } })),
          h("span", { class: "num tag-runs" }, String(s.runs)),
          h("span", { class: `num tag-ok${s.finished && s.ok < s.finished ? " is-bad" : ""}` }, s.finished ? `${Math.round((100 * s.ok) / s.finished)}%` : "—"),
          h("span", { class: "num tag-cost" }, fmtCost(s.usage))))))
      : h("p", { class: "muted" }, "No tagged runs in the last 7 days."),
    stats.length > shown.length ? h("p", { class: "faint side-more" }, `+${stats.length - shown.length} more in Runs → filter by tag`) : null);
}

// ---------- running cards ----------

function runningCard(ctx, run) {
  const chain = isChain(run);
  // A chain's units in flight are its running link's.
  const live = chain ? ctx.data.runs.find((r) => r.parent === run.id && r.status === "running") : run;
  const current = ((live && live.current) || []).slice(0, 6);
  const done = run.units_done || 0, total = run.units_total || 0;
  let eta = null;
  // A resume starts with the units it kept already done: they took no time here.
  const kept = (!chain && run.meta && run.meta.resume && run.meta.resume.kept) || 0;
  if (!chain && done > kept && total > done) {
    // Wall-clock time per finished unit already reflects parallel jobs.
    const per = (ctx.data.now - run.started_at) / (done - kept);
    eta = per * (total - done);
  }
  const linkNow = chain ? (run.chain || []).findIndex((l) => l.status === "running") : -1;
  return h("a", { class: "card hoverable run-card", href: `#/runs/${run.id}` },
    h("div", { class: "row" },
      h("div", { class: "rc-name" }, h("span", { class: "title" }, run.flow || "—"),
        run.description ? h("span", { class: "rc-desc" }, run.description) : null),
      h("span", { class: "chips" }, chain ? badge("chain", "accent") : badge(run.source || "cli"), pill("running"))),
    h("div", { class: "rc-gauge" },
      h("div", { class: "rc-units" }, h("span", { class: "big num" }, String(done)), h("span", { class: "of num" }, `/ ${total || "?"}`),
        h("span", { class: "rc-cap" }, chain ? `links · ${run.units_ok || 0} ok` : `units · ${run.units_ok || 0} ok`)),
      h("div", { class: "rc-time" }, h("span", { class: "big num" }, since(run.started_at, "elapsed")),
        h("span", { class: "rc-cap" }, eta ? `~${fmtDuration(eta)} left (estimate)` : "elapsed"))),
    chain ? h("div", { class: "rc-rail" }, chainRail(run),
      linkNow >= 0 ? h("span", { class: "muted" }, `link ${linkNow + 1}: `, h("strong", {}, run.chain[linkNow].flow)) : null) : progress(run, true),
    current.length ? h("div", { class: "chips" }, current.map((u) => h("span", { class: "unit-chip" },
      h("span", { class: "spin", "aria-hidden": "true" }), basename(u.label),
      u.brand ? h("span", { class: "faint" }, ` · ${u.brand}${u.attempt > 1 ? ` (attempt ${u.attempt})` : ""}`) : null,
      " · ", since(u.started_at, "elapsed")))) : null,
    tagChips(run.tags, { max: 4, static: true }));
}
