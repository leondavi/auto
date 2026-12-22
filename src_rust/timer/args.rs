//! A timer's child run arguments, rebuilt from the parsed run options
//! ([`FlowArgs`]) rather than from the command line as typed: what runs is
//! exactly what clap understood and the preview showed, wherever the
//! options were typed (`auto run -p a.md triage …` included).
//!
//! Left out: what belongs to the report (`--json`, `--report`,
//! `--markdown`), to the cap (the timer passes its own per run), to the
//! preview (`--dry-run`) and to the timer itself (`TimerArgs`, never part
//! of `FlowArgs`).

use crate::cli::FlowArgs;

/// The child run's arguments after the flow name.
pub fn child_args(a: &FlowArgs) -> Vec<String> {
    // Every field is named, so a new run option can't be forgotten here:
    // it doesn't compile until it is passed on or left out on purpose.
    let FlowArgs {
        paths,
        vars,
        var_defaults: _, // a saved chain's defaults, never typed
        brand,
        model,
        autonomy,
        note,
        dry_run: _,
        each,
        batch,
        jobs,
        retries,
        fallback,
        timeout,
        check,
        json: _,
        report: _,
        markdown: _,
        max_cost: _,
        raise_cost: _,
        tags,
        then,
        dirs,
        read_dirs,
        passthrough,
    } = a;
    let mut out: Vec<String> = Vec::new();
    // One word per option (`--path=-odd.md`): a value that starts with `-`
    // can't be read as a flag.
    let mut opt = |name: &str, value: String| out.push(format!("{name}={value}"));
    for p in paths {
        opt("--path", p.clone());
    }
    for (k, v) in vars {
        opt("--var", format!("{k}={v}"));
    }
    if let Some(b) = brand {
        opt("--brand", b.clone());
    }
    if let Some(m) = model {
        opt("--model", m.clone());
    }
    if let Some(au) = autonomy {
        opt("--autonomy", au.label().to_string());
    }
    if let Some(n) = note {
        opt("--note", n.clone());
    }
    if let Some(n) = batch {
        opt("--batch", n.to_string());
    }
    if let Some(n) = jobs {
        opt("--jobs", n.to_string());
    }
    if let Some(n) = retries {
        opt("--retries", n.to_string());
    }
    if !fallback.is_empty() {
        opt("--fallback", fallback.join(","));
    }
    if let Some(s) = timeout {
        opt("--timeout", s.to_string());
    }
    if let Some(c) = check {
        opt("--check", c.clone());
    }
    for t in tags {
        opt("--tag", t.clone());
    }
    for f in then {
        opt("--then", f.clone());
    }
    for d in dirs {
        opt("--dir", d.clone());
    }
    for d in read_dirs {
        opt("--read-dir", d.clone());
    }
    if *each {
        out.push("--each".to_string());
    }
    if !passthrough.is_empty() {
        out.push("--".to_string());
        out.extend(passthrough.iter().cloned());
    }
    out
}

/// The child's arguments with the timer's own options added before any
/// `--` (after it, they would go to the agent CLI).
pub fn with_own(args: &[String], own: &[String]) -> Vec<String> {
    let at = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let mut out = args[..at].to_vec();
    out.extend(own.iter().cloned());
    out.extend(args[at..].iter().cloned());
    out
}

/// `--var k=v` values among the child's arguments (up to `--`).
pub fn vars_of(args: &[String]) -> Vec<(String, String)> {
    let at = args.iter().position(|a| a == "--").unwrap_or(args.len());
    args[..at]
        .iter()
        .filter_map(|a| a.strip_prefix("--var="))
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::cli::ExternalFlow;
    use crate::config::Autonomy;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn parse(args: &[String]) -> FlowArgs {
        let mut argv = vec!["triage".to_string()];
        argv.extend(args.iter().cloned());
        ExternalFlow::try_parse_from(argv).unwrap().args
    }

    /// Every option a run takes survives the trip to the child run (the
    /// ones the timer keeps for itself don't).
    #[test]
    fn the_child_run_gets_what_was_parsed() {
        let a = FlowArgs {
            paths: s(&["a.md", "-odd name.md"]),
            vars: vec![("out".into(), "x=y".into())],
            brand: Some("claude".into()),
            model: Some("haiku".into()),
            autonomy: Some(Autonomy::Plan),
            note: Some("--every is not an option here".into()),
            each: true,
            batch: Some(3),
            jobs: Some(2),
            retries: Some(1),
            fallback: s(&["codex", "gemini"]),
            timeout: Some(90),
            check: Some("test -f {{out}}".into()),
            tags: s(&["weekly"]),
            then: s(&["fix"]),
            dirs: s(&["../logs"]),
            read_dirs: s(&["../data"]),
            passthrough: s(&["--verbose"]),
            // Left out: the timer handles these itself.
            json: true,
            dry_run: true,
            max_cost: Some(2.0),
            report: Some("r.json".into()),
            ..FlowArgs::default()
        };
        let child = child_args(&a);
        let back = parse(&child);
        let kept = FlowArgs {
            json: false,
            dry_run: false,
            max_cost: None,
            report: None,
            ..a
        };
        assert_eq!(format!("{back:?}"), format!("{kept:?}"));
        assert_eq!(child.last().map(String::as_str), Some("--verbose"));
    }

    #[test]
    fn own_options_go_before_the_agent_arguments() {
        let own = s(&["--json", "--max-cost", "1"]);
        assert_eq!(
            with_own(&s(&["--path=a", "--", "--verbose"]), &own),
            s(&["--path=a", "--json", "--max-cost", "1", "--", "--verbose"])
        );
        assert_eq!(
            with_own(&s(&["--path=a"]), &own),
            s(&["--path=a", "--json", "--max-cost", "1"])
        );
    }

    #[test]
    fn finds_vars_before_the_agent_arguments() {
        let a = s(&["--var=a=1", "--var=b=2=3", "--", "--var=x=y"]);
        assert_eq!(
            vars_of(&a),
            vec![("a".into(), "1".into()), ("b".into(), "2=3".into())]
        );
    }
}
