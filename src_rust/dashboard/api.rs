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
        "counts": counts,
        "runs": runs,
    })
}

/// `GET /api/runs/<id>`: one run in full, with huge outputs capped.
pub fn run(state: &State, id: &str) -> Option<Value> {
    let record = history::get(&state.home, id)?;
    let mut v = serde_json::to_value(&record).ok()?;
    cap_outputs(&mut v);
    v["now"] = json!(history::now_ms());
    Some(v)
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

/// `GET /api/flows`: the catalog of the served home.
pub fn flows(home: &Path) -> Value {
    let Ok(ws) = Workspace::load(Some(home)) else {
        return json!({ "flows": [], "issues": [{ "path": home.join("auto.config.json"), "message": "config does not parse" }] });
    };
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
    let issues: Vec<Value> = cat
        .issues
        .iter()
        .map(|i| json!({ "path": i.path.display().to_string(), "message": i.message }))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_large_outputs_anywhere() {
        let mut v = json!({ "units": [{ "attempts": [{ "steps": [{ "output": "é".repeat(OUTPUT_CAP) }] }] }] });
        cap_outputs(&mut v);
        let step = &v["units"][0]["attempts"][0]["steps"][0];
        assert_eq!(step["output_truncated"], true);
        assert!(step["output"].as_str().unwrap().len() <= OUTPUT_CAP);
    }
}
