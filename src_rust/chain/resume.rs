//! `auto resume [ID]`: continue a broken or interrupted chain from the link
//! that broke, reusing the links that already succeeded (and were paid for).
//!
//! - **Which run:** a full id, or a unique start or end of one; without an
//!   id, the newest unfinished run started in this folder or one inside it.
//! - **Where it starts:** the first link that isn't ok, or `--from N`.
//! - **What it receives:** exactly what the previous link handed over. A
//!   link that edits in place has usually changed those files before it
//!   broke, so they are restored from the handover snapshot (current
//!   versions are backed up first). `--as-is` keeps the files as they are.
//! - **`--recheck`:** the handover was fixed by hand — re-run the handover
//!   checks for the broken link without paying for its agent, then go on.
//! - **Options:** the original run's (vars, agent, retries, …), with any
//!   given to `auto resume` taking precedence. The chain runs in its
//!   original folder and auto home, with the flows as they are *now* — so
//!   a prompt fixed after the break is used.
//! - **Safety:** a lock keeps two resumes of one run apart; a run is
//!   resumed once (`--again` to resume it a second time).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::check::snapshot_name;
use super::{execute, Chain, Start};
use crate::catalog::{Catalog, LinkSpec};
use crate::cli::FlowArgs;
use crate::config::{Autonomy, Workspace};
use crate::dirspec::DirSpec;
use crate::exec::report::UnitReport;
use crate::exec::FailedOn;
use crate::history::{self, ChainLink, FileStamp, Origin, RunRecord, Status};
use crate::resume::{Lock, ResumeOptions};
use crate::term;

/// Continue the chain run `record` (found by [`crate::resume::resume`]).
pub fn resume(ws: &Workspace, record: &RunRecord, o: ResumeOptions) -> Result<()> {
    if o.continue_conversation {
        bail!("--continue reopens a flow run's agent conversations; a chain resumes from its broken link (leave out --continue)");
    }
    let id = record.id.clone();
    refuse(record, o.from, o.again)?;
    let overrides = o.overrides;
    // Options that would change *what* is resumed aren't taken.
    if !overrides.paths.is_empty()
        || overrides.per_unit()
        || overrides.jobs.is_some_and(|j| j > 1)
        || !overrides.then.is_empty()
    {
        bail!("auto resume continues the recorded chain: --path, --each, --jobs and --then can't be changed (run the chain again instead)");
    }
    let _lock = Lock::take(&ws.home, &id, "chain")?;
    // Another resume may have finished with this run while we waited.
    let record = &crate::resume::reread(&ws.home, record)?;
    refuse(record, o.from, o.again)?;

    // Run where, and with the auto home, it ran before.
    if !record.cwd.is_empty() {
        std::env::set_current_dir(&record.cwd)
            .with_context(|| format!("the chain ran in {}, which is gone", record.cwd))?;
    }
    let ws = if record.home.is_empty() {
        ws.clone()
    } else {
        Workspace::load(Some(Path::new(&record.home)))?
    };
    let cat = Catalog::load(&ws);
    let chain = Chain {
        name: record.flow.clone(),
        description: record.description.clone(),
        links: record.chain.iter().map(spec_of).collect(),
        // The saved chain flow it ran (its `live_notes`, say, still hold).
        saved: record
            .meta
            .saved_chain
            .as_deref()
            .or(Some(record.flow.as_str()))
            .and_then(|n| cat.flow(n))
            .filter(|f| f.is_chain())
            .map(|f| f.name.clone()),
    };
    let n = chain.links.len();
    let index = match o.from {
        Some(k) if (1..=n).contains(&k) => k - 1,
        Some(_) => bail!("--from must be between 1 and {n}"),
        None => record
            .chain
            .iter()
            .position(|l| l.status != "ok")
            .unwrap_or(n),
    };
    if index >= n {
        bail!("every link of chain {id} succeeded — nothing to resume");
    }
    if index > 0 && record.chain[index - 1].status != "ok" {
        bail!(
            "link {index} of chain {id} didn't succeed, so link {} has nothing to start from",
            index + 1
        );
    }
    if o.recheck && !can_recheck(&ws, &record.chain[index]) {
        bail!(
            "--recheck re-checks a refused handover, or a link whose agent did its work but failed its flow's check or the findings (KAT) gate; link {} is {} for another reason — resume without --recheck to run its agent again",
            index + 1,
            record.chain[index].status
        );
    }

    let added_note = overrides.note.clone();
    let mut args = options(record, overrides);
    // The chain's own `--note` was for link 1: a resume that starts later
    // gives that link only the note added for the resume.
    if index > 0 {
        args.note = add_note(None, added_note.as_deref());
    }
    // What the first link to run receives: what link 1 received (or, when
    // the chain was stopped before that was recorded, its `--path` as
    // given), else what the link before it handed over.
    let input: Vec<PathBuf> = if index == 0 {
        record.chain[0].inputs.iter().map(PathBuf::from).collect()
    } else {
        record.chain[index - 1]
            .handover
            .iter()
            .map(PathBuf::from)
            .collect()
    };
    let input = (!input.is_empty()).then_some(input);
    // Check the chain can run before touching any file.
    super::preflight(&ws, &cat, &chain, &args, index, input.as_deref())?;
    if index > 0 && !o.as_is && !o.recheck {
        let prev = &record.chain[index - 1];
        if args.dry_run {
            if needs_restore(prev) {
                term::warn(&format!(
                    "a real resume would first restore what link {index} handed over (the files changed since)"
                ));
            }
        } else {
            restore(prev, index)?;
        }
    }
    for f in input.iter().flatten() {
        if !f.exists() {
            bail!(
                "{} no longer exists — run the chain again from the start",
                f.display()
            );
        }
    }

    let start = Start {
        index,
        input,
        reused: record.chain[..index].to_vec(),
        resumed_from: Some(id.clone()),
        root: Some(record.root.clone().unwrap_or_else(|| id.clone())),
        recheck: o.recheck,
        rechecked_findings: o
            .recheck
            .then(|| record.chain.get(index).and_then(|l| l.findings.clone()))
            .flatten(),
    };
    if !args.json {
        eprintln!(
            "{} resuming chain {} ({id}) at link {}/{n}",
            term::accent("◆"),
            record.flow,
            index + 1
        );
    }
    if args.dry_run && args.json {
        return dry_run_json(&ws, &cat, &chain, &args, record, &start, o.as_is);
    }
    let origin = o.origin.unwrap_or(Origin::Cli);
    let outcome = execute(&ws, &cat, &chain, &args, origin, start)?;
    if let Some(new) = &outcome.id {
        history::annotate(&ws.home, &id, |r| r.resumed_by = Some(new.clone()));
    }
    outcome.result()
}

/// `auto resume <chain> --dry-run --json`: where the resume starts, what
/// it keeps, whether files would be restored first, and every link's plan
/// (`null` for kept links), as one `kind: "resume_dry_run"` object.
fn dry_run_json(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    args: &FlowArgs,
    record: &RunRecord,
    start: &Start,
    as_is: bool,
) -> Result<()> {
    let flows = super::check::flows(cat, chain)?;
    let first_input: Vec<String> = match &start.input {
        Some(files) => files.iter().map(|f| f.display().to_string()).collect(),
        None => args.paths.clone(),
    };
    let ahead = super::check::plan_ahead(
        ws,
        cat,
        chain,
        &flows,
        args,
        start.index,
        &first_input,
        start.input.is_some(),
    )?;
    let plan = super::output::dry_run_json(ws, chain, &flows, &ahead, args)?;
    let index = start.index;
    let restore = index > 0 && !as_is && !start.recheck && needs_restore(&record.chain[index - 1]);
    term::json(&serde_json::json!({
        "kind": "resume_dry_run",
        "resumes": "chain",
        "id": record.id,
        "flow": record.flow,
        "from_link": index + 1,
        "kept_links": index,
        "recheck": start.recheck,
        "restore": restore,
        "input": first_input,
        "plan": plan,
    }))
}

/// Can `--recheck` judge this link again without its agent? A refused
/// handover (`broken`), or a link that failed only on what a recheck runs
/// again: its flow's own check, or the findings (KAT) gate.
fn can_recheck(ws: &Workspace, link: &ChainLink) -> bool {
    match link.status.as_str() {
        "broken" => true,
        "failed" => link
            .run_id
            .as_deref()
            .and_then(|id| history::get(&ws.home, id))
            .and_then(|run| run.units.into_iter().next())
            .and_then(|u| serde_json::from_value::<UnitReport>(u).ok())
            .is_some_and(|u| recheckable(&u)),
        _ => false,
    }
}

/// A link's unit whose agent did its work and that failed only on its
/// flow's own check or on the findings (KAT) gate.
pub(crate) fn recheckable(unit: &UnitReport) -> bool {
    let Some(last) = unit.decisive_attempt() else {
        return false;
    };
    if !last.read_only_changed.is_empty() {
        return false;
    }
    match FailedOn::of(Some(unit)) {
        FailedOn::Check => true,
        FailedOn::Agent => last
            .error
            .as_deref()
            .is_some_and(|e| e.starts_with(crate::exec::FINDINGS_REFUSED)),
        FailedOn::Outputs | FailedOn::Unchanged => false,
    }
}

/// Chain runs a resume doesn't take: one still running, one that completed
/// (without `--from`), one already resumed (without `--again`).
fn refuse(record: &RunRecord, from: Option<usize>, again: bool) -> Result<()> {
    let id = &record.id;
    match record.status {
        Some(Status::Running) => bail!("chain {id} is still running"),
        Some(Status::Done) if from.is_none() => {
            bail!("chain {id} completed — nothing to resume (use --from N to run it again from link N)")
        }
        _ => {}
    }
    if let (Some(by), false) = (&record.resumed_by, again) {
        bail!("chain {id} was already resumed as {by} — resume that one, or pass --again");
    }
    Ok(())
}

fn spec_of(l: &ChainLink) -> LinkSpec {
    LinkSpec {
        flow: l.flow.clone(),
        check: l.check.clone(),
        vars: l.vars.clone(),
        brand: l.brand.clone(),
        model: l.model.clone(),
        dirs: l.dirs.clone(),
        kat: l.kat.clone(),
        session: l.session,
    }
}

/// The original run's options, overridden by those given to `auto resume`.
pub(crate) fn options(record: &RunRecord, o: FlowArgs) -> FlowArgs {
    let m = &record.meta;
    let mut vars = m.vars.clone();
    for (k, v) in o.vars {
        vars.retain(|(key, _)| *key != k);
        vars.push((k, v));
    }
    // The chain's own defaults stay templates, filled in per link; a value
    // given now as --var replaces one.
    let var_defaults = m
        .var_defaults
        .iter()
        .filter(|d| !vars.iter().any(|(k, _)| *k == d.name))
        .cloned()
        .collect();
    FlowArgs {
        paths: m.paths.clone(),
        vars,
        var_defaults,
        brand: o.brand.or_else(|| m.brand.clone()),
        model: o.model.or_else(|| m.model.clone()),
        autonomy: o
            .autonomy
            .or_else(|| m.autonomy.as_deref().and_then(Autonomy::parse)),
        note: add_note(m.note.as_deref(), o.note.as_deref()),
        retries: o.retries.or(m.retries),
        fallback: if o.fallback.is_empty() {
            m.fallback.clone()
        } else {
            o.fallback
        },
        timeout: o.timeout.or(m.timeout),
        check: o.check.or_else(|| m.check.clone()),
        passthrough: if o.passthrough.is_empty() {
            m.passthrough.clone()
        } else {
            o.passthrough
        },
        // The original run's folders, plus any given to `auto resume`
        // (read-only ones stay read-only).
        dirs: folders(&m.dirs, false).chain(o.dirs).collect(),
        read_dirs: folders(&m.dirs, true).chain(o.read_dirs).collect(),
        then: m.then.clone(),
        // The original run's tags, plus any given to `auto resume`.
        tags: record.tags.iter().chain(&o.tags).cloned().collect(),
        max_cost: o.max_cost.or(m.max_cost),
        raise_cost: o.raise_cost.or(m.raise_cost),
        json: o.json,
        report: o.report,
        markdown: o.markdown,
        dry_run: o.dry_run,
        ..FlowArgs::default()
    }
}

/// `--note` on a resume adds to the run's own note (it doesn't replace
/// it), so the original instructions still hold.
fn add_note(original: Option<&str>, added: Option<&str>) -> Option<String> {
    fn clean(n: Option<&str>) -> Option<&str> {
        n.map(str::trim).filter(|n| !n.is_empty())
    }
    match (clean(original), clean(added)) {
        (Some(a), Some(b)) => Some(format!("{a}\n\nWhen resuming: {b}")),
        (Some(a), None) => Some(a.to_string()),
        (None, Some(b)) => Some(format!("When resuming: {b}")),
        (None, None) => None,
    }
}

/// The recorded folders that are (or aren't) read-only, as paths.
fn folders(dirs: &[DirSpec], read_only: bool) -> impl Iterator<Item = String> + '_ {
    dirs.iter()
        .filter(move |d| d.read_only == read_only)
        .map(|d| d.path.clone())
}

/// Put back exactly what link `index` (1-based number of the previous
/// link) handed over, if those files changed since — the broken link may
/// have edited them in place. Current versions are backed up first.
/// Did any handed-over file change since the handover?
fn needs_restore(prev: &ChainLink) -> bool {
    prev.stamps
        .iter()
        .any(|s| FileStamp::of(Path::new(&s.path)).as_ref() != Some(s))
}

fn restore(prev: &ChainLink, index: usize) -> Result<()> {
    let changed: Vec<&FileStamp> = prev
        .stamps
        .iter()
        .filter(|s| FileStamp::of(Path::new(&s.path)).as_ref() != Some(*s))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let Some(dir) = prev
        .snapshot
        .as_deref()
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
    else {
        bail!(
            "{} changed since link {index} handed it over, and no copy was kept — pass --as-is to continue with the files as they are now",
            changed[0].path
        );
    };
    let backup = dir.with_file_name(format!(
        "{}-before-resume-{}",
        dir.file_name()
            .map_or("x".into(), |n| n.to_string_lossy().into_owned()),
        history::now_ms()
    ));
    fs::create_dir_all(&backup).with_context(|| format!("creating {}", backup.display()))?;
    for (k, path) in prev.handover.iter().enumerate() {
        let path = Path::new(path);
        let name = snapshot_name(k, path);
        if path.exists() {
            fs::copy(path, backup.join(&name))
                .with_context(|| format!("backing up {}", path.display()))?;
        }
        fs::copy(dir.join(&name), path).with_context(|| format!("restoring {}", path.display()))?;
    }
    term::warn(&format!(
        "restored {} file(s) to what link {index} handed over — the versions you had are in {}",
        prev.handover.len(),
        backup.display()
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::RunMeta;

    #[test]
    fn a_resume_keeps_read_only_folders_read_only() {
        // As recorded: one folder of each kind, in the stored format.
        let record: RunRecord = serde_json::from_str(
            r#"{"kind":"chain","meta":{"dirs":["logs",{"path":"ref","read_only":true}]},
                "chain":[{"flow":"a","dirs":[{"path":"x","read_only":true}],"status":"ok"}]}"#,
        )
        .unwrap();
        assert_eq!(
            record.meta.dirs,
            [DirSpec::read_write("logs"), DirSpec::read_only("ref")]
        );
        let given = FlowArgs {
            read_dirs: vec!["more".into()],
            ..FlowArgs::default()
        };
        let args = options(&record, given);
        assert_eq!(args.dirs, ["logs"]);
        assert_eq!(args.read_dirs, ["ref", "more"]);
        assert_eq!(spec_of(&record.chain[0]).dirs, [DirSpec::read_only("x")]);
        // Old records (plain strings only) still load.
        let old: RunMeta = serde_json::from_str(r#"{"dirs":["logs"]}"#).unwrap();
        assert_eq!(old.dirs, [DirSpec::read_write("logs")]);
    }
}
