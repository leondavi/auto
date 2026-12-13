//! Agent handover: a validated protocol for moving work (and responsibility
//! for running processes) from one agent session to another — same brand or
//! across brands — and for people too.
//!
//! - **Light.** auto reads no transcripts and scans no session stores. The
//!   agents do the work and keep their own memory; auto defines the steps,
//!   checks them against the repository and the processes, and dispatches.
//! - **Files, one writer each,** in `.auto/handovers/<id>/` (ignored by git):
//!   `brief.md` (source), `acceptance.md` (target), `answers.md` (source),
//!   `state.json` (auto). A copy of the state feeds the dashboard.
//! - **Stages:** draft → released (source passes R1–R5) → accepted (target
//!   passes A1–A5), or cancelled. `auto handover next` tells whoever runs it
//!   what to do; `auto handover check` validates and moves the stage.
//! - **Driver:** `auto handover --to BRAND` runs the steps as ordinary flow
//!   runs (built-in `handover` / `takeover` flows) — see [`driver`].

pub mod brief;
mod check;
pub mod driver;
pub mod git;
pub mod next;
pub mod procs;
pub mod state;
pub mod takeover;
#[cfg(all(test, unix))]
mod tests;

use anyhow::{bail, Context, Result};
use serde_json::json;

use crate::config::Workspace;
use crate::history;
use crate::term;
pub use check::CheckOpts;
use state::{Stage, State};

/// `auto handover new`: start a handover and write the brief template.
pub fn new(ws: &Workspace, to: Option<&str>, since: Option<&str>, json: bool) -> Result<State> {
    let st = create(ws, to, since)?;
    let repo = state::repo_here();
    if json {
        println!("{}", serde_json::to_string_pretty(&summary(&st, &repo))?);
    } else {
        term::success(&format!(
            "handover {} started — fill in {}",
            st.label(),
            rel(&repo, &st.brief_path(&repo))
        ));
        println!("{}", next::text(&st, &repo, Some("source")));
    }
    Ok(st)
}

/// Start a handover (folder, brief template, state) without printing.
pub fn create(ws: &Workspace, to: Option<&str>, since: Option<&str>) -> Result<State> {
    let repo = state::repo_here();
    if !git::is_repo(&repo) {
        bail!("agent handover works inside a git repository (it checks the work against git)");
    }
    let since = match since {
        Some(rev) => Some(
            git::commit(&repo, rev)
                .with_context(|| format!("--since {rev}: not a commit in this repository"))?,
        ),
        None => None,
    };
    let since = since.as_deref();
    let me = next::whoami();
    let now = history::now_ms();
    let id = history::new_id(now);
    let name = state::new_name(&repo);
    let folder = state::ensure_folder(&repo, &id)?;
    let branch = git::branch(&repo);
    let head = git::head(&repo);
    let mut facts = String::new();
    let changed = git::changed_files(&repo);
    if !changed.is_empty() {
        facts.push_str(&format!(
            "changed or untracked files now:\n{}\n",
            changed
                .iter()
                .map(|f| format!("  {f}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    if let Some(sha) = since {
        facts.push_str(&format!(
            "commits since {sha}:\n{}\n",
            git::log_since(&repo, sha).join("\n")
        ));
        facts.push_str(&format!("{}\n", git::diff_stat(&repo, sha)));
    }
    let raw = brief::template(
        &id,
        &me.brand,
        me.resume.as_deref(),
        branch.as_deref(),
        head.as_deref(),
        &facts,
    );
    let raw = raw.replacen(
        &format!("id: {id}\n"),
        &format!("id: {id}\nname: {name}\n"),
        1,
    );
    std::fs::write(folder.join("brief.md"), raw)?;
    let mut st = State {
        v: 1,
        id: id.clone(),
        name,
        title: "(not written yet)".into(),
        repo: repo.display().to_string(),
        branch,
        from: me,
        to: to.map(|b| state::Party {
            brand: b.into(),
            ..Default::default()
        }),
        since: since.map(String::from),
        created_at: now,
        ..State::default()
    };
    st.event("draft", &st.from.brand.clone());
    finish(ws, &repo, &mut st)?;
    Ok(st)
}

/// `auto handover check`: validate the current (or named) stage and move it
/// forward when everything passes. Fails (non-zero) on problems.
pub fn check(
    ws: &Workspace,
    id: Option<&str>,
    stage: Option<&str>,
    opts: &CheckOpts,
    waive: bool,
    json: bool,
) -> Result<State> {
    let (st, steps, ok, recorded, release) = evaluate(ws, id, stage, opts, waive)?;
    let repo = state::repo_here();
    if json {
        let mut v = summary(&st, &repo);
        v["ok"] = json!(ok);
        v["recorded"] = json!(recorded);
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!(
            "{} handover {} · {}",
            term::accent("◆"),
            st.label(),
            st.title
        );
        print!("{}", check::render(&steps));
        if ok {
            match st.stage {
                Stage::Released => term::success(&format!(
                    "released as {name} — in the other agent, say \"take over {name} with auto\" (or run `auto takeover {name}` there)",
                    name = st.label()
                )),
                Stage::Accepted => term::success("accepted — the target owns the work now"),
                _ => {}
            }
        }
    }
    if !ok {
        bail!(
            "handover {} is not {} yet",
            st.id,
            if release { "released" } else { "accepted" }
        );
    }
    Ok(st)
}

/// Check a stage without printing (the driver); true when it passed.
pub fn check_silent(ws: &Workspace, id: &str, stage: &str) -> Result<bool> {
    Ok(evaluate(ws, Some(id), Some(stage), &CheckOpts::default(), false)?.2)
}

/// Run the checks for a stage, move the stage when they pass, save.
fn evaluate(
    ws: &Workspace,
    id: Option<&str>,
    stage: Option<&str>,
    opts: &CheckOpts,
    waive: bool,
) -> Result<(State, Vec<state::StepResult>, bool, bool, bool)> {
    let repo = state::repo_here();
    let mut st = state::resolve(&repo, id)?;
    let loaded_at = st.updated_at;
    if st.stage == Stage::Cancelled {
        bail!("handover {} was cancelled", st.label());
    }
    let me = next::whoami();
    if !opts.allow.is_empty() && me.brand != "person" {
        // The brief comes from another agent: only the person decides what
        // of it may run (here, or with `allow_commands` in their own flow).
        bail!("--allow is for the person overseeing the handover — an agent runs the commands itself and records the results");
    }
    if waive {
        // Settling open questions without answers is the person's call.
        if me.brand != "person" {
            bail!("--waive is for the person overseeing the handover — an agent records `assumption: …` for a question instead");
        }
        st.waived = true;
    }
    let release = match stage {
        Some("released") | Some("release") => true,
        Some("accepted") | Some("accept") => false,
        Some(other) => bail!("unknown stage '{other}' (released or accepted)"),
        None => st.stage == Stage::Draft,
    };
    if release && st.stage == Stage::Accepted {
        bail!(
            "handover {} is already accepted by {} — start a new one with `auto handover new`",
            st.label(),
            st.to.as_ref().map_or("the target", |t| t.brand.as_str())
        );
    }
    if !release && st.stage == Stage::Draft {
        bail!(
            "handover {} isn't released yet — the source runs `auto handover check` first",
            st.id
        );
    }
    let opts = with_catalog_defaults(ws, opts);
    let steps = if release {
        check::release(&mut st, &repo, &opts)
    } else {
        check::accept(&mut st, &repo, &opts)
    };
    let ok = steps.iter().all(|s| s.ok);
    if release {
        st.release = steps.clone();
    } else {
        st.accept = steps.clone();
    }
    st.checked_at = history::now_ms();
    if ok && release {
        let fresh = st.stage == Stage::Draft;
        st.stage = Stage::Released;
        st.head = git::head(&repo);
        st.fingerprint = Some(git::fingerprint(&repo));
        let me_is_source = me.session.is_some() && me.session == st.from.session;
        if me.brand != "person" && !me_is_source {
            if st.writer.is_some() {
                // The driver's writer (a fork, or another agent): never the source.
                state::merge(&mut st.writer, &me);
            } else if st.from.brand == "person" || st.from.session.is_none() {
                st.from = me.clone();
            }
        }
        st.event(
            if fresh { "released" } else { "re-released" },
            &st.from.brand.clone(),
        );
    } else if ok && st.stage == Stage::Released {
        let is_source = me.session.is_some() && me.session == st.from.session;
        if !is_source && me.brand != "person" {
            state::merge(&mut st.to, &me);
        }
        st.stage = Stage::Accepted;
        let by = st
            .to
            .as_ref()
            .map_or("target".to_string(), |t| t.brand.clone());
        st.event("accepted", &by);
    } else if !release && st.stage == Stage::Released {
        // The target is working on its acceptance: remember who it is.
        let is_source = me.session.is_some() && me.session == st.from.session;
        if !is_source && me.brand != "person" {
            state::merge(&mut st.to, &me);
        }
    }
    // Another command changed it while the checks ran: don't overwrite.
    if state::State::load(&repo, &st.id).is_ok_and(|cur| cur.updated_at != loaded_at) {
        bail!(
            "handover {} changed while this check ran — run the check again",
            st.label()
        );
    }
    let recorded = finish(ws, &repo, &mut st)?;
    Ok((st, steps, ok, recorded, release))
}

/// Required sections and allow-list from the (overridable) built-ins.
fn with_catalog_defaults(ws: &Workspace, o: &CheckOpts) -> CheckOpts {
    let cat = crate::catalog::Catalog::load(ws);
    let mut o = o.clone();
    if o.required.is_empty() {
        if let Some(sk) = cat.skill("handover-brief") {
            let raw = std::fs::read_to_string(&sk.path)
                .ok()
                .or_else(|| crate::catalog::builtin::skill_raw("handover-brief").map(String::from))
                .unwrap_or_default();
            if let Some(list) = crate::catalog::frontmatter::parse(&raw).get("required_sections") {
                o.required = list
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
        }
    }
    for f in ["handover", "takeover"] {
        if let Some(flow) = cat.flow(f) {
            o.allow.extend(
                flow.allow_commands
                    .iter()
                    .filter(|c| !c.starts_with("auto ") && !c.starts_with("git "))
                    .cloned(),
            );
        }
    }
    o
}

/// `auto handover status`.
pub fn status(id: Option<&str>, all: bool, json: bool) -> Result<()> {
    let repo = state::repo_here();
    let list: Vec<State> = if all || id.is_none() && state::resolve(&repo, None).is_err() {
        state::all(&repo)
    } else {
        vec![state::resolve(&repo, id)?]
    };
    if json {
        let v: Vec<_> = list.iter().map(|s| summary(s, &repo)).collect();
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    if list.is_empty() {
        term::dim("no handovers in this repository — start one with `auto handover new`");
        return Ok(());
    }
    for s in &list {
        print_status(s, &repo);
    }
    Ok(())
}

fn print_status(s: &State, repo: &std::path::Path) {
    let to = s.to.as_ref().map_or("?".to_string(), |t| t.brand.clone());
    println!(
        "{} {} · {} → {} · {} · {}",
        term::accent("◆"),
        s.id,
        s.from.brand,
        to,
        s.stage.label(),
        s.title
    );
    for (side, steps) in [("release", &s.release), ("accept ", &s.accept)] {
        if steps.is_empty() {
            continue;
        }
        let line: Vec<String> = steps
            .iter()
            .map(|st| {
                format!(
                    "{} {} {}",
                    if st.ok {
                        term::green("✓")
                    } else {
                        term::red("✗")
                    },
                    st.id,
                    st.label
                )
            })
            .collect();
        println!("   {side}  {}", line.join("   "));
    }
    for p in &s.processes {
        let alive = match p.alive {
            Some(true) => term::green("alive"),
            Some(false) => term::red("stopped"),
            None => term::muted("unknown"),
        };
        println!(
            "   process {} {} {alive}{}",
            p.name,
            p.pid.map(|x| x.to_string()).unwrap_or_default(),
            if p.orphan_risk == "yes" {
                term::red(" · tied to the source session")
            } else {
                String::new()
            }
        );
    }
    if let Some(r) = &s.from.resume {
        println!("   source: {}", term::muted(r));
    }
    if let Some(r) = s.writer.as_ref().and_then(|w| w.resume.as_ref()) {
        println!("   brief by: {}", term::muted(r));
    }
    if let Some(r) = s.to.as_ref().and_then(|t| t.resume.as_ref()) {
        println!("   target: {}", term::muted(r));
    }
    println!("   next: {}", term::muted(&s.next.say));
    let _ = repo;
}

/// `auto handover next`.
pub fn next(id: Option<&str>, role: Option<&str>, json: bool) -> Result<()> {
    let repo = state::repo_here();
    let st = state::resolve(&repo, id)?;
    let text = next::text(&st, &repo, role);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({ "id": st.id, "stage": st.stage.label(), "role": next::role(&st, role), "steps": text })
            )?
        );
    } else {
        println!("{text}");
    }
    Ok(())
}

/// `auto handover cancel`.
pub fn cancel(ws: &Workspace, id: &str) -> Result<()> {
    let repo = state::repo_here();
    let mut st = state::resolve(&repo, Some(id))?;
    match st.stage {
        Stage::Accepted => bail!(
            "handover {} is already accepted — it can't be cancelled",
            st.label()
        ),
        Stage::Cancelled => bail!("handover {} is already cancelled", st.label()),
        _ => {}
    }
    st.stage = Stage::Cancelled;
    st.event("cancelled", &next::whoami().brand);
    finish(ws, &repo, &mut st)?;
    term::success(&format!("handover {} cancelled", st.label()));
    Ok(())
}

/// Save the state, refresh "next", and update the dashboard record.
/// Returns whether the dashboard record was written.
fn finish(ws: &Workspace, repo: &std::path::Path, st: &mut State) -> Result<bool> {
    st.next = next_hint(st);
    st.save(repo)?;
    let v = serde_json::to_value(&*st).unwrap_or_default();
    Ok(history::handover::save(&ws.home, &st.id, &v))
}

/// Who acts next, and what they type.
fn next_hint(st: &State) -> state::Next {
    let to = st
        .to
        .as_ref()
        .map_or("<brand>".to_string(), |t| t.brand.clone());
    let (who, say) = match st.stage {
        Stage::Draft => (
            st.from.brand.clone(),
            format!(
                "finish the brief, then `auto handover check --id {}`",
                st.label()
            ),
        ),
        Stage::Released if st.questions.open > 0 => (
            st.from.brand.clone(),
            format!(
                "answer the questions: `auto handover next --id {} --as source`",
                st.label()
            ),
        ),
        Stage::Released => (
            to.clone(),
            format!(
                "in the other agent, say \"take over {name} with auto\" (it runs `auto takeover {name}`), or here: `auto handover --id {name} --to {to}`",
                name = st.label()
            ),
        ),
        Stage::Accepted => (to, "done — the target owns the work".into()),
        Stage::Cancelled => (String::new(), "cancelled".into()),
    };
    state::Next { who, say }
}

/// The JSON shape `--json` prints.
fn summary(st: &State, repo: &std::path::Path) -> serde_json::Value {
    let mut v = serde_json::to_value(st).unwrap_or_default();
    v["brief"] = json!(rel(repo, &st.brief_path(repo)));
    v
}

fn rel(repo: &std::path::Path, p: &std::path::Path) -> String {
    p.strip_prefix(repo).unwrap_or(p).display().to_string()
}
