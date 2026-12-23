//! `auto takeover [NAME]`: the receiving side's one command. With a name,
//! take that handover over. Without one, look for handovers waiting to be
//! taken over: one → take it; several → list them so the person picks;
//! none here → show the ones waiting in other folders.

use anyhow::Result;
use serde_json::{json, Value};

use super::next;
use super::state::{self, Stage, State};
use crate::config::Workspace;
use crate::term;

pub fn takeover(ws: &Workspace, name: Option<&str>, json: bool) -> Result<()> {
    let repo = state::repo_here();
    if let Some(name) = name {
        let st = state::resolve(&repo, Some(name))?;
        return take(&st, &repo, json);
    }
    let all = state::all(&repo);
    let waiting: Vec<&State> = all.iter().filter(|s| s.stage == Stage::Released).collect();
    if let [one] = waiting.as_slice() {
        return take(one, &repo, json);
    }
    let drafts: Vec<&State> = all.iter().filter(|s| s.stage == Stage::Draft).collect();
    let elsewhere: Vec<Value> = if waiting.is_empty() {
        crate::history::handover::list(&ws.home)
            .into_iter()
            .filter(|v| {
                v["stage"] == "released" && v["repo"].as_str() != Some(&repo.display().to_string())
            })
            .take(10)
            .collect()
    } else {
        vec![]
    };
    if json {
        let row = |s: &&State| json!({"name": s.label(), "id": s.id, "title": s.title, "from": s.from.brand, "stage": s.stage.label(), "command": format!("auto takeover {}", s.label())});
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "kind": "takeover_list",
                "repo": repo.display().to_string(),
                "waiting": waiting.iter().map(row).collect::<Vec<_>>(),
                "drafts": drafts.iter().map(row).collect::<Vec<_>>(),
                "elsewhere": elsewhere.iter().map(|v| json!({
                    "name": v["name"].as_str().filter(|n| !n.is_empty()).or(v["id"].as_str()),
                    "title": v["title"], "from": v["from"]["brand"], "repo": v["repo"],
                })).collect::<Vec<_>>(),
            }))?
        );
        return Ok(());
    }
    if !waiting.is_empty() {
        println!(
            "{} {} handovers are waiting here — ask the user which one to take over:",
            term::accent("◆"),
            waiting.len()
        );
        for s in &waiting {
            println!(
                "  {}  {}  {}",
                term::silver(&s.label()),
                s.title,
                term::muted(&format!(
                    "from {} · auto takeover {}",
                    s.from.brand,
                    s.label()
                ))
            );
        }
        return Ok(());
    }
    println!(
        "{} no handover is waiting to be taken over here ({})",
        term::accent("◆"),
        repo.display()
    );
    for s in &drafts {
        println!(
            "  {}  {}  {}",
            term::silver(&s.label()),
            s.title,
            term::muted(&format!(
                "still being written by {} — not released yet",
                s.from.brand
            ))
        );
    }
    if !elsewhere.is_empty() {
        println!("Waiting in other folders:");
        for v in &elsewhere {
            let name = v["name"]
                .as_str()
                .filter(|n| !n.is_empty())
                .or(v["id"].as_str())
                .unwrap_or("?");
            let repo = v["repo"].as_str().unwrap_or("?");
            println!(
                "  {}  {}  {}",
                term::silver(name),
                v["title"].as_str().unwrap_or(""),
                term::muted(&format!(
                    "from {} · cd {} && auto takeover {name}",
                    v["from"]["brand"].as_str().unwrap_or("?"),
                    crate::brands::session::quote(repo)
                ))
            );
        }
    }
    Ok(())
}

/// Take one over: who it's from, then the target's steps.
fn take(st: &State, repo: &std::path::Path, json: bool) -> Result<()> {
    match st.stage {
        Stage::Released => {}
        Stage::Draft => anyhow::bail!(
            "handover {} isn't released yet — {} is still writing the brief; take it over once `auto handover check` passes there",
            st.label(),
            st.from.brand
        ),
        Stage::Accepted => anyhow::bail!(
            "handover {} was already taken over by {}",
            st.label(),
            st.to.as_ref().map_or("another agent", |t| t.brand.as_str())
        ),
        Stage::Cancelled => anyhow::bail!("handover {} was cancelled", st.label()),
    }
    let text = next::text(st, repo, Some("target"));
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({"kind": "takeover", "name": st.label(), "id": st.id, "title": st.title, "stage": st.stage.label(), "from": st.from, "next": text})
            )?
        );
    } else {
        println!(
            "{} taking over {} · {} (from {})",
            term::accent("◆"),
            st.label(),
            st.title,
            st.from.brand
        );
        if let Some(r) = &st.from.resume {
            println!("  source conversation: {}", term::muted(r));
        }
        println!("\n{text}");
    }
    Ok(())
}
