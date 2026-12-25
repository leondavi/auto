// Findings (KAT) on a chain's page: each link as a stage, the packet each
// producing link made (the gate's verdict, its size against its budget,
// claims kept and dropped, quotes verified and not found), where it was
// delivered (the next link, or carried past links that changed nothing)
// and whether it was looked at again on delivery. A packet opens in a
// dialog with its claims, quotes (file:line, verified), hypotheses and the
// gate's notes; "Look again now" re-checks every quote as `auto kat show`
// does. Data: /api/runs/<id>/kat (refreshed with the chain while it runs).

import { h, badge, since, copy, cmdLine, plural, fmtAbs, basename, toast } from "./ui.js";
import { icon } from "./icons.js";

const VERDICT = {
  accepted: ["ok", "accepted", "Every claim kept has evidence auto found in the files"],
  trimmed: ["warn", "trimmed", "Over its byte budget: the least important parts were left out, each one named"],
  refused: ["err", "refused", "Not a usable packet: the chain broke at this link"],
  none: ["", "none", "Re-checked by hand (--recheck): no agent ran, so no findings"],
};

/** A link's state on the track (the same rule as the pipeline). */
function stageOf(chain, l) {
  if (l.reused) return "reused";
  if (chain.status !== "running" && (l.status === "running" || l.status === "pending")) return "skipped";
  return l.status || "pending";
}

/** KB with one decimal. */
function kb(n) {
  return `${(n / 1024).toFixed(1)} KB`;
}

/** The packet each link made, from /kat when loaded, else the chain record. */
function katLinks(ctx, run) {
  const k = ctx.kat && ctx.kat.id === run.id ? ctx.kat : null;
  return (run.chain || []).map((l, i) => {
    const x = k && k.links[i] ? k.links[i] : {};
    return { ...l, ...x, findings: x.findings !== undefined ? x.findings : l.findings, status: l.status, reused: l.reused, index: i };
  });
}

/** Does this chain have anything to show on the Findings tab? */
export function hasFindings(run) {
  return (run.chain || []).some((l) => l.findings || (l.kat != null && l.kat !== false));
}

/** The small packet chip on a pipeline edge: verdict colour, size. */
export function packetChip(ctx, run, i, opts = {}) {
  const l = (run.chain || [])[i];
  const f = l && l.findings;
  if (!f) {
    if (l && l.kat != null && l.kat !== false && !opts.quiet) {
      const st = stageOf(run, l);
      if (st === "pending" || st === "running") return h("span", { class: "packet-chip is-pending", title: "This link will hand on findings (KAT)" }, icon("packet", { size: 13 }), st === "running" ? "writing…" : "findings");
    }
    return null;
  }
  const [tone, word, why] = VERDICT[f.verdict] || ["", f.verdict, ""];
  const size = f.bytes && f.max_bytes ? ` · ${kb(f.bytes)} of ${kb(f.max_bytes)}` : "";
  return h("button", {
    class: `packet-chip is-${tone || "plain"}`, type: "button",
    title: `Findings from link ${i + 1}: ${word}${size}. ${why}. Open the packet.`,
    "aria-label": `Open the findings link ${i + 1} handed on: ${word}`,
    onClick: (e) => { e.stopPropagation(); openPacket(ctx, run, i); },
  }, icon("packet", { size: 13 }), word, f.claims != null && f.verdict !== "refused" ? h("span", { class: "pc-n num" }, String(f.claims)) : null);
}

/** Packets crossing the edge after link `i` (made at or before it,
 *  delivered past it): [{ from, made }]. Needs /kat for deliveries. */
export function crossing(ctx, run, i) {
  const k = ctx.kat && ctx.kat.id === run.id ? ctx.kat : null;
  if (!k) return [];
  return k.links.filter((x) => x.index <= i && (x.delivered_to || []).some((to) => to > i))
    .map((x) => ({ from: x.index, made: x.index === i }));
}

// ---------- the Findings tab ----------

export function katTrack(ctx, run) {
  const links = katLinks(ctx, run);
  const producers = links.filter((l) => l.findings);
  const loaded = ctx.kat && ctx.kat.id === run.id;
  const tally = { accepted: 0, trimmed: 0, refused: 0 };
  let verified = 0, failed = 0, dropped = 0;
  for (const l of producers) {
    if (l.findings.verdict in tally) tally[l.findings.verdict] += 1;
    verified += (l.quotes && l.quotes.verified) || 0;
    failed += (l.quotes && l.quotes.failed) || 0;
    dropped += l.findings.claims_dropped || 0;
  }
  const head = h("div", { class: "kat-head" },
    h("div", {},
      h("h2", {}, icon("packet", { size: 18, class: "ic-lead" }), "Findings"),
      h("p", { class: "section-sub" }, producers.length
        ? `${plural(producers.length, "packet")} · ${[tally.accepted && `${tally.accepted} accepted`, tally.trimmed && `${tally.trimmed} trimmed`, tally.refused && `${tally.refused} refused`].filter(Boolean).join(" · ")}`
        : "No link has handed on findings yet.")),
    h("div", { class: "kat-stats" },
      stat("Quotes verified", String(verified), "ok"),
      stat("Not found", String(failed), failed ? "warn" : ""),
      stat("Claims dropped", String(dropped), dropped ? "warn" : "")));

  const rows = [];
  links.forEach((l, i) => {
    const st = stageOf(run, l);
    const received = (l.received || []);
    rows.push(h("li", { class: `kt-stage is-${st}` },
      h("span", { class: "kt-node", "aria-hidden": "true" }),
      h("div", { class: "kt-body" },
        h("div", { class: "kt-line" },
          h("span", { class: "kt-num num" }, String(i + 1)), h("strong", {}, l.flow),
          h("span", { class: `link-state is-${st}` }, STAGE_WORD[st] || st),
          l.continued ? h("span", { class: "badge thread-badge", title: "Continued the previous link's conversation" }, icon("thread", { size: 12 }), "same conversation") : null,
          l.untouched ? h("span", { class: "badge", title: "Changed nothing: findings made before it travel on past it" }, "changed nothing") : null),
        received.length ? h("p", { class: "kt-received" }, icon("arrow", { size: 13 }), h("span", {}, "received ",
          received.map((r, n) => [n ? ", " : "", h("button", { class: "linkish", type: "button", onClick: () => openPacket(ctx, run, r.from) }, `link ${r.from + 1}'s findings`),
            r.through ? h("span", { class: "faint" }, " (carried past links that changed nothing)") : null])),
          st === "pending" || st === "skipped" ? h("span", { class: "faint" }, " · not delivered yet")
            : h("span", { class: "kt-fresh", title: "auto looked at every quote again before handing the packet over" }, " · ", icon("eye", { size: 13 }), "looked at again on delivery")) : null)));
    if (l.findings) rows.push(h("li", { class: "kt-cargo" }, h("span", { class: "kt-rail", "aria-hidden": "true" }), cargo(ctx, run, l, links)));
    else if (l.kat != null && l.kat !== false && (st === "pending" || st === "running") && i + 1 < links.length) {
      rows.push(h("li", { class: "kt-cargo" }, h("span", { class: "kt-rail", "aria-hidden": "true" }),
        h("div", { class: "cargo is-waiting" }, icon("packet", { size: 16 }), h("span", {}, st === "running" ? "Writing its findings…" : "Will hand on findings when it has run"))));
    }
  });

  return h("section", { class: "section card kat" }, head,
    !loaded && producers.length ? h("p", { class: "faint" }, "Loading the packets…") : null,
    h("ol", { class: "kat-track", "aria-label": "Links and the findings they handed on" }, rows));
}

const STAGE_WORD = { ok: "ok", failed: "flow failed", broken: "handover refused", skipped: "not run", pending: "waiting", running: "running", reused: "reused" };

function stat(label, value, tone) {
  return h("div", { class: `kat-stat${tone ? ` is-${tone}` : ""}` }, h("span", { class: "num" }, value), h("span", { class: "label" }, label));
}

/** A packet on the track: verdict, size meter, counts, where it went. */
function cargo(ctx, run, l, links) {
  const f = l.findings;
  const [tone, word, why] = VERDICT[f.verdict] || ["", f.verdict, ""];
  const pct = f.bytes && f.max_bytes ? Math.min(100, (100 * f.bytes) / f.max_bytes) : 0;
  const to = l.delivered_to || [];
  // Links it was carried past (they changed nothing), 1-based.
  const past = [...new Set(to.filter((k) => k > l.index + 1).flatMap((k) => Array.from({ length: k - l.index - 1 }, (_, n) => l.index + 2 + n)))];
  const delivered = to.length ? h("p", { class: "cargo-to" }, icon("arrow", { size: 13 }),
    h("span", {}, "delivered to ", to.map((k, n) => [n ? ", " : "", h("strong", {}, `link ${k + 1}`), " ", h("span", { class: "faint" }, links[k] ? links[k].flow : "")]),
      past.length ? h("span", { class: "faint" }, ` · carried past link ${past.join(", ")}, which changed nothing`) : null))
    : f.verdict === "refused" ? h("p", { class: "cargo-to is-err" }, icon("x", { size: 13 }), "not delivered: the chain broke here")
      : l.index + 1 >= links.length ? h("p", { class: "cargo-to faint" }, "the last link: nobody to hand it to")
        : h("p", { class: "cargo-to faint" }, icon("clock", { size: 13 }), "waiting for the next link");
  const open = () => openPacket(ctx, run, l.index);
  return h("div", {
    class: `cargo is-${tone || "plain"}`, role: "button", tabindex: "0", id: `cargo-${l.index}`, "aria-label": `Open link ${l.index + 1}'s findings: ${word}`,
    onClick: (e) => { if (!e.target.closest("button")) open(); },
    onKeydown: (e) => { if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) { open(); e.preventDefault(); } },
  },
    h("div", { class: "cargo-top" },
      h("span", { class: "cargo-mark", "aria-hidden": "true" }, icon("packet", { size: 18 })),
      h("span", { class: "cargo-title" }, `Findings from link ${l.index + 1}`),
      badge(word, tone, why),
      h("span", { class: "cargo-open", "aria-hidden": "true" }, "Open", icon("arrow", { size: 13 }))),
    f.verdict !== "refused" ? h("div", { class: "cargo-figs" },
      h("span", { class: "cargo-size" },
        h("span", { class: "num" }, f.bytes ? kb(f.bytes) : "—"), h("span", { class: "faint" }, f.max_bytes ? ` of ${kb(f.max_bytes)}` : ""),
        h("span", { class: `cargo-meter${pct > 95 ? " is-full" : ""}`, role: "img", "aria-label": `${Math.round(pct)}% of its budget` }, h("span", { css: { width: `${pct}%` } }))),
      fig(f.claims === 1 ? "claim" : "claims", f.claims), f.claims_dropped ? fig("dropped", f.claims_dropped, "warn") : null, fig(f.hypotheses === 1 ? "hypothesis" : "hypotheses", f.hypotheses),
      l.quotes ? fig(l.quotes.verified === 1 ? "quote ✓" : "quotes ✓", l.quotes.verified, "ok") : null, l.quotes && l.quotes.failed ? fig("not found ✗", l.quotes.failed, "warn") : null)
      : h("p", { class: "cargo-why" }, (f.notes || [])[0] || "refused"),
    delivered);
}

function fig(label, n, tone) {
  return h("span", { class: `cargo-fig${tone ? ` is-${tone}` : ""}` }, h("span", { class: "num" }, String(n || 0)), " ", label);
}

// ---------- the packet dialog ----------

let dialog = null;
let shown = null;    // the packet open now ("<chain id>:<link>")
let current = null;  // the app context that opened it

/** Open the packet a deep link names (?packet=N, 1-based), once. */
export function packetFromRoute(ctx, run) {
  const n = Number(ctx.route.params.packet);
  if (!Number.isInteger(n) || n < 1 || !ctx.kat || ctx.kat.id !== run.id) return;
  if (shown === `${run.id}:${n - 1}`) return;
  setTimeout(() => openPacket(ctx, run, n - 1), 0);
}

/** Open link `i`'s packet in a dialog. */
export function openPacket(ctx, run, i) {
  if (!dialog) {
    dialog = h("dialog", { class: "dialog packet-dialog", "aria-labelledby": "packet-title" });
    dialog.addEventListener("click", (e) => { if (e.target === dialog) dialog.close(); });
    // Closing forgets a deep link to the packet (#/runs/<id>?packet=N).
    dialog.addEventListener("close", () => {
      shown = null;
      if (current && current.route.params.packet) {
        const { packet, ...rest } = current.route.params;
        current.setParams(rest);
      }
    });
    document.body.append(dialog);
  }
  const draw = (fresh) => {
    const links = katLinks(ctx, run);
    const l = links[i];
    if (!l) return;
    dialog.replaceChildren(packetBody(ctx, run, l, fresh, draw));
  };
  shown = `${run.id}:${i}`;
  current = ctx;
  draw(null);
  if (!dialog.open) dialog.showModal();
}

function packetBody(ctx, run, l, fresh, redraw) {
  const f = l.findings || {};
  const p = l.packet;
  const [tone, word, why] = VERDICT[f.verdict] || ["", f.verdict || "—", ""];
  const lookAgain = async (btn) => {
    btn.disabled = true;
    btn.replaceChildren(icon("refresh", { size: 14, class: "spinning" }), "Looking…");
    try {
      const res = await fetch(`/api/runs/${encodeURIComponent(run.id)}/kat/fresh`, { cache: "no-store" });
      if (!res.ok) throw new Error(`${res.status}`);
      const k = await res.json();
      redraw(k.links[l.index] ? k.links[l.index].fresh : null);
    } catch (e) {
      toast(`Could not look again (${e.message || e})`, "err");
      redraw(null);
    }
  };
  const claims = p ? p.claims || [] : [];
  return h("div", { class: "packet" },
    h("div", { class: "packet-head" },
      h("div", {},
        h("span", { class: "eyebrow" }, `Link ${l.index + 1} · ${l.flow}`),
        h("h2", { id: "packet-title" }, "Findings", badge(word, tone, why))),
      h("button", { class: "icon-btn", type: "button", "aria-label": "Close", onClick: () => dialog.close() }, icon("close", { size: 16 }))),
    p ? h("div", { class: "packet-meta" },
      h("span", {}, h("strong", { class: "num" }, kb(p.bytes)), ` of ${kb(p.max_bytes)}`),
      h("span", {}, plural(claims.length, "claim")),
      f.claims_dropped ? h("span", { class: "is-warn" }, `${f.claims_dropped} dropped for the budget`) : null,
      h("span", {}, plural((p.hypotheses || []).length, "hypothesis").replace("hypothesiss", "hypotheses")),
      p.admitted_at ? h("span", { class: "faint", title: fmtAbs(p.admitted_at) }, "admitted ", since(p.admitted_at)) : null,
      p.git_head ? h("span", { class: "mono faint", title: p.git_head }, `@${p.git_head.slice(0, 8)}`) : null) : null,
    p ? h("p", { class: "packet-summary" }, p.summary) : null,
    !p && f.verdict === "refused" ? h("div", { class: "alert err" }, icon("alert", { size: 16 }), h("div", { class: "alert-body" },
      h("strong", {}, "Refused: "), (f.notes || []).join("; ") || "no usable packet")) : null,
    !p && f.verdict !== "refused" && f.file ? h("p", { class: "muted" }, "The packet file isn't in the run history any more.") : null,
    !f.verdict ? h("p", { class: "muted" }, "This link hasn't handed on findings yet.") : null,

    claims.length ? h("section", { class: "packet-sec" },
      h("div", { class: "packet-sec-head" }, h("h3", {}, "Claims"),
        h("button", { class: "btn small", type: "button", onClick: (e) => lookAgain(e.currentTarget), title: "Read every quoted file again now, as auto kat show does (read-only)" },
          icon("eye", { size: 14 }), fresh ? "Look again" : "Look again now")),
      fresh && fresh.code_moved ? h("p", { class: "alert warn" }, icon("info", { size: 15 }), "The repository has new commits since this packet was made.") : null,
      h("ol", { class: "claims" }, claims.map((c, ci) => h("li", { class: "claim" },
        h("p", { class: "claim-text" }, c.claim),
        h("ul", { class: "evidence" }, (c.evidence || []).map((e, ei) => evidence(e, fresh && fresh.claims && fresh.claims[ci] ? fresh.claims[ci][ei] : null))))))) : null,

    p && (p.hypotheses || []).length ? h("section", { class: "packet-sec" }, h("h3", {}, "Hypotheses ", h("span", { class: "faint" }, "to test, not facts")),
      h("ul", { class: "plain-list" }, p.hypotheses.map((x) => typeof x === "string" ? h("li", {}, x)
        : h("li", {}, x.claim, x.test ? h("span", { class: "muted" }, ` — test: ${x.test}`) : null)))) : null,
    p && (p.open_questions || []).length ? h("section", { class: "packet-sec" }, h("h3", {}, "Open questions"),
      h("ul", { class: "plain-list" }, p.open_questions.map((q) => h("li", {}, q)))) : null,
    p && (p.next_focus || []).length ? h("section", { class: "packet-sec" }, h("h3", {}, "Where to look next"),
      h("ul", { class: "plain-list" }, p.next_focus.map((x) => typeof x === "string" ? h("li", { class: "mono" }, x)
        : h("li", {}, h("span", { class: "mono" }, x.path), x.why ? h("span", { class: "muted" }, ` — ${x.why}`) : null)))) : null,
    p && (p.not_examined || []).length ? h("p", { class: "muted packet-ne" }, "Not examined in depth: ",
      p.not_examined.map((x) => (typeof x === "string" ? x : x.path)).join(", ")) : null,
    ((p && p.notes) || (!p && f.notes) || []).length ? h("section", { class: "packet-sec" }, h("h3", {}, "What the gate did"),
      h("ul", { class: "gate-notes" }, ((p && p.notes) || f.notes).map((n) => h("li", {}, icon(/^demoted|left out|not found/.test(n) ? "alert" : "info", { size: 14 }), h("span", {}, n))))) : null,
    f.file || f.raw ? h("section", { class: "packet-sec packet-files" },
      f.file ? cmdLine(`auto kat show ${f.file}`, { mini: true, what: "Copied — run it to see the packet as the next link gets it" }) : null,
      f.raw ? cmdLine(`auto kat check ${f.raw}`, { mini: true, what: "Copied — run it to re-test what the agent wrote" }) : null,
      l.whole ? h("p", { class: "faint" }, "The whole packet, before trimming, is saved next to it (kat.whole.json).") : null) : null);
}

function evidence(e, fresh) {
  const where = e.lines ? `${e.path}:${e.lines[0]}${e.lines[1] !== e.lines[0] ? `–${e.lines[1]}` : ""}` : e.path;
  const quote = e.exact != null ? e.exact : e.absent;
  return h("li", { class: `ev${fresh && fresh.stale ? " is-stale" : ""}` },
    h("div", { class: "ev-head" },
      h("button", { class: "linkish mono", type: "button", title: `Copy ${where}`, onClick: () => copy(where, `Copied ${basename(where)}`) }, icon("file", { size: 13 }), where),
      e.absent != null ? badge("must be absent", "info", "Evidence that this text is NOT in the file") : null,
      h("span", { class: "ev-ok", title: e.matches > 1 ? `Found in ${e.matches} places` : "Found where quoted" }, icon("check", { size: 13 }), "verified", e.matches > 1 ? ` ×${e.matches}` : ""),
      e.changed_during_step ? badge("changed during the step", "warn", "The file changed while the producing link ran") : null,
      fresh ? h("span", { class: `ev-fresh${fresh.stale ? " is-stale" : ""}` }, icon(fresh.stale ? "alert" : "eye", { size: 13 }), fresh.label) : null),
    quote ? h("pre", { class: "ev-quote" }, e.quoted || quote) : null,
    e.shows ? h("p", { class: "ev-shows muted" }, e.shows) : null);
}
