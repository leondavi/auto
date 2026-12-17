// Chains: the link rail shown in run lists, and the chain page — a pipeline
// of its links (what each handed to the next, the conversation they shared,
// the findings that travelled), where the chain broke and how to resume it.
// A flow that failed is marked on its *node*; a handover that was refused
// (missing/empty files, a failing link check) on the *connector* after it.

import {
  h, pill, badge, since, copyButton, cmdLine, code, fmtDuration, fmtCost, fmtTokens, fmtCache, fmtAbs, basename, plural, tagChips, copy,
  money, hbars,
} from "./ui.js";
import { isChain, isTop, costLimitMessage, tagsOf, chainTraits } from "./metrics.js";
import { icon } from "./icons.js";
import { katTrack, packetChip, openPacket, crossing, hasFindings, packetFromRoute } from "./views-kat.js";

const LABEL = {
  ok: "ok", failed: "flow failed", broken: "handover refused", skipped: "not run",
  pending: "waiting", running: "running", reused: "reused",
};

export { isChain, isTop };

/** A link's state as shown: a chain that stopped reporting leaves its
 *  unfinished links "not run"; links carried over by a resume are "reused". */
export function linkState(run, l) {
  if (l.reused) return "reused";
  if (run.status !== "running" && (l.status === "running" || l.status === "pending")) return "skipped";
  return l.status || "pending";
}

/** The 1-based link the chain broke at, if it did. */
export function brokenAt(run) {
  const i = (run.chain || []).findIndex((l) => l.status === "failed" || l.status === "broken");
  return i < 0 ? null : i + 1;
}

/** "complete", "broken at 2/3", "running", "interrupted". */
export function chainState(run) {
  const n = (run.chain || []).length;
  const at = brokenAt(run);
  if (run.status === "running") return "running";
  if (at) return `broken at ${at}/${n}`;
  return run.status === "done" ? "complete" : run.status;
}

/** ●─●─✗─○ */
export function chainRail(run) {
  const links = run.chain || [];
  const parts = [];
  links.forEach((l, i) => {
    if (i) {
      const prev = linkState(run, links[i - 1]);
      parts.push(h("i", { class: `rail-line${prev === "broken" ? " is-broken" : prev === "ok" || prev === "reused" ? " is-ok" : ""}${l.continued ? " is-thread" : ""}` }));
    }
    const s = linkState(run, l);
    parts.push(h("i", { class: `rail-node is-${s}`, title: `${i + 1}. ${l.flow}: ${LABEL[s] || s}` }));
    // The last link's own result can be refused too: a broken stub after it.
    if (i === links.length - 1 && s === "broken") parts.push(h("i", { class: "rail-line is-broken is-tail" }));
  });
  return h("span", { class: "rail", role: "img", "aria-label": `chain of ${plural(links.length, "link")}: ${chainState(run)}` }, parts);
}

/** The command that continues a broken or interrupted chain, if any. */
export function resumeCommand(run) {
  if (!isChain(run) || run.status === "running" || run.status === "done" || run.resumed_by) return null;
  return `auto resume ${run.id}`;
}

/** The command that continues a failed or interrupted flow run, if any:
 *  not a chain's link (its chain is resumed), not a handover's run (`auto
 *  takeover` continues those), not a comparison, not resumed already. */
export function flowResumeCommand(run) {
  if ((run.kind || "flow") !== "flow" || run.parent || run.resumed_by) return null;
  if (run.status !== "error" && run.status !== "interrupted") return null;
  if (tagsOf(run).some((t) => t.startsWith("handover:"))) return null;
  return `auto resume ${run.id}`;
}

/** A link to another run, or its id as plain text when history no longer
 *  has it (auto keeps the newest 500 runs). `runs`: the run summaries. */
export function runLink(runs, id, text) {
  if ((runs || []).some((r) => r.id === id)) return h("a", { href: `#/runs/${id}` }, text || id);
  return h("span", { class: "mono", title: `Run ${id} is no longer in history (auto keeps the newest 500 runs)` }, id);
}

// ---------- cost caps ----------

/** "$0.80 of $0.50" with a gauge, for a run started with --max-cost. The
 *  record keeps the cap it started with; one raised at the prompt isn't
 *  recorded, so the gauge can read over 100%. */
export function capGauge(run) {
  const m = run.meta || {};
  if (m.max_cost == null) return null;
  const cap = Number(m.max_cost);
  const spent = run.usage && run.usage.cost_usd;
  const money = (v) => `$${Number(v).toFixed(2)}`;
  const pct = spent != null && cap > 0 ? (100 * spent) / cap : null;
  const level = pct == null ? "" : pct >= 100 ? " is-over" : pct >= 80 ? " is-near" : "";
  return h("div", { class: `cap${level}`, title: m.raise_cost != null ? `Raises by ${money(m.raise_cost)} when asked (--raise-cost)` : null },
    h("span", { class: "cap-text" }, spent != null
      ? [money(spent), h("span", { class: "faint" }, ` of ${money(cap)}`)]
      : [h("span", { class: "faint" }, "cap "), money(cap)]),
    pct != null
      ? h("span", { class: "cap-bar", role: "img", "aria-label": `${Math.round(pct)}% of the cost cap spent` },
        h("span", { css: { width: `${Math.min(100, pct)}%` } }))
      : h("span", { class: "faint cap-note" }, "spend not reported"));
}

/** The callout for a run its cost cap stopped, with the way forward. */
export function capCallout(run, rerun, parent) {
  const msg = costLimitMessage(run);
  if (!msg) return null;
  // A link is continued through its chain (`parent`: the chain's summary).
  const owner = run.parent ? parent : run;
  const chain = isChain(run) || !!run.parent;
  // A flow run `auto resume` takes is continued too, keeping its units.
  const resumable = chain ? !!owner && !owner.resumed_by : !!flowResumeCommand(run);
  // `rerun`: the run's command, or [it without --max-cost, its "-- …" tail].
  const [head, tail] = Array.isArray(rerun) ? rerun : [String(rerun || "").replace(/ --max-cost \S+/, ""), ""];
  // Pre-filled up to the amount: paste it, type the new cap, run.
  const next = resumable ? `auto resume ${owner.id} --max-cost `
    : chain || run.resumed_by ? null : `${head} --max-cost `;
  const detail = msg.replace(/^cost limit reached:?\s*/i, "").replace(/\s*\(--max-cost\)$/, "");
  return h("div", { class: "callout cap-callout", role: "note" },
    h("span", { class: "callout-mark", "aria-hidden": "true" }, "$"),
    h("div", { class: "callout-body" },
      h("strong", {}, isChain(run) && brokenAt(run) ? `Stopped by its cost cap at link ${brokenAt(run)} (${run.chain[brokenAt(run) - 1].flow})` : "Stopped by its cost cap"),
      h("p", {}, detail ? `${detail[0].toUpperCase()}${detail.slice(1)}.` : msg),
      next ? [
        h("p", { class: "faint" }, !resumable ? "Run it again with a higher cap:"
          : chain ? "Continue where it stopped with a higher cap — finished links are kept:"
            : "Continue where it stopped with a higher cap — units that succeeded are kept:"),
        h("div", { class: "cmd" }, h("span", { class: "prompt" }, "$"),
          h("code", {}, next, h("span", { class: "placeholder" }, "USD"), resumable ? null : tail),
          h("button", {
            class: "btn small ghost", type: "button", "aria-label": "Copy the command with a higher cost cap",
            // Arguments for the agent (after `--`) come last: copy USD to replace.
            onClick: () => (!resumable && tail ? copy(`${next}USD${tail}`, "Copied — replace USD with the new cap, then run it")
              : copy(next, "Copied — type the new cap, then run it")),
          }, "Copy")),
      ] : h("p", { class: "faint" }, owner === run ? "It has been resumed since — follow the link above."
        : owner ? "Its chain has been resumed since — open the chain above." : "Resume its chain with a higher cap.")));
}

function files(list) {
  const names = (list || []).map(basename);
  if (!names.length) return "no files";
  return names.length > 3 ? `${names.slice(0, 3).join(", ")} +${names.length - 3}` : names.join(", ");
}

/** Notes added while the run ran (`auto note`), read-only: each one's
 *  level, status, and where and how it reached an agent. */
export function liveNotes(run) {
  const notes = run.live_notes || [];
  if (!notes.length) return null;
  const tone = { delivered: "ok", waiting: "warn", "not delivered": "err" };
  const where = (d) => `${d.link != null ? `link ${d.link + 1}, ` : ""}unit ${d.unit + 1}: ${d.how}`;
  return h("section", { class: "section live-notes", "aria-label": "Live notes" },
    h("div", { class: "section-head" }, h("h2", {}, icon("info", { size: 17, class: "ic-lead ic-info" }), "Live notes"), h("span", { class: "faint" }, "added with auto note while it ran")),
    h("ul", { class: "live-notes-list" }, notes.map((n) => h("li", { class: "card live-note" },
      h("div", { class: "chips" }, h("strong", {}, `#${n.id}`), badge(n.level, "info"), badge(n.status, tone[n.status] || ""),
        n.file ? badge(basename(n.file), "", n.file) : null, n.from_agent ? badge("from an agent", "warn") : null,
        h("span", { class: "faint" }, since(n.added_at))),
      h("p", { class: "note-text" }, n.text),
      (n.deliveries || []).length ? h("p", { class: "note-went muted" }, n.deliveries.map(where).join(" · ")) : null))));
}

// ---------- the pipeline ----------
//
// One node per link, an edge between each pair: the files handed over,
// the link's check, and the findings (KAT) packets crossing it. Links that
// continued the previous link's conversation share one thread under them.
// Horizontal on wide screens, stacked on narrow ones. Arrow keys move
// between nodes; Enter or a click shows the link's details below.

/** The link whose details show when none is picked: the running one,
 *  else the one that broke, else the first. */
function defaultLink(run) {
  const links = run.chain || [];
  const running = links.findIndex((l) => linkState(run, l) === "running");
  if (running >= 0) return running;
  const at = brokenAt(run);
  return at ? at - 1 : 0;
}

function selectedLink(ctx, run) {
  const n = Number(ctx.route.params.link);
  return Number.isInteger(n) && n >= 1 && n <= (run.chain || []).length ? n - 1 : defaultLink(run);
}

/** Link summaries (agent, model) from the link's own run, when listed. */
function linkRun(ctx, l) {
  return l.run_id ? ctx.data.runs.find((r) => r.id === l.run_id) : null;
}

function pipeline(ctx, run, sel) {
  const links = run.chain || [];
  // Animate the nodes in once per chain page, never on the live re-renders.
  const intro = !ctx.state.intro.has(run.id);
  ctx.state.intro.add(run.id);
  const resumeAt = run.resumed_from ? links.findIndex((l) => !l.reused) : -1;
  const pick = (i) => ctx.setParams({ ...ctx.route.params, link: String(i + 1) });
  const parts = [];
  links.forEach((l, i) => {
    const s = linkState(run, l);
    const lr = linkRun(ctx, l);
    const brand = (lr && lr.brand) || l.brand;
    const model = l.model || (lr && lr.meta && lr.meta.model);
    const next = links[i + 1];
    const thread = [l.continued ? "thr-in" : "", next && next.continued ? "thr-out" : ""].filter(Boolean).join(" ");
    parts.push(h("button", {
      class: `pl-node is-${s}${i === sel ? " is-sel" : ""}${thread ? ` ${thread}` : ""}${i === resumeAt ? " is-resume-start" : ""}`,
      type: "button", id: `pl-node-${i}`, dataset: { link: String(i) }, tabindex: i === sel ? "0" : "-1",
      css: intro ? { "--d": `${i * 70}ms` } : null,
      "aria-pressed": String(i === sel),
      "aria-label": `Link ${i + 1} of ${links.length}: ${l.flow}, ${LABEL[s] || s}${brand ? `, ${brand}` : ""}${l.continued ? ", continues the previous conversation" : ""}`,
      title: [`${i + 1}. ${l.flow}: ${LABEL[s] || s}`, brand && `agent ${brand}${model ? ` · ${model}` : ""}`,
        l.continued && "continued the previous link's conversation", (l.problems || [])[0]].filter(Boolean).join("\n"),
      onClick: () => pick(i),
      onKeydown: (e) => {
        const dir = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
        if (dir == null) return;
        const to = document.getElementById(`pl-node-${Math.max(0, Math.min(links.length - 1, i + dir))}`);
        if (to) { to.focus(); e.preventDefault(); e.stopPropagation(); }
      },
    },
      i === resumeAt ? h("span", { class: "pl-flag" }, icon("flag", { size: 12 }), "resumed here") : null,
      h("span", { class: "pl-top" }, h("span", { class: "pl-num num" }, String(i + 1)), h("span", { class: `pl-state is-${s}` }, s === "running" ? h("span", { class: "spin", "aria-hidden": "true" }) : null, LABEL[s] || s)),
      h("span", { class: "pl-name" }, l.flow),
      h("span", { class: "pl-agent" }, brand ? [icon("agents", { size: 12 }), brand] : h("span", { class: "faint" }, "agent —"), model ? h("span", { class: "faint" }, ` · ${model}`) : null),
      h("span", { class: "pl-figs num" }, s === "reused" ? "kept from the earlier run"
        : s === "running" && lr ? [since(lr.started_at, "elapsed"), " · ", fmtCost(lr.usage)]
          : s === "skipped" || s === "pending" ? "—" : `${fmtDuration(l.duration_ms || 0)} · ${fmtCost(l.usage)}`),
      l.continued ? h("span", { class: "pl-thread", title: "Same agent conversation as the link before" }, icon("thread", { size: 12 }), "same conversation") : null,
      thread ? h("span", { class: "pl-band", "aria-hidden": "true" }) : null));
    if (next) parts.push(edge(ctx, run, l, i, next));
    else if (s === "broken") parts.push(edge(ctx, run, l, i, null));
  });
  const anyThread = links.some((l) => l.continued);
  const anyKat = links.some((l) => l.findings || (l.kat != null && l.kat !== false));
  return h("section", { class: "section card pipeline-card", "aria-label": "Pipeline" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, icon("flows", { size: 18, class: "ic-lead" }), "Pipeline"),
        h("p", { class: "section-sub" }, `${plural(links.length, "link")} · ${chainState(run)} · pick a link for its details`)),
      h("div", { class: "legend" },
        h("span", {}, icon("file", { size: 13 }), "handed over"),
        anyThread ? h("span", {}, h("i", { class: "l-thread" }), "one conversation") : null,
        anyKat ? h("span", {}, icon("packet", { size: 13 }), "findings") : null)),
    h("div", { class: `pipeline${intro ? " intro" : ""}`, role: "group", "aria-label": `Links of ${run.flow}` }, parts));
}

/** What passes from link `i` to the next: files, check, findings. */
function edge(ctx, run, l, i, next) {
  const s = linkState(run, l);
  const ok = s === "ok" || s === "reused";
  const thread = next && next.continued;
  const crossing = crossingPackets(ctx, run, i);
  const own = packetChip(ctx, run, i);
  const carried = crossing.filter((c) => !c.made).map((c) => h("button", {
    class: "packet-chip is-carried", type: "button", title: `Link ${c.from + 1}'s findings, carried on: the links since changed nothing`,
    "aria-label": `Open link ${c.from + 1}'s findings, carried past this link`, onClick: () => openPacket(ctx, run, c.from),
  }, icon("packet", { size: 12 }), `from ${c.from + 1}`));
  const state = s === "broken" ? "is-broken" : ok ? "is-ok" : "is-idle";
  return h("div", { class: `pl-edge ${state}${thread ? " is-thread" : ""}`, role: "presentation" },
    h("span", { class: "pl-line", "aria-hidden": "true" }),
    h("div", { class: "pl-cargo" },
      s === "broken" ? h("span", { class: "pl-refused", title: (l.problems || []).join("\n") }, icon("x", { size: 13 }), next ? "handover refused" : "result refused")
        : ok && (l.handover || []).length ? h("span", { class: "pl-files", title: (l.handover || []).join("\n") }, icon("file", { size: 13 }), (l.handover || []).length === 1 ? basename(l.handover[0]) : `${l.handover.length} files`) : null,
      l.check && ok ? h("span", { class: `pl-check${l.check_ok ? " is-ok" : ""}`, title: `Check: ${l.check}` }, l.check_ok ? "✓" : "·", " check") : null,
      own, carried));
}

function crossingPackets(ctx, run, i) {
  return crossing(ctx, run, i);
}

// ---------- one link's details ----------

function linkDetails(ctx, run, i) {
  const l = (run.chain || [])[i];
  if (!l) return null;
  const s = linkState(run, l);
  const lr = linkRun(ctx, l);
  const brand = (lr && lr.brand) || l.brand;
  const model = l.model || (lr && lr.meta && lr.meta.model);
  const usage = s === "running" && lr ? lr.usage : l.usage;
  const k = ctx.kat && ctx.kat.id === run.id && ctx.kat.links[i];
  const received = (k && k.received) || [];
  const convo = l.continued ? "continued the previous link's conversation"
    : l.session === "continue" ? (s === "ok" || s === "failed" || s === "broken" ? "asked to continue, but its agent started a new one" : "will continue the previous link's conversation")
      : i ? "a new conversation" : "the first conversation";
  const kv = (label, value) => (value == null || value === "" ? null : h("div", { class: "kv" }, h("span", { class: "label" }, label), h("div", { class: "v" }, value)));
  return h("section", { class: `card link-detail is-${s}`, "aria-label": `Link ${i + 1} details` },
    h("div", { class: "link-head" },
      h("span", { class: "link-num" }, String(i + 1)),
      h("div", { class: "link-title" }, h("strong", {}, l.flow),
        h("span", { class: "faint" }, (l.inputs || []).length ? `on ${files(l.inputs)}` : i === 0 ? "" : "on the previous link's files")),
      h("span", { class: `link-state is-${s}` }, LABEL[s] || s),
      l.run_id ? h("a", { class: "btn small", href: `#/runs/${l.run_id}` }, "Open its run", icon("arrow", { size: 13 })) : null),
    s === "failed" || s === "broken" ? h("ul", { class: "problems" }, (l.problems || []).map((p) => h("li", {}, p))) : null,
    s === "failed" && l.changed ? h("p", { class: "faint" }, "It changed its files before failing.") : null,
    h("div", { class: "kv-grid" },
      kv("Agent", brand ? [brand, model ? h("span", { class: "faint" }, ` · ${model}`) : null] : null),
      kv("Conversation", h("span", {}, l.continued ? icon("thread", { size: 13, class: "ic-lead" }) : null, convo)),
      kv(s === "running" ? "Running for" : "Duration", s === "reused" ? "kept from the earlier run" : s === "running" && lr ? since(lr.started_at, "elapsed") : s === "pending" || s === "skipped" ? null : fmtDuration(l.duration_ms || 0)),
      kv("Cost", s === "reused" || s === "pending" || s === "skipped" ? null : fmtCost(usage)),
      kv("Tokens", s === "reused" || s === "pending" || s === "skipped" ? null : [fmtTokens(usage), fmtCache(usage) ? h("span", { class: "faint" }, ` · ${fmtCache(usage)}`) : null]),
      kv("Handed over", (l.handover || []).length ? h("span", { class: "mono", title: l.handover.join("\n") }, files(l.handover)) : null),
      kv("Check", l.check ? h("span", {}, h("code", {}, l.check), " ", l.check_ok == null ? null : l.check_ok ? badge("passed", "ok") : badge("failed", "err")) : null),
      kv("Changed", l.untouched ? "nothing (findings made before it travel on)" : l.changed === false ? "none of its input files" : l.changed ? "its files" : null),
      kv("Options", Object.keys(l.vars || {}).length ? h("span", { class: "chips" }, Object.entries(l.vars).map(([k2, v]) => badge(`${k2}=${v}`))) : null),
      kv("Findings", l.findings || (l.kat != null && l.kat !== false) ? h("span", { class: "chips" }, packetChip(ctx, run, i) || badge("none yet"),
        l.findings && l.findings.bytes ? h("span", { class: "faint num" }, `${(l.findings.bytes / 1024).toFixed(1)} of ${(l.findings.max_bytes / 1024).toFixed(1)} KB`) : null) : null),
      kv("Received", received.length ? h("span", { class: "chips" }, received.map((r) => h("button", { class: "packet-chip is-plain", type: "button", onClick: () => openPacket(ctx, run, r.from) },
        icon("packet", { size: 12 }), `link ${r.from + 1}'s findings${r.through ? " (carried on)" : ""}`))) : null)));
}

/** Where the money went: cost per link and per agent. */
function chainCost(ctx, run) {
  const links = run.chain || [];
  const rows = links.map((l, i) => {
    const lr = linkRun(ctx, l);
    const u = linkState(run, l) === "running" && lr ? lr.usage : l.usage;
    return { i, l, cost: u && u.cost_usd, brand: (lr && lr.brand) || l.brand };
  }).filter((r) => r.cost != null && r.cost > 0 && !r.l.reused);
  if (rows.length < 2) return null;
  const byBrand = new Map();
  for (const r of rows) byBrand.set(r.brand || "?", (byBrand.get(r.brand || "?") || 0) + r.cost);
  const total = rows.reduce((n, r) => n + r.cost, 0);
  const sorted = [...rows].sort((a, b) => b.cost - a.cost);
  return h("section", { class: "section duo" },
    h("article", { class: "card side-card" },
      h("div", { class: "section-head" }, h("div", {}, h("h2", {}, icon("coin", { size: 17, class: "ic-lead" }), "Cost by link"), h("p", { class: "section-sub" }, `${money(total)} across ${plural(rows.length, "link")} that ran here`))),
      hbars(sorted.map((r) => ({ label: `${r.i + 1}. ${r.l.flow}`, value: r.cost, text: money(r.cost), href: r.l.run_id ? `#/runs/${r.l.run_id}` : null })))),
    h("article", { class: "card side-card" },
      h("div", { class: "section-head" }, h("div", {}, h("h2", {}, icon("agents", { size: 17, class: "ic-lead" }), "Cost by agent"), h("p", { class: "section-sub" }, "as each agent reported it"))),
      hbars([...byBrand.entries()].sort((a, b) => b[1] - a[1]).map(([b, v]) => ({ label: b, value: v, text: `${money(v)} · ${Math.round((100 * v) / total)}%` })))));
}

export function chainView(ctx, run, rerun, fact) {
  const now = ctx.data.now;
  const links = run.chain || [];
  const n = links.length;
  const ok = links.filter((l) => l.status === "ok").length;
  const duration = (run.finished_at || now) - run.started_at;
  const resume = resumeCommand(run);
  const at = brokenAt(run);
  const refused = at && links[at - 1].status === "broken";
  const sel = selectedLink(ctx, run);
  const tab = ctx.route.params.tab || "links";
  packetFromRoute(ctx, run);
  const traits = chainTraits(run);

  const capped = capCallout(run, rerun);
  const cap = capGauge(run);
  // One-off chains are described as "chain: a → b", the title again.
  const desc = run.description && run.description !== `chain: ${run.flow}` ? run.description : null;

  const hero = h("section", { class: "card hero" },
    h("div", { class: "hero-top" },
      h("div", { class: "hero-title" },
        h("span", { class: "eyebrow" }, run.resumed_from ? "Resumed chain" : "Chain"),
        h("h1", {}, run.flow || "—", pill(run.status, true), run.status === "running" ? null : badge(chainState(run), at ? "err" : run.status === "done" ? "ok" : "")),
        desc ? h("p", { class: "desc" }, desc) : null,
        tagChips(run.tags, { large: true })),
      h("div", { class: "chips hero-actions" },
        h("a", { class: "btn", href: `#/compare?a=${encodeURIComponent(run.id)}` }, icon("compare", { size: 15 }), "Compare"),
        h("a", { class: "btn", href: `/api/runs/${run.id}/raw`, download: `auto-chain-${run.id}.json` }, icon("download", { size: 15 }), "JSON"),
        copyButton(run.id, "Copy id"))),
    h("div", { class: "facts" },
      fact("Started", h("span", { title: fmtAbs(run.started_at) }, since(run.started_at))),
      fact(run.status === "running" ? "Running for" : "Duration", run.status === "running" ? since(run.started_at, "elapsed") : fmtDuration(duration)),
      fact("Links", `${ok} ok / ${n}`),
      fact("Tokens", [fmtTokens(run.usage), fmtCache(run.usage) ? h("span", { class: "fact-sub" }, fmtCache(run.usage)) : null]),
      cap ? fact("Spend / cap", cap) : fact("Cost", fmtCost(run.usage)),
      traits.continued ? fact("Conversations", `${n - traits.continued} for ${plural(n, "link")}`) : fact("Source", badge(run.source || "cli"))),
    cmdLine(rerun),
    run.resumed_from ? h("div", { class: "alert info" }, icon("info", { size: 16 }), h("span", {}, "Resumed from ", runLink(ctx.data.runs, run.resumed_from, "an earlier run"),
      " — reused links weren't run (or paid for) again.")) : null,
    run.resumed_by ? h("div", { class: "alert info" }, icon("info", { size: 16 }), h("span", {}, "This chain was resumed: ", runLink(ctx.data.runs, run.resumed_by, "see how it went →"))) : null,
    run.error && !capped ? h("div", { class: "alert err", role: "alert" }, icon("alert", { size: 16 }),
      h("div", { class: "alert-body" }, h("strong", {}, at ? `Broken at link ${at} (${links[at - 1].flow}) ` : "Error "),
        h("span", {}, at ? (links[at - 1].problems || []).join("; ") || run.error : run.error))) : null,
    run.status === "interrupted" ? h("div", { class: "alert warn" }, icon("alert", { size: 16 }),
      "The chain stopped reporting before it finished (closed terminal, crash or Ctrl+C).") : null,
    capped,
    resume && !capped ? h("div", { class: "resume" },
      h("p", {}, `Fix it, then continue from link ${at || links.findIndex((l) => l.status !== "ok") + 1}${at > 1 ? " — earlier links are kept" : ""}:`),
      cmdLine(resume),
      refused ? h("p", { class: "faint" }, "Fixed the files by hand? Check them without running the agent again: ",
        h("code", {}, `${resume} --recheck`)) : null) : null);

  const tabs = [["links", "Links"], hasFindings(run) ? ["findings", "Findings"] : null, ["raw", "Raw JSON"]].filter(Boolean);
  const subtabs = h("div", { class: "subtabs", role: "tablist" }, tabs.map(([key, label]) =>
    h("button", { type: "button", role: "tab", "aria-selected": String(tab === key), onClick: () => ctx.setParams({ ...ctx.route.params, tab: key === "links" ? undefined : key }) },
      label, key === "findings" ? h("span", { class: "tab-count" }, String(links.filter((l) => l.findings).length || "")) : null)));
  const body = tab === "raw" ? code(JSON.stringify(run, null, 2), { wrap: false, key: `${run.id}:raw` })
    : tab === "findings" ? katTrack(ctx, run)
      : h("div", {}, linkDetails(ctx, run, sel), chainCost(ctx, run));

  return h("div", {},
    h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/runs" }, "Runs"), h("span", { class: "sep", "aria-hidden": "true" }, "/"), h("span", {}, run.flow || "—"), h("span", { class: "faint mono crumb-id" }, run.id)),
    hero, pipeline(ctx, run, sel), liveNotes(run), subtabs, body);
}
