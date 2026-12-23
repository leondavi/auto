//! `auto handover --to BRAND`: drive a handover for you. Each step is an
//! ordinary, recorded flow run (built-in `handover` and `takeover` flows,
//! tagged `handover:<id>`); auto validates after each one. Running the same
//! command again continues from the current stage.
//!
//! - **Release:** the `handover` flow, run by the source — a *fork* of the
//!   conversation given with `--source claude:<id>` / `claude:last` (the
//!   original is never touched) — or, when that isn't possible, by the
//!   writer (`--writer`, default the target), from the repository and git.
//! - **Accept:** the target opens interactively with a short first message
//!   (and a known conversation id), or runs headless with `--task`.

use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

use super::state::{self, Party, Stage, State};
use super::{git, CheckOpts};
use crate::brands::session::{self, Session};
use crate::catalog::Catalog;
use crate::cli::HandoverDrive;
use crate::compose::RunOptions;
use crate::config::Workspace;
use crate::exec::{self, ExecOptions};
use crate::history::{self, Origin, Recorder, RunMeta, RunRecord};
use crate::term;

pub fn drive(ws: &Workspace, d: HandoverDrive) -> Result<()> {
    // It starts agents, which may start auto: the same nesting limit as a run.
    exec::check_depth()?;
    let repo = state::repo_here();
    if !git::is_repo(&repo) {
        bail!("agent handover works inside a git repository");
    }
    // Without --task the target opens interactively, on this terminal:
    // with none (an agent's shell, a script), say so before anything runs.
    if d.task.is_none() && !term::interactive() {
        return Err(term::hinted(
            "without --task the target agent opens interactively, and there is no terminal here",
            "add --task \"<the next step>\" to run the target headless (it reports back when it is done)",
        ));
    }
    // Check every agent named before anything is created.
    for b in [d.to.as_deref(), d.writer.as_deref()].into_iter().flatten() {
        crate::commands::check_brand(ws, Some(b))?;
    }
    if let Some(src) = d.source.as_deref() {
        let brand = src.split_once(':').map_or(src, |(b, _)| b);
        crate::commands::check_brand(ws, Some(brand))?;
    }
    let mut st = match &d.id {
        Some(id) => state::resolve(&repo, Some(id))?,
        None => {
            let open = state::all(&repo)
                .into_iter()
                .filter(|s| s.stage.open())
                .count();
            if open == 0 {
                d.to.as_ref()
                    .context("say who takes over: --to claude|codex|gemini|copilot")?;
                super::create(ws, d.to.as_deref(), d.since.as_deref())?
            } else {
                state::resolve(&repo, None)?
            }
        }
    };
    match st.stage {
        Stage::Cancelled => bail!("handover {} was cancelled", st.label()),
        Stage::Accepted => {
            term::success(&format!(
                "handover {} is already accepted by {}",
                st.label(),
                st.to.as_ref().map_or("the target", |t| t.brand.as_str())
            ));
            return Ok(());
        }
        _ => {}
    }
    let target =
        d.to.clone()
            .or_else(|| st.to.as_ref().map(|t| t.brand.clone()))
            .context("say who takes over: --to claude|codex|gemini|copilot")?;
    crate::commands::check_brand(ws, Some(&target))?;
    if st.to.as_ref().is_none_or(|t| t.brand != target) {
        st.to = Some(Party {
            brand: target.clone(),
            ..Party::default()
        });
    }
    // `--source claude:<id>`: that conversation is where the work came from
    // (only while the brief is still being written).
    if st.stage == Stage::Draft {
        if let Some((brand, id)) = d
            .source
            .as_deref()
            .and_then(|s| s.split_once(':'))
            .filter(|(_, id)| *id != "last")
        {
            st.from = Party {
                brand: brand.into(),
                session: Some(id.into()),
                resume: session::resume_line(brand, id, &repo.display().to_string()),
                pid: None,
            };
        }
    }
    st.save(&repo)?;
    eprintln!(
        "{} handover {} · {} → {}",
        term::accent("◆"),
        st.label(),
        source_label(&d, &st),
        target
    );

    if st.stage == Stage::Draft {
        release(ws, &repo, &mut st, &d, &target)?;
    }
    if st.stage == Stage::Released {
        accept(ws, &repo, &mut st, &d, &target)?;
    }
    let st = State::load(&repo, &st.id)?;
    eprintln!();
    match st.stage {
        Stage::Accepted => term::success(&format!("handed over to {} · {}", target, st.title)),
        Stage::Released => term::warn("released, but not accepted yet — run the same command again, or `auto handover next` in the target"),
        _ => {}
    }
    if let Some(r) = &st.from.resume {
        eprintln!("  source: {}", term::muted(r));
    }
    if let Some(r) = st.writer.as_ref().and_then(|w| w.resume.as_ref()) {
        eprintln!("  brief written by: {}", term::muted(r));
    }
    if let Some(r) = st.to.as_ref().and_then(|t| t.resume.as_ref()) {
        eprintln!("  target: {}", term::muted(r));
    }
    Ok(())
}

fn source_label(d: &HandoverDrive, st: &State) -> String {
    d.source.clone().unwrap_or_else(|| st.from.brand.clone())
}

/// The release step: the source (or the writer) completes the brief until
/// `auto handover check` passes.
fn release(
    ws: &Workspace,
    repo: &Path,
    st: &mut State,
    d: &HandoverDrive,
    target: &str,
) -> Result<()> {
    let (brand, sess) = match d.source.as_deref() {
        Some(src) => {
            let (brand, id) = src.split_once(':').unwrap_or((src, "last"));
            let caps = session::caps(brand);
            if !caps.resume {
                bail!("{brand} conversations can't be resumed by auto — use --writer instead");
            }
            if !caps.fork && !d.append_ok {
                bail!("{brand} can't fork a conversation, so resuming would add a turn to the original — pass --append-ok to allow that, or use --writer");
            }
            let fork = caps.fork;
            let s = if id == "last" {
                Session::Last { fork, into: None }
            } else {
                Session::Resume {
                    id: id.to_string(),
                    fork,
                    into: None,
                }
            };
            (brand.to_string(), s)
        }
        None => (
            d.writer.clone().unwrap_or_else(|| target.to_string()),
            Session::New,
        ),
    };
    eprintln!(
        "{} release · {brand}{}",
        term::accent("◆"),
        if matches!(sess, Session::New) {
            " writes the brief from the repository"
        } else {
            " (a fork of the conversation) writes the brief"
        }
    );
    let vars = vec![
        ("to_hint".to_string(), format!(" --to {target}")),
        ("id_flag".to_string(), format!(" --id {}", st.label())),
    ];
    mark_writer(repo, st, &brand)?;
    run_step(
        ws,
        repo,
        st,
        "handover",
        &brand,
        sess.clone(),
        vars.clone(),
        d,
    )?;
    let mut passed = released(ws, repo, st)?;
    if !passed && !matches!(sess, Session::New) {
        let writer = d.writer.clone().unwrap_or_else(|| target.to_string());
        term::warn(&format!("the source conversation couldn't finish the release — {writer} writes the brief from the repository instead (decisions it can't know are marked unknown)"));
        mark_writer(repo, st, &writer)?;
        run_step(ws, repo, st, "handover", &writer, Session::New, vars, d)?;
        passed = released(ws, repo, st)?;
    }
    if !passed {
        print_check(ws, &st.id, "released");
        bail!(
            "handover {} isn't released — fix what's listed and run the same command again",
            st.label()
        );
    }
    Ok(())
}

/// Did the release step release it? Decided from the stage; when the writer
/// didn't run the check itself, it runs once here.
fn released(ws: &Workspace, repo: &Path, st: &mut State) -> Result<bool> {
    *st = State::load(repo, &st.id)?;
    if st.stage == Stage::Draft {
        check_quiet(ws, &st.id, "released");
        *st = State::load(repo, &st.id)?;
    }
    Ok(st.stage == Stage::Released)
}

/// The brief is about to be written by `brand` (a fork, or another agent):
/// record it as the writer, so its checks never replace the source.
fn mark_writer(repo: &Path, st: &mut State, brand: &str) -> Result<()> {
    let mut cur = State::load(repo, &st.id)?;
    cur.writer = Some(Party {
        brand: brand.into(),
        ..Party::default()
    });
    cur.save(repo)?;
    *st = cur;
    Ok(())
}

/// The accept step: the target takes over (interactive or headless).
fn accept(
    ws: &Workspace,
    repo: &Path,
    st: &mut State,
    d: &HandoverDrive,
    target: &str,
) -> Result<()> {
    let caps = session::caps(target);
    if let Some(task) = &d.task {
        eprintln!(
            "{} accept · {target} takes over (headless)",
            term::accent("◆")
        );
        let vars = vec![
            ("task".to_string(), task.clone()),
            ("name".to_string(), st.label()),
        ];
        run_step(ws, repo, st, "takeover", target, Session::New, vars, d)?;
    } else {
        // Interactive: a known conversation id where the CLI accepts one.
        let sess = if caps.assign {
            Session::Assign(crate::ids::uuid_v4())
        } else {
            Session::New
        };
        let first = format!(
            "Run `auto takeover {}` and follow it until `auto handover check` passes, then continue with the first open task.",
            st.label()
        );
        let args = session::interactive(target, &first, &sess)
            .context("this agent can't be opened interactively by auto")?;
        let brand = crate::brands::find(&ws.config, target).context("unknown agent")?;
        let program = crate::brands::binary_for(brand.as_ref(), &ws.config.brand(target));
        let exe = crate::scan::locate(&program)
            .with_context(|| format!("'{program}' is not installed"))?;
        if let Session::Assign(id) = &sess {
            let mut cur = State::load(repo, &st.id)?;
            let to = cur.to.get_or_insert_with(Party::default);
            to.brand = target.into();
            to.session = Some(id.clone());
            to.resume = session::resume_line(target, id, &repo.display().to_string());
            cur.save(repo)?;
        }
        eprintln!("{} accept · opening {target} — it reads the brief and accepts it; exit it when you're done", term::accent("◆"));
        run_interactive(&exe, &args, repo)?;
    }
    *st = State::load(repo, &st.id)?;
    if st.stage == Stage::Released && !check_quiet(ws, &st.id, "accepted") {
        print_check(ws, &st.id, "accepted");
    }
    *st = State::load(repo, &st.id)?;
    Ok(())
}

/// Run a built-in (or user-overridden) handover flow as a recorded run.
#[allow(clippy::too_many_arguments)]
fn run_step(
    ws: &Workspace,
    repo: &Path,
    st: &mut State,
    flow_name: &str,
    brand: &str,
    sess: Session,
    vars: Vec<(String, String)>,
    d: &HandoverDrive,
) -> Result<bool> {
    exec::check_depth()?;
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(flow_name)?;
    let base = RunOptions {
        session: Some(sess),
        brand: Some(brand.to_string()),
        vars: vars.clone(),
        ..RunOptions::default()
    };
    let budget = exec::budget::from_options(d.max_cost, None, None, d.json)?;
    let x = ExecOptions {
        budget,
        ..ExecOptions::default()
    };
    let tags = history::run_tags(&[format!("handover:{}", st.id)]);
    let recorder = Recorder::start(
        &ws.home,
        RunRecord {
            flow: flow.name.clone(),
            description: flow.description.clone(),
            source: history::source_label(Origin::Cli, |k| std::env::var(k).ok()).into(),
            tags,
            cwd: repo.display().to_string(),
            meta: RunMeta {
                brand: Some(brand.into()),
                vars,
                ..RunMeta::default()
            },
            ..RunRecord::default()
        },
    );
    let observer: &dyn exec::Observer = match &recorder {
        Some(r) => r,
        None => &exec::NoObserver,
    };
    let prev = std::env::current_dir().ok();
    std::env::set_current_dir(repo).ok();
    let result = exec::run_observed(ws, &cat, flow, &base, &x, observer);
    if let Some(p) = prev {
        std::env::set_current_dir(p).ok();
    }
    let report = match result {
        Ok(r) => r,
        Err(e) => {
            if let Some(rec) = &recorder {
                rec.fail(&format!("{e:#}"));
            }
            term::warn(&format!("{flow_name}: {e:#}"));
            return Ok(false);
        }
    };
    if let Some(rec) = &recorder {
        rec.finish(&report);
    }
    report.print_summary();
    let mut cur = State::load(repo, &st.id)?;
    if let Some(rec) = &recorder {
        cur.runs.push(rec.id());
    }
    // The conversation that did this step (a fork for the source).
    let step_session = report
        .units
        .iter()
        .flat_map(|u| u.attempts.iter())
        .flat_map(|a| a.steps.iter())
        .rev()
        .find_map(|s| s.session.clone());
    if let Some(id) = step_session {
        let resume = session::resume_line(brand, &id, &repo.display().to_string());
        let who = Party {
            brand: brand.into(),
            session: Some(id),
            resume,
            pid: None,
        };
        if flow_name == "takeover" {
            cur.to = Some(who);
        } else {
            cur.writer = Some(who);
        }
    }
    cur.save(repo)?;
    *st = cur;
    Ok(report.ok)
}

/// Run `auto handover check` for a stage; true when it passed.
fn check_quiet(ws: &Workspace, id: &str, stage: &str) -> bool {
    super::check_silent(ws, id, stage).unwrap_or(false)
}

fn print_check(ws: &Workspace, id: &str, stage: &str) {
    let _ = super::check(
        ws,
        Some(id),
        Some(stage),
        &CheckOpts::default(),
        false,
        false,
    );
}

/// Open an agent CLI on this terminal and wait for it (stdin, stdout and
/// stderr inherited; auto ignores Ctrl+C meanwhile so it can check after,
/// while the agent — and whatever it starts — gets Ctrl+C as usual).
fn run_interactive(exe: &Path, args: &[String], cwd: &Path) -> Result<()> {
    let mut cmd = Command::new(exe);
    cmd.args(args).current_dir(cwd);
    // An agent auto opens is one level deeper, like one a run starts.
    cmd.env("AUTO_DEPTH", (exec::depth() + 1).to_string());
    if let Some(path) = exec::path_with_auto() {
        cmd.env("PATH", path);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: signal() is async-signal-safe; restores the default
        // Ctrl+C handling in the child before it runs the agent.
        unsafe {
            cmd.pre_exec(|| {
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                Ok(())
            });
        }
    }
    #[cfg(unix)]
    // SAFETY: plain signal disposition changes around a blocking wait.
    let prev = unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN) };
    let status = cmd.status();
    #[cfg(unix)]
    // SAFETY: restores the previous disposition.
    unsafe {
        libc::signal(libc::SIGINT, prev);
    }
    status.with_context(|| format!("starting {}", exe.display()))?;
    Ok(())
}
