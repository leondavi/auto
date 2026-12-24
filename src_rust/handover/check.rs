//! The protocol's checks. Release (R1–R5) is the source's side, accept
//! (A1–A5 + freeze) the target's. Every check is deterministic and backed
//! by the repository, the processes or the files — never by the agent's word
//! alone. auto runs no command from the brief unless it is allow-listed.

use std::fs;
use std::path::Path;
use std::time::Duration;

use super::brief::{self, Doc};
use super::git;
use super::procs;
use super::state::{State, StepResult, VerifyRun};

/// Options for one check.
#[derive(Debug, Default, Clone)]
pub struct CheckOpts {
    /// Run allow-listed *How to verify* commands.
    pub run: bool,
    /// Glob patterns of commands auto may run (`--allow`, flow `allow_commands`).
    pub allow: Vec<String>,
    /// A clean tree is required (everything committed).
    pub require_commit: bool,
    /// Required brief sections (from the skill), or the defaults.
    pub required: Vec<String>,
}

fn step(id: &str, label: &str, problems: Vec<String>, warnings: Vec<String>) -> StepResult {
    StepResult {
        id: id.into(),
        label: label.into(),
        ok: problems.is_empty(),
        problems,
        warnings,
    }
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// The release checks. Updates `state` (processes, verify runs, sha).
pub fn release(state: &mut State, repo: &Path, o: &CheckOpts) -> Vec<StepResult> {
    let brief_path = state.brief_path(repo);
    let Some(raw) = read(&brief_path) else {
        return vec![step(
            "R1",
            "Brief",
            vec![format!(
                "{} is missing — run `auto handover new`",
                rel(repo, &brief_path)
            )],
            vec![],
        )];
    };
    let doc = Doc::parse(&raw);
    if !doc.title.is_empty() && !doc.title.starts_with('<') {
        state.title = procs::mask(&cut(&doc.title, 80));
    }
    // The brief may name its target (`to: codex`).
    if let (None, Some(to)) = (&state.to, doc.meta.get("to").filter(|t| !t.is_empty())) {
        state.to = Some(super::state::Party {
            brand: to.clone(),
            ..Default::default()
        });
    }
    let mut out = Vec::new();

    // R1 — the brief is complete.
    let mut p = Vec::new();
    let required: Vec<String> = if o.required.is_empty() {
        brief::REQUIRED.iter().map(|s| s.to_string()).collect()
    } else {
        o.required.clone()
    };
    for s in &required {
        if !doc.has(s) {
            p.push(format!("section \"{s}\" is missing or empty"));
        }
    }
    let tasks = doc.section("Open tasks").map(|t| brief::tasks(&t));
    if let Some(None) = tasks {
        p.push("open tasks must be numbered, e.g. `- [ ] T1: …` (or `None`)".into());
    }
    if raw.len() > 64 * 1024 {
        p.push(format!(
            "the brief is {} KB; keep it under 64 KB",
            raw.len() / 1024
        ));
    }
    out.push(step("R1", "Brief", p, vec![]));

    // R2 — the work is saved: committed, or every change is listed.
    let mut p = Vec::new();
    let listed = doc
        .section("Changed files")
        .map(|t| brief::changed_files(&t))
        .unwrap_or_default();
    let mut changed = git::changed_files(repo);
    if let Some(sha) = &state.since {
        for f in git::diff_names(repo, sha) {
            if !changed.contains(&f) {
                changed.push(f);
            }
        }
    }
    if o.require_commit && !git::changed_files(repo).is_empty() {
        p.push("uncommitted changes — commit them (this handover requires a clean tree)".into());
    }
    // Logs of running processes are expected to keep changing.
    let logs: Vec<String> = doc
        .section("Running processes")
        .map(|t| brief::processes(&t))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| p.log)
        .collect();
    for f in changed
        .iter()
        .filter(|f| !logs.iter().any(|l| covers(repo, l, f, &changed)))
    {
        let mentioned = listed.iter().any(|l| covers(repo, l, f, &changed));
        if !mentioned {
            p.push(format!(
                "{f} changed but isn't listed under \"Changed files\""
            ));
        }
    }
    out.push(step("R2", "Work saved", p, vec![]));

    // R3 — verified: every command has a result that matches what's expected.
    let entries = doc
        .section("How to verify")
        .map(|t| brief::verify_entries(&t))
        .unwrap_or_default();
    out.push(verify_step("R3", "Verified", &entries, state, repo, o));

    // R4 — running processes are safe to hand over.
    let specs = doc
        .section("Running processes")
        .map(|t| brief::processes(&t))
        .unwrap_or_default();
    let (statuses, p, w) = procs::check(&specs, repo, state.from.pid);
    state.processes = statuses;
    out.push(step("R4", "Processes safe", p, w));

    // R5 — no secrets in the brief.
    out.push(step("R5", "No secrets", brief::secrets(&raw), vec![]));

    state.brief_sha = brief::sha(&brief_path);
    out
}

/// The accept checks (the target's side) plus the freeze check.
pub fn accept(state: &mut State, repo: &Path, _o: &CheckOpts) -> Vec<StepResult> {
    let folder = super::state::dir(repo, &state.id);
    let brief_raw = read(&state.brief_path(repo)).unwrap_or_default();
    let brief = Doc::parse(&brief_raw);
    let Some(acc_raw) = read(&folder.join("acceptance.md")) else {
        return vec![step(
            "A1",
            "Read",
            vec![format!(
                "{} is missing — the target writes it",
                rel(repo, &folder.join("acceptance.md"))
            )],
            vec![],
        )];
    };
    let acc = Doc::parse(&acc_raw);
    let mut out = Vec::new();

    // A1 — read the current brief and restated it.
    let mut p = Vec::new();
    if !acc.has("Understanding") {
        p.push(
            "\"Understanding\" is missing: restate the goal, the current state and your first step"
                .into(),
        );
    }
    match (&state.brief_sha, brief::sha(&state.brief_path(repo))) {
        (Some(released), Some(now)) if *released != now => p.push(
            "the brief changed after it was released — the source must release it again".into(),
        ),
        (Some(released), _) if !acc_raw.contains(&released[..7.min(released.len())]) => {
            p.push(format!(
                "quote the brief version you read (brief_sha {}) in acceptance.md",
                &released[..7.min(released.len())]
            ))
        }
        _ => {}
    }
    out.push(step("A1", "Read", p, vec![]));

    // A2 — re-verified in the target's environment.
    let entries = brief
        .section("How to verify")
        .map(|t| brief::verify_entries(&t))
        .unwrap_or_default();
    let fp = git::fingerprint(repo);
    let cached = !entries.is_empty()
        && entries.iter().all(|e| {
            state
                .verify_runs
                .iter()
                .any(|r| r.command == procs::mask(&e.command) && r.fingerprint == fp && r.ok)
        });
    if cached || acc.has("Verification") {
        out.push(step("A2", "Re-verified", vec![], vec![]));
    } else {
        out.push(step("A2", "Re-verified", vec!["\"Verification\" is missing: run the brief's How to verify commands and record the results".into()], vec![]));
    }

    // A3 — took over every running process.
    let specs = brief
        .section("Running processes")
        .map(|t| brief::processes(&t))
        .unwrap_or_default();
    let (mut statuses, mut p, w) = procs::check(&specs, repo, state.from.pid);
    let adopted = acc.section("Processes").unwrap_or_default();
    for s in &mut statuses {
        if has_word(&adopted, &s.name) {
            s.owner = state
                .to
                .as_ref()
                .map(|t| t.brand.clone())
                .or(Some("target".into()));
        } else {
            p.push(format!(
                "process {} isn't adopted under \"Processes\"",
                s.name
            ));
        }
    }
    state.processes = statuses;
    out.push(step("A3", "Processes adopted", p, w));

    // A4 — every question answered, assumed or waived.
    let qs = acc
        .section("Questions")
        .map(|t| brief::questions(&t))
        .unwrap_or_default();
    let answered = read(&folder.join("answers.md"))
        .map(|a| brief::answer_ids(&a))
        .unwrap_or_default();
    let mut p = Vec::new();
    let mut q = super::state::Questions::default();
    for (id, text, assumption) in &qs {
        if answered.contains(id) {
            q.answered += 1;
        } else if assumption.is_some() {
            q.assumed += 1;
        } else if state.waived {
            q.waived += 1;
        } else {
            q.open += 1;
            p.push(format!("{id} is open: {}", cut(text, 80)));
        }
    }
    if acc.section("Questions").is_none() {
        p.push("\"Questions\" is missing (write `None` if there are none)".into());
    }
    state.questions = q;
    let w = if state.questions.assumed > 0 {
        vec![format!(
            "{} question(s) settled by assumption",
            state.questions.assumed
        )]
    } else {
        vec![]
    };
    out.push(step("A4", "Questions", p, w));

    // A5 — every open task acknowledged.
    let tasks = brief
        .section("Open tasks")
        .and_then(|t| brief::tasks(&t))
        .unwrap_or_default();
    let acc_tasks = acc.section("Tasks").unwrap_or_default();
    let missing: Vec<&String> = tasks.iter().filter(|t| !has_word(&acc_tasks, t)).collect();
    let p = if missing.is_empty() {
        vec![]
    } else {
        vec![format!(
            "\"Tasks\" doesn't mention {}",
            missing
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )]
    };
    out.push(step("A5", "Tasks adopted", p, vec![]));

    // Freeze — nothing changed since the release, and history kept it.
    if let Some(head) = &state.head {
        if !git::is_ancestor(repo, head) {
            out.push(step("F", "Unchanged since release", vec![format!("the released commit {head} is no longer in this branch's history — the source must release again")], vec![]));
        }
    }
    if let Some(at_release) = &state.fingerprint {
        if *at_release != fp {
            let n = git::changed_files(repo).len();
            out.push(step("F", "Unchanged since release", vec![], vec![format!("the tree changed since the release ({n} file(s) differ) — the source may still be working")]));
        }
    }
    out
}

/// R3 (and the shared verify logic): recorded results must match; with
/// `--run`, allow-listed commands are run (cached per tree fingerprint).
fn verify_step(
    id: &str,
    label: &str,
    entries: &[brief::VerifyEntry],
    state: &mut State,
    repo: &Path,
    o: &CheckOpts,
) -> StepResult {
    let mut p = Vec::new();
    let mut w = Vec::new();
    if entries.is_empty() {
        p.push("\"How to verify\" lists no commands in `backticks`".into());
    }
    let fp = git::fingerprint(repo);
    for e in entries {
        if o.run {
            if !allowed(&e.command, &o.allow) {
                w.push(format!(
                    "not run (not allow-listed): `{}` — add it with --allow",
                    procs::mask(&e.command)
                ));
            } else if let Some(prev) = state
                .verify_runs
                .iter()
                .find(|r| r.command == procs::mask(&e.command) && r.fingerprint == fp)
            {
                if !prev.ok {
                    p.push(format!(
                        "`{}` failed (exit {})",
                        procs::mask(&e.command),
                        prev.exit.map_or("?".into(), |x| x.to_string())
                    ));
                }
                continue;
            } else {
                let r = crate::exec::process::run_shell(
                    &e.command,
                    repo,
                    &[],
                    Some(Duration::from_secs(600)),
                );
                let (ok, exit, text) = match r {
                    Ok(r) => (
                        r.exit_code == Some(e.expect_exit)
                            && e.contains
                                .as_ref()
                                .is_none_or(|c| r.stdout.contains(c) || r.stderr.contains(c)),
                        r.exit_code,
                        String::new(),
                    ),
                    Err(err) => (false, None, format!("{err:#}")),
                };
                // Stored (and shown on the dashboard) masked.
                let masked = procs::mask(&e.command);
                state.verify_runs.retain(|v| v.command != masked);
                state.verify_runs.push(VerifyRun {
                    command: masked,
                    fingerprint: fp.clone(),
                    ok,
                    exit,
                });
                if !ok {
                    p.push(format!(
                        "`{}` failed (exit {}){}",
                        procs::mask(&e.command),
                        exit.map_or("?".into(), |x| x.to_string()),
                        if text.is_empty() {
                            String::new()
                        } else {
                            format!(": {text}")
                        }
                    ));
                }
                continue;
            }
        }
        match e.result_exit {
            None if e.not_run => w.push(format!(
                "`{}` was not run by the source — the target must run it",
                procs::mask(&e.command)
            )),
            None => p.push(format!(
                "`{}` has no recorded result (add `result: exit N`, or `result: not run (why)` if you can't run it)",
                procs::mask(&e.command)
            )),
            Some(got) if got != e.expect_exit => p.push(format!(
                "`{}` recorded exit {got}, expected {}",
                procs::mask(&e.command),
                e.expect_exit
            )),
            _ => {}
        }
    }
    step(id, label, p, w)
}

/// Does a path the brief names (`listed`) cover the changed file `changed`
/// (relative to the repository; `all` is every changed file)? Compared by
/// whole components, so `a.rs` never covers `src/data.rs`: the same path
/// (relative to the repository, or absolute), the end of exactly one
/// changed file's path (`check.rs` for `src/handover/check.rs`, but not
/// `mod.rs` when two `mod.rs` changed), or a folder holding it
/// (`src/handover/`, or a folder named without its slash).
fn covers(repo: &Path, listed: &str, changed: &str, all: &[String]) -> bool {
    let listed = listed.trim();
    let clean = |p: &str| -> std::path::PathBuf {
        Path::new(p)
            .components()
            .filter(|c| !matches!(c, std::path::Component::CurDir))
            .collect()
    };
    let (l, f) = (clean(listed), clean(changed));
    if l.as_os_str().is_empty() || f.as_os_str().is_empty() {
        return false;
    }
    let l = l.strip_prefix(repo).map(Path::to_path_buf).unwrap_or(l);
    // The repository itself names no file: listing it would cover them all.
    if l.as_os_str().is_empty() {
        return false;
    }
    if f == l || l.ends_with(&f) {
        return true;
    }
    if l.is_relative() && f.ends_with(&l) {
        let ends = all.iter().filter(|c| clean(c).ends_with(&l)).count();
        if ends == 1 {
            return true;
        }
    }
    // A folder: everything under it.
    let folder = listed.ends_with('/') || listed.ends_with('\\') || repo.join(&l).is_dir();
    folder && f.starts_with(&l)
}

/// May this brief command run? A pattern (`cargo test*`) only covers plain
/// commands: anything that could chain or redirect (`;`, `&&`, `|`, `$( )`,
/// backticks, `<`, `>`, newlines) must match a pattern exactly, because the
/// brief was written by someone else.
fn allowed(cmd: &str, allow: &[String]) -> bool {
    let shelly = cmd.contains(|c: char| ";&|$`()<>\n\r".contains(c));
    allow
        .iter()
        .any(|pat| pat == cmd || (!shelly && glob::Pattern::new(pat).is_ok_and(|g| g.matches(cmd))))
}

/// Does `text` mention `word` on its own (`T1` but not `T10`)?
fn has_word(text: &str, word: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    text.match_indices(word).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + word.len()..].chars().next();
        !before.is_some_and(is_part) && !after.is_some_and(is_part)
    })
}

fn rel(repo: &Path, p: &Path) -> String {
    p.strip_prefix(repo).unwrap_or(p).display().to_string()
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

/// Print a check's results: details first, the summary on the **last** line
/// (retry feedback keeps only the tail of a check's output).
pub fn render(steps: &[StepResult]) -> String {
    let mut out = String::new();
    for s in steps {
        let mark = if s.ok { "✓" } else { "✗" };
        out.push_str(&format!("{mark} {} {}\n", s.id, s.label));
        for p in &s.problems {
            out.push_str(&format!("    ✗ {p}\n"));
        }
        for w in &s.warnings {
            out.push_str(&format!("    ! {w}\n"));
        }
    }
    let failed: Vec<String> = steps
        .iter()
        .filter(|s| !s.ok)
        .map(|s| {
            format!(
                "{} {}",
                s.id,
                s.problems.first().map(|p| cut(p, 70)).unwrap_or_default()
            )
        })
        .collect();
    if failed.is_empty() {
        out.push_str("all checks passed\n");
    } else {
        let n: usize = steps.iter().map(|s| s.problems.len()).sum();
        out.push_str(&format!("{n} problem(s): {}\n", failed.join("; ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::covers;
    use std::path::Path;

    #[test]
    fn a_listed_path_covers_whole_components_and_folders() {
        let repo = Path::new("/nonexistent-repo");
        let all: Vec<String> = ["src/data.rs", "src/a/mod.rs", "src/b/mod.rs", "docs/x.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let c = |l: &str, f: &str| covers(repo, l, f, &all);
        // The same file, however it is written.
        assert!(c("src/data.rs", "src/data.rs"));
        assert!(c("./src/data.rs", "src/data.rs"));
        assert!(c("/nonexistent-repo/src/data.rs", "src/data.rs"));
        // The end of one changed file's path, by whole components.
        assert!(c("data.rs", "src/data.rs"));
        assert!(!c("a.rs", "src/data.rs"), "a.rs is not data.rs");
        // Ambiguous: two mod.rs changed, a bare name covers neither.
        assert!(!c("mod.rs", "src/a/mod.rs"));
        assert!(c("a/mod.rs", "src/a/mod.rs"));
        // A folder covers what is in it.
        assert!(c("src/", "src/a/mod.rs"));
        assert!(c("docs/", "docs/x.md"));
        assert!(!c("doc/", "docs/x.md"));
        // The repository itself, or `.`, names no file.
        assert!(!c("/nonexistent-repo", "src/data.rs"));
        assert!(!c("/nonexistent-repo/", "docs/x.md"));
        assert!(!c("/nonexistent-repo/.", "docs/x.md"));
        assert!(!c(".", "docs/x.md"));
        assert!(!c("./", "docs/x.md"));
    }
}
