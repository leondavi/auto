//! Execution: hand a composed [`Plan`] to the selected brand and run each
//! step as a child process. The prompt is written to the child's stdin;
//! stdout and stderr stay attached to the terminal so the agent's output
//! streams straight to the user.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{bail, Context, Result};

use crate::brands::{self, AgentRequest, Invocation};
use crate::compose::Plan;
use crate::config::Workspace;
use crate::scan;
use crate::term;

/// Build the concrete invocations for every step of `plan`.
pub fn invocations(ws: &Workspace, plan: &Plan) -> Result<Vec<Invocation>> {
    invocations_with(ws, plan, |req| req.clone())
}

fn invocations_with(
    ws: &Workspace,
    plan: &Plan,
    prepare: impl Fn(&AgentRequest) -> AgentRequest,
) -> Result<Vec<Invocation>> {
    let Some(brand) = brands::find(&ws.config, &plan.brand) else {
        let known = brands::ids(&ws.config).join(", ");
        bail!("unknown brand '{}' (known: {known})", plan.brand);
    };
    let settings = ws.config.brand(brand.id());
    Ok(plan
        .steps
        .iter()
        .map(|s| brand.invocation(&prepare(&s.request), &settings))
        .collect())
}

/// Print what would run without running it.
pub fn dry_run(ws: &Workspace, plan: &Plan) -> Result<()> {
    let invs = invocations(ws, plan)?;
    term::plan_header(plan);
    for (i, (step, inv)) in plan.steps.iter().zip(&invs).enumerate() {
        term::step_banner(i + 1, plan.steps.len(), &step.label);
        term::dim(&format!("$ {}", inv.display(48)));
        if let Some(system) = &step.request.system {
            term::section("system / skills", system);
        }
        term::section("prompt", &step.request.prompt);
    }
    Ok(())
}

/// A per-run scratch folder for files handed to the agent; removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch> {
        let dir = std::env::temp_dir().join(format!("auto-{}", std::process::id()));
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        Ok(Scratch(dir))
    }

    fn write(&self, name: &str, text: &str) -> Result<PathBuf> {
        let path = self.0.join(name);
        fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Run every step in order, stopping at the first failure.
pub fn execute(ws: &Workspace, plan: &Plan) -> Result<()> {
    // Skills go to a file so CLIs that support it read them from there.
    let scratch = Scratch::new()?;
    let mut system_files = Vec::new();
    for (i, step) in plan.steps.iter().enumerate() {
        system_files.push(match &step.request.system {
            Some(text) => Some(scratch.write(&format!("skills-{}.md", i + 1), text)?),
            None => None,
        });
    }
    let next = std::cell::Cell::new(0);
    let invs = invocations_with(ws, plan, |req| {
        let i = next.replace(next.get() + 1);
        AgentRequest {
            system_file: system_files.get(i).cloned().flatten(),
            ..req.clone()
        }
    })?;

    // Spawn the exact executable `locate` found (it also searches common
    // install folders missing from PATH, and resolves Windows `.cmd` shims).
    let program = &invs[0].program;
    let Some(executable) = scan::locate(program) else {
        bail!(
            "'{program}' was not found for brand '{}'. Install it, set its path with \
             `auto config set brands.{}.binary <path>`, or pick another brand (`auto --scan`).",
            plan.brand,
            plan.brand
        );
    };

    term::plan_header(plan);
    let started = Instant::now();
    for (i, (step, inv)) in plan.steps.iter().zip(&invs).enumerate() {
        term::step_banner(i + 1, plan.steps.len(), &step.label);
        let status = spawn(&executable, inv, &plan.workdir, &plan.flow)?;
        if !status.success() {
            let code = status
                .code()
                .map_or("signal".to_string(), |c| c.to_string());
            bail!(
                "step {} ({}) failed with exit code {code}",
                i + 1,
                step.label
            );
        }
    }
    term::done(&plan.flow, started.elapsed());
    Ok(())
}

/// Start one agent process, feed its stdin, and wait for it.
fn spawn(
    executable: &Path,
    inv: &Invocation,
    workdir: &Path,
    flow: &str,
) -> Result<std::process::ExitStatus> {
    let mut cmd = Command::new(executable);
    cmd.args(&inv.args)
        .current_dir(workdir)
        .env("AUTO_FLOW", flow);
    cmd.stdin(if inv.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::inherit()
    });
    let mut child = cmd
        .spawn()
        .with_context(|| format!("launching {}", executable.display()))?;
    if let Some(text) = &inv.stdin {
        if let Some(mut pipe) = child.stdin.take() {
            // A CLI that exits early closes the pipe; its exit status tells
            // the real story, so a broken pipe here is not an error.
            let _ = pipe.write_all(text.as_bytes());
        } // dropping the pipe sends EOF
    }
    child.wait().context("waiting for the agent")
}
