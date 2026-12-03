//! `auto resume [ID]`: continue a broken or interrupted chain from the link
//! that broke, reusing the links that already succeeded (and were paid for).
//!
//! - **Which run:** a full id, or a unique start or end of one; without an
//!   id, the newest unfinished chain started in this folder (else anywhere).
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
use crate::history::{self, ChainLink, FileStamp, Origin, RunRecord, Status};
use crate::term;

/// What `auto resume` was asked to do.
#[derive(Debug, Default)]
pub struct ResumeOptions {
    pub id: Option<String>,
    /// Start at this link (1-based) instead of the first one not ok.
    pub from: Option<usize>,
    pub as_is: bool,
    pub recheck: bool,
    pub again: bool,
    /// Overrides for the original run's options.
    pub overrides: FlowArgs,
}

pub fn resume(ws: &Workspace, o: ResumeOptions) -> Result<()> {
    let records = history::chain_runs(&ws.home);
    let record = find(&records, o.id.as_deref())?;
    let id = record.id.clone();
    match record.status {
        Some(Status::Running) => bail!("chain {id} is still running"),
        Some(Status::Done) if o.from.is_none() => {
            bail!("chain {id} completed — nothing to resume (use --from N to run it again from link N)")
        }
        _ => {}
    }
    if let (Some(by), false) = (&record.resumed_by, o.again) {
        bail!("chain {id} was already resumed as {by} — resume that one, or pass --again");
    }
    let mut overrides = o.overrides;
    // Options that would change *what* is resumed aren't taken.
    if !overrides.paths.is_empty()
        || overrides.each
        || overrides.jobs > 1
        || !overrides.then.is_empty()
    {
        bail!("auto resume continues the recorded chain: --path, --each, --jobs and --then can't be changed (run the chain again instead)");
    }
    // Report files are relative to where *you* are, not the chain's folder.
    let here = std::env::current_dir().unwrap_or_default();
    overrides.report = overrides.report.map(|p| here.join(p));
    overrides.markdown = overrides.markdown.map(|p| here.join(p));
    let _lock = Lock::take(&ws.home, &id)?;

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
        saved: None,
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
    if o.recheck && record.chain[index].status != "broken" {
        bail!(
            "--recheck re-checks a refused handover, but link {} is {}",
            index + 1,
            record.chain[index].status
        );
    }

    let args = options(record, overrides);
    // What the first link to run receives.
    let input: Vec<PathBuf> = if index == 0 {
        record.chain[0].inputs.iter().map(PathBuf::from).collect()
    } else {
        record.chain[index - 1]
            .handover
            .iter()
            .map(PathBuf::from)
            .collect()
    };
    // Check the chain can run before touching any file.
    super::preflight(&ws, &cat, &chain, &args, index, &input)?;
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
    for f in &input {
        if !f.exists() {
            bail!(
                "{} no longer exists — run the chain again from the start",
                f.display()
            );
        }
    }

    let start = Start {
        index,
        input: (!input.is_empty()).then_some(input),
        reused: record.chain[..index].to_vec(),
        resumed_from: Some(id.clone()),
        root: Some(record.root.clone().unwrap_or_else(|| id.clone())),
        recheck: o.recheck,
    };
    if !args.json {
        eprintln!(
            "{} resuming chain {} ({id}) at link {}/{n}",
            term::gold("◆"),
            record.flow,
            index + 1
        );
    }
    let outcome = execute(&ws, &cat, &chain, &args, Origin::Cli, start)?;
    if let Some(new) = &outcome.id {
        history::annotate(&ws.home, &id, |r| r.resumed_by = Some(new.clone()));
    }
    outcome.result()
}

/// The chain run `query` names (or the newest unfinished one).
fn find<'r>(records: &'r [RunRecord], query: Option<&str>) -> Result<&'r RunRecord> {
    let unfinished = |r: &&RunRecord| {
        matches!(r.status, Some(Status::Error | Status::Interrupted)) && r.resumed_by.is_none()
    };
    let Some(q) = query else {
        let here = std::env::current_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        return records
            .iter()
            .filter(unfinished)
            .find(|r| r.cwd == here)
            .or_else(|| records.iter().find(unfinished))
            .context("no broken or interrupted chain to resume (see `auto dashboard`, or pass a chain run id)");
    };
    if let Some(r) = records.iter().find(|r| r.id == q) {
        return Ok(r);
    }
    let matches: Vec<&RunRecord> = records
        .iter()
        .filter(|r| r.id.starts_with(q) || r.id.ends_with(q))
        .collect();
    match matches.as_slice() {
        [one] => Ok(one),
        [] => bail!("no chain run matches '{q}'"),
        many => bail!(
            "'{q}' matches {} chain runs: {} — give more of the id",
            many.len(),
            many.iter()
                .take(4)
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn spec_of(l: &ChainLink) -> LinkSpec {
    LinkSpec {
        flow: l.flow.clone(),
        check: l.check.clone(),
        vars: l.vars.clone(),
        brand: l.brand.clone(),
        model: l.model.clone(),
        dirs: l.dirs.clone(),
    }
}

/// The original run's options, overridden by those given to `auto resume`.
fn options(record: &RunRecord, o: FlowArgs) -> FlowArgs {
    let m = &record.meta;
    let mut vars = m.vars.clone();
    for (k, v) in o.vars {
        vars.retain(|(key, _)| *key != k);
        vars.push((k, v));
    }
    FlowArgs {
        paths: m.paths.clone(),
        vars,
        brand: o.brand.or_else(|| m.brand.clone()),
        model: o.model.or_else(|| m.model.clone()),
        autonomy: o
            .autonomy
            .or_else(|| m.autonomy.as_deref().and_then(Autonomy::parse)),
        note: o.note.or_else(|| m.note.clone()),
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

/// Keeps two resumes of the same run apart (`<id>.resume.lock`, holding
/// the pid; a lock left by a dead process is taken over).
struct Lock(PathBuf);

impl Lock {
    fn take(home: &Path, id: &str) -> Result<Lock> {
        let path = history::runs_dir(home).join(format!("{id}.resume.lock"));
        for _ in 0..2 {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Lock(path));
                }
                Err(_) => {
                    let pid = fs::read_to_string(&path)
                        .ok()
                        .and_then(|t| t.trim().parse::<u32>().ok());
                    // A lock written a moment ago may not hold its pid yet.
                    let fresh = fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .is_ok_and(|t| {
                            t.elapsed().unwrap_or_default() < std::time::Duration::from_secs(10)
                        });
                    let held = match pid {
                        Some(pid) => crate::dashboard::background::alive(pid),
                        None => fresh,
                    };
                    if held {
                        bail!(
                            "chain {id} is being resumed right now{} — if that's wrong, delete {}",
                            pid.map(|p| format!(" (process {p})")).unwrap_or_default(),
                            path.display()
                        );
                    }
                    let _ = fs::remove_file(&path); // left by a process that died
                }
            }
        }
        bail!("could not lock chain {id} for resuming")
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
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
