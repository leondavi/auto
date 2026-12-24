//! Retries in the failed attempt's conversation, skills, missing fallback
//! agents, shell rules, and cost caps (continued, charged and refused).

use super::*;

#[test]
fn a_retry_goes_back_into_the_failed_attempts_conversation() {
    use brands::session::Session;
    use report::{Attempt, CheckReport, StepReport};
    let attempt =
        |brand: &str, error: Option<&str>, session: Option<&str>, exit: Option<i32>| Attempt {
            brand: brand.into(),
            attempt: 1,
            error: error.map(String::from),
            steps: vec![StepReport {
                ok: exit == Some(0),
                exit_code: exit,
                session: session.map(String::from),
                ..StepReport::default()
            }],
            ..Attempt::default()
        };
    let brand = |id: &str| brands::find(&Config::default(), id).unwrap();
    let refused = format!("{FINDINGS_REFUSED} the final reply has no ```kat block");
    let failed_check = Attempt {
        check: Some(CheckReport {
            command: "sh test.sh".into(),
            ok: false,
            ..CheckReport::default()
        }),
        ..attempt("claude", None, Some("s1"), Some(0))
    };
    // Claude Code: back in, in a copy of the conversation.
    assert_eq!(
        retry_session(Some(&failed_check), brand("claude").as_ref(), false),
        Some(Session::Resume {
            id: "s1".into(),
            fork: true,
            into: None
        })
    );
    // Gemini CLI, Copilot CLI and Codex can't fork: they continue it.
    for id in ["gemini", "copilot", "codex"] {
        let a = Attempt {
            brand: id.into(),
            ..failed_check.clone()
        };
        assert_eq!(
            retry_session(Some(&a), brand(id).as_ref(), false),
            Some(Session::Resume {
                id: "s1".into(),
                fork: false,
                into: None
            }),
            "{id}"
        );
    }
    // The agent failed the step itself (its CLI exited cleanly): back in.
    let declared = attempt(
        "claude",
        Some("agent reported failure: x"),
        Some("s1"),
        Some(0),
    );
    assert!(retry_session(Some(&declared), brand("claude").as_ref(), false).is_some());
    // A CLI that crashed or timed out may have saved no conversation.
    let crashed = attempt("claude", Some("exit code 1"), Some("s1"), Some(1));
    assert!(retry_session(Some(&crashed), brand("claude").as_ref(), false).is_none());
    let mut timed_out = attempt("claude", Some("timed out"), Some("s1"), None);
    timed_out.steps[0].timed_out = true;
    assert!(retry_session(Some(&timed_out), brand("claude").as_ref(), false).is_none());
    // Another agent (a fallback), or no conversation id: start fresh.
    assert!(retry_session(Some(&failed_check), brand("codex").as_ref(), false).is_none());
    let no_id = attempt("claude", None, None, Some(0));
    assert!(retry_session(Some(&no_id), brand("claude").as_ref(), false).is_none());
    // "retry": "fresh" starts over, unless only the findings were wrong.
    assert!(retry_session(Some(&failed_check), brand("claude").as_ref(), true).is_none());
    let gate_only = attempt("claude", Some(&refused), Some("s1"), Some(0));
    assert!(retry_session(Some(&gate_only), brand("claude").as_ref(), true).is_some());
}

#[test]
fn a_retry_in_the_conversation_is_sent_only_what_went_wrong() {
    let p = retry_prompt("The check `sh t.sh` failed.");
    assert!(p.starts_with("# The previous attempt failed"));
    assert!(p.contains("The check `sh t.sh` failed."));
    assert!(p.len() < 400, "no second copy of the task: {p}");
}

#[test]
fn skill_text_can_name_its_own_folder() {
    let (ws, root) = fixture("skilldir", "cat > /dev/null");
    fs::create_dir_all(root.join("skills/tools")).unwrap();
    fs::write(
        root.join("skills/tools/SKILL.md"),
        "---\nname: tools\ndescription: d\n---\nRun `sh {{skill_dir:tools}}/gate.sh {{path}}`.\n",
    )
    .unwrap();
    fs::write(
        root.join("flows/s.json"),
        r#"{"prompts":["p"],"skills":["tools"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("s").unwrap(), &base).unwrap();
    let system = plan.steps[0].request.system.clone().unwrap();
    let dir = root.join("skills/tools").display().to_string();
    assert!(system.contains(&format!("sh {dir}/gate.sh")), "{system}");
    // Only the skill's folders: a skill is a convention, not a task.
    assert!(system.contains("{{path}}"), "{system}");
}

#[test]
fn skills_reach_a_conversation_auto_did_not_start_in_its_prompt() {
    // `auto handover --source claude:<id>`: Claude Code keeps the system
    // text the conversation started with, so skills appended as system text
    // would be dropped. They go on stdin with the prompt instead.
    use brands::session::Session;
    let (ws, root) = fixture("resumed-skills", "cat > /dev/null");
    fs::create_dir_all(root.join("skills/brief")).unwrap();
    fs::write(
        root.join("skills/brief/SKILL.md"),
        "---\nname: brief\ndescription: d\n---\nWrite the brief like this.\n",
    )
    .unwrap();
    fs::write(
        root.join("flows/s.json"),
        r#"{"prompts":["p"],"skills":["brief"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let built = |session: Option<Session>| {
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            session,
            ..Default::default()
        };
        let plan = compose::plan(&ws, &cat, cat.flow("s").unwrap(), &base).unwrap();
        let req = AgentRequest {
            // As a real run: the system text (if any) in a file.
            system_file: plan.steps[0]
                .request
                .system
                .as_ref()
                .map(|_| root.join("system.md")),
            ..plan.steps[0].request.clone()
        };
        claude.build(&req)
    };
    for session in [
        Session::Resume {
            id: "theirs".into(),
            fork: true,
            into: None,
        },
        Session::Last {
            fork: true,
            into: None,
        },
    ] {
        let spec = built(Some(session.clone()));
        assert!(
            !spec.args.iter().any(|a| a == "--append-system-prompt-file"),
            "{session:?}: {:?}",
            spec.args
        );
        let stdin = spec.stdin.unwrap();
        assert!(stdin.contains("Write the brief like this."), "{stdin}");
        assert!(stdin.contains("Do it to"), "{stdin}");
    }
    // A new conversation: the skills are system text, as always.
    let spec = built(None);
    assert!(spec.args.iter().any(|a| a == "--append-system-prompt-file"));
    assert!(!spec.stdin.unwrap().contains("Write the brief like this."));
}

#[test]
fn a_retry_that_keeps_the_first_attempts_edit_is_not_unchanged() {
    // Attempt 1 edits the target, then its check fails (say, a flaky test).
    // Attempt 2 finds the edit already right and changes nothing: the unit
    // did edit its target, so it passes once the check does.
    let (ws, root) = fixture(
        "mustedit-retry",
        "cat > /dev/null; grep -q edited \"$AUTO_TARGETS\" || echo edited >> \"$AUTO_TARGETS\"",
    );
    fs::write(
        root.join("flows/m.json"),
        r#"{"prompts":["p"],"must_edit":true}"#,
    )
    .unwrap();
    let flag = root.join("checked-once");
    let x = ExecOptions {
        retries: Some(1),
        check: Some(format!(
            "test -f {f} || {{ touch {f}; exit 1; }}",
            f = flag.display()
        )),
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    };
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("m").unwrap(), &base, &x).unwrap();
    assert!(r.ok, "{}", r.units[0].failure());
    assert_eq!(r.units[0].attempts.len(), 2);
}

#[test]
fn a_missing_fallback_agent_does_not_hide_why_the_unit_failed() {
    let (mut ws, root) = fixture("ghostfallback", "cat > /dev/null; echo done");
    ws.config.custom_brands.push(CustomBrand {
        id: "ghost".into(),
        binary: "/nonexistent/ghost-agent".into(),
        args: vec![],
        version_args: vec![],
    });
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let x = ExecOptions {
        fallback: vec!["ghost".into()],
        check: Some("echo 'lint error: line 3'; exit 1".into()),
        capture: true,
        quiet: true,
        retry_delay: Some(Duration::ZERO),
        ..Default::default()
    };
    let r = run(&ws, &cat, cat.flow("f").unwrap(), &base, &x).unwrap();
    let why = r.units[0].failure();
    assert!(why.contains("lint error: line 3"), "{why}");
    assert!(why.contains("not installed"), "{why}");
    assert_eq!(
        crate::exec::recheck::FailedOn::of(Some(&r.units[0])),
        crate::exec::recheck::FailedOn::Check
    );
}

#[test]
fn work_the_agent_could_not_test_is_not_reported_as_failed() {
    // A headless run often refuses the agent's own test command. Agents
    // that had done the work then ended with AUTO_FAILED and broke the
    // chain; testing the result is the flow's check, not a reason to fail.
    let (ws, root) = fixture("untested", "cat > /dev/null");
    fs::write(root.join("flows/u.json"), r#"{"prompts":["p"]}"#).unwrap();
    let cat = Catalog::load(&ws);
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let plan = compose::plan(&ws, &cat, cat.flow("u").unwrap(), &base).unwrap();
    let prompt = &plan.steps[0].request.prompt;
    assert!(prompt.contains("AUTO_FAILED: <short reason>"), "{prompt}");
    assert!(
        prompt.contains("could not test it yourself") && prompt.contains("don't add that line"),
        "{prompt}"
    );
}

#[test]
fn an_agent_without_a_shell_gets_no_shell_rules() {
    let (ws, root) = fixture("noshell", "cat > /dev/null");
    let prompt_for = |brand: &str, tools: &str| {
        fs::write(
            root.join("flows/n.json"),
            format!(r#"{{"prompts":["p"],"brand":"{brand}","autonomy":"edits","tools":{tools}}}"#),
        )
        .unwrap();
        let cat = Catalog::load(&ws);
        let base = RunOptions {
            paths: vec![root.join("work/a.md").display().to_string()],
            ..Default::default()
        };
        let plan = compose::plan(&ws, &cat, cat.flow("n").unwrap(), &base).unwrap();
        plan.steps[0].request.prompt.clone()
    };
    assert!(!prompt_for("claude", r#"["read","edit"]"#).contains("# Shell commands"));
    let with_shell = prompt_for("claude", r#"["read","edit","shell"]"#);
    assert!(with_shell.contains("# Shell commands"));
    // How to read a large file: in the shell rules, or (said once) in the
    // large-files list when there is one.
    assert!(
        with_shell.contains("don't read a large file") ^ with_shell.contains("# Large files"),
        "{with_shell}"
    );
    // Gemini CLI loads its whole tool set whatever "tools" says: it keeps them.
    assert!(prompt_for("gemini", r#"["read","edit"]"#).contains("# Shell commands"));
}

#[test]
fn a_step_stopped_at_the_cost_cap_is_reported_as_such() {
    // As Claude Code 2.1.319 prints it when `--max-budget-usd` stops it.
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let result = process::ProcessResult {
        exit_code: Some(1),
        success: false,
        timed_out: false,
        stopped: false,
        signal: None,
        stdout: r#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":0.6,"session_id":"s1"}"#.into(),
        stderr: String::new(),
        duration: Duration::from_secs(1),
    };
    let step = step_report(claude.as_ref(), "fix", result);
    assert!(step.stopped_for_cost && !step.ok);
    assert_eq!(
        step.session.as_deref(),
        Some("s1"),
        "its conversation can be continued"
    );
    assert_eq!(step.usage.cost_usd, Some(0.6), "what it spent still counts");
    assert!(step.error.unwrap().contains("cost cap"));
    // Its conversation is reopened in a copy while the run has money left.
    let step = StepReport {
        session: Some("s1".into()),
        ..StepReport::default()
    };
    assert!(live::reopen(claude.as_ref(), &step).is_some());
}

#[test]
fn claude_is_given_what_is_left_of_the_cap() {
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let req = AgentRequest {
        max_budget_usd: Some(1.25),
        ..Default::default()
    };
    let args = claude.build(&req).args;
    assert!(
        args.windows(2).any(|w| w == ["--max-budget-usd", "1.2500"]),
        "{args:?}"
    );
    assert!(!claude
        .build(&AgentRequest::default())
        .args
        .contains(&"--max-budget-usd".to_string()));
    // Gemini CLI has no such flag: auto checks the cap between its steps.
    let gemini = brands::find(&Config::default(), "gemini").unwrap();
    assert!(!gemini.build(&req).args.iter().any(|a| a.contains("budget")));
}

#[test]
fn chain_links_that_differ_only_by_edit_load_the_same_tools() {
    use crate::catalog::Tool::{Agents, Edit, Read, Shell, Web};
    let chain = [Read, Edit, Shell];
    // An investigator without edit loads the chain's tools, edits refused.
    assert_eq!(
        compose::shared_tools(Some(&[Read, Shell]), Some(&chain)),
        Some(chain.to_vec())
    );
    // Anything else can only be refused by removing it: no sharing.
    assert_eq!(
        compose::shared_tools(Some(&[Read, Edit]), Some(&chain)),
        None
    );
    assert_eq!(compose::shared_tools(Some(&[Read]), Some(&chain)), None);
    assert_eq!(
        compose::shared_tools(Some(&[Read, Web]), Some(&chain)),
        None
    );
    assert_eq!(compose::shared_tools(Some(&chain), Some(&chain)), None);
    assert_eq!(compose::shared_tools(None, Some(&chain)), None);
    // A flow that loads everything leaves nothing to share.
    let mut all = Flow::default();
    let mut narrow = Flow {
        tools: Some(vec![Shell, Read]),
        ..Flow::default()
    };
    let claude2 = ["claude".to_string(), "claude".to_string()];
    assert_eq!(compose::chain_tools(&[&narrow, &all], &claude2), None);
    all.tools = Some(vec![Agents, Edit, Read]);
    narrow.tools = Some(vec![Shell, Read]);
    assert_eq!(
        compose::chain_tools(&[&narrow, &all], &claude2),
        Some(vec![Read, Edit, Shell, Agents])
    );
    // Links on other agents don't count: they share nothing with Claude Code.
    let mixed = ["claude".to_string(), "codex".to_string()];
    assert_eq!(
        compose::chain_tools(&[&narrow, &all], &mixed),
        Some(vec![Read, Shell])
    );
    let none = ["codex".to_string(), "gemini".to_string()];
    assert_eq!(compose::chain_tools(&[&narrow, &all], &none), None);
    // Claude Code: the chain's tools, and a rule that refuses every edit.
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let req = AgentRequest {
        tools: Some(vec![Read, Shell]),
        shared_tools: Some(chain.to_vec()),
        ..Default::default()
    };
    let args = claude.build(&req).args;
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--tools" && w[1].contains("Edit")),
        "{args:?}"
    );
    assert!(
        args.windows(2)
            .any(|w| w == ["--disallowedTools", "Edit(//**)"]),
        "{args:?}"
    );
    // Without a chain, only its own tools.
    let alone = claude
        .build(&AgentRequest {
            tools: Some(vec![Read, Shell]),
            ..Default::default()
        })
        .args;
    assert!(
        alone
            .windows(2)
            .any(|w| w == ["--tools", "Read,Glob,Grep,Bash,PowerShell"])
            && !alone.contains(&"Edit(//**)".to_string()),
        "{alone:?}"
    );
}

#[test]
fn a_continued_conversation_is_charged_only_for_what_it_added() {
    use brands::session::Session;
    // Claude Code 2.1.319: a fork of a $0.0012 conversation that added
    // $0.00035 reports total_cost_usd 0.00155.
    let step = |session: &str, cost: f64| StepReport {
        session: Some(session.into()),
        usage: crate::usage::Usage {
            cost_usd: Some(cost),
            ..Default::default()
        },
        ..StepReport::default()
    };
    let mut counted = Vec::new();
    let mut first = step("a", 0.0012);
    charge_own_share(&mut first, &Session::New, &mut counted);
    assert_eq!(first.usage.cost_usd, Some(0.0012));
    assert_eq!(
        first.session_cost_usd, None,
        "a new conversation's cost is its own"
    );
    let resumed = |id: &str| Session::Resume {
        id: id.into(),
        fork: true,
        into: None,
    };
    let mut retry = step("b", 0.00155);
    charge_own_share(&mut retry, &resumed("a"), &mut counted);
    assert!((retry.usage.cost_usd.unwrap() - 0.00035).abs() < 1e-12);
    assert_eq!(retry.session_cost_usd, Some(0.00155));
    // A second retry forks the first retry's copy: again only what it added.
    let mut again = step("c", 0.0020);
    charge_own_share(&mut again, &resumed("b"), &mut counted);
    assert!((again.usage.cost_usd.unwrap() - 0.00045).abs() < 1e-12);
    // A conversation auto never counted (a stopped step printed no cost):
    // the whole reported cost is new to the run.
    let mut unknown = step("d", 0.003);
    charge_own_share(&mut unknown, &resumed("zzz"), &mut counted);
    assert_eq!(unknown.usage.cost_usd, Some(0.003));
    // A total below what was counted can't include it: it is the step's own.
    let mut own_only = step("e", 0.0005);
    charge_own_share(&mut own_only, &resumed("c"), &mut counted);
    assert_eq!(own_only.usage.cost_usd, Some(0.0005));
    // A fork a hard note killed prints no cost, but carries what was
    // counted forward: the fork after it is charged only what it added.
    let mut killed = StepReport {
        session: Some("f".into()),
        ..StepReport::default()
    };
    charge_own_share(&mut killed, &resumed("c"), &mut counted);
    assert_eq!(killed.usage.cost_usd, None);
    assert_eq!(killed.session_cost_usd, Some(0.0020));
    let mut after = step("g", 0.0026);
    charge_own_share(&mut after, &resumed("f"), &mut counted);
    assert!((after.usage.cost_usd.unwrap() - 0.0006).abs() < 1e-12);
}

#[test]
fn a_step_is_charged_every_agent_s_tokens_but_only_what_it_added() {
    use crate::usage::Usage;
    use brands::session::Session;
    let tokens = |input: u64, output: u64| Usage {
        input_tokens: Some(input),
        output_tokens: Some(output),
        ..Default::default()
    };
    // As Claude Code 2.1.353 reports them: `usage` is the main agent's for
    // this run, `modelUsage` (`session_tokens` here) every agent's from the
    // conversation's start.
    let step = |session: &str, cost: f64, main: Usage, all: Usage| StepReport {
        session: Some(session.into()),
        usage: Usage {
            cost_usd: Some(cost),
            ..main
        },
        session_tokens: Some(all),
        ..StepReport::default()
    };
    let resumed = |id: &str| Session::Resume {
        id: id.into(),
        fork: true,
        into: None,
    };
    let mut counted = Vec::new();
    // A new conversation that started subagents: all their tokens count.
    let mut first = step("a", 0.06, tokens(70_000, 1_000), tokens(120_000, 2_500));
    charge_own_share(&mut first, &Session::New, &mut counted);
    assert_eq!(first.usage.input_tokens, Some(120_000));
    assert_eq!(first.usage.output_tokens, Some(2_500));
    assert_eq!(
        first.session_tokens, None,
        "a new conversation's are its own"
    );
    // A retry forks it: the conversation's totals include the first's.
    let mut retry = step("b", 0.10, tokens(80_000, 900), tokens(200_000, 3_400));
    charge_own_share(&mut retry, &resumed("a"), &mut counted);
    assert_eq!(retry.usage.input_tokens, Some(80_000));
    assert_eq!(retry.usage.output_tokens, Some(900));
    assert_eq!(retry.session_tokens, Some(tokens(200_000, 3_400)));
    assert!((retry.usage.cost_usd.unwrap() - 0.04).abs() < 1e-12);
    // A fork a hard note killed carries the totals forward.
    let mut killed = StepReport {
        session: Some("c".into()),
        ..StepReport::default()
    };
    charge_own_share(&mut killed, &resumed("b"), &mut counted);
    assert_eq!(killed.session_tokens, Some(tokens(200_000, 3_400)));
    let mut after = step("d", 0.12, tokens(10_000, 50), tokens(230_000, 3_500));
    charge_own_share(&mut after, &resumed("c"), &mut counted);
    assert_eq!(after.usage.input_tokens, Some(30_000));
    assert_eq!(after.usage.output_tokens, Some(100));
    // A conversation auto didn't count (a person's own): its earlier
    // tokens are not this step's, so the main agent's own stand in.
    let mut theirs = step("e", 0.5, tokens(9_000, 300), tokens(900_000, 40_000));
    charge_own_share(&mut theirs, &resumed("zzz"), &mut counted);
    assert_eq!(theirs.usage.input_tokens, Some(9_000));
    assert_eq!(theirs.session_tokens, Some(tokens(900_000, 40_000)));
    let mut last = step("f", 0.5, tokens(9_000, 300), tokens(900_000, 40_000));
    let latest = Session::Last {
        fork: true,
        into: None,
    };
    charge_own_share(&mut last, &latest, &mut counted);
    assert_eq!(last.usage.output_tokens, Some(300));
}

#[test]
fn a_failure_declared_in_an_earlier_turn_fails_the_step() {
    let claude = brands::find(&Config::default(), "claude").unwrap();
    let result = process::ProcessResult {
        exit_code: Some(0),
        success: true,
        timed_out: false,
        stopped: false,
        signal: None,
        stdout: r#"{"type":"result","subtype":"success","is_error":false,"session_id":"s1",
            "earlier_results":["I can't do this.\nAUTO_FAILED: the input file is missing"],
            "result":"The helper finished."}"#
            .into(),
        stderr: String::new(),
        duration: Duration::from_secs(1),
    };
    let step = step_report(claude.as_ref(), "fix", result);
    assert!(!step.ok);
    assert!(step.error.unwrap().contains("the input file is missing"));
}

#[test]
fn a_step_stopped_at_the_cost_cap_again_and_again_stops_the_run() {
    // A stand-in for Claude Code that stops at the cost cap every time.
    let (mut ws, root) = fixture(
        "cost-loop",
        r#"cat > /dev/null; echo x >> "$(dirname "$0")/calls"
printf '%s\n' '{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":0.01,"session_id":"s1"}'"#,
    );
    ws.config.brand_mut("claude").binary = Some(root.join("agent.sh").display().to_string());
    fs::write(
        root.join("flows/f.json"),
        r#"{"prompts":["p"],"brand":"claude"}"#,
    )
    .unwrap();
    let budget = budget::Budget::new(100.0, None, true);
    let x = ExecOptions {
        capture: true,
        quiet: true,
        retries: Some(1),
        budget: Some(budget.clone()),
        ..Default::default()
    };
    let cat = Catalog::load(&ws);
    let flow = cat.flow("f").unwrap().clone();
    let base = RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        ..Default::default()
    };
    let r = run(&ws, &cat, &flow, &base, &x).unwrap();
    assert!(!r.ok);
    // The first run and three continuations; then the run is stopped, so
    // the retry never starts.
    let calls = fs::read_to_string(root.join("calls")).unwrap();
    assert_eq!(calls.lines().count(), 4, "{r:?}");
    assert!(budget.stopped());
    let error = format!("{r:?}");
    assert!(
        error.contains("stopped at the cost cap 4 times in one step"),
        "{error}"
    );
}

#[test]
fn a_cost_cap_an_agent_can_t_count_is_said_before_the_run() {
    let (ws, root) = fixture("cost-gap", "cat > /dev/null");
    fs::write(
        root.join("flows/c.json"),
        r#"{"prompts":["p"],"allow_commands":["python -m pytest *"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let flow = cat.flow("c").unwrap();
    let opts = |brand: &str, max_cost: Option<f64>| RunOptions {
        paths: vec![root.join("work/a.md").display().to_string()],
        brand: Some(brand.into()),
        max_cost,
        ..Default::default()
    };
    let uncounted =
        "--max-cost can't count copilot's steps (it reports no cost); they run uncapped";
    let copilot = compose::plan(&ws, &cat, flow, &opts("copilot", Some(2.0))).unwrap();
    assert!(
        copilot.gaps.iter().any(|w| w == uncounted),
        "{:?}",
        copilot.gaps
    );
    let json = dry_run_json(&ws, &copilot, &[]).unwrap();
    let warnings = json["warnings"].as_array().unwrap();
    assert!(warnings.iter().any(|w| w == uncounted), "{warnings:?}");
    // Its rule for the command is wider than the entry: said too.
    let wider =
        "allow_commands \"python -m pytest *\": GitHub Copilot CLI can match only \"python\"";
    assert!(warnings
        .iter()
        .any(|w| w.as_str().is_some_and(|w| w.starts_with(wider))));
    // No cap, no cost warning; Claude Code counts (and caps) its own steps.
    let uncapped = compose::plan(&ws, &cat, flow, &opts("copilot", None)).unwrap();
    assert!(!uncapped.warnings.iter().any(|w| w.contains("--max-cost")));
    let claude = compose::plan(&ws, &cat, flow, &opts("claude", Some(2.0))).unwrap();
    assert!(
        !claude.warnings.iter().any(|w| w.contains("--max-cost")),
        "{:?}",
        claude.warnings
    );
    assert!(claude.gaps.is_empty(), "{:?}", claude.gaps);
    // A flow's own cap counts too, and a dry run names a fallback's gaps.
    fs::write(
        root.join("flows/d.json"),
        r#"{"prompts":["p"],"max_cost":1,"fallback":["codex"]}"#,
    )
    .unwrap();
    let cat = Catalog::load(&ws);
    let flow = cat.flow("d").unwrap();
    let base = opts("claude", None);
    assert!(compose::plan(&ws, &cat, flow, &base)
        .unwrap()
        .gaps
        .is_empty());
    assert_eq!(
        fallback_gaps(&ws, &cat, flow, &base, &[]),
        ["if it falls back to codex: --max-cost can't count codex's steps (it reports no cost); they run uncapped"]
    );
}
