// Agent handovers: the list (stage rail, check counts, processes) and one
// handover's page — who hands what to whom, the checks each side passed,
// the processes as last observed, and exactly what to type next. Also the
// Overview's handover card and attention items.
// All of it comes from /api/handovers: the CLI's copies of each handover's
// state (no brief text; commands and problems masked by the CLI). Nothing
// here — nor the server — probes a process or opens a repository.

import { h, pill, badge, empty, since, copy, copyButton, fmtAbs, plural } from "./ui.js";
import { pageHead } from "./views-list.js";

const STAGES = ["draft", "released", "accepted"];
const STAGE_LABEL = { draft: "Draft", released: "Released", accepted: "Accepted", cancelled: "Cancelled" };
const STAGE_HINT = {
  draft: "The source is writing the brief and checking its work in",
  released: "Released by the source; waiting for the target to accept",
  accepted: "Accepted: the target owns the work",
  cancelled: "Cancelled: nobody owns it through auto any more",
};

// ---------- small parts, shared with the Overview ----------

/** A handover's short name ("amber-otter"); older records have only an id. */
export function hoName(ho) {
  return ho.name || ho.id;
}

/** What commands call it by: the name when it has one (auto accepts both). */
function hoRef(ho) {
  return ho.name || ho.id;
}

/** When each stage was reached: the summary's own, else from the timeline. */
function reachedOf(ho) {
  if (ho.reached) return ho.reached;
  const out = { draft: ho.created_at || null };
  for (const e of ho.timeline || []) {
    const s = String(e.stage || "").replace(/^re-/, "");
    if (s in STAGE_LABEL && e.at) out[s] = Math.max(out[s] || 0, e.at);
  }
  return out;
}

export function stageBadge(stage) {
  return h("span", { class: `ho-stage is-${stage || "draft"}`, title: STAGE_HINT[stage] || "" },
    h("span", { class: "dot", "aria-hidden": "true" }), STAGE_LABEL[stage] || stage || "Draft");
}

/** draft ●─ released ●─ accepted ●; a cancelled handover stops at ✕.
 *  `large` adds each stage's name and when it was reached. */
export function stageRail(ho, large = false) {
  const stage = ho.stage || "draft";
  const reached = reachedOf(ho);
  const cancelled = stage === "cancelled";
  // How far it got: the last stage reached before a cancel, else the stage.
  const at = cancelled ? Math.max(0, ...STAGES.map((s, i) => (reached[s] ? i : 0))) : Math.max(0, STAGES.indexOf(stage));
  const parts = [];
  const node = (name, state, when) => {
    const text = `${STAGE_LABEL[name]}${when ? ` · ${fmtAbs(when)}` : state === "todo" ? " · not yet" : ""}`;
    if (!large) return h("i", { class: `ho-node is-${state}`, title: text });
    return h("span", { class: `ho-step is-${state}` },
      h("i", { class: `ho-node is-${state}`, "aria-hidden": "true" }),
      h("span", { class: "ho-step-name" }, STAGE_LABEL[name]),
      h("span", { class: "ho-step-at faint" }, when ? since(when) : state === "todo" ? "not yet" : "—"));
  };
  STAGES.forEach((s, i) => {
    if (cancelled && i > at) return;
    if (i) parts.push(h("i", { class: `ho-line${i <= at ? " is-done" : ""}`, "aria-hidden": "true" }));
    const state = cancelled ? "past" : stage === "accepted" || i < at ? "done" : i === at ? "current" : "todo";
    parts.push(node(s, state, reached[s]));
  });
  if (cancelled) {
    parts.push(h("i", { class: "ho-line is-cut", "aria-hidden": "true" }));
    parts.push(node("cancelled", "cancelled", reached.cancelled));
  }
  return h("span", {
    class: `ho-rail${large ? " lg" : ""}${cancelled ? " is-cancelled" : ""}`, role: "img",
    "aria-label": `Stage: ${STAGE_LABEL[stage] || stage}${cancelled ? ` after ${STAGE_LABEL[STAGES[at]].toLowerCase()}` : ""}`,
  }, parts);
}

function brandChip(party, role) {
  if (!party || !party.brand) return h("span", { class: "ho-brand is-none", title: `${role}: not known yet` }, "anyone");
  return h("span", { class: "ho-brand", title: `${role}: ${party.brand}${party.session ? ` · conversation ${party.session}` : ""}` },
    h("span", { class: "ho-mono", "aria-hidden": "true" }, party.brand.charAt(0).toUpperCase()), party.brand);
}

/** claude → codex */
export function routeChips(ho) {
  return h("span", { class: "ho-route", "aria-label": `from ${(ho.from && ho.from.brand) || "?"} to ${(ho.to && ho.to.brand) || "anyone"}` },
    brandChip(ho.from, "From"), h("span", { class: "ho-arrow", "aria-hidden": "true" }, "→"), brandChip(ho.to, "To"));
}

/** The commands in a "next" hint (its `backticked` parts). */
function commandsIn(say) {
  return [...String(say || "").matchAll(/`([^`]+)`/g)].map((m) => m[1]);
}

/** "say" with its `commands` drawn as code. */
function sayText(say) {
  return String(say || "").split("`").map((part, i) => (i % 2 ? h("code", {}, part) : part));
}

/** The one command to show next to a handover in short lists. */
export function nextCommand(ho) {
  const open = ho.stage === "draft" || ho.stage === "released";
  if (ho.stage === "released" && !(ho.questions && ho.questions.open > 0)) return `auto takeover ${hoRef(ho)}`;
  const cmd = commandsIn(ho.next && ho.next.say)[0];
  if (cmd) return ho.name ? cmd.split(ho.id).join(ho.name) : cmd;
  return open ? `auto handover status --id ${hoRef(ho)}` : null;
}

function cmdLine(text, toastText, mini = false) {
  return h("div", { class: `cmd${mini ? " mini" : ""}` }, h("span", { class: "prompt" }, "$"), h("code", {}, text),
    h("button", { class: "btn small ghost", type: "button", onClick: (e) => { e.stopPropagation(); copy(text, toastText); } }, "Copy"));
}

function counts(c, what) {
  if (!c || !c.total) return h("span", { class: "faint", title: `${what}: not checked yet` }, "—");
  return h("span", { class: "ho-count", title: `${what}: ${c.ok} passed, ${c.failed} failed` },
    h("span", { class: "is-ok" }, "✓", h("span", { class: "num" }, String(c.ok))),
    h("span", { class: c.failed ? "is-err" : "is-zero" }, "✗", h("span", { class: "num" }, String(c.failed))));
}

function procCell(p) {
  if (!p || !p.total) return h("span", { class: "faint" }, "—");
  return h("span", { class: "ho-procs" },
    h("span", { class: `num${p.dead ? " is-err" : ""}`, title: `${p.alive} of ${p.total} alive at the last check` }, `${p.alive}/${p.total}`),
    h("span", { class: "faint" }, " live"),
    p.orphan_risk ? badge("orphan risk", "err", "A process would stop with the source agent's session") : null);
}

/** The open handovers that need someone, most recently updated first. */
export function needingAttention(ctx) {
  return ((ctx.handovers && ctx.handovers.handovers) || []).filter((x) => x.attention);
}

// ---------- the list ----------

export function handoversView(ctx) {
  const data = ctx.handovers;
  if (!data) return h("div", {}, pageHead("Handovers", null, null, "Agent handover"), h("div", { class: "skeleton sk-row" }), h("div", { class: "skeleton sk-row" }));
  const p = ctx.route.params;
  const set = (k, v) => ctx.setParams({ ...p, [k]: v || undefined });
  const all = data.handovers || [];
  const n = { "": all.length };
  for (const x of all) n[x.stage] = (n[x.stage] || 0) + 1;
  const attn = all.filter((x) => x.attention).length;
  const list = all.filter((x) => (!p.stage || x.stage === p.stage) && (!p.attention || x.attention));
  ctx.state.visible = list;

  const head = pageHead("Handovers", "Work moved from one agent session to another — checked out by the source, checked in by the target.", null, "Agent handover");
  if (!all.length) {
    return h("div", {}, head, empty("No handovers yet",
      "Hand work from one agent conversation to another — same agent or a different one. The source checks its work in (brief, saved work, verified, processes safe, no secrets); the target checks it out.",
      h("div", { class: "starter" }, ...["auto handover --to codex", "auto handover new --to gemini", "auto handover next"].map((c) => cmdLine(c, "Copied")))));
  }
  const seg = (key, label, options) => h("div", { class: "segmented", role: "group", "aria-label": label }, options.map(([value, text, c]) =>
    h("button", { type: "button", "aria-pressed": String((p[key] || "") === value), onClick: () => set(key, value) },
      text, c != null ? h("span", { class: "n" }, String(c)) : null)));
  const filters = h("div", { class: "filters", role: "search", "aria-label": "Filter handovers" },
    seg("stage", "Stage", [["", "All", n[""]], ...["draft", "released", "accepted", "cancelled"].map((s) => [s, STAGE_LABEL[s], n[s] || 0])]),
    seg("attention", "Attention", [["", "Everything"], ["1", "Needs attention", attn]]),
    p.stage || p.attention ? h("button", { class: "btn ghost", type: "button", onClick: () => ctx.setParams({}) }, "Clear filters") : null);

  const rows = list.map((x) => {
    const href = `#/handovers/${x.id}`;
    const open = () => ctx.navigate(href);
    return h("tr", {
      class: `${ctx.state.selId === x.id ? "selected" : ""}${x.attention ? " needs-attention" : ""}`, tabindex: "0", dataset: { id: x.id, href },
      onClick: open, onKeydown: (e) => { if (e.target === e.currentTarget && e.key === "Enter") open(); },
      "aria-label": `${hoName(x)}: ${x.title}, ${STAGE_LABEL[x.stage] || x.stage}, from ${(x.from && x.from.brand) || "?"} to ${(x.to && x.to.brand) || "anyone"}${x.attention ? `, needs attention: ${x.attention}` : ""}`,
    },
      h("td", { class: "ho-c-title" }, h("div", { class: "ho-title" },
        h("span", { class: "ho-name-line" }, h("strong", { class: "ho-name" }, hoName(x)),
          x.name ? h("span", { class: "faint mono ho-id", title: x.id }, x.id) : null),
        x.title ? h("span", { class: "ho-subtitle" }, sayText(x.title)) : null,
        h("span", { class: "ho-where" }, h("span", { class: "mono", title: x.repo || "" }, x.repo_name || "—"), x.branch ? h("span", { class: "faint" }, ` · ${x.branch}`) : null),
        x.attention ? h("span", { class: "ho-attn", title: (x.attention_all || []).join("\n") }, x.attention,
          (x.attention_all || []).length > 1 ? h("span", { class: "faint" }, ` +${x.attention_all.length - 1}`) : null) : null)),
      h("td", { class: "ho-c-route" }, routeChips(x)),
      h("td", { class: "ho-c-stage" }, h("span", { class: "ho-stage-cell" }, stageRail(x), stageBadge(x.stage))),
      h("td", { class: "ho-c-rel" }, h("span", { class: "ho-k", "aria-hidden": "true" }, "Release "), counts(x.release, "Release checks")),
      h("td", { class: "ho-c-acc" }, h("span", { class: "ho-k", "aria-hidden": "true" }, "Accept "), counts(x.accept, "Accept checks")),
      h("td", { class: "ho-c-procs" }, procCell(x.processes)),
      h("td", { class: "ho-c-checked nowrap", title: x.checked_at ? fmtAbs(x.checked_at) : "never checked" }, x.checked_at ? since(x.checked_at) : h("span", { class: "faint" }, "never")));
  });
  const th = (label, cls = "") => h("th", { scope: "col", class: cls }, label);
  const table = list.length ? h("div", { class: "panel table-wrap" },
    h("table", { class: "data cards ho-table" },
      h("thead", {}, h("tr", {}, th("Handover"), th("Agents"), th("Stage"), th("Release"), th("Accept"), th("Processes"), th("Last check"))),
      h("tbody", {}, rows)))
    : empty("No handovers match", p.attention ? "Nothing needs attention — every open handover is moving." : "Try another stage.",
      h("button", { class: "btn", type: "button", onClick: () => ctx.setParams({}) }, "Clear filters"));
  return h("div", {}, head, filters, table,
    h("p", { class: "faint ho-foot" }, "Process facts are as of each handover's last check: the dashboard never probes them. Refresh one with ",
      h("code", {}, "auto handover check --id <id>"), " in its repository."));
}

// ---------- one handover ----------

export function handoverView(ctx, ho) {
  if (!ho) return h("div", {}, h("div", { class: "skeleton sk-hero" }), h("div", { class: "skeleton sk-row" }), h("div", { class: "skeleton sk-row" }));
  if (ho.missing) {
    return h("div", { class: "card empty" },
      h("div", { class: "empty-mark", "aria-hidden": "true" }, h("img", { src: "/assets/logo.svg", alt: "" })),
      h("h2", {}, "This handover isn't in the dashboard's history"),
      h("p", {}, "The dashboard keeps the newest 200 handovers, written whenever a handover command runs. Its own folder in the repository (.auto/handovers/<id>) still has it."),
      h("a", { class: "btn", href: "#/handovers" }, "Back to handovers"));
  }
  const reasons = ho.attention_all || [];
  const folderRel = `.auto/handovers/${ho.id}`;
  const fact = (label, value) => h("div", { class: "fact" }, h("span", { class: "label" }, label), h("div", { class: "v" }, value));
  const short = (s) => (s ? String(s).slice(0, 12) : null);

  const hero = h("section", { class: "card hero ho-hero" },
    h("div", { class: "hero-top" },
      h("div", { class: "ho-hero-main" },
        h("span", { class: "eyebrow" }, "Agent handover"),
        h("h1", {}, hoName(ho), stageBadge(ho.stage)),
        ho.title ? h("p", { class: "desc" }, sayText(ho.title)) : null,
        ho.name ? h("span", { class: "faint mono ho-id" }, ho.id) : null,
        h("div", { class: "ho-hero-route" }, routeChips(ho), h("span", { class: "faint" }, STAGE_HINT[ho.stage] || ""))),
      h("div", { class: "chips" }, copyButton(ho.id, "Copy id"))),
    h("div", { class: "ho-rail-big" }, stageRail(ho, true)),
    reasons.length ? h("div", { class: "alert warn ho-alert", role: "note" },
      h("div", { class: "alert-body" }, h("strong", {}, "Needs attention"),
        h("ul", { class: "ho-reasons" }, reasons.map((r) => h("li", {}, r))))) : null,
    h("div", { class: "facts" },
      fact("Repository", h("span", { class: "chips ho-wrap" }, h("span", { class: "mono", title: ho.repo || "" }, ho.repo_name || "—"), ho.repo ? copyButton(ho.repo, "Copy path") : null)),
      fact("Branch", ho.branch ? h("span", { class: "mono" }, ho.branch) : "—"),
      fact("Head", ho.head ? h("span", { class: "mono", title: "The commit at the last check" }, short(ho.head)) : "—"),
      fact("Brief", ho.brief_sha ? h("span", { class: "mono", title: "auto's fingerprint of the brief (not a git hash)" }, short(ho.brief_sha)) : h("span", { class: "faint" }, "not written yet")),
      ho.since ? fact("Work since", h("span", { class: "mono" }, short(ho.since))) : null,
      fact("Started", ho.created_at ? h("span", { title: fmtAbs(ho.created_at) }, since(ho.created_at)) : "—"),
      fact("Last check", ho.checked_at ? h("span", { title: fmtAbs(ho.checked_at) }, since(ho.checked_at)) : h("span", { class: "faint" }, "never")),
      fact("Folder", h("span", { class: "chips ho-folder" }, h("span", { class: "mono", title: ho.folder || folderRel }, folderRel), copyButton(ho.folder || folderRel, "Copy")))));

  const top = h("section", { class: "section duo ho-duo" }, nextBox(ho), parties(ho));
  const checks = h("section", { class: "section duo ho-duo" },
    checklist("Release", "the source checks its work in", ho.release, ho.stage === "draft" ? "Not checked yet — the source runs `auto handover check`." : "No release checks recorded."),
    checklist("Accept", "the target checks it out", ho.accept, ho.stage === "draft" ? "Waiting for the release." : ho.stage === "cancelled" ? "Cancelled before anyone accepted it." : "Not checked yet — the target runs `auto handover check`.", ho.verify_runs));
  const lower = h("section", { class: "section duo ho-duo" },
    h("div", { class: "ho-stack" }, questionsCard(ho), timelineCard(ho)),
    runsCard(ctx, ho));

  return h("div", {},
    h("nav", { class: "crumbs", "aria-label": "Breadcrumb" }, h("a", { href: "#/handovers" }, "Handovers"), h("span", { class: "sep", "aria-hidden": "true" }, "/"),
      h("span", { class: "ho-crumb" }, hoName(ho)), ho.name ? h("span", { class: "faint mono crumb-id" }, ho.id) : null),
    hero, top, checks, processesCard(ho), lower);
}

/** Who acts next and exactly what to type. */
function nextBox(ho) {
  const n = ho.next || {};
  const open = ho.stage === "draft" || ho.stage === "released";
  const role = ho.stage === "draft" || (ho.stage === "released" && ho.questions && ho.questions.open > 0) ? "source" : "target";
  const ref = hoRef(ho);
  // The CLI's hint names the handover by id; commands take the name too.
  const say = ho.name ? String(n.say || "").split(ho.id).join(ref) : n.say;
  const cmds = commandsIn(say);
  const extra = (open ? [
    [`auto handover check --id ${ref}`, "Run the checks again (refreshes this page)"],
    [`auto handover status --id ${ref}`, "Where it stands, in the terminal"],
  ] : [[`auto handover status --id ${ref}`, "Where it stands, in the terminal"]]).filter(([c]) => !cmds.includes(c));
  // The receiving side's easy way in, once it's released.
  const takeover = ho.stage === "released" ? h("div", { class: "ho-takeover" },
    h("span", { class: "label" }, `For the target${ho.to && ho.to.brand ? ` (${ho.to.brand})` : ""}`),
    cmdLine(`auto takeover ${ref}`, "Copied — run it in the repository"),
    h("p", { class: "ho-phrase" }, "Or tell the other agent: ",
      h("q", {}, `take over ${ref} with auto`),
      h("button", { class: "btn small ghost", type: "button", onClick: () => copy(`take over ${ref} with auto`, "Copied — say it to the other agent") }, "Copy"))) : null;
  return h("article", { class: `card ho-next is-${ho.stage}` },
    h("div", { class: "ho-next-head" },
      h("span", { class: "ho-next-mark", "aria-hidden": "true" }, open ? "→" : ho.stage === "accepted" ? "✓" : "✕"),
      h("div", {},
        h("span", { class: "label" }, "Next"),
        h("h2", {}, open ? [n.who || "someone", h("span", { class: "faint" }, ` · the ${role}`)] : ho.stage === "accepted" ? "Nothing to do" : "Cancelled"))),
    h("p", { class: "ho-say" }, open ? sayText(say) : ho.stage === "accepted"
      ? [`${(ho.to && ho.to.brand) || "The target"} owns the work now. `, ho.from && ho.from.resume ? "The source conversation is below if you need it." : ""]
      : "Nothing to do. The handover's files stay in its folder."),
    cmds.map((c) => cmdLine(c, "Copied — run it in the repository")),
    takeover,
    extra.length && h("div", { class: "ho-more" }, extra.map(([c, what]) => h("div", {}, h("span", { class: "faint ho-more-what" }, what), cmdLine(c, "Copied — run it in the repository", true)))),
    ho.repo ? h("p", { class: "faint ho-in" }, "Run these in ", h("span", { class: "mono", title: ho.repo }, ho.repo_name || ho.repo), " ",
      h("button", { class: "btn small ghost", type: "button", onClick: () => copy(`cd ${shq(ho.repo)}`, "Copied the cd command") }, "Copy cd")) : null);
}

function shq(s) {
  return /^[\w@%+=:,./~-]+$/.test(s) ? s : `'${String(s).replace(/'/g, "'\\''")}'`;
}

/** The three conversations: source, brief writer, target. */
function parties(ho) {
  const row = (label, party, missing) => h("li", { class: "ho-party" },
    h("div", { class: "ho-party-head" }, h("span", { class: "label" }, label),
      party && party.brand ? brandChip(party, label) : null,
      party && party.session ? h("span", { class: "mono faint ho-session", title: party.session }, party.session) : null,
      party && party.pid ? h("span", { class: "faint num" }, `pid ${party.pid}`) : null),
    party && party.resume ? cmdLine(party.resume, "Copied — paste it in a terminal to reopen the conversation", true)
      : h("p", { class: "faint ho-party-none" }, missing));
  return h("article", { class: "card side-card ho-parties" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Conversations"), h("p", { class: "section-sub" }, "Reopen any side where it left off"))),
    h("ul", { class: "list" },
      row("Source", ho.from, "No way back recorded — the source ran outside a known agent."),
      row("Brief written by", ho.writer, "The source itself."),
      row("Target", ho.to, ho.to && ho.to.brand ? `${ho.to.brand} — its conversation appears once it takes over.` : "Anyone — no target named yet.")));
}

function checklist(title, sub, steps, none, verify) {
  const list = steps || [];
  const ok = list.filter((s) => s.ok).length;
  return h("article", { class: "card side-card ho-checks-card" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, title), h("p", { class: "section-sub" }, sub)),
      list.length ? h("span", { class: `ho-tally${ok < list.length ? " is-bad" : ""}` }, `${ok} of ${list.length} passed`) : null),
    list.length ? h("ul", { class: "ho-checks" }, list.map((s) => {
      const warn = s.ok && (s.warnings || []).length;
      const cls = !s.ok ? "is-fail" : warn ? "is-warn" : "is-ok";
      return h("li", { class: cls },
        h("span", { class: "ho-mark", "aria-label": !s.ok ? "failed" : warn ? "passed with warnings" : "passed" }, !s.ok ? "✗" : warn ? "!" : "✓"),
        h("div", { class: "ho-check-main" },
          h("div", { class: "ho-check-line" }, h("span", { class: "mono ho-check-id" }, s.id), h("strong", {}, s.label || s.id),
            s.id === "F" ? h("span", { class: "faint" }, "freeze check") : null),
          (s.problems || []).length ? h("ul", { class: "ho-lines is-err" }, s.problems.map((p) => h("li", {}, sayText(p)))) : null,
          (s.warnings || []).length ? h("ul", { class: "ho-lines is-warn" }, s.warnings.map((w) => h("li", {}, sayText(w)))) : null));
    })) : h("p", { class: "muted ho-none" }, sayText(none)),
    verify && verify.length ? h("div", { class: "ho-verify" },
      h("span", { class: "label" }, "Verify commands auto ran"),
      h("ul", { class: "ho-lines" }, verify.map((v) => h("li", { class: v.ok ? "" : "is-err" },
        h("span", { class: v.ok ? "ho-ok" : "ho-bad" }, v.ok ? "✓ " : "✗ "), h("code", {}, v.command),
        v.exit != null ? h("span", { class: "faint" }, ` · exit ${v.exit}`) : null)))) : null);
}

function processesCard(ho) {
  const procs = ho.processes || [];
  const observed = Math.max(0, ...procs.map((p) => p.observed_at || 0)) || ho.checked_at;
  const alive = (p) => p.alive === true ? badge("alive", "ok")
    : p.alive === false ? (p.expect === "finished" ? badge("finished", "ok") : badge("not running", "err"))
      : badge(p.where === "remote" ? "not checked (remote)" : "unknown");
  const risk = (r) => r === "yes" ? badge("yes — tied to the source", "err") : r === "no" ? badge("no", "ok") : badge("unknown");
  const logAge = (s) => s == null ? null : s < 60 ? `${s}s` : s < 3600 ? `${Math.round(s / 60)}m` : `${Math.round(s / 360) / 10}h`;
  const rows = procs.map((p) => h("tr", { class: p.alive === false && p.expect !== "finished" ? "is-dead" : "" },
    h("td", { class: "ho-p-name" }, h("strong", {}, p.name), p.pid ? h("span", { class: "faint num" }, ` ${p.pid}`) : null,
      p.where === "remote" ? [" ", badge("remote", "info")] : null),
    h("td", { class: "ho-p-cmd" }, h("code", { title: p.command }, p.command || "—")),
    h("td", { class: "ho-p-alive" }, alive(p), p.expect === "finished" && p.alive !== false ? h("span", { class: "faint" }, " expected to finish") : null),
    h("td", { class: "ho-p-owner" }, h("span", { class: "ho-k", "aria-hidden": "true" }, "owner "), p.owner || h("span", { class: "faint" }, "—")),
    h("td", { class: "ho-p-risk" }, h("span", { class: "ho-k", "aria-hidden": "true" }, "orphan risk "), risk(p.orphan_risk)),
    h("td", { class: "ho-p-log" }, p.log ? [h("span", { class: "mono", title: p.log }, p.log), p.log_age_s != null ? h("span", { class: "faint" }, ` · ${logAge(p.log_age_s)} old`) : null] : h("span", { class: "faint" }, "no log"))));
  return h("section", { class: "section" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Processes"),
        h("p", { class: "section-sub" }, procs.length && observed ? ["As of last check, ", since(observed), " — the dashboard never probes them"] : "Jobs the source leaves running for the target")),
      procs.length ? h("span", { class: "faint" }, `${procs.filter((p) => p.alive === true).length} of ${procs.length} alive`) : null),
    procs.length ? h("div", { class: "panel table-wrap" },
      h("table", { class: "data cards ho-ptable" },
        h("thead", {}, h("tr", {}, ["Process", "Command", "Alive", "Owner", "Orphan risk", "Log"].map((x) => h("th", { scope: "col" }, x)))),
        h("tbody", {}, rows)))
      : h("div", { class: "card quiet" }, h("span", { class: "quiet-dot", "aria-hidden": "true" }), h("span", {}, "No running processes in this handover.")));
}

function questionsCard(ho) {
  const q = ho.questions || {};
  const cell = (label, n, cls) => h("div", { class: `ho-q${n && cls ? ` ${cls}` : ""}` }, h("span", { class: "ho-q-n num" }, String(n || 0)), h("span", { class: "label" }, label));
  return h("article", { class: "card side-card" },
    h("div", { class: "section-head" }, h("div", {}, h("h2", {}, "Questions"), h("p", { class: "section-sub" }, "From the target; answered by the source")),
      ho.waived ? badge("checks waived", "warn", "Someone accepted with --waive") : null),
    h("div", { class: "ho-qs" }, cell("open", q.open, "is-open"), cell("answered", q.answered), cell("assumed", q.assumed, "is-assumed"), cell("waived", q.waived, "is-assumed")),
    q.open ? h("p", { class: "faint ho-none" }, "The source answers in answers.md; the target's next check picks it up.") : null);
}

function timelineCard(ho) {
  const events = ho.timeline || [];
  return h("article", { class: "card side-card" },
    h("div", { class: "section-head" }, h("h2", {}, "Timeline")),
    events.length ? h("ol", { class: "ho-timeline" }, events.map((e) => {
      const base = String(e.stage || "").replace(/^re-/, "");
      return h("li", { class: `is-${base}` },
        h("span", { class: "ho-tl-dot", "aria-hidden": "true" }),
        h("div", { class: "ho-tl-main" }, h("strong", {}, e.stage), e.by ? h("span", { class: "faint" }, ` by ${e.by}`) : null),
        h("span", { class: "faint num ho-tl-at", title: fmtAbs(e.at) }, since(e.at)));
    })) : h("p", { class: "muted ho-none" }, "No events recorded."));
}

/** The flow runs the handover driver made, plus any run tagged with it. */
function runsCard(ctx, ho) {
  const tag = `handover:${ho.id}`;
  const ids = [...new Set([...(ho.runs || []), ...ctx.data.runs.filter((r) => (r.tags || []).includes(tag)).map((r) => r.id)])];
  const byId = new Map(ctx.data.runs.map((r) => [r.id, r]));
  return h("article", { class: "card side-card" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Runs"), h("p", { class: "section-sub" }, "Flow runs made for this handover")),
      ids.length ? h("a", { href: `#/runs?tag=${encodeURIComponent(tag)}` }, "In Runs →") : null),
    ids.length ? h("ul", { class: "list ho-runs" }, ids.map((id) => {
      const r = byId.get(id);
      return h("li", {},
        h("div", { class: "main" }, h("div", { class: "line" },
          h("a", { href: `#/runs/${id}` }, h("strong", {}, r ? r.flow : "run")),
          r && r.brand ? h("span", { class: "muted" }, r.brand) : null,
          h("span", { class: "faint" }, r ? since(r.started_at) : "not in history any more"))),
        r ? pill(r.status) : null);
    })) : h("p", { class: "muted ho-none" }, sayText("None — this handover was driven by hand (`auto handover next`), not with `auto handover --to`.")));
}

// ---------- Overview ----------

/** Counts by stage, and the open handovers that need someone. */
export function handoversCard(ctx) {
  const list = (ctx.handovers && ctx.handovers.handovers) || [];
  if (!list.length) return null;
  const n = {};
  for (const x of list) n[x.stage] = (n[x.stage] || 0) + 1;
  const waiting = needingAttention(ctx);
  const stat = (stage, label, cls) => h("a", { class: `chain-stat is-${cls}`, href: `#/handovers?stage=${stage}` },
    h("span", { class: "chain-stat-n num" }, String(n[stage] || 0)), h("span", { class: "chain-stat-l" }, label));
  return h("article", { class: "card side-card ho-card" },
    h("div", { class: "section-head" },
      h("div", {}, h("h2", {}, "Agent handovers"), h("p", { class: "section-sub" }, `${plural(list.length, "handover")} · ${(n.draft || 0) + (n.released || 0)} open`)),
      h("a", { href: "#/handovers" }, "All handovers →")),
    h("div", { class: "chain-stats" },
      stat("draft", "draft", "draft"), stat("released", "released", "run"), stat("accepted", "accepted", "ok"), stat("cancelled", "cancelled", "off")),
    h("div", { class: "side-sub" }, h("span", { class: "label" }, "Needs attention"),
      waiting.length ? h("span", { class: "faint" }, plural(waiting.length, "handover")) : null),
    waiting.length ? h("ul", { class: "list resume-list" }, waiting.slice(0, 3).map((x) => {
      const cmd = nextCommand(x);
      return h("li", {}, h("div", { class: "main" },
        h("div", { class: "line" }, h("a", { href: `#/handovers/${x.id}`, title: x.title || "" }, h("strong", {}, hoName(x))), routeChips(x), stageRail(x)),
        x.title ? h("span", { class: "ho-subtitle" }, x.title) : null,
        h("span", { class: "ho-attn" }, x.attention),
        cmd ? cmdLine(cmd, "Copied — run it in the repository", true) : null));
    }))
      : h("div", { class: "all-clear" }, h("span", { class: "ok-mark", "aria-hidden": "true" }, "✓"), h("p", {}, "Every open handover is moving.")),
    waiting.length > 3 ? h("a", { class: "side-more", href: "#/handovers?attention=1" }, `${waiting.length - 3} more →`) : null);
}

/** A handover in the Overview's "Needs attention" list. */
export function handoverAttentionItem(x) {
  return h("li", { class: "is-handover" },
    h("div", { class: "main" },
      h("div", { class: "line" }, h("a", { href: `#/handovers/${x.id}`, title: x.title || "" }, h("strong", {}, hoName(x))), routeChips(x),
        x.title ? h("span", { class: "faint ho-subtitle-inline" }, x.title) : null),
      h("span", { class: "err-line ho-attn-line", title: (x.attention_all || []).join("\n") }, x.attention)),
    stageBadge(x.stage));
}
