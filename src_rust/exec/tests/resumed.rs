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
    assert!(!prompt.contains("Do it to"), "no second copy of the task: {prompt}");
}
