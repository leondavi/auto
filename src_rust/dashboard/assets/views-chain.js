// Chains: the link rail shown in run lists, and the chain page — each link,
// what it handed to the next, where the chain broke and how to resume it.
// A flow that failed is marked on its *node*; a handover that was refused
// (missing/empty files, a failing link check) on the *connector* after it.

import { h, pill, badge, since, copyButton, fmtDuration, fmtCost, fmtTokens, fmtAbs, basename, plural } from "./ui.js";

const LABEL = {
  ok: "ok", failed: "flow failed", broken: "handover refused", skipped: "not run",
  pending: "waiting", running: "running", reused: "reused",
};

export const isChain = (r) => r.kind === "chain";
/** Top-level runs: chains and standalone flow runs (not a chain's links). */
export const isTop = (r) => !r.parent;

/** A link's state as shown: a chain that stopped reporting leaves its
 *  unfinished links "not run"; links carried over by a resume are "reused". */
function linkState(run, l) {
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
      parts.push(h("i", { class: `rail-line${prev === "broken" ? " is-broken" : prev === "ok" || prev === "reused" ? " is-ok" : ""}` }));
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

function files(list) {
  const names = (list || []).map(basename);
  if (!names.length) return "no files";
  return names.length > 3 ? `${names.slice(0, 3).join(", ")} +${names.length - 3}` : names.join(", ");
}

function linkCard(run, l, i, n) {
  const s = linkState(run, l);
  const opts = [
    l.brand ? `agent ${l.brand}` : null, l.model ? `model ${l.model}` : null,
    ...Object.entries(l.vars || {}).map(([k, v]) => `${k}=${v}`),
  ].filter(Boolean);
  return h("article", { class: `card link-card is-${s}` },
    h("div", { class: "link-head" },
      h("span", { class: "link-num" }, String(i + 1)),
      h("div", { class: "link-title" },
        h("strong", {}, l.flow),
        h("span", { class: "faint" }, (l.inputs || []).length ? `on ${files(l.inputs)}` : i === 0 ? "" : "on the previous link's files")),
      h("span", { class: `link-state is-${s}` }, LABEL[s] || s),
      h("span", { class: "link-meta num" },
        s === "reused" ? "from the earlier run" : [fmtDuration(l.duration_ms || 0), " · ", fmtCost(l.usage)]),
      l.run_id ? h("a", { class: "btn ghost small", href: `#/runs/${l.run_id}` }, "Open run →") : null),
    opts.length ? h("div", { class: "chips link-opts" }, opts.map((o) => badge(o))) : null,
    s === "failed" ? h("ul", { class: "problems" }, (l.problems || []).map((p) => h("li", {}, p))) : null,
    s === "failed" && l.changed ? h("p", { class: "faint" }, "It changed its files before failing.") : null);
}

function connector(run, l, i, next) {
  const s = linkState(run, l);
  if (s === "broken") {
    return h("div", { class: "handover is-broken", role: "note" },
      h("span", { class: "handover-mark", "aria-hidden": "true" }, "✗"),
      h("div", {},
        h("strong", {}, next ? `Handover to ${next.flow} refused` : "Result refused"),
        h("ul", { class: "problems" }, (l.problems || []).map((p) => h("li", {}, p)))));
  }
  if (s !== "ok" && s !== "reused") return h("div", { class: "handover is-idle", "aria-hidden": "true" });
  return h("div", { class: "handover is-ok" },
    h("span", { class: "handover-mark", "aria-hidden": "true" }, "↓"),
    h("span", {}, `passes ${files(l.handover)} to `, h("strong", {}, next.flow)),
    l.check ? badge(l.check_ok ? "check ok" : "check", l.check_ok ? "ok" : "", l.check) : null);
}

export function chainView(ctx, run, rerun, fact) {
  const now = ctx.data.now;
  const links = run.chain || [];
  const n = links.length;
  const ok = links.filter((l) => l.status === "ok").length;
  const duration = (run.finished_at || now) - run.started_at;
  const resume = resumeCommand(run);
  const last = links[n - 1];
  const at = brokenAt(run);
  const refused = at && links[at - 1].status === "broken";

  const hero = h("section", { class: "card hero" },
    h("div", { class: "hero-top" },
      h("div", {},
        h("span", { class: "eyebrow" }, "Chain"),
        h("h1", {}, run.flow || "—", pill(run.status, true), badge(chainState(run), at ? "err" : run.status === "done" ? "ok" : "")),
        run.description ? h("p", { class: "desc" }, run.description) : null),
      h("div", { class: "chips" },
        h("a", { class: "btn", href: `/api/runs/${run.id}/raw`, download: `auto-chain-${run.id}.json` }, "Download JSON"),
        copyButton(run.id, "Copy id"))),
    h("div", { class: "rail-big" }, chainRail(run)),
    h("div", { class: "facts" },
      fact("Started", h("span", { title: fmtAbs(run.started_at) }, since(run.started_at))),
      fact(run.status === "running" ? "Running for" : "Duration", run.status === "running" ? since(run.started_at, "elapsed") : fmtDuration(duration)),
      fact("Links", `${ok} ok / ${n}`),
      fact("Tokens", fmtTokens(run.usage)),
      fact("Cost", fmtCost(run.usage)),
      fact("Source", badge(run.source || "cli"))),
    h("div", { class: "cmd" }, h("span", { class: "prompt" }, "$"), h("code", {}, rerun), copyButton(rerun, "Copy")),
    run.resumed_from ? h("div", { class: "alert info" }, "Resumed from ", h("a", { href: `#/runs/${run.resumed_from}` }, "an earlier run"),
      " — reused links weren't run (or paid for) again.") : null,
    run.resumed_by ? h("div", { class: "alert info" }, "This chain was resumed: ", h("a", { href: `#/runs/${run.resumed_by}` }, "see how it went →")) : null,
    run.error ? h("div", { class: "alert err", role: "alert" },
      h("strong", {}, at ? `Broken at link ${at} (${links[at - 1].flow})` : "Error"),
      h("span", {}, at ? (links[at - 1].problems || []).join("; ") || run.error : run.error)) : null,
    run.status === "interrupted" ? h("div", { class: "alert warn" },
      "The chain stopped reporting before it finished (closed terminal, crash or Ctrl+C).") : null,
    resume ? h("div", { class: "resume" },
      h("p", {}, `Fix it, then continue from link ${at || links.findIndex((l) => l.status !== "ok") + 1}${at > 1 ? " — earlier links are kept" : ""}:`),
      h("div", { class: "cmd" }, h("span", { class: "prompt" }, "$"), h("code", {}, resume), copyButton(resume, "Copy")),
      refused ? h("p", { class: "faint" }, "Fixed the files by hand? Check them without running the agent again: ",
        h("code", {}, `${resume} --recheck`)) : null) : null);

  const body = h("section", { class: "section chain-links" },
    h("div", { class: "section-head" }, h("h2", {}, "Links"), h("span", { class: "faint" },
      last && linkState(run, last) === "ok" ? `result: ${files(last.handover)}` : "")),
    links.map((l, i) => [linkCard(run, l, i, n),
      i + 1 < n ? connector(run, l, i, links[i + 1])
        : linkState(run, l) === "broken" ? connector(run, l, i, null) : null]));

  return h("div", {},
    h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/runs" }, "Runs"), h("span", { class: "sep", "aria-hidden": "true" }, "/"), h("span", {}, run.flow || "—"), h("span", { class: "faint mono crumb-id" }, run.id)),
    hero, body);
}
