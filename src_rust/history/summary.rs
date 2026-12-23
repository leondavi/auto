//! Light summaries of records for listings (the dashboard): per-agent
//! totals, retries, fallbacks and why attempts failed, re-read only when
//! a file changed.

use super::*;

/// Per-agent totals inside one run.
///
/// `units` / `ok` count the units this agent *finished* (the last agent to
/// try them). Everything else is per attempt, so with retries and fallback
/// each agent is credited with exactly its own tries, time and spend.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BrandAgg {
    pub units: usize,
    pub ok: usize,
    /// Attempts this agent made, and how many succeeded.
    pub attempts: usize,
    pub attempts_ok: usize,
    /// Time spent in this agent's attempts.
    pub duration_ms: u64,
    /// Tokens and cost of this agent's attempts.
    pub usage: Usage,
}

/// A record without unit details, plus figures the dashboard lists.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    #[serde(flatten)]
    pub record: RunRecord,
    /// Extra attempts of the same agent across all units.
    pub retries: usize,
    /// Units rescued by a fallback agent.
    pub fallbacks: usize,
    pub by_brand: BTreeMap<String, BrandAgg>,
    /// The "cost limit reached" message, when the run's cost cap stopped it
    /// (listings carry no unit details to find it in).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_limit: Option<String>,
    /// Tool calls refused for want of an approval (each unit's repeats
    /// counted once), and the units that had any.
    pub refused: usize,
    pub refused_units: usize,
    /// Failed attempts by why they failed ([`failure_kind`]): what retries
    /// and fallbacks were spent on. Left out when none failed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub failures: BTreeMap<String, usize>,
}

/// Why an attempt failed, as one short phrase the dashboard groups by:
/// `cost cap`, `read-only folder`, `timed out`, `check failed`,
/// `no change`, `agent missing`, else `agent error`. `error` is the
/// attempt's error or, without one, its failed step's.
pub fn failure_kind(error: Option<&str>, timed_out: bool, check_failed: bool) -> &'static str {
    let e = error.unwrap_or("");
    if e.contains("cost limit reached") {
        "cost cap"
    } else if e.starts_with("read-only folder changed") {
        "read-only folder"
    } else if timed_out || e.contains("timed out") {
        "timed out"
    } else if check_failed || e.starts_with("check failed") {
        "check failed"
    } else if e.contains("no target file was changed") {
        "no change"
    } else if e.contains("is not installed") {
        "agent missing"
    } else {
        "agent error"
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct UnitLite {
    brand: Option<String>,
    ok: bool,
    duration_ms: u64,
    usage: Usage,
    attempts: Vec<AttemptLite>,
    /// Kept from the run `auto resume` continued: counted there, not here.
    reused: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct AttemptLite {
    brand: String,
    attempt: u32,
    ok: bool,
    duration_ms: u64,
    error: Option<String>,
    steps: Vec<StepLite>,
    check: Option<CheckLite>,
    /// `auto resume --recheck`: files checked, no agent ran.
    rechecked: bool,
}

impl AttemptLite {
    fn failure(&self) -> &'static str {
        let step = self.steps.iter().find(|s| !s.ok && s.error.is_some());
        failure_kind(
            self.error
                .as_deref()
                .or(step.and_then(|s| s.error.as_deref())),
            self.steps.iter().any(|s| s.timed_out),
            self.check.as_ref().is_some_and(|c| !c.ok),
        )
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct StepLite {
    usage: Usage,
    denied: Vec<String>,
    ok: bool,
    timed_out: bool,
    error: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct CheckLite {
    ok: bool,
}

pub(super) fn summarize(mut record: RunRecord) -> Summary {
    // Listings carry only the gist of a comparison (no outputs or paths).
    if let Some(entries) = record.compare.get("entries").and_then(Value::as_array) {
        let light: Vec<Value> = entries
            .iter()
            .map(|e| {
                serde_json::json!({
                    "brand": e["brand"], "ok": e["ok"], "score": e["score"],
                    "duration_ms": e["duration_ms"], "usage": e["usage"],
                })
            })
            .collect();
        record.compare = serde_json::json!({ "best": record.compare["best"], "entries": light });
    }
    // Listings don't need every unit's targets.
    record.planned = Vec::new();
    let (mut retries, mut fallbacks) = (0, 0);
    let (mut refused, mut refused_units) = (0, 0);
    let mut cost_limit: Option<String> = None;
    let mut failures: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_brand: BTreeMap<String, BrandAgg> = BTreeMap::new();
    for v in std::mem::take(&mut record.units) {
        let Ok(u) = serde_json::from_value::<UnitLite>(v) else {
            continue;
        };
        // Kept from an earlier run (counted there), or fixed by hand and
        // rechecked (no agent did the work): not this run's agent work.
        if u.reused || (!u.attempts.is_empty() && u.attempts.iter().all(|a| a.rechecked)) {
            continue;
        }
        retries += u.attempts.iter().filter(|a| a.attempt > 1).count();
        let mut denied: Vec<&str> = Vec::new();
        for d in u
            .attempts
            .iter()
            .flat_map(|a| &a.steps)
            .flat_map(|s| &s.denied)
        {
            if !denied.contains(&d.as_str()) {
                denied.push(d);
            }
        }
        refused += denied.len();
        refused_units += usize::from(!denied.is_empty());
        let first = u.attempts.first().map(|a| a.brand.as_str());
        if u.ok && u.brand.as_deref() != first {
            fallbacks += 1;
        }
        if let Some(b) = &u.brand {
            let agg = by_brand.entry(b.clone()).or_default();
            agg.units += 1;
            agg.ok += usize::from(u.ok);
        }
        if u.attempts.is_empty() {
            // No attempt details: credit the unit to the agent that ran it.
            if let Some(b) = u.brand {
                let agg = by_brand.entry(b).or_default();
                agg.attempts += 1;
                agg.attempts_ok += usize::from(u.ok);
                agg.duration_ms += u.duration_ms;
                agg.usage = agg.usage.add(u.usage);
            }
        }
        for a in u.attempts.into_iter().filter(|a| !a.rechecked) {
            if !a.ok {
                *failures.entry(a.failure().to_string()).or_default() += 1;
            }
            if let Some(e) = a
                .error
                .as_deref()
                .filter(|e| e.contains("cost limit reached"))
            {
                cost_limit.get_or_insert_with(|| e.to_string());
            }
            let agg = by_brand.entry(a.brand).or_default();
            agg.attempts += 1;
            agg.attempts_ok += usize::from(a.ok);
            agg.duration_ms += a.duration_ms;
            for s in a.steps {
                agg.usage = agg.usage.add(s.usage);
            }
        }
    }
    Summary {
        record,
        retries,
        fallbacks,
        by_brand,
        cost_limit,
        refused,
        refused_units,
        failures,
    }
}

/// Parsed summaries of every record, re-reading only files that changed
/// (by modification time and size). A file that can't be read or parsed
/// right now — e.g. mid-rename on Windows — keeps its last good summary.
#[derive(Default)]
pub struct Index {
    entries: HashMap<PathBuf, (SystemTime, u64, Summary)>,
}

impl Index {
    /// Refresh from `home` and return summaries, newest first, with their
    /// effective status as of now.
    pub fn refresh(&mut self, home: &Path) -> Vec<Summary> {
        let files: Vec<PathBuf> = read_dirs(home)
            .iter()
            .flat_map(|d| record_files(d))
            .collect();
        let listed: std::collections::HashSet<&PathBuf> = files.iter().collect();
        self.entries.retain(|p, _| listed.contains(p));
        let now = now_ms();
        for path in files.iter().cloned() {
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let stamp = (meta.modified().unwrap_or(UNIX_EPOCH), meta.len());
            // Unchanged files are skipped — except live runs: on filesystems
            // with coarse timestamps a heartbeat of the same size could look
            // unchanged, and a live run is exactly what must stay current.
            // A record left "running" by a run that was stopped (Ctrl+C) is
            // settled, not live: it isn't read again on every refresh.
            let fresh = self.entries.get(&path).is_some_and(|(m, l, s)| {
                (*m, *l) == stamp && s.record.effective_status(now) != Status::Running
            });
            if fresh {
                continue;
            }
            if let Some(record) = read_record(&path) {
                self.entries
                    .insert(path, (stamp.0, stamp.1, summarize(record)));
            }
        }
        let mut out: Vec<Summary> = self
            .entries
            .values()
            .map(|(_, _, s)| {
                let mut s = s.clone();
                s.record.settle(now);
                s
            })
            .collect();
        out.sort_by(|a, b| {
            b.record
                .started_at
                .cmp(&a.record.started_at)
                .then(b.record.id.cmp(&a.record.id))
        });
        out
    }
}
