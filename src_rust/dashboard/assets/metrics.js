// Figures computed from /api/runs, shared by every view. No DOM here.
// The counting rules, in one place:
// - a chain and its links are one run: run counts and success rates use
//   top-level runs only (chains and standalone flow runs);
// - spend is counted where it happened, on the flow runs (a chain's links
//   included), never again on the chain record that sums them.

export const DAY = 86400000;

export const isChain = (r) => r.kind === "chain";
/** Top-level runs: chains and standalone flow runs (not a chain's links). */
export const isTop = (r) => !r.parent;

export function runDuration(run, now) {
  if (run.finished_at) return run.finished_at - run.started_at;
  // Only a live run is still going; anything else ended at its last update.
  return (run.status === "running" ? now : run.updated_at || now) - run.started_at;
}

export function median(values) {
  if (!values.length) return null;
  const v = [...values].sort((a, b) => a - b);
  const m = Math.floor(v.length / 2);
  return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2;
}

export function sumUsage(items) {
  const out = { input_tokens: null, output_tokens: null, cost_usd: null, cache_read_tokens: null, cache_write_tokens: null };
  for (const u of items) {
    if (!u) continue;
    for (const k of Object.keys(out)) if (u[k] != null) out[k] = (out[k] || 0) + u[k];
  }
  return out;
}

/** Agents a run used: its per-agent totals, or a comparison's entrants. */
export function runBrands(run) {
  const names = Object.keys(run.by_brand || {});
  if (names.length || run.kind !== "compare") return names;
  return ((run.compare && run.compare.entries) || []).map((e) => e.brand).filter(Boolean);
}

/** Group a chain's link runs by the chain's id. */
export function linkRunsByChain(runs) {
  const out = new Map();
  for (const r of runs) {
    if (!r.parent) continue;
    if (!out.has(r.parent)) out.set(r.parent, []);
    out.get(r.parent).push(r);
  }
  return out;
}

// ---------- tags ----------

export function tagsOf(run) {
  return Array.isArray(run.tags) ? run.tags.filter((t) => typeof t === "string" && t) : [];
}

/** Every tag on a top-level run, most used first. */
export function allTags(runs) {
  const n = new Map();
  for (const r of runs) if (isTop(r)) for (const t of tagsOf(r)) n.set(t, (n.get(t) || 0) + 1);
  return [...n.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([t]) => t);
}

/** Per tag, for runs started since `from`: runs and success from top-level
 *  runs, spend from flow runs (chain links carry their chain's tags). */
export function tagStats(runs, from) {
  const by = new Map();
  const get = (t) => {
    if (!by.has(t)) by.set(t, { tag: t, runs: 0, finished: 0, ok: 0, running: 0, usage: [] });
    return by.get(t);
  };
  for (const r of runs) {
    if (r.started_at < from) continue;
    for (const t of tagsOf(r)) {
      const s = get(t);
      if (isTop(r)) {
        s.runs += 1;
        if (r.status === "running") s.running += 1;
        else { s.finished += 1; if (r.status === "done") s.ok += 1; }
      }
      if (!isChain(r)) s.usage.push(r.usage);
    }
  }
  return [...by.values()].filter((s) => s.runs > 0)
    .map((s) => ({ ...s, usage: sumUsage(s.usage) }))
    .sort((a, b) => b.runs - a.runs || a.tag.localeCompare(b.tag));
}

// ---------- cost caps ----------

const CAP_RE = /cost limit reached/i;

/** The "cost limit reached" message that stopped a run, if one did: from
 *  its error, a chain link's problems, or (full records) a unit's attempts. */
export function costLimitMessage(run) {
  if (run.cost_limit) return capLine(run.cost_limit);
  if (run.error && CAP_RE.test(run.error)) return capLine(run.error);
  for (const l of run.chain || []) for (const p of l.problems || []) if (CAP_RE.test(p)) return capLine(p);
  for (const u of run.units || []) {
    for (const a of u.attempts || []) {
      if (a.error && CAP_RE.test(a.error)) return capLine(a.error);
      for (const s of a.steps || []) if (s.error && CAP_RE.test(s.error)) return capLine(s.error);
    }
  }
  return null;
}

function capLine(text) {
  const m = String(text).match(/cost limit reached[^\n]*/i);
  return m ? m[0] : String(text);
}

// ---------- days ----------

/** The last `n` calendar days in local time, oldest first. Steps dates, not
 *  24-hour blocks, so days around a daylight-saving change stay exact. */
export function lastDays(now, n = 14) {
  const out = [];
  for (let i = n - 1; i >= 0; i--) {
    const start = new Date(now); start.setHours(0, 0, 0, 0); start.setDate(start.getDate() - i);
    const next = new Date(start); next.setDate(next.getDate() + 1);
    out.push({
      start: start.getTime(), end: next.getTime(),
      label: start.toLocaleDateString(), short: start.toLocaleDateString(undefined, { day: "numeric", month: "short" }),
      key: dayKey(start.getTime()),
    });
  }
  return out;
}

/** A local calendar day as "YYYY-MM-DD" (the Runs list's `day` filter). */
export function dayKey(ts) {
  const d = new Date(ts);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** [start, end) of a "YYYY-MM-DD" local day, or null. */
export function dayRange(key) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(key || "");
  if (!m) return null;
  const start = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  const end = new Date(start); end.setDate(end.getDate() + 1);
  return [start.getTime(), end.getTime()];
}

// ---------- why attempts failed ----------

/** Failed attempts by why, across `runs` (flow runs only: a chain's own
 *  record carries no units), most common first: [[kind, n], …]. */
export function failureTally(runs) {
  const n = new Map();
  for (const r of runs) {
    if (isChain(r)) continue;
    for (const [k, v] of Object.entries(r.failures || {})) n.set(k, (n.get(k) || 0) + v);
  }
  return [...n.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
}

/** The Runs list's "issue" filter: [label, test on a run summary]. */
export const ISSUES = {
  retried: ["Retried", (r) => r.retries > 0],
  fallback: ["Fallback agent", (r) => r.fallbacks > 0],
  refused: ["Refused calls", (r) => r.refused > 0],
  capped: ["Cost cap", (r) => !!costLimitMessage(r)],
  "check failed": ["Check failed", (r) => !!(r.failures || {})["check failed"]],
  "timed out": ["Timed out", (r) => !!(r.failures || {})["timed out"]],
  "no change": ["Changed nothing", (r) => !!(r.failures || {})["no change"]],
  "read-only folder": ["Read-only folder changed", (r) => !!(r.failures || {})["read-only folder"]],
  "agent error": ["Agent error", (r) => !!(r.failures || {})["agent error"]],
};

/** A chain's traits for badges: links on KAT, links that continued the
 *  previous link's conversation, findings refused. */
export function chainTraits(run) {
  const links = run.chain || [];
  return {
    kat: links.some((l) => l.findings || (l.kat != null && l.kat !== false)),
    continued: links.filter((l) => l.continued).length,
    refused: links.some((l) => l.findings && l.findings.verdict === "refused"),
  };
}
