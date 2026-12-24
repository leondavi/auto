//! Engine tests for what the built-in agents' CLIs report: stand-in CLIs
//! are shell scripts set as a brand's `binary`.
use super::*;
use crate::config::{BrandSettings, Config, CustomBrand};
use std::fs;

/// A workspace whose `brand` agent's CLI is `script`, plus a custom "good"
/// agent that always succeeds (`cat`), and one target file.
fn fixture(name: &str, brand: &str, script: &str, flow: &str) -> (Workspace, PathBuf) {
    let root = std::env::temp_dir().join(format!("auto-brand-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in ["flows", "prompts", "skills", "work"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    fs::write(root.join("prompts/p.md"), "Do it to {{path}}").unwrap();
    fs::write(root.join("flows/f.json"), flow).unwrap();
    fs::write(root.join("work/a.md"), "x").unwrap();
    let cli = root.join("cli.sh");
    fs::write(&cli, format!("#!/bin/sh\n{script}\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
    let mut config = Config {
        default_brand: brand.into(),
        ..Config::default()
    };
    config.brands.insert(
        brand.into(),
        BrandSettings {
            binary: Some(cli.display().to_string()),
            ..Default::default()
        },
    );
    config.custom_brands.push(CustomBrand {
        id: "good".into(),
        binary: "/bin/cat".into(),
        args: vec![],
        version_args: vec![],
    });
    (
        Workspace {
            home: root.clone(),
            config,
        },
        root,
    )
}

fn run_flow(ws: &Workspace, root: &std::path::Path, base: RunOptions, x: ExecOptions) -> Report {
    let cat = Catalog::load(ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..base
    };
    run(ws, &cat, &flow, &base, &x).unwrap()
}

fn quiet(retries: u32, fallback: &[&str]) -> ExecOptions {
    ExecOptions {
        retries: Some(retries),
        fallback: fallback.iter().map(|f| f.to_string()).collect(),
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    }
}

#[test]
fn an_error_result_fails_the_step_even_with_exit_code_0() {
    let script = r#"cat > /dev/null; echo '{"type":"result","subtype":"error_max_turns","is_error":true,"result":"Reached max turns","session_id":"s1","total_cost_usd":0.01}'"#;
    let (ws, root) = fixture("is-error", "claude", script, r#"{"prompts":["p"]}"#);
    let r = run_flow(&ws, &root, RunOptions::default(), quiet(0, &[]));
    assert!(!r.ok, "{r:?}");
    let step = &r.units[0].attempts[0].steps[0];
    assert!(!step.ok);
    let error = step.error.as_deref().unwrap_or_default();
    assert!(error.contains("ended its run with an error"), "{error}");
    assert!(error.contains("Reached max turns"), "{error}");
}

#[test]
fn an_untrusted_gemini_folder_is_not_retried_but_falls_back() {
    let script = r#"cat > /dev/null; echo 'Gemini CLI is not running in a trusted directory. To proceed, either use `--skip-trust`' >&2; exit 55"#;
    let (ws, root) = fixture("untrusted", "gemini", script, r#"{"prompts":["p"]}"#);
    let r = run_flow(&ws, &root, RunOptions::default(), quiet(2, &["good"]));
    assert!(r.ok, "{r:?}");
    let unit = &r.units[0];
    let tries: Vec<(&str, bool)> = unit
        .attempts
        .iter()
        .map(|a| (a.brand.as_str(), a.ok))
        .collect();
    // One try with Gemini (no retries: it can't help), then the fallback.
    assert_eq!(tries, [("gemini", false), ("good", true)]);
    let error = unit.attempts[0].steps[0]
        .error
        .as_deref()
        .unwrap_or_default();
    assert!(error.starts_with(brands::CANT_START), "{error}");
    assert!(error.contains("trust it"), "{error}");
}

#[test]
fn a_fallback_agent_never_gets_the_main_agent_s_model() {
    // The main agent fails; the fallback (Gemini) records its arguments.
    let script = r#"cat > /dev/null; echo "$@" > "$(dirname "$0")/args"; echo '{"response":"ok"}'"#;
    let flow = r#"{"prompts":["p"],"brand":"good","model":"opus"}"#;
    let (mut ws, root) = fixture("fb-model", "gemini", script, flow);
    ws.config.custom_brands[0].binary = "/bin/false".into();
    for model in [None, Some("sonnet")] {
        let base = RunOptions {
            model: model.map(String::from),
            ..Default::default()
        };
        let r = run_flow(&ws, &root, base, quiet(0, &["gemini"]));
        assert!(r.ok, "{r:?}");
        let args = fs::read_to_string(root.join("args")).unwrap();
        assert!(!args.contains("--model"), "{model:?}: {args}");
    }
}

#[test]
fn a_fallback_agent_never_gets_the_main_agent_s_extra_arguments() {
    // The main agent fails; the fallback (Gemini) records its arguments.
    let script = r#"cat > /dev/null; echo "$@" > "$(dirname "$0")/args"; echo '{"response":"ok"}'"#;
    let flow = r#"{"prompts":["p"],"brand":"good","extra_args":["--effort","high"],"fallback":["gemini"]}"#;
    let (mut ws, root) = fixture("fb-args", "gemini", script, flow);
    ws.config.custom_brands[0].binary = "/bin/false".into();
    ws.config.brand_mut("gemini").extra_args = vec!["--own-flag".into()];
    let base = RunOptions {
        passthrough: vec!["--thinking".into()],
        ..Default::default()
    };
    let r = run_flow(&ws, &root, base, quiet(0, &["gemini"]));
    assert!(r.ok, "{r:?}");
    let args = fs::read_to_string(root.join("args")).unwrap();
    assert!(!args.contains("--effort"), "{args}");
    assert!(!args.contains("--thinking"), "{args}");
    assert!(
        args.contains("--own-flag"),
        "its own settings still apply: {args}"
    );
    // The main agent's plan gets them and says the fallback won't.
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let opts = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        passthrough: vec!["--thinking".into()],
        ..Default::default()
    };
    let main = compose::plan(&ws, &cat, &flow, &opts).unwrap();
    assert_eq!(
        main.steps[0].request.extra_args,
        ["--effort", "high", "--thinking"]
    );
    assert!(
        main.warnings.iter().any(|w| w
            == "the extra arguments (--effort high --thinking) are for good only: its fallback agents (gemini) run without them"),
        "{:?}",
        main.warnings
    );
    // `--brand` another agent: the flow's arguments are its own agent's.
    let other = compose::plan(
        &ws,
        &cat,
        &flow,
        &RunOptions {
            brand: Some("gemini".into()),
            ..opts
        },
    )
    .unwrap();
    assert_eq!(
        other.steps[0].request.extra_args,
        ["--own-flag", "--thinking"]
    );
    assert!(
        other
            .warnings
            .iter()
            .any(|w| w
                == "the flow's extra_args (--effort high) are for good: gemini doesn't get them"),
        "{:?}",
        other.warnings
    );
}

#[test]
fn a_flow_s_model_is_its_own_agent_s_and_the_plan_says_so() {
    let flow = r#"{"prompts":["p"],"brand":"claude","model":"opus","fallback":["codex"]}"#;
    let (ws, root) = fixture("plan-model", "claude", "true", flow);
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let plan = |brand: &str| {
        let opts = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            brand: Some(brand.into()),
            ..Default::default()
        };
        compose::plan(&ws, &cat, &flow, &opts).unwrap()
    };
    let main = plan("claude");
    assert_eq!(main.steps[0].request.model.as_deref(), Some("opus"));
    assert!(
        main.warnings
            .iter()
            .any(|w| w.contains("\"opus\" is for claude only")
                && w.contains("codex: its default model")),
        "{:?}",
        main.warnings
    );
    let other = plan("Gemini");
    assert_eq!(other.steps[0].request.model, None);
    assert!(
        other
            .warnings
            .iter()
            .any(|w| w.contains("the flow's model \"opus\" is for claude: gemini uses its own")),
        "{:?}",
        other.warnings
    );
}

#[test]
fn the_plan_warns_about_project_settings_and_refuses_a_too_long_command_line() {
    let (mut ws, root) = fixture("plan-checks", "claude", "true", r#"{"prompts":["p"]}"#);
    let work = root.join("work");
    fs::create_dir_all(work.join(".claude")).unwrap();
    fs::write(
        work.join(".claude/settings.json"),
        r#"{"permissions":{"allow":["Bash"]}}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let opts = RunOptions {
        paths: vec![work.join("a.md").display().to_string()],
        workdir: Some(work.clone()),
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, &flow, &opts).unwrap();
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("permissions.allow")),
        "{:?}",
        plan.warnings
    );
    // A custom agent that takes a huge prompt on its command line.
    ws.config.custom_brands[0].args = vec!["{full_prompt}".into()];
    let opts = RunOptions {
        brand: Some("good".into()),
        note: Some("x".repeat(3_000_000)),
        ..opts
    };
    let err = compose::plan(&ws, &cat, &flow, &opts)
        .unwrap_err()
        .to_string();
    assert!(err.contains("on stdin"), "{err}");
}
