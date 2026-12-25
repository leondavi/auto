//! The dashboard's read-only JSON API. Listings stay light (summaries only,
//! a few targets, short errors); details cap very large agent outputs.

use std::path::Path;

use serde_json::{json, Value};

use super::State;
use crate::brands;
use crate::catalog::Catalog;
use crate::config::Workspace;
use crate::history::{self, Status};
use crate::scan;

/// Agent outputs larger than this are cut in run details.
const OUTPUT_CAP: usize = 256 * 1024;
/// Errors in listings are cut to this many characters.
const ERROR_CAP: usize = 300;

pub fn health(state: &State) -> Value {
    json!({
        "app": "auto",
        "version": env!("AUTO_VERSION"),
        "home": state.home.display().to_string(),
        "history": history::runs_dir(&state.home).display().to_string(),
        "pid": std::process::id(),
        "port": state.port,
        "started_at": state.started_at,
        "stops_at": state.stops_at,
    })
}

/// `GET /api/runs`: every run, newest first, as light summaries.
pub fn runs(state: &State) -> Value {
    let summaries = state
        .index
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .refresh(&state.home);
    let mut counts =
        json!({ "running": 0, "done": 0, "error": 0, "interrupted": 0, "total": summaries.len() });
    let mut runs = Vec::with_capacity(summaries.len());
    for s in summaries {
        let key = match s.record.status.unwrap_or(Status::Running) {
            Status::Running => "running",
            Status::Done => "done",
            Status::Error => "error",
            Status::Interrupted => "interrupted",
        };
        counts[key] = json!(counts[key].as_u64().unwrap_or(0) + 1);
        let mut v = serde_json::to_value(&s).unwrap_or(Value::Null);
        if let Some(map) = v.as_object_mut() {
            map.remove("units");
            if let Some(err) = map.get("error").and_then(Value::as_str) {
                if err.chars().count() > ERROR_CAP {
                    let short: String = err.chars().take(ERROR_CAP).collect();
                    map.insert("error".into(), json!(format!("{short}…")));
                }
            }
            if let Some(current) = map.get_mut("current").and_then(Value::as_array_mut) {
                current.truncate(8);
            }
        }
        runs.push(v);
    }
    json!({
        "now": history::now_ms(),
        "home": state.home.display().to_string(),
        "history": history::runs_dir(&state.home).display().to_string(),
        "version": env!("AUTO_VERSION"),
        // When a background dashboard stops by itself (the page says so).
        "stops_at": state.stops_at,
        "counts": counts,
        "runs": runs,
    })
}

/// `GET /api/runs/<id>`: one run in full, with huge outputs capped.
pub fn run(state: &State, id: &str) -> Option<Value> {
    let mut record = history::get(&state.home, id)?;
    if record.live_notes.is_empty() {
        record.live_notes = notes_so_far(&state.home, &record);
    }
    let mut v = serde_json::to_value(&record).ok()?;
    cap_outputs(&mut v);
    mark_failures(&mut v);
    v["now"] = json!(history::now_ms());
    Some(v)
}

/// Give every failed attempt a `failure`: why it failed, in the words the
/// listing groups by ([`history::failure_kind`]), so a retry says why.
fn mark_failures(v: &mut Value) {
    let Some(units) = v.get_mut("units").and_then(Value::as_array_mut) else {
        return;
    };
    for a in units
        .iter_mut()
        .filter_map(|u| u.get_mut("attempts").and_then(Value::as_array_mut))
        .flatten()
    {
        if a["ok"].as_bool() == Some(true) || a["rechecked"].as_bool() == Some(true) {
            continue;
        }
        let steps = list_of(a, "steps");
        let step_error = steps
            .iter()
            .find(|s| s["ok"].as_bool() != Some(true) && s["error"].is_string())
            .and_then(|s| s["error"].as_str());
        let kind = history::failure_kind(
            a["error"].as_str().or(step_error),
            steps.iter().any(|s| s["timed_out"].as_bool() == Some(true)),
            a["check"]["ok"].as_bool() == Some(false),
        );
        a["failure"] = json!(kind);
    }
}

// ----- chain findings (KAT) --------------------------------------------------

/// Saved packets larger than this aren't read (a packet's budget is 256 KB
/// at most; the whole version of a trimmed one is a little larger).
const PACKET_CAP: u64 = 2 * 1024 * 1024;

/// `GET /api/runs/<id>/kat`: a chain's findings, link by link: each link's
/// packet as the gate let it through (claims with their checked quotes,
/// hypotheses, questions), the gate's verdict, and where it travelled
/// (the next link, and past links that changed nothing), by the same rule
/// the chain uses ([`crate::kat::HandoffChain`]). With `look_again`
/// (`/kat/fresh`) every quote is also looked at again now, as `auto kat
/// show` does: read-only, and only inside the folders the packet allows.
/// `None` when the run isn't in history or isn't a chain.
pub fn kat(state: &State, id: &str, look_again: bool) -> Option<Value> {
    let record = history::get(&state.home, id)?;
    if record.kind != "chain" {
        return None;
    }
    let history_dir = history::runs_dir(&state.home);
    let mut held = crate::kat::HandoffChain::default();
    let mut links = Vec::with_capacity(record.chain.len());
    for (i, l) in record.chain.iter().enumerate() {
        let received: Vec<Value> = held
            .for_link(i)
            .iter()
            .map(|h| json!({ "from": h.link, "through": crate::kat::deliver_to(h.link) != i }))
            .collect();
        held.ran(i, l.untouched.then_some(false));
        let rec = l.findings.as_ref();
        let file = rec
            .and_then(|r| r.file.as_deref())
            .and_then(|f| inside(&history_dir, Path::new(f)));
        let packet = file.as_deref().and_then(read_packet);
        if let (Some(f), Some(r)) = (&file, rec) {
            if matches!(r.verdict.as_str(), "accepted" | "trimmed") {
                held.step(crate::kat::Held {
                    link: i,
                    file: f.clone(),
                });
            }
        }
        let whole = file
            .as_deref()
            .map(|f| f.with_file_name("kat.whole.json"))
            .is_some_and(|w| w.is_file());
        let fresh = match (&packet, look_again) {
            (Some(p), true) => fresh_of(p),
            _ => Value::Null,
        };
        links.push(json!({
            "index": i,
            "flow": l.flow,
            "status": l.status,
            "reused": l.reused,
            "untouched": l.untouched,
            "changed": l.changed,
            "continued": l.continued,
            "session": l.session,
            "kat": l.kat,
            "brand": l.brand,
            "model": l.model,
            "findings": rec,
            "quotes": quote_counts(packet.as_ref(), rec),
            "packet": packet.as_ref().map(|p| serde_json::to_value(p).unwrap_or(Value::Null)),
            "whole": whole,
            "received": received,
            "fresh": fresh,
        }));
    }
    // Who received each link's packet (the reverse of `received`).
    let mut delivered: Vec<Vec<usize>> = vec![Vec::new(); links.len()];
    for (i, l) in links.iter().enumerate() {
        for r in list_of(l, "received") {
            if let Some(from) = r["from"]
                .as_u64()
                .and_then(|f| delivered.get_mut(f as usize))
            {
                from.push(i);
            }
        }
    }
    for (l, to) in links.iter_mut().zip(delivered) {
        l["delivered_to"] = json!(to);
    }
    Some(json!({
        "id": record.id,
        "status": record.status,
        "looked_again": look_again,
        "now": history::now_ms(),
        "links": links,
    }))
}

/// `path`, canonical, when it is a file inside `dir` (the run history):
/// a record never makes the server read anything else.
fn inside(dir: &Path, path: &Path) -> Option<std::path::PathBuf> {
    let dir = dir.canonicalize().ok()?;
    let real = path.canonicalize().ok()?;
    (real.starts_with(&dir) && real.is_file()).then_some(real)
}

fn read_packet(file: &Path) -> Option<crate::kat::gate::Admitted> {
    if std::fs::metadata(file).ok()?.len() > PACKET_CAP {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// Quotes the gate checked (kept with their claims) and the ones it could
/// not find (each named in a note: left out of a claim, or the reason a
/// claim was demoted to a hypothesis).
fn quote_counts(
    packet: Option<&crate::kat::gate::Admitted>,
    rec: Option<&crate::kat::KatRecord>,
) -> Value {
    let notes: &[String] = match (packet, rec) {
        (Some(p), _) => &p.notes,
        (None, Some(r)) => &r.notes,
        _ => &[],
    };
    let failed = notes
        .iter()
        .filter(|n| {
            n.starts_with("evidence left out")
                || (n.starts_with("demoted to a hypothesis") && !n.ends_with("(no evidence)"))
        })
        .count();
    let verified = packet.map_or(0, |p| p.claims.iter().map(|c| c.evidence.len()).sum());
    json!({ "verified": verified, "failed": failed })
}

/// Each quote looked at again now: per claim, per piece of evidence.
fn fresh_of(p: &crate::kat::gate::Admitted) -> Value {
    let verdicts = crate::kat::fresh::look_all(p);
    json!({
        "code_moved": crate::kat::fresh::code_moved(p),
        "claims": verdicts.iter().map(|c| c.iter().map(|v| json!({
            "label": v.label(),
            "stale": v.is_stale(),
        })).collect::<Vec<_>>()).collect::<Vec<_>>(),
    })
}

/// The live notes of a run that hasn't settled them yet (it is running, or
/// stopped without finishing): from its notes file, or its chain's.
fn notes_so_far(home: &Path, record: &history::RunRecord) -> Vec<crate::notes::Note> {
    let key = record.parent.as_deref().unwrap_or(&record.id);
    crate::notes::store::Store::new(&history::runs_dir(home), key)
        .and_then(|s| s.read())
        .map(|f| f.notes)
        .unwrap_or_default()
}

/// Cut every `output` string longer than [`OUTPUT_CAP`], anywhere in `v`,
/// and flag the parent with `output_truncated`.
fn cap_outputs(v: &mut Value) {
    match v {
        Value::Object(map) => {
            let long = map
                .get("output")
                .and_then(Value::as_str)
                .filter(|s| s.len() > OUTPUT_CAP)
                .map(|s| {
                    let mut cut = OUTPUT_CAP;
                    while !s.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    s[..cut].to_string()
                });
            if let Some(short) = long {
                map.insert("output".into(), json!(short));
                map.insert("output_truncated".into(), json!(true));
            }
            for child in map.values_mut() {
                cap_outputs(child);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(cap_outputs),
        _ => {}
    }
}

/// `GET /api/flows`: the catalog of the served home. A config that doesn't
/// load is one more issue, with its error: the flows are still listed (with
/// the default settings), as `auto ui` lists them.
pub fn flows(home: &Path) -> Value {
    let (ws, config_error) = Workspace::load_or_defaults(Some(home));
    let cat = Catalog::load(&ws);
    let flows: Vec<Value> = cat
        .flows
        .iter()
        .map(|f| {
            json!({
                "name": f.name,
                "description": f.description,
                "prompts": f.prompts.iter().map(|p| p.label()).collect::<Vec<_>>(),
                "skills": f.skills,
                "files": f.files,
                "brand": f.brand,
                "mode": format!("{:?}", f.mode).to_lowercase(),
                "retries": f.retries,
                "fallback": f.fallback,
                "check": f.check,
                "kind": if f.is_chain() { "chain" } else { "flow" },
                "links": f.chain.iter().map(|l| l.flow().to_string()).collect::<Vec<_>>(),
                "source_path": f.source.display().to_string(),
            })
        })
        .collect();
    let issues: Vec<Value> = config_error
        .map(|e| json!({ "path": ws.config_path().display().to_string(), "message": format!("{e:#}") }))
        .into_iter()
        .chain(
            cat.issues
                .iter()
                .map(|i| json!({ "path": i.path.display().to_string(), "message": i.message })),
        )
        .collect();
    json!({ "flows": flows, "issues": issues, "default_brand": ws.config.default_brand })
}

/// `GET /api/agents`: known agents and whether they're installed (a PATH
/// lookup only — no slow `--version` calls).
pub fn agents(home: &Path) -> Value {
    let ws = Workspace::load(Some(home)).unwrap_or(Workspace {
        home: home.to_path_buf(),
        config: Default::default(),
    });
    let agents: Vec<Value> = brands::registry(&ws.config)
        .iter()
        .map(|b| {
            let settings = ws.config.brand(b.id());
            let binary = brands::binary_for(b.as_ref(), &settings);
            json!({
                "id": b.id(),
                "name": b.display_name(),
                "installed": scan::locate(&binary).is_some(),
                "custom": b.is_custom(),
                "model": settings.model,
                "reports_usage": b.supports_structured(),
            })
        })
        .collect();
    json!({ "default_brand": ws.config.default_brand, "agents": agents })
}

// ----- agent handovers -------------------------------------------------------
//
// The records are the CLI's copies of each handover's `state.json` (no
// brief text; commands and problems already masked). The server only reads
// them: it never opens a repository or a brief, and never probes a process.

const MIN: u64 = 60_000;
/// A released handover nobody accepted for this long needs attention.
const WAITING_MS: u64 = 30 * MIN;
/// Open questions unanswered for this long (since the last stage change).
const QUESTIONS_MS: u64 = 15 * MIN;
/// Process facts older than this are stale: run `auto handover check`.
const STALE_MS: u64 = 60 * MIN;

/// `GET /api/timers`: every timer's summary, newest first, as it stands
/// now (a dead timer is shown closed but not written: the dashboard never
/// writes), plus the flush log.
pub fn timers(state: &State) -> Value {
    // Summaries, not whole records: no run list, fingerprint or arguments
    // on every poll (`/api/timers/<id>` has the record).
    let now = history::now_ms();
    let timers: Vec<crate::timer::Summary> = state
        .timers
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .all(&state.home)
        .iter()
        .map(|t| t.summary(now))
        .collect();
    json!({
        "now": now,
        "timers": timers,
        "flushes": crate::timer::flushes(&state.home),
    })
}

/// `GET /api/timers/<id>`: one timer.
pub fn timer(state: &State, id: &str) -> Option<Value> {
    let t = crate::timer::read(&state.home, id)?;
    serde_json::to_value(crate::timer::settle(&state.home, t, false)).ok()
}

/// `GET /api/handovers`: every handover, newest first, as summaries.
pub fn handovers(state: &State) -> Value {
    let now = history::now_ms();
    let list: Vec<Value> = history::handover::list(&state.home)
        .into_iter()
        .filter(|r| r["id"].as_str().is_some_and(history::valid_id))
        .map(|mut r| {
            normalize(&mut r);
            handover_summary(&r, now)
        })
        .collect();
    json!({ "now": now, "handovers": list })
}

/// `GET /api/handovers/<id>`: one handover in full, plus what the list shows.
pub fn handover(state: &State, id: &str) -> Option<Value> {
    let mut v = history::handover::get(&state.home, id)?;
    if !v.is_object() {
        return None;
    }
    normalize(&mut v);
    let now = history::now_ms();
    let reasons = attention(&v, now);
    v["attention"] = reasons.first().map_or(Value::Null, |r| json!(r));
    v["attention_all"] = json!(reasons);
    v["repo_name"] = json!(repo_name(str_of(&v, "repo")));
    v["folder"] = json!(handover_folder(str_of(&v, "repo"), id));
    v["now"] = json!(now);
    Some(v)
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn list_of<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// Early records kept one `steps` list: split it into release (R…) and
/// accept (A…, F) so every record has the same shape.
fn normalize(v: &mut Value) {
    if v.get("release").is_some() || v.get("accept").is_some() {
        return;
    }
    let Some(steps) = v.get("steps").and_then(Value::as_array).cloned() else {
        return;
    };
    let (release, accept): (Vec<Value>, Vec<Value>) = steps
        .into_iter()
        .partition(|s| str_of(s, "id").starts_with('R'));
    v["release"] = json!(release);
    v["accept"] = json!(accept);
}

/// The repository's folder name (`/work/api/` → `api`).
fn repo_name(repo: &str) -> String {
    let trimmed = repo.trim_end_matches(['/', '\\']);
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

/// `<repo>/.auto/handovers/<id>`, where the handover's files live.
fn handover_folder(repo: &str, id: &str) -> String {
    if repo.is_empty() {
        return format!(".auto/handovers/{id}");
    }
    let sep = if repo.contains('\\') && !repo.contains('/') {
        "\\"
    } else {
        "/"
    };
    let base = repo.trim_end_matches(['/', '\\']);
    format!("{base}{sep}.auto{sep}handovers{sep}{id}")
}

/// The check list that decides the current stage: the source's (release)
/// while a draft, the target's (accept) once released.
fn current_checks(v: &Value) -> &[Value] {
    match str_of(v, "stage") {
        "draft" => list_of(v, "release"),
        "released" if !list_of(v, "accept").is_empty() => list_of(v, "accept"),
        "released" => list_of(v, "release"),
        _ => &[],
    }
}

fn ok_failed(steps: &[Value]) -> Value {
    let ok = steps
        .iter()
        .filter(|s| s["ok"].as_bool() == Some(true))
        .count();
    json!({ "ok": ok, "failed": steps.len() - ok, "total": steps.len() })
}

/// When the handover reached `stage` last (`re-released` counts as released).
fn reached_at(v: &Value, stage: &str) -> Option<u64> {
    list_of(v, "timeline")
        .iter()
        .filter(|e| {
            let s = str_of(e, "stage");
            s == stage || s.strip_prefix("re-") == Some(stage)
        })
        .filter_map(|e| e["at"].as_u64())
        .max()
}

fn last_event_at(v: &Value) -> u64 {
    list_of(v, "timeline")
        .iter()
        .filter_map(|e| e["at"].as_u64())
        .max()
        .or_else(|| v["created_at"].as_u64())
        .unwrap_or(0)
}

/// A process that should be running.
fn expected_running(p: &Value) -> bool {
    str_of(p, "expect") != "finished"
}

fn mins(ms: u64) -> String {
    let m = ms / MIN;
    if m >= 120 {
        format!("{} h", m / 60)
    } else {
        format!("{m} min")
    }
}

/// Why an open handover needs someone, most urgent first. Closed ones
/// (accepted, cancelled) never do: the target owns the work, or nobody.
fn attention(v: &Value, now: u64) -> Vec<String> {
    let stage = str_of(v, "stage");
    if stage != "draft" && stage != "released" {
        return Vec::new();
    }
    let mut out = Vec::new();
    let checks = current_checks(v);
    let failed: Vec<&str> = checks
        .iter()
        .filter(|s| s["ok"].as_bool() == Some(false))
        .map(|s| str_of(s, "id"))
        .collect();
    if !failed.is_empty() {
        out.push(format!("the last check failed ({})", failed.join(", ")));
    }
    let procs = list_of(v, "processes");
    let dead: Vec<&str> = procs
        .iter()
        .filter(|p| expected_running(p) && p["alive"].as_bool() == Some(false))
        .map(|p| str_of(p, "name"))
        .collect();
    if !dead.is_empty() {
        out.push(format!("process not running: {}", dead.join(", ")));
    }
    let risky: Vec<&str> = procs
        .iter()
        .filter(|p| str_of(p, "orphan_risk") == "yes")
        .map(|p| str_of(p, "name"))
        .collect();
    if !risky.is_empty() {
        out.push(format!(
            "would stop with the source agent: {}",
            risky.join(", ")
        ));
    }
    let quiet = checks
        .iter()
        .flat_map(|s| list_of(s, "warnings"))
        .filter_map(Value::as_str)
        .find(|w| w.contains("log quiet"));
    if let Some(w) = quiet {
        out.push(w.to_string());
    }
    let open_q = v["questions"]["open"].as_u64().unwrap_or(0);
    let since_change = now.saturating_sub(last_event_at(v));
    if open_q > 0 && since_change > QUESTIONS_MS {
        out.push(format!(
            "{open_q} open question{} for {}",
            if open_q == 1 { "" } else { "s" },
            mins(since_change)
        ));
    }
    if stage == "released" {
        let at = reached_at(v, "released").unwrap_or_else(|| v["updated_at"].as_u64().unwrap_or(0));
        let waited = now.saturating_sub(at);
        if at > 0 && waited > WAITING_MS && open_q == 0 {
            out.push(format!("released {} ago, not accepted yet", mins(waited)));
        }
    }
    let oldest = procs
        .iter()
        .filter(|p| expected_running(p))
        .filter_map(|p| p["observed_at"].as_u64())
        .filter(|&t| t > 0)
        .min();
    if let Some(t) = oldest {
        if now.saturating_sub(t) > STALE_MS {
            out.push(format!(
                "processes last checked {} ago",
                mins(now.saturating_sub(t))
            ));
        }
    }
    out
}

fn party(p: &Value) -> Value {
    if !p.is_object() {
        return Value::Null;
    }
    json!({ "brand": p["brand"], "resume": p["resume"], "session": p["session"] })
}

/// The light shape the list and the Overview use.
fn handover_summary(v: &Value, now: u64) -> Value {
    let procs = list_of(v, "processes");
    let alive = procs
        .iter()
        .filter(|p| p["alive"].as_bool() == Some(true))
        .count();
    let reasons = attention(v, now);
    let observed = procs.iter().filter_map(|p| p["observed_at"].as_u64()).max();
    json!({
        "id": v["id"],
        "name": v["name"],
        "title": v["title"],
        "repo": v["repo"],
        "repo_name": repo_name(str_of(v, "repo")),
        "branch": v["branch"],
        "stage": v["stage"],
        "from": party(&v["from"]),
        "writer": party(&v["writer"]),
        "to": party(&v["to"]),
        "release": ok_failed(list_of(v, "release")),
        "accept": ok_failed(list_of(v, "accept")),
        "check": ok_failed(current_checks(v)),
        "processes": {
            "alive": alive,
            "total": procs.len(),
            "dead": procs.iter().filter(|p| expected_running(p) && p["alive"].as_bool() == Some(false)).count(),
            "orphan_risk": procs.iter().any(|p| str_of(p, "orphan_risk") == "yes"),
            "observed_at": observed,
        },
        "questions": v["questions"],
        "next": v["next"],
        "reached": {
            "draft": reached_at(v, "draft").or_else(|| v["created_at"].as_u64()),
            "released": reached_at(v, "released"),
            "accepted": reached_at(v, "accepted"),
            "cancelled": reached_at(v, "cancelled"),
        },
        "runs": v["runs"].as_array().map_or(0, Vec::len),
        "created_at": v["created_at"],
        "updated_at": v["updated_at"],
        "checked_at": v["checked_at"],
        "attention": reasons.first(),
        "attention_all": reasons,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn released(now: u64) -> Value {
        json!({
            "id": "20261201-000000-0000000-0001", "title": "t", "repo": "/work/api/", "stage": "released",
            "from": { "brand": "claude", "resume": "cd /work/api && claude --resume x" },
            "timeline": [{ "stage": "draft", "at": now - 50 * MIN, "by": "claude" }, { "stage": "released", "at": now - 40 * MIN, "by": "claude" }],
            "release": [{ "id": "R1", "label": "Brief", "ok": true }],
            "accept": [],
            "processes": [{ "name": "train", "alive": true, "expect": "running", "orphan_risk": "no", "observed_at": now - 5 * MIN }],
            "questions": { "open": 0 },
        })
    }

    #[test]
    fn handover_attention_reasons() {
        let now = 10_000 * MIN;
        let mut v = released(now);
        assert_eq!(
            attention(&v, now),
            vec!["released 40 min ago, not accepted yet"]
        );
        v["questions"]["open"] = json!(2);
        assert_eq!(attention(&v, now), vec!["2 open questions for 40 min"]);
        v["accept"] = json!([{ "id": "A2", "ok": false }, { "id": "A3", "ok": true, "warnings": ["train: log quiet for 2h (quiet_ok is 30m)"] }]);
        v["processes"][0]["orphan_risk"] = json!("yes");
        v["processes"][0]["alive"] = json!(false);
        v["processes"][0]["observed_at"] = json!(now - 3 * 60 * MIN);
        let r = attention(&v, now);
        assert_eq!(r[0], "the last check failed (A2)");
        assert_eq!(r[1], "process not running: train");
        assert_eq!(r[2], "would stop with the source agent: train");
        assert!(r[3].starts_with("train: log quiet"));
        assert_eq!(r.last().unwrap(), "processes last checked 3 h ago");
        v["stage"] = json!("accepted");
        assert!(attention(&v, now).is_empty());
    }

    #[test]
    fn handover_summary_shape() {
        let now = 10_000 * MIN;
        let mut v = json!({ "id": "x", "name": "amber-otter", "repo": "/work/api/", "stage": "accepted",
            "steps": [{ "id": "A1", "ok": true }, { "id": "R1", "ok": false }] });
        normalize(&mut v);
        let s = handover_summary(&v, now);
        assert_eq!(
            (s["repo_name"].as_str(), s["name"].as_str()),
            (Some("api"), Some("amber-otter"))
        );
        assert_eq!(s["release"]["failed"], 1);
        assert_eq!(s["accept"]["ok"], 1);
        assert_eq!(s["attention"], Value::Null);
        assert_eq!(
            handover_folder("/work/api/", "x"),
            "/work/api/.auto/handovers/x"
        );
    }

    /// A three-link chain: link 1 hands on an accepted packet, link 2
    /// changed nothing (so the packet travels on to link 3) and made one
    /// that was trimmed; a fourth link's packet lies outside the history.
    #[test]
    fn chain_findings_travel_link_to_link() {
        let home = std::env::temp_dir().join(format!("auto-kat-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let runs = history::runs_dir(&home);
        let id = "20261216-101500-1230000-4f2a";
        let packet = |verdict: &str, claims: Value| {
            json!({ "auto": "kat/1", "verdict": verdict, "bytes": 900, "max_bytes": 12288,
                    "admitted_at": 1, "summary": "where it stands", "claims": claims,
                    "hypotheses": [{ "claim": "the cache is never cleared", "test": "restart twice" }],
                    "notes": ["evidence left out for \"x\": a.rs: not found",
                              "demoted to a hypothesis: \"y\" (b.rs: not found)",
                              "demoted to a hypothesis: \"z\" (no evidence)"] })
        };
        let claim = json!([{ "claim": "retries ignore the cap", "evidence": [
            { "path": "src/a.rs", "file": "/nowhere/src/a.rs", "exact": "let cap = 0;",
              "lines": [12, 12], "matches": 1, "size": 10, "hash": "0" }] }]);
        let save = |link: usize, v: &Value| {
            let dir = runs.join(format!("{id}.handover")).join(link.to_string());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("kat.json"), v.to_string()).unwrap();
            dir.join("kat.json").display().to_string()
        };
        let first = save(0, &packet("accepted", claim.clone()));
        let second = save(1, &packet("trimmed", json!([])));
        let outside = home.join("elsewhere.json");
        std::fs::write(&outside, packet("accepted", claim).to_string()).unwrap();
        let finding = |verdict: &str, file: &str| {
            json!({ "verdict": verdict, "file": file,
            "bytes": 900, "max_bytes": 12288, "claims": 1, "hypotheses": 1, "claims_dropped": 2 })
        };
        let record = json!({
            "id": id, "kind": "chain", "flow": "review", "status": "done", "started_at": 1, "updated_at": 2,
            "chain": [
                { "flow": "find", "status": "ok", "findings": finding("accepted", &first), "duration_ms": 1 },
                { "flow": "review", "status": "ok", "untouched": true, "continued": true, "session": "continue",
                  "findings": finding("trimmed", &second), "duration_ms": 1 },
                { "flow": "fix", "status": "ok", "findings": finding("accepted", &outside.display().to_string()), "duration_ms": 1 },
                { "flow": "ship", "status": "pending", "duration_ms": 0 },
            ],
        });
        std::fs::write(runs.join(format!("{id}.json")), record.to_string()).unwrap();
        let state = State::new(home.clone(), 7410);

        let v = kat(&state, id, false).unwrap();
        let links = v["links"].as_array().unwrap();
        assert_eq!(
            links[0]["packet"]["claims"][0]["evidence"][0]["lines"],
            json!([12, 12])
        );
        assert_eq!(links[0]["quotes"], json!({ "verified": 1, "failed": 2 }));
        assert_eq!(links[0]["findings"]["claims_dropped"], 2);
        // Link 1's packet reaches link 2, and passes the untouched link 2 to link 3.
        assert_eq!(links[0]["delivered_to"], json!([1, 2]));
        assert_eq!(
            links[2]["received"],
            json!([{ "from": 0, "through": true }, { "from": 1, "through": false }])
        );
        assert_eq!(
            (
                links[1]["continued"].as_bool(),
                links[1]["session"].as_str()
            ),
            (Some(true), Some("continue"))
        );
        // A packet file outside the run history is never read, and never travels.
        assert!(links[2]["packet"].is_null());
        assert_eq!(links[3]["received"], json!([]));
        assert!(links[0]["fresh"].is_null());
        // Looking again: the quoted file is gone, so the quote is stale.
        let again = kat(&state, id, true).unwrap();
        assert_eq!(again["links"][0]["fresh"]["claims"][0][0]["stale"], true);
        // A flow run, or an unknown id, has no findings to show.
        assert!(kat(&state, "20250101-000000-0000000-0000", false).is_none());
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The page polls only `/api/runs`: it carries when a background
    /// dashboard stops by itself, so the footer can say so and the page
    /// can explain why it went quiet. A foreground one never stops.
    #[test]
    fn runs_say_when_a_background_dashboard_stops() {
        let home = std::env::temp_dir().join(format!("auto-stops-api-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&home);
        let mut state = State::new(home.clone(), 7410);
        assert!(runs(&state)["stops_at"].is_null());
        state.stops_at = Some(1_798_000_000_000);
        assert_eq!(runs(&state)["stops_at"], 1_798_000_000_000u64);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A config that doesn't parse doesn't hide every flow: they are
    /// listed, and the issue says what is wrong with the config.
    #[test]
    fn flows_are_listed_when_the_config_does_not_parse() {
        let home = std::env::temp_dir().join(format!("auto-flows-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("flows")).unwrap();
        std::fs::create_dir_all(home.join("prompts")).unwrap();
        std::fs::write(home.join("prompts/hi.md"), "Say hi").unwrap();
        std::fs::write(home.join("flows/hi.json"), r#"{"prompts":["hi"]}"#).unwrap();
        std::fs::write(home.join("auto.config.json"), "{ not json").unwrap();
        let v = flows(&home);
        let names: Vec<&str> = v["flows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["name"].as_str())
            .collect();
        assert!(names.contains(&"hi"), "{v}");
        let issue = &v["issues"][0];
        assert!(
            issue["path"]
                .as_str()
                .unwrap()
                .ends_with("auto.config.json"),
            "{v}"
        );
        assert!(
            issue["message"].as_str().unwrap().contains("parsing"),
            "{v}"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn failed_attempts_say_why() {
        let mut v = json!({ "units": [{ "attempts": [
            { "ok": false, "check": { "ok": false } },
            { "ok": false, "steps": [{ "ok": false, "error": "cost limit reached: $2 of $2" }] },
            { "ok": false, "rechecked": true },
            { "ok": true },
        ] }] });
        mark_failures(&mut v);
        let a = &v["units"][0]["attempts"];
        assert_eq!(
            (a[0]["failure"].as_str(), a[1]["failure"].as_str()),
            (Some("check failed"), Some("cost cap"))
        );
        assert!(a[2].get("failure").is_none() && a[3].get("failure").is_none());
    }

    #[test]
    fn caps_large_outputs_anywhere() {
        let mut v = json!({ "units": [{ "attempts": [{ "steps": [{ "output": "é".repeat(OUTPUT_CAP) }] }] }] });
        cap_outputs(&mut v);
        let step = &v["units"][0]["attempts"][0]["steps"][0];
        assert_eq!(step["output_truncated"], true);
        assert!(step["output"].as_str().unwrap().len() <= OUTPUT_CAP);
    }
}
