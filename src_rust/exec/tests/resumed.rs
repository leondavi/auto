//! A resumed unit back in its own conversation, and attempts that go
//! straight to the fallback agent.

use super::*;

/// A stand-in for Claude Code that records its arguments and prompt, then
/// prints `reply` (one JSON result line).
fn fake_claude(name: &str, reply: &str) -> (Workspace, PathBuf) {
    let (mut ws, root) = fixture(
        name,
        &format!(
            r#"d="$(dirname "$0")"; echo "$@" >> "$d/args"; cat >> "$d/prompt.log"; echo ---- >> "$d/prompt.log"
printf '%s\n' '{reply}'"#
        ),
    );
    ws.config.brand_mut("claude").binary = Some(root.join("agent.sh").display().to_string());
    fs::write(
        root.join("flows/f.json"),
        r#"{"prompts":["p"],"brand":"claude"}"#,
    )
    .unwrap();
    (ws, root)
}

#[test]
fn a_resumed_unit_back_in_its_conversation_is_sent_only_what_went_wrong() {
    let (ws, root) = fake_claude(
        "resume-continue",
        r#"{"type":"result","is_error":false,"result":"done","session_id":"s2"}"#,
    );
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let a = root.join("work/a.md").display().to_string();
    let base = RunOptions::default();
    let x = ExecOptions {
        capture: true,
        quiet: true,
        units: Some(Planned {
            units: vec![UnitSpec {
                index: 0,
                paths: vec![a],
                previous: Some(
                    "This continues auto run r1, where this work failed. Reason: tests".into(),
                ),
                conversation: Some(("claude".into(), "s1".into())),
                conversation_cost: Some(0.1),
            }],
            total: 1,
        }),
        ..Default::default()
    };
    let r = run(&ws, &cat, &flow, &base, &x).unwrap();
    assert!(r.ok, "{r:?}");
    let args = fs::read_to_string(root.join("args")).unwrap();
    assert!(args.contains("--resume s1"), "{args}");
    let prompt = fs::read_to_string(root.join("prompt.log")).unwrap();
    assert!(
        prompt.starts_with("# The previous attempt failed"),
        "{prompt}"
    );
    assert!(prompt.contains("This continues auto run r1"), "{prompt}");
    assert!(
        !prompt.contains("Do it to"),
        "no second copy of the task: {prompt}"
    );
}

#[test]
fn an_account_usage_limit_goes_straight_to_the_fallback_agent() {
    let (ws, root) = fixture(
        "usage-limit",
        r#"cat > /dev/null; echo x >> "$(dirname "$0")/calls"; echo 'Error: RESOURCE_EXHAUSTED: quota' >&2; exit 1"#,
    );
    let x = ExecOptions {
        capture: true,
        quiet: true,
        retries: Some(2),
        retry_delay: Some(Duration::from_millis(1)),
        fallback: vec!["good".into()],
        ..Default::default()
    };
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, &flow, &base, &x).unwrap();
    assert!(r.ok, "{r:?}");
    // No retries with the agent that is out of usage: once, then the fallback.
    let calls = fs::read_to_string(root.join("calls")).unwrap();
    assert_eq!(calls.lines().count(), 1);
    let brands: Vec<&str> = r.units[0]
        .attempts
        .iter()
        .map(|a| a.brand.as_str())
        .collect();
    assert_eq!(brands, ["fake", "good"]);
    let why = r.units[0].attempts[0].steps[0].error.as_deref().unwrap();
    assert!(why.contains("usage limit"), "{why}");
}

/// A two-step `sequential` flow (prompts p, then q) whose agent logs
/// every prompt it gets.
fn two_steps(name: &str, script: &str) -> (Workspace, PathBuf) {
    let (ws, root) = fixture(name, script);
    fs::write(root.join("prompts/q.md"), "Then check {{path}}").unwrap();
    fs::write(
        root.join("flows/f.json"),
        r#"{"prompts":["p","q"],"mode":"sequential"}"#,
    )
    .unwrap();
    (ws, root)
}

/// Every prompt the agent got, in order.
fn prompts_of(root: &std::path::Path) -> Vec<String> {
    fs::read_to_string(root.join("prompt.log"))
        .unwrap_or_default()
        .split("----\n")
        .filter(|p| !p.trim().is_empty())
        .map(String::from)
        .collect()
}

fn run_one(ws: &Workspace, root: &std::path::Path, check: Option<&str>) -> Report {
    let cat = Catalog::load(ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        capture: true,
        quiet: true,
        retries: Some(1),
        retry_delay: Some(Duration::from_millis(1)),
        check: check.map(String::from),
        ..Default::default()
    };
    run(ws, &cat, &flow, &base, &x).unwrap()
}

#[test]
fn a_sequential_flows_retry_after_a_failed_check_runs_only_the_last_step() {
    let (ws, root) = two_steps(
        "seq-check",
        r#"d="$(dirname "$0")"; cat >> "$d/prompt.log"; echo ---- >> "$d/prompt.log"; echo done"#,
    );
    // Fails the first time it runs, passes after.
    let check = format!(
        "test -f {0}/checked || {{ touch {0}/checked; echo 'error: totals'; exit 1; }}",
        root.display()
    );
    let r = run_one(&ws, &root, Some(&check));
    assert!(r.ok, "{r:?}");
    let prompts = prompts_of(&root);
    assert_eq!(prompts.len(), 3, "p, q, then q again: {prompts:?}");
    assert!(prompts[0].starts_with("Do it to") && !prompts[0].contains("previous attempt"));
    // Only the last step again, told what failed.
    assert!(prompts[2].starts_with("Then check"), "{}", prompts[2]);
    assert!(prompts[2].contains("error: totals"), "{}", prompts[2]);
    let labels: Vec<&str> = r.units[0].attempts[1]
        .steps
        .iter()
        .map(|s| s.label.as_str())
        .collect();
    assert_eq!(labels, ["q"]);
}

#[test]
fn a_sequential_flows_retry_starts_at_the_step_that_failed() {
    // Step q fails the first time; the retry starts there, not at p.
    let (ws, root) = two_steps(
        "seq-step",
        r#"d="$(dirname "$0")"; p=$(cat); printf '%s\n----\n' "$p" >> "$d/prompt.log"
case "$p" in "Then check"*) [ -f "$d/once" ] || { touch "$d/once"; echo broke >&2; exit 1; } ;; esac
echo done"#,
    );
    let r = run_one(&ws, &root, None);
    assert!(r.ok, "{r:?}");
    let prompts = prompts_of(&root);
    assert_eq!(prompts.len(), 3, "p, q (failed), then q again: {prompts:?}");
    assert!(prompts[2].starts_with("Then check"), "{}", prompts[2]);
    assert!(
        prompts[2].contains("previous attempt failed"),
        "{}",
        prompts[2]
    );
}

#[test]
fn where_a_retry_restarts() {
    use report::{Attempt, StepReport};
    let step = |ok: bool| StepReport {
        ok,
        ..StepReport::default()
    };
    let attempt = |steps: Vec<StepReport>| Attempt {
        steps,
        ..Attempt::default()
    };
    // Every step passed (the check failed): the last step.
    assert_eq!(restart_at(&attempt(vec![step(true), step(true)]), 0, 2), 1);
    // The second of three failed: there.
    assert_eq!(restart_at(&attempt(vec![step(true), step(false)]), 0, 3), 1);
    // A step continued after a note counts once.
    let noted = StepReport {
        stopped_for_note: true,
        ..StepReport::default()
    };
    assert_eq!(
        restart_at(&attempt(vec![step(true), noted, step(false)]), 0, 3),
        1
    );
    // An attempt that itself started at step 2 of 3 and failed there.
    assert_eq!(restart_at(&attempt(vec![step(false)]), 2, 3), 2);
    // One step: always the first.
    assert_eq!(restart_at(&attempt(vec![step(true)]), 0, 1), 0);
}
