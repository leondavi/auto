// auto dashboard — app shell: routing (#/view?params), live polling with
// back-off, rendering, theme, keyboard shortcuts and finish notifications.

import { h, toast, tickTimes, plural, copy } from "./ui.js";
import { icon } from "./icons.js";
import { runsView, flowsView, agentsView } from "./views-list.js";
import { overview } from "./views-overview.js";
import { runView, rerunCommand } from "./views-run.js";
import { resumeCommand, flowResumeCommand } from "./views-chain.js";
import { hasFindings } from "./views-kat.js";
import { compareView, defaultPartner } from "./views-compare.js";
import { handoversView, handoverView, needingAttention } from "./views-handover.js";
import { timersView, timerView } from "./views-timers.js";

const FAST = 2000;   // while anything runs
const SLOW = 8000;   // otherwise
const MAX_BACKOFF = 30000;
const META_EVERY = 30000; // flows and agents lists
// A request that hasn't answered in this long is given up (a server that
// was suspended, or a computer that slept, keeps the connection open).
const FETCH_TIMEOUT = 15000;
// No good answer for this long: the page says so instead of "Live".
const STALE_AFTER = 25000;

const ctx = {
  data: { runs: [], counts: { running: 0, done: 0, error: 0, interrupted: 0, total: 0 }, now: Date.now(), home: "", version: "" },
  flows: null,
  agents: null,
  run: null,          // the run shown in the detail view
  kat: null,          // /api/runs/<id>/kat for the chain shown
  cmp: { a: null, b: null }, // full records of the two runs compared
  handovers: null,    // /api/handovers
  timers: null,       // /api/timers
  timer: null,        // the timer shown in its own page
  handover: null,     // the handover shown in its own page
  route: { view: "overview", params: {}, id: null },
  // selId: the run selected with j/k (by id, so it survives re-renders and
  // expanded chains); open: chains expanded in Runs; chart: runs or spend.
  // intro: chain pages whose pipeline has played its entrance already;
  // marked: runs picked with x in Runs, to compare.
  state: { limit: 50, selId: null, visible: [], expanded: new Set(), collapsed: new Set(), open: new Set(), chart: "runs", days: 14, searchTimer: 0, intro: new Set(), marked: [] },
  navigate(hash) { if (location.hash !== hash) location.hash = hash; else render(); },
  setParams(params) {
    const qs = new URLSearchParams(Object.entries(params).filter(([, v]) => v !== undefined && v !== ""));
    const base = ctx.route.id ? `#/${LIST_OF[ctx.route.view]}/${ctx.route.id}` : `#/${ctx.route.view}`;
    const before = ctx.route.view === "compare" ? `${ctx.route.params.a}|${ctx.route.params.b}` : "";
    const next = qs.toString() ? `${base}?${qs}` : base;
    history.replaceState(null, "", next);
    parseRoute();
    ctx.state.limit = 50;
    ctx.state.selId = null; // the list is a different one now
    render();
    if (ctx.route.view === "compare" && `${ctx.route.params.a}|${ctx.route.params.b}` !== before) refreshSoon();
  },
  rerender() { render(); },
};

let loaded = false;
let inFlight = false;     // one poll at a time
let again = false;        // a refresh was asked for while one was running
let backTo = "#/runs";    // where Esc returns from a run (keeps filters)
let backToHo = "#/handovers";
let backToTm = "#/timers";
let lastRunsText = "";
let lastRunText = "";
let lastKatText = "";
let lastCmpText = "";
let lastHosText = "", lastHoText = "", hosAt = 0;
let lastTimersText = "", timersAt = 0, lastTimerText = "";
let failures = 0;
let timer = 0;
let lastOk = 0;
let previousStatus = new Map();
let flowsAt = 0, agentsAt = 0, lastFlowsText = "", lastAgentsText = "";

// ---------- routing ----------

/** The list each detail view belongs to (its tab, and its URL). */
const LIST_OF = { run: "runs", handover: "handovers", timer: "timers" };

function parseRoute() {
  const raw = location.hash.replace(/^#\/?/, "");
  const [path, query] = raw.split("?");
  const parts = (path || "overview").split("/").filter(Boolean);
  const params = Object.fromEntries(new URLSearchParams(query || ""));
  if (parts[0] === "runs" && parts[1]) {
    ctx.route = { view: "run", params, id: decodeURIComponent(parts[1]) };
  } else if (parts[0] === "handovers" && parts[1]) {
    ctx.route = { view: "handover", params, id: decodeURIComponent(parts[1]) };
  } else if (parts[0] === "timers" && parts[1]) {
    ctx.route = { view: "timer", params, id: decodeURIComponent(parts[1]) };
  } else {
    const view = ["overview", "runs", "flows", "agents", "handovers", "timers", "compare"].includes(parts[0]) ? parts[0] : "overview";
    ctx.route = { view, params, id: null };
  }
}

window.addEventListener("hashchange", (e) => {
  const before = `${ctx.route.view}:${ctx.route.id}`;
  const from = e.oldURL && e.oldURL.includes("#") ? e.oldURL.slice(e.oldURL.indexOf("#")) : "";
  parseRoute();
  if (ctx.route.view === "run" && from && !from.startsWith("#/runs/")) backTo = from;
  if (ctx.route.view === "handover" && from && !from.startsWith("#/handovers/")) backToHo = from.startsWith("#/runs/") ? "#/handovers" : from;
  if (ctx.route.view === "timer" && from && !from.startsWith("#/timers/")) backToTm = from.startsWith("#/runs/") ? "#/timers" : from;
  ctx.state.selId = null;
  if (ctx.route.id && `${ctx.route.view}:${ctx.route.id}` !== before) {
    ctx.run = null; lastRunText = ""; ctx.handover = null; lastHoText = ""; ctx.kat = null; lastKatText = ""; ctx.timer = null; lastTimerText = ""; refresh();
  } else if (ctx.route.view === "compare") refreshSoon();
  render();
  document.getElementById("view").focus({ preventScroll: true });
  window.scrollTo(0, 0);
});

// ---------- data ----------

async function getJson(url) {
  // Never wait forever: a hung request would stop every later poll.
  const abort = new AbortController();
  const timeout = setTimeout(() => abort.abort(), FETCH_TIMEOUT);
  try {
    const res = await fetch(url, { cache: "no-store", headers: { Accept: "application/json" }, signal: abort.signal });
    if ((res.status === 404 || res.status === 400) && ["/api/runs/", "/api/handovers/", "/api/timers/"].some((p) => url.startsWith(p))) {
      // A run, handover or timer that isn't there, or an id that can't be
      // one (a typed or pasted link): "not found", not "the server is down".
      if (res.status === 404) return { missing: true };
      const body = await res.json().catch(() => null);
      if (body && body.error && body.error.code === "bad_id") return { missing: true };
    }
    if (!res.ok) throw new Error(`${res.status} ${res.statusText}`);
    return await res.text();
  } finally {
    clearTimeout(timeout);
  }
}

/** Ignore the clock field when deciding whether anything changed. */
function stable(text) {
  return typeof text === "string" ? text.replace(/"now":\d+,?/, "") : text;
}

async function refresh() {
  if (inFlight) { again = true; return false; }
  clearTimeout(timer);
  if (document.hidden) { setLive("paused"); return false; }
  inFlight = true;
  let changed = false;
  let ok = false;
  try {
    const text = await getJson("/api/runs");
    if (stable(text) !== stable(lastRunsText)) {
      lastRunsText = text;
      const data = JSON.parse(text);
      // A chain and its links are one run to the user: count top-level runs.
      const top = data.runs.filter((r) => !r.parent);
      data.counts = { total: top.length, running: 0, done: 0, error: 0, interrupted: 0 };
      for (const r of top) if (r.status in data.counts) data.counts[r.status] += 1;
      notifyFinished(data.runs);
      ctx.data = data;
      changed = true;
    } else {
      ctx.data.now = Date.now();
    }
    if (ctx.route.view === "run" && ctx.route.id) {
      const wanted = ctx.route.id;
      const res = await getJson(`/api/runs/${encodeURIComponent(wanted)}`);
      // Drop the answer if the user has moved on to another run meanwhile.
      if (ctx.route.id === wanted) {
        if (typeof res === "object") { ctx.run = res; changed = true; } else if (stable(res) !== stable(lastRunText)) {
          lastRunText = res;
          ctx.run = JSON.parse(res);
          changed = true;
        }
      }
    }
    // A chain's findings (KAT), with the chain, while its page is open.
    if (ctx.route.view === "run" && ctx.run && ctx.run.id === ctx.route.id && ctx.run.kind === "chain" && hasFindings(ctx.run)) {
      const wanted = ctx.route.id;
      const res = await getJson(`/api/runs/${encodeURIComponent(wanted)}/kat`);
      if (ctx.route.id === wanted && typeof res === "string" && stable(res) !== stable(lastKatText)) {
        lastKatText = res;
        ctx.kat = JSON.parse(res);
        changed = true;
      }
    }
    // Compare: B defaults to the previous run of A's flow; both in full.
    if (ctx.route.view === "compare") {
      const p = ctx.route.params;
      if (p.a && !p.b) {
        const b = defaultPartner(ctx.data.runs, p.a);
        if (b) { history.replaceState(null, "", `#/compare?a=${encodeURIComponent(p.a)}&b=${encodeURIComponent(b)}`); parseRoute(); changed = true; }
      }
      const { a, b } = ctx.route.params;
      if (a && b) {
        const [ra, rb] = await Promise.all([getJson(`/api/runs/${encodeURIComponent(a)}`), getJson(`/api/runs/${encodeURIComponent(b)}`)]);
        const text = `${typeof ra === "string" ? stable(ra) : "-"}|${typeof rb === "string" ? stable(rb) : "-"}`;
        if (text !== lastCmpText) {
          lastCmpText = text;
          ctx.cmp = { a: typeof ra === "string" ? JSON.parse(ra) : null, b: typeof rb === "string" ? JSON.parse(rb) : null };
          changed = true;
        }
      }
    }
    // Handovers: every poll where they're shown, else now and then (the
    // tab's attention count).
    const view = ctx.route.view;
    if (["overview", "handovers", "handover"].includes(view) || !hosAt || Date.now() - hosAt > META_EVERY) {
      const text = await getJson("/api/handovers");
      if (stable(text) !== stable(lastHosText)) { lastHosText = text; ctx.handovers = JSON.parse(text); changed = true; }
      hosAt = Date.now();
    }
    if (view === "handover" && ctx.route.id) {
      const wanted = ctx.route.id;
      const res = await getJson(`/api/handovers/${encodeURIComponent(wanted)}`);
      if (ctx.route.id === wanted) {
        if (typeof res === "object") { ctx.handover = res; changed = true; } else if (stable(res) !== stable(lastHoText)) {
          lastHoText = res;
          ctx.handover = JSON.parse(res);
          changed = true;
        }
      }
    }
    // Timers: every poll while shown, else now and then (the tab's count).
    if (view === "timers" || view === "timer" || !timersAt || Date.now() - timersAt > META_EVERY) {
      const text = await getJson("/api/timers");
      if (stable(text) !== stable(lastTimersText)) { lastTimersText = text; ctx.timers = JSON.parse(text); changed = true; }
      timersAt = Date.now();
    }
    if (view === "timer" && ctx.route.id) {
      const wanted = ctx.route.id;
      const res = await getJson(`/api/timers/${encodeURIComponent(wanted)}`);
      if (ctx.route.id === wanted) {
        if (typeof res === "object") { ctx.timer = res; changed = true; } else if (res !== lastTimerText) {
          lastTimerText = res;
          ctx.timer = JSON.parse(res);
          changed = true;
        }
      }
    }
    // Flows and agents change rarely (a new flow, an agent installed):
    // re-read them every half minute while their tab is open.
    const stale = (at) => !at || Date.now() - at > META_EVERY;
    if (ctx.route.view === "flows" && (!ctx.flows || stale(flowsAt))) {
      const text = await getJson("/api/flows");
      if (text !== lastFlowsText) { lastFlowsText = text; ctx.flows = JSON.parse(text); changed = true; }
      flowsAt = Date.now();
    }
    if (ctx.route.view === "agents" && (!ctx.agents || stale(agentsAt))) {
      const text = await getJson("/api/agents");
      if (text !== lastAgentsText) { lastAgentsText = text; ctx.agents = JSON.parse(text); changed = true; }
      agentsAt = Date.now();
    }
    failures = 0;
    lastOk = Date.now();
    loaded = true;
    ok = true;
    if (!renderError) banner(null);
    setLive("live");
  } catch (err) {
    failures += 1;
    setLive("offline");
    banner(stoppedByItself()
      ? "The background dashboard stopped by itself after its 4 hours. Run `auto dashboard` to start it again."
      : "The dashboard server is not responding — retrying. If you closed auto, run `auto dashboard` again.", true);
  } finally {
    inFlight = false;
  }
  if (changed) softRender();
  if (again) { again = false; return refresh(); }
  schedule();
  return ok;
}

function schedule() {
  const anyRunning = ctx.data.counts && ctx.data.counts.running > 0;
  const delay = failures ? Math.min(MAX_BACKOFF, FAST * 2 ** (failures - 1)) : anyRunning || (ctx.run && ctx.run.status === "running") ? FAST : SLOW;
  timer = setTimeout(refresh, delay);
}

/** A background dashboard whose time is up (it stops by itself). */
function stoppedByItself() {
  return !!ctx.data.stops_at && Date.now() >= ctx.data.stops_at - 5000;
}

/** Toast when a run we saw running has finished: chains and standalone
 *  runs only (a chain's links finish while it goes on). */
function notifyFinished(runs) {
  const next = new Map(runs.map((r) => [r.id, r.status]));
  if (previousStatus.size) {
    for (const r of runs) {
      if (!r.parent && previousStatus.get(r.id) === "running" && r.status !== "running") {
        const msg = `${r.flow} ${r.status === "done" ? "finished" : r.status} — ${r.units_ok} of ${r.units_total || r.units_done} ok`;
        toast(msg, r.status === "done" ? "ok" : "err", 6000);
      }
    }
  }
  previousStatus = next;
}

let visibleAt = Date.now();
document.addEventListener("visibilitychange", () => { if (!document.hidden) { visibleAt = Date.now(); refresh(); } else setLive("paused"); });

// ---------- chrome ----------

function setLive(mode) {
  const el = document.getElementById("live");
  el.classList.toggle("is-live", mode === "live");
  el.classList.toggle("is-offline", mode === "offline" || mode === "stale");
  el.classList.toggle("is-paused", mode === "paused");
  el.title = lastOk ? `Last update ${new Date(lastOk).toLocaleTimeString()}` : "";
  const text = el.querySelector(".live-text");
  if (mode === "paused") text.textContent = "Paused";
  else if (mode === "offline") text.textContent = "Offline · retrying";
  else if (mode === "stale") text.textContent = "Not updating · retrying";
  else text.textContent = ctx.data.counts.running ? `Live · ${ctx.data.counts.running} running` : "Live";
}

function banner(message, retry = false) {
  const el = document.getElementById("banner");
  el.hidden = !message;
  el.replaceChildren();
  if (!message) return;
  el.append(icon("alert", { size: 16 }), h("span", { class: "banner-text" }, message),
    retry ? h("button", { class: "btn small", type: "button", onClick: () => refresh() }, icon("refresh", { size: 13 }), "Retry now") : null);
}

function chrome() {
  for (const a of document.querySelectorAll(".tabs a")) {
    const active = a.dataset.tab === (ctx.route.view === "compare" ? "runs" : LIST_OF[ctx.route.view] || ctx.route.view);
    a.setAttribute("aria-selected", String(active));
    a.tabIndex = active ? 0 : -1;
    // On a narrow screen the tab bar scrolls: keep the current tab in view.
    if (active) {
      const bar = a.parentElement.getBoundingClientRect(), tab = a.getBoundingClientRect();
      if (tab.left < bar.left || tab.right > bar.right) a.parentElement.scrollLeft += tab.left - bar.left - 16;
    }
  }
  const c = ctx.data.counts;
  const count = document.getElementById("count-runs");
  const recentErrors = ctx.data.runs.filter((r) => r.status === "error" && r.started_at > Date.now() - 86400000).length;
  count.textContent = c.running ? String(c.running) : recentErrors ? String(recentErrors) : "";
  count.className = `tab-count${!c.running && recentErrors ? " is-error" : ""}`;
  count.title = c.running ? `${plural(c.running, "run")} running` : recentErrors ? `${plural(recentErrors, "error")} in the last 24h` : "";
  const hoCount = document.getElementById("count-handovers");
  const attn = needingAttention(ctx).length;
  hoCount.textContent = attn ? String(attn) : "";
  hoCount.className = `tab-count${attn ? " is-warn" : ""}`;
  hoCount.title = attn ? `${plural(attn, "handover")} need${attn === 1 ? "s" : ""} attention` : "";
  const tmCount = document.getElementById("count-timers");
  const activeTimers = ((ctx.timers && ctx.timers.timers) || []).filter((t) => !t.end).length;
  tmCount.textContent = activeTimers ? String(activeTimers) : "";
  tmCount.className = "tab-count";
  tmCount.title = activeTimers ? `${plural(activeTimers, "timer")} active` : "";
  document.title = c.running ? `(${c.running}) running · auto` : "auto · dashboard";
  const where = document.getElementById("home-path");
  where.textContent = ctx.data.history ? `runs: ${ctx.data.history}` : "";
  where.title = ctx.data.home ? `Every auto run on this computer is recorded here. Flows: ${ctx.data.home}` : "";
  document.getElementById("version").textContent = ctx.data.version ? `v${ctx.data.version}` : "";
  paintStops();
}

/** A background dashboard stops by itself: say when, in the footer. */
function paintStops() {
  const stops = document.getElementById("stops");
  const left = ctx.data.stops_at ? ctx.data.stops_at - Date.now() : null;
  stops.textContent = left == null ? "" : left > 0 ? ` · stops by itself in ${fmtLeft(left)}` : " · stopped by itself";
  stops.title = ctx.data.stops_at ? `A background dashboard serves for 4 hours. Stop it sooner with auto dashboard --stop. Stops at ${new Date(ctx.data.stops_at).toLocaleTimeString()}.` : "";
}

/** "3h 12m", "8m": time left, rounded up to the minute. */
function fmtLeft(ms) {
  const mins = Math.ceil(ms / 60000);
  const hh = Math.floor(mins / 60), m = mins % 60;
  return hh ? (m ? `${hh}h ${m}m` : `${hh}h`) : `${m}m`;
}

// ---------- rendering ----------

let renderError = false;

/** Render, but never let a rendering bug stop the live updates: show it in
 *  the banner and keep polling. */
function render() {
  dirty = false;
  try {
    paint();
    if (renderError) { renderError = false; banner(null); }
  } catch (err) {
    renderError = true;
    console.error(err);
    banner(`Part of this page could not be drawn (${err && err.message ? err.message : err}). It keeps updating; try another tab or press r.`);
  }
}

/** True while the user has text selected on the page (copying output). */
function selecting() {
  const sel = window.getSelection && window.getSelection();
  if (!sel || sel.isCollapsed || !sel.rangeCount) return false;
  return document.getElementById("view").contains(sel.getRangeAt(0).commonAncestorContainer);
}

let dirty = false;
/** Poll-driven render: wait while a selection is open so it isn't wiped. */
function softRender() {
  if (selecting()) { dirty = true; chrome(); return; }
  render();
}

function paint() {
  chrome();
  const view = document.getElementById("view");
  // Keep focus, caret and any not-yet-applied search text across re-renders.
  const active = document.activeElement;
  const focusId = active && active.id;
  const focusRow = active && active.dataset && active.dataset.id;
  const caret = active && typeof active.selectionStart === "number" ? active.selectionStart : null;
  const draft = active && active.tagName === "INPUT" ? active.value : null;
  const scroll = window.scrollY;

  let node;
  if (!loaded) {
    node = h("div", { class: "loading", "aria-busy": "true", "aria-label": "Loading runs" },
      h("div", { class: "skeleton sk-head" }),
      h("div", { class: "grid grid-kpi" }, [0, 1, 2, 3].map(() => h("div", { class: "skeleton sk-kpi" }))),
      h("div", { class: "section skeleton sk-chart" }),
      h("div", { class: "section" }, [0, 1, 2, 3].map(() => h("div", { class: "skeleton sk-row" }))));
  }
  else if (ctx.route.view === "run") node = runView(ctx, ctx.run);
  else if (ctx.route.view === "runs") node = runsView(ctx);
  else if (ctx.route.view === "flows") { node = flowsView(ctx); if (!ctx.flows) refreshSoon(); }
  else if (ctx.route.view === "agents") { node = agentsView(ctx); if (!ctx.agents) refreshSoon(); }
  else if (ctx.route.view === "handovers") { node = handoversView(ctx); if (!ctx.handovers) refreshSoon(); }
  else if (ctx.route.view === "handover") node = handoverView(ctx, ctx.handover);
  else if (ctx.route.view === "timers") { node = timersView(ctx); if (!ctx.timers) refreshSoon(); }
  else if (ctx.route.view === "timer") node = timerView(ctx, ctx.timer);
  else if (ctx.route.view === "compare") node = compareView(ctx);
  else node = overview(ctx);

  view.replaceChildren(node);
  if (focusId) {
    const el = document.getElementById(focusId);
    if (el) {
      if (draft !== null && el.tagName === "INPUT" && el.value !== draft) el.value = draft;
      el.focus({ preventScroll: true });
      if (caret !== null && typeof el.setSelectionRange === "function") el.setSelectionRange(caret, caret);
    }
  } else if (focusRow) {
    const row = view.querySelector(`[data-id="${CSS.escape(focusRow)}"]`);
    if (row) row.focus({ preventScroll: true });
  }
  window.scrollTo(0, scroll);
}

let soon = 0;
function refreshSoon() { clearTimeout(soon); soon = setTimeout(refresh, 50); }

// ---------- theme ----------

const THEMES = ["system", "dark", "light"];
function applyTheme(theme) {
  if (theme === "system") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", theme);
  const btn = document.getElementById("theme");
  btn.replaceChildren(icon(theme === "dark" ? "moon" : theme === "light" ? "sun" : "auto", { size: 15 }),
    h("span", { class: "theme-text" }, theme === "dark" ? "Dark" : theme === "light" ? "Light" : "Auto"));
  btn.setAttribute("aria-label", `Theme: ${theme === "system" ? "auto" : theme} (change)`);
  try { localStorage.setItem("auto-theme", theme); } catch { /* private mode */ }
}
function cycleTheme() {
  let cur = "system";
  try { cur = localStorage.getItem("auto-theme") || "system"; } catch { /* ignore */ }
  applyTheme(THEMES[(THEMES.indexOf(cur) + 1) % THEMES.length]);
}

// ---------- keyboard ----------

function isTyping(e) {
  const t = e.target;
  return t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);
}

function selectableRows() {
  return [...document.querySelectorAll("table.data tbody tr[data-id]")];
}

function moveSelection(delta) {
  const rows = selectableRows();
  if (!rows.length) return;
  // From the selected row, else from the focused one, else from the top.
  let at = rows.findIndex((r) => r.dataset.id === ctx.state.selId);
  if (at < 0) at = rows.indexOf(document.activeElement);
  const next = at < 0 ? (delta > 0 ? 0 : rows.length - 1) : Math.max(0, Math.min(rows.length - 1, at + delta));
  ctx.state.selId = rows[next].dataset.id;
  rows.forEach((r, i) => r.classList.toggle("selected", i === next));
  rows[next].focus();
}

document.addEventListener("keydown", (e) => {
  const dialog = document.getElementById("shortcuts");
  if (e.key === "Escape") {
    if (dialog.open) { dialog.close(); return; }
    if (isTyping(e)) { e.target.blur(); return; }
    if (ctx.route.view === "run") { ctx.navigate(backTo); return; }
    if (ctx.route.view === "handover") { ctx.navigate(backToHo); return; }
    if (ctx.route.view === "timer") { ctx.navigate(backToTm); return; }
  }
  // The help dialog is modal: no shortcuts behind it (and a second "?"
  // would make showModal() throw).
  if (dialog.open || e.defaultPrevented) return;
  if (isTyping(e) || e.metaKey || e.ctrlKey || e.altKey) return;
  const tabs = { 1: "#/overview", 2: "#/runs", 3: "#/flows", 4: "#/agents", 5: "#/handovers", 6: "#/timers" };
  if (tabs[e.key]) { ctx.navigate(tabs[e.key]); e.preventDefault(); return; }
  switch (e.key) {
    case "/": {
      if (ctx.route.view !== "runs") ctx.navigate("#/runs");
      setTimeout(() => { const s = document.getElementById("search"); if (s) s.focus(); }, 30);
      e.preventDefault();
      break;
    }
    case "j": case "ArrowDown": if (document.querySelector("table.data tbody tr[data-id]")) { moveSelection(1); e.preventDefault(); } break;
    case "k": case "ArrowUp": if (document.querySelector("table.data tbody tr[data-id]")) { moveSelection(-1); e.preventDefault(); } break;
    case "o": case "Enter": {
      const row = selectableRows().find((r) => r.dataset.id === ctx.state.selId);
      // From the page, or from the selected row itself (its own Enter handler
      // already ran, so only "o" gets here for a focused row).
      if (row && (e.target === document.body || e.target === document.getElementById("view") || (e.key === "o" && e.target === row))) {
        ctx.navigate(row.dataset.href || `#/runs/${row.dataset.id}`); e.preventDefault();
      }
      break;
    }
    case "x": {
      // Compare: from a run's page, with the previous run of its flow; in
      // Runs, mark the selected row (two marked open the comparison).
      if (ctx.route.view === "run" && ctx.route.id) { ctx.navigate(`#/compare?a=${encodeURIComponent(ctx.route.id)}`); e.preventDefault(); break; }
      const id = ctx.state.selId || (document.activeElement && document.activeElement.dataset && document.activeElement.dataset.id);
      if (!id || ctx.route.view !== "runs") break;
      const m = ctx.state.marked;
      if (m.includes(id)) m.splice(m.indexOf(id), 1); else m.push(id);
      if (m.length >= 2) { const [a, b] = m.splice(0, 2); ctx.navigate(`#/compare?a=${encodeURIComponent(a)}&b=${encodeURIComponent(b)}`); } else { toast(m.length ? "Marked — pick one more with x to compare" : "Unmarked", "info", 1800); render(); }
      e.preventDefault();
      break;
    }
    case "c": {
      // Copy what continues this run, else what runs it again.
      if (ctx.route.view !== "run" || !ctx.run || ctx.run.missing) break;
      const cmd = resumeCommand(ctx.run) || flowResumeCommand(ctx.run) || rerunCommand(ctx.run);
      copy(cmd, `Copied: ${cmd.length > 60 ? `${cmd.slice(0, 57)}…` : cmd}`);
      e.preventDefault();
      break;
    }
    case "r": refresh().then((ok) => { if (ok) toast("Refreshed", "info", 1200); }); break;
    case "T": if (e.shiftKey) cycleTheme(); break;
    case "?": dialog.showModal(); e.preventDefault(); break;
    default:
  }
});

// Arrow keys move between tabs when a tab has focus (roving tabindex).
document.querySelector(".tabs").addEventListener("keydown", (e) => {
  if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
  const tabs = [...document.querySelectorAll(".tabs a")];
  const i = tabs.indexOf(document.activeElement);
  if (i < 0) return;
  const next = tabs[(i + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length];
  next.focus();
  next.click();
  e.preventDefault();
});

// ---------- start ----------

// "#view" would be read as a route: focus the content instead.
document.querySelector(".skip").addEventListener("click", (e) => {
  e.preventDefault();
  document.getElementById("view").focus();
});
// Line icons on the tabs and the help button.
const TAB_ICONS = { overview: "overview", runs: "runs", flows: "flows", agents: "agents", handovers: "handover", timers: "clock" };
for (const a of document.querySelectorAll(".tabs a")) a.prepend(icon(TAB_ICONS[a.dataset.tab] || "info", { size: 15 }));
document.getElementById("help").append(icon("keyboard", { size: 16 }));
document.getElementById("help").addEventListener("click", () => { const d = document.getElementById("shortcuts"); if (!d.open) d.showModal(); });
document.getElementById("shortcuts-close").addEventListener("click", () => document.getElementById("shortcuts").close());
document.getElementById("theme").addEventListener("click", cycleTheme);
try { applyTheme(localStorage.getItem("auto-theme") || "system"); } catch { applyTheme("system"); }
// Every second: catch up a render held back by a selection, tick the
// relative times, and own up when the answers have stopped coming.
setInterval(() => {
  if (dirty && !selecting()) render();
  tickTimes();
  paintStops();
  if (lastOk && !document.hidden && !failures) setLive(Date.now() - Math.max(lastOk, visibleAt) > STALE_AFTER ? "stale" : "live");
}, 1000);
parseRoute();
render();
refresh();
