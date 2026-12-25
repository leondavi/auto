//! Tests for composition.

use super::*;

#[test]
fn a_continued_step_keeps_the_conversation_s_system_text() {
    let req = |system: Option<&str>| AgentRequest {
        system: system.map(String::from),
        prompt: "Fix it".into(),
        ..AgentRequest::default()
    };
    // Its own skills differ: they move to the top of its prompt.
    let mut r = req(Some("fix skills"));
    continue_in(&mut r, Some("look skills".into()));
    assert_eq!(r.system.as_deref(), Some("look skills"));
    assert!(r.prompt.starts_with(CONTINUED));
    assert!(r.prompt.ends_with("fix skills\n\n---\n\nFix it"));
    // The same skills, or none: only the new-task line.
    for own in [Some("look skills"), None] {
        let mut r = req(own);
        continue_in(&mut r, Some("look skills".into()));
        assert_eq!(r.prompt, format!("{CONTINUED}Fix it"));
    }
    // A conversation without system text keeps having none.
    let mut r = req(Some("fix skills"));
    continue_in(&mut r, None);
    assert_eq!(r.system, None);
    assert!(r.prompt.contains("fix skills"));
}
use crate::catalog::flow::VarDecl;

#[test]
fn render_fills_known_and_keeps_unknown() {
    let mut vars = BTreeMap::new();
    vars.insert("path".to_string(), "a.md".to_string());
    assert_eq!(
        render("Edit {{ path }} and {{other}}", &vars),
        "Edit a.md and {{other}}"
    );
    assert_eq!(render("open {{ never", &vars), "open {{ never");
}

#[test]
fn large_files_are_named_with_their_size() {
    let dir = std::env::temp_dir().join(format!("auto-large-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["logs", ".git", "node_modules/pkg", "src"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let big = vec![b'x'; 142 * 1024];
    std::fs::write(dir.join("logs/report.log"), &big).unwrap();
    std::fs::write(dir.join(".git/pack"), &big).unwrap();
    std::fs::write(dir.join("node_modules/pkg/bundle.js"), &big).unwrap();
    std::fs::write(dir.join("src/main.sh"), "echo hi").unwrap();
    let large = large_files(&dir, std::slice::from_ref(&dir));
    assert_eq!(large, vec![("logs/report.log".to_string(), 142 * 1024)]);
    let extras = Extras {
        large: &large,
        ..Extras::default()
    };
    let text = finish_prompt("Fix it", &[], &extras);
    assert!(text.contains("# Large files"), "{text}");
    assert!(text.contains("- logs/report.log (142 KB)"), "{text}");
    assert!(!finish_prompt("Fix it", &[], &Extras::default()).contains("# Large files"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn large_files_leave_out_binaries_ignored_files_and_non_targets() {
    let dir = std::env::temp_dir().join(format!("auto-large-skip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["assets", "logs", "out", "src"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let big = vec![b'x'; 40 * 1024];
    for f in [
        "assets/demo.gif",
        "assets/App.ICNS",
        "logs/run.log",
        "out/trace.jsonl",
        "src/big.rs",
    ] {
        std::fs::write(dir.join(f), &big).unwrap();
    }
    std::fs::write(dir.join("src/small.rs"), "fn main() {}").unwrap();
    std::fs::write(dir.join(".gitignore"), "out/\n").unwrap();
    let git = std::process::Command::new("git")
        .arg("-C")
        .arg(&dir)
        .args(["init", "-q"])
        .status();
    let names = |found: Vec<(String, u64)>| found.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    let all = names(large_files(&dir, std::slice::from_ref(&dir)));
    if git.is_ok_and(|s| s.success()) {
        assert_eq!(all, ["logs/run.log", "src/big.rs"]);
    } else {
        assert_eq!(all, ["logs/run.log", "out/trace.jsonl", "src/big.rs"]);
    }
    // Files as targets: only those of them that are large.
    let targets = [
        dir.join("src/big.rs"),
        dir.join("src/small.rs"),
        dir.join("assets/demo.gif"),
    ];
    assert_eq!(names(large_files_once(&dir, &targets)), ["src/big.rs"]);
    // A folder target: the folder is scanned as before.
    assert_eq!(
        names(large_files_once(&dir, &[dir.join("src")])).len(),
        all.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_continuing_step_is_not_told_twice_what_the_conversation_holds() {
    let large = vec![("logs/run.log".to_string(), 40 * 1024)];
    let extras = Extras {
        large: &large,
        commands: Some(vec!["cargo test*".into()]),
        ..Extras::default()
    };
    let first = finish_prompt("Look", &[], &extras);
    assert!(first.contains("# Large files") && first.contains("# Shell commands"));
    assert!(first.contains("don't add that line"));
    let next = Extras {
        said: Some(&first),
        ..extras.clone()
    };
    let text = finish_prompt("Fix", &[], &next);
    assert!(
        !text.contains("# Large files") && !text.contains("# Shell commands"),
        "{text}"
    );
    assert!(
        text.contains("The large-file list and the shell-command rules from your previous task in this conversation still apply."),
        "{text}"
    );
    assert!(!text.contains("don't add that line"), "{text}");
    assert!(
        text.contains("As before: if you could not complete this task"),
        "{text}"
    );
    // Anything that differs (other allowed commands) is sent in full.
    let other = Extras {
        commands: Some(vec!["npm test".into()]),
        ..next.clone()
    };
    let text = finish_prompt("Fix", &[], &other);
    assert!(
        text.contains("# Shell commands") && text.contains("- `npm test`"),
        "{text}"
    );
    assert!(
        text.contains(
            "The large-file list from your previous task in this conversation still applies."
        ),
        "{text}"
    );
}

#[test]
fn large_files_are_looked_for_once_per_run() {
    let dir = std::env::temp_dir().join(format!("auto-large-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let big = vec![b'x'; 40 * 1024];
    std::fs::write(dir.join("a.log"), &big).unwrap();
    let names = |found: Vec<(String, u64)>| found.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    {
        let _run = LargeFilesOnce::begin();
        assert_eq!(names(large_files_once(&dir, &[])), ["a.log"]);
        // Written during the run: every later unit still gets the list
        // the first one got (one scan, the same prompt).
        std::fs::write(dir.join("b.log"), &big).unwrap();
        assert_eq!(names(large_files_once(&dir, &[])), ["a.log"]);
    }
    // A new look finds it (the next run's; other tests' runs may still
    // be going, so `large_files_once` could still answer from theirs).
    assert_eq!(
        names(large_files(&dir, &large_roots(&dir, &[]))),
        ["a.log", "b.log"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn skipped_build_folders_are_always_said_and_named_by_whole_parts() {
    let dir = std::env::temp_dir().join(format!("auto-glob-skip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["pkg/core", "pkg/target", "targets"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("pkg/core/a.py"), "x").unwrap();
    std::fs::write(dir.join("pkg/target/b.py"), "x").unwrap();
    std::fs::write(dir.join("targets/c.py"), "x").unwrap();
    let mut warnings = Vec::new();
    let found = resolve_targets(&dir, &["**/*.py".into()], &mut warnings).unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("skipped 1 file in dependency or build folders")),
        "{warnings:?}"
    );
    // `targets/` is not `target/`: still skipped below it.
    let mut warnings = Vec::new();
    let found = resolve_targets(&dir, &["targets/../pkg/**/*.py".into()], &mut warnings).unwrap();
    assert!(
        found
            .iter()
            .all(|p| !p.to_string_lossy().contains("/target/")),
        "{found:?}"
    );
    // Named as a whole part: included.
    let mut warnings = Vec::new();
    let found = resolve_targets(&dir, &["pkg/target/*.py".into()], &mut warnings).unwrap();
    assert_eq!(found.len(), 1, "{found:?} {warnings:?}");
    assert!(warnings.is_empty(), "{warnings:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn target_section_only_when_not_mentioned() {
    let t = vec![PathBuf::from("/x/a.md")];
    let none = Extras::default();
    assert!(finish_prompt("Fix it", &t, &none).contains("# Target files"));
    assert!(!finish_prompt("Fix /x/a.md", &t, &none).contains("# Target files"));
}

#[test]
fn a_long_target_list_names_fifty_and_points_at_the_file() {
    let t: Vec<PathBuf> = (0..60)
        .map(|i| PathBuf::from(format!("/x/{i}.md")))
        .collect();
    let text = finish_prompt("Fix them", &t, &Extras::default());
    assert!(text.contains("- /x/49.md\n"), "{text}");
    assert!(!text.contains("/x/50.md"), "{text}");
    assert!(
        text.contains("and 10 more") && text.contains("AUTO_TARGETS_FILE"),
        "{text}"
    );
    let short = finish_prompt("Fix them", &t[..PROMPT_TARGETS_MAX], &Extras::default());
    assert!(!short.contains("more:"), "{short}");
}

#[test]
fn the_agent_is_told_which_commands_it_may_run() {
    let allowed = vec!["git -C * log *".to_string()];
    use crate::brands::Brand;
    let refuses = |brand: &dyn Brand| brand.reads_allow_commands();
    let claude = refuses(&crate::brands::claude::Claude);
    let told = |refuses: bool, autonomy: Autonomy| {
        let extras = Extras {
            commands: shell_rules(refuses, autonomy, &allowed, false),
            ..Extras::default()
        };
        finish_prompt("Review it", &[], &extras)
    };
    let text = told(claude, Autonomy::Edits);
    assert!(text.contains("# Shell commands") && text.contains("`git -C * log *`"));
    // Codex's sandbox allows commands; plan and full need no list.
    let codex = refuses(&crate::brands::codex::Codex);
    assert!(!told(codex, Autonomy::Edits).contains("# Shell commands"));
    assert!(!told(claude, Autonomy::Plan).contains("# Shell commands"));
    assert!(!told(claude, Autonomy::Full).contains("# Shell commands"));
    let none = Extras {
        commands: shell_rules(
            refuses(&crate::brands::gemini::Gemini),
            Autonomy::Edits,
            &[],
            false,
        ),
        ..Extras::default()
    };
    assert!(finish_prompt("x", &[], &none).contains("No other commands are allowed"));
    // No shell at all: no rules about commands.
    assert!(shell_rules(claude, Autonomy::Edits, &allowed, true).is_none());
}

#[test]
fn capability_gaps_say_what_each_agent_can_t_do() {
    use crate::brands::{claude::Claude, codex::Codex, copilot::Copilot, Brand};
    let req = AgentRequest {
        allow_commands: vec!["python -m pytest *".into(), "make *".into()],
        autonomy: Autonomy::Edits,
        ..AgentRequest::default()
    };
    let gaps = |a: &dyn Brand, capped: bool| {
        capability_gaps(Some(a), a.id(), &req, Path::new("/w"), false, capped).other
    };
    assert!(gaps(&Claude, true).is_empty());
    let copilot = gaps(&Copilot, true);
    assert_eq!(copilot.len(), 2, "{copilot:?}");
    assert!(copilot[0].starts_with("allow_commands \"python -m pytest *\": "));
    assert_eq!(
        copilot[1],
        "--max-cost can't count copilot's steps (it reports no cost); they run uncapped"
    );
    assert_eq!(gaps(&Copilot, false).len(), 1);
    // Codex reads none of them: one warning for both.
    let codex = gaps(&Codex, false);
    assert_eq!(codex.len(), 1, "{codex:?}");
    assert!(codex[0].starts_with("allow_commands \"python -m pytest *\", \"make *\": "));
    // A plan run can't write what the flow must write.
    let plan = AgentRequest {
        autonomy: Autonomy::Plan,
        ..AgentRequest::default()
    };
    let g = capability_gaps(Some(&Claude), "claude", &plan, Path::new("/w"), true, false);
    assert!(g.other.iter().any(|w| w.contains("must write files")));
}

#[test]
fn tools_that_leave_out_what_the_flow_needs_are_warned_about() {
    use crate::catalog::Tool;
    let cmds = vec!["python3 *check.py *".to_string()];
    let gaps = tool_gaps(&[Tool::Read, Tool::Edit], &cmds, true, Autonomy::Edits);
    assert_eq!(gaps.len(), 1);
    assert!(gaps[0].contains("\"shell\""));
    let gaps = tool_gaps(&[Tool::Read], &[], true, Autonomy::Edits);
    assert!(gaps[0].contains("\"edit\""));
    // A read-only run that writes nothing needs neither.
    assert!(tool_gaps(&[Tool::Read], &[], false, Autonomy::Plan).is_empty());
    assert!(tool_gaps(&[Tool::Read, Tool::Shell], &cmds, true, Autonomy::Edits).is_empty());
}

#[test]
fn targets_dedup_and_escape_base() {
    let base = std::env::temp_dir().join(format!("auto-[t]-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("a.md"), "").unwrap();
    std::fs::write(base.join("b.md"), "").unwrap();
    let mut warnings = Vec::new();
    let pats = ["a.md".to_string(), "b.md".to_string(), "*.md".to_string()];
    let out = resolve_targets(&base, &pats, &mut warnings).unwrap();
    assert_eq!(out, [base.join("a.md"), base.join("b.md")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn broad_folders_are_never_shared() {
    assert!(too_broad(Path::new("/")));
    assert!(too_broad(Path::new("/etc")));
    assert!(too_broad(&crate::config::user_dir().unwrap()));
    assert!(!too_broad(&std::env::temp_dir()));
    assert!(!too_broad(&std::env::temp_dir().join("project")));
    #[cfg(unix)]
    assert!(!too_broad(Path::new("/tmp")));
}

#[test]
fn recognises_path_values() {
    for p in [
        "out/deck.html",
        "deck.html",
        "~/x",
        "./a",
        "../b.md",
        "C:\\x\\y",
    ] {
        assert!(looks_like_path(p), "{p}");
    }
    for v in ["dark", "v1.2", "3.14", "https://x.io/a", "two words.md", ""] {
        assert!(!looks_like_path(v), "{v}");
    }
}

#[test]
fn globs_skip_hidden_and_dependency_folders_unless_named() {
    let root = std::env::temp_dir().join(format!("auto-globskip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // The project itself lives in a folder named `target`.
    let cwd = root.join("target/proj");
    for d in ["src/.venv/lib", "src/node_modules/pkg", "src/app"] {
        std::fs::create_dir_all(cwd.join(d)).unwrap();
    }
    for f in [
        "src/.venv/lib/z.py",
        "src/node_modules/pkg/q.py",
        "src/app/a.py",
    ] {
        std::fs::write(cwd.join(f), "x").unwrap();
    }
    let mut w = Vec::new();
    let got = resolve_targets(&cwd, &["src/**/*.py".into()], &mut w).unwrap();
    assert_eq!(got, vec![cwd.join("src/app/a.py")], "{w:?}");
    let got = resolve_targets(&cwd, &["src/node_modules/**/*.py".into()], &mut w).unwrap();
    assert_eq!(got, vec![cwd.join("src/node_modules/pkg/q.py")]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = cwd.join("src/locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let mut w = Vec::new();
        let got = resolve_targets(&cwd, &["src/**/*.py".into()], &mut w);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(got.unwrap(), vec![cwd.join("src/app/a.py")]);
    }
}

#[test]
fn only_values_with_evidence_are_taken_for_paths() {
    let cwd = std::env::temp_dir().join(format!("auto-pathvals-{}", std::process::id()));
    std::fs::create_dir_all(cwd.join("reports")).unwrap();
    // Paths: path syntax, a file name, a folder that exists here.
    for p in [
        "./out",
        "../b",
        "~/x",
        "out/deck.html",
        "deck.html",
        "reports/2026",
    ] {
        assert!(path_value(p, &cwd), "{p}");
    }
    // Not paths: git refs, repo names, plain words, versions, URLs.
    for v in [
        "origin/master",
        "feature/x",
        "leondavi/auto",
        "dark",
        "v1.2",
        "https://x.io/a",
    ] {
        assert!(!path_value(v, &cwd), "{v}");
    }
    let _ = std::fs::remove_dir_all(&cwd);
}

#[test]
fn a_declared_path_setting_wins_over_the_guess() {
    let cwd = std::env::temp_dir();
    let flow = |path: Option<bool>| Flow {
        vars: vec![VarDecl {
            name: "base".into(),
            path,
            ..VarDecl::default()
        }],
        ..Flow::default()
    };
    let resolved = |f: &Flow, v: &str| resolve_path_var(f, "base", v.into(), &cwd, None).0;
    // "path": false: never rewritten, even when it looks like a path.
    assert_eq!(
        resolved(&flow(Some(false)), "out/deck.html"),
        "out/deck.html"
    );
    // "path": true: always a path, even a plain word.
    assert_eq!(
        resolved(&flow(Some(true)), "notes"),
        cwd.join("notes").display().to_string()
    );
    // Unset: a git ref stays as written.
    assert_eq!(resolved(&flow(None), "origin/master"), "origin/master");
    // And a guessed rewrite is reported.
    let given = vec![("base".to_string(), "out/deck.html".to_string())];
    let now = vec![(
        "base".to_string(),
        cwd.join("out/deck.html").display().to_string(),
    )];
    let w = guessed_paths(&flow(None), &given, &now);
    assert!(w[0].contains("\"path\": false"), "{w:?}");
    assert!(guessed_paths(&flow(Some(true)), &given, &now).is_empty());
}

#[test]
fn detects_target_placeholders() {
    assert!(needs_target("Edit {{ path }} now"));
    assert!(!needs_target("Summarise the repo"));
}

#[test]
fn defaults_use_placeholders_and_other_vars() {
    let decl = |name: &str, default: &str| VarDecl {
        name: name.into(),
        default: Some(default.into()),
        ..Default::default()
    };
    let flow = Flow {
        name: "f".into(),
        vars: vec![
            // Refers to a variable declared after it.
            decl("cmd", "wc -l {{path}} > {{out}} # {{flow}} {{nope}}"),
            decl("out", "{{path}}.out"),
            decl("loop", "{{loop}}{{cycle}}"),
            decl("cycle", "{{loop}}"),
        ],
        ..Default::default()
    };
    let base = std::env::temp_dir().join("w");
    let cwd = base.as_path();
    let a = base.join("a.txt").display().to_string();
    let out = format!("{a}.out");
    let mut builtins = BTreeMap::new();
    builtins.insert("path".to_string(), a.clone());
    builtins.insert("flow".to_string(), "f".to_string());
    let get =
        |vars: &[(String, String)], k: &str| vars.iter().find(|(n, _)| n == k).unwrap().1.clone();

    let (vars, paths) = resolve_vars(
        &flow,
        &[],
        flow_vars(&flow, &[]).unwrap(),
        &builtins,
        cwd,
        None,
    );
    assert_eq!(get(&vars, "out"), out);
    assert_eq!(
        get(&vars, "cmd"),
        format!("wc -l {a} > {out} # f {{{{nope}}}}")
    );
    assert_eq!(
        get(&vars, "cycle"),
        "{{loop}}",
        "a cycle is kept as written"
    );
    assert_eq!(paths, [PathBuf::from(&out)]);

    // A --var value is literal, and defaults that use it see it resolved.
    let given = [("out".to_string(), "r/{{x}}.md".to_string())];
    let (vars, _) = resolve_vars(
        &flow,
        &given,
        flow_vars(&flow, &given).unwrap(),
        &builtins,
        cwd,
        None,
    );
    let given_out = absolutize(cwd, Path::new("r/{{x}}.md"))
        .display()
        .to_string();
    assert_eq!(get(&vars, "out"), given_out);
    assert!(get(&vars, "cmd").ends_with(&format!("> {given_out} # f {{{{nope}}}}")));
}

#[test]
fn a_var_given_twice_keeps_its_last_value_declared_or_not() {
    let flow = Flow {
        name: "f".into(),
        vars: vec![VarDecl {
            name: "theme".into(),
            ..VarDecl::default()
        }],
        ..Flow::default()
    };
    let given: Vec<(String, String)> = [
        ("theme", "dark"),
        ("tone", "dry"),
        ("theme", "light"),
        ("tone", "warm"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let vars = flow_vars(&flow, &given).unwrap();
    assert_eq!(
        vars,
        [
            ("theme".to_string(), "light".to_string()),
            ("tone".to_string(), "warm".to_string())
        ]
    );
    // The value given first isn't taken for a path the last one became.
    assert!(guessed_paths(&flow, &given, &vars).is_empty());
}

#[test]
fn parse_var_requires_key() {
    assert_eq!(parse_var("a=b=c").unwrap(), ("a".into(), "b=c".into()));
    assert!(parse_var("=x").is_err());
    assert!(parse_var("nokey").is_err());
}

#[test]
fn a_flow_that_can_edit_unjudged_is_warned_about() {
    use crate::catalog::Tool;
    let flow = |tools: Option<Vec<Tool>>| Flow {
        name: "f".into(),
        tools,
        ..Flow::default()
    };
    let edits = Autonomy::Edits;
    let warned =
        |f: &Flow, a: Autonomy, check: Option<&str>| unchecked_edits(f, a, check).is_some();
    assert!(warned(&flow(None), edits, None));
    assert!(warned(
        &flow(Some(vec![Tool::Read, Tool::Edit])),
        edits,
        None
    ));
    // Read-only by its tools or its autonomy: nothing to judge.
    assert!(!warned(&flow(Some(vec![Tool::Read])), edits, None));
    assert!(!warned(&flow(None), Autonomy::Plan, None));
    // Any one way of judging the work is enough, `--check` included.
    assert!(!warned(&flow(None), edits, Some("npm test")));
    for judged in [
        Flow {
            must_edit: true,
            ..flow(None)
        },
        Flow {
            outputs: vec!["out.md".into()],
            ..flow(None)
        },
        Flow {
            check: Some("true".into()),
            ..flow(None)
        },
        Flow {
            source: "builtin:handover".into(),
            ..flow(None)
        },
    ] {
        assert!(!warned(&judged, edits, None), "{judged:?}");
    }
}

#[test]
fn a_var_no_flow_uses_is_warned_about_with_the_nearest_name() {
    let dir = std::env::temp_dir().join(format!("auto-unusedvars-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("prompts")).unwrap();
    std::fs::write(dir.join("prompts/p.md"), "Use {{theme}} on {{path}}").unwrap();
    let ws = Workspace {
        home: dir.clone(),
        config: crate::config::Config::default(),
    };
    let cat = Catalog::load(&ws);
    let flow = Flow {
        name: "f".into(),
        prompts: vec![catalog::PromptRef::Named("p".into())],
        check: Some("test -n \"$AUTO_VAR_LEVEL\"".into()),
        vars: vec![catalog::flow::VarDecl {
            name: "declared".into(),
            ..Default::default()
        }],
        ..Flow::default()
    };
    let given = |k: &str| vec![(k.to_string(), "x".to_string())];
    let warned = |k: &str, extra: &[&str]| unused_vars(&cat, &[&flow], &given(k), extra);
    let w = warned("theem", &[]);
    assert_eq!(w.len(), 1);
    assert!(
        w[0].contains("--var theem is not used") && w[0].contains("did you mean theme?"),
        "{w:?}"
    );
    // Used in a prompt, by the check's environment, declared, or by --check.
    for used in ["theme", "level", "declared"] {
        assert!(warned(used, &[]).is_empty(), "{used}");
    }
    assert!(warned("extra", &["grep {{extra}} out.md"]).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
