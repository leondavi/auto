//! Implementations of the plain (non-UI) commands: list, show, scan,
//! config and init. Each prints styled output via [`crate::term`].

use anyhow::{bail, Result};

use crate::brands;
use crate::catalog::{Catalog, Flow};
use crate::cli::{ConfigAction, ListWhat};
use crate::config::{DirKind, Workspace};
use crate::scan;
use crate::settings;
use crate::term;

/// `auto list [what]`
pub fn list(ws: &Workspace, what: ListWhat) {
    let cat = Catalog::load(ws);
    term::banner();
    let show = |w: ListWhat| what == ListWhat::All || what == w;

    if show(ListWhat::Flows) {
        term::heading("Flows", cat.flows.len());
        let width = cat.flows.iter().map(|f| f.name.len()).max().unwrap_or(0);
        for f in &cat.flows {
            term::row(&f.name, width, &f.description);
        }
        if cat.flows.is_empty() {
            term::dim(&format!(
                "  none yet in {} — try `auto init`",
                ws.primary_dir(DirKind::Flows).display()
            ));
        }
    }
    if show(ListWhat::Prompts) {
        term::heading("Prompts", cat.prompts.len());
        let width = cat.prompts.iter().map(|p| p.name.len()).max().unwrap_or(0);
        for p in &cat.prompts {
            term::row(&p.name, width, &p.description);
        }
    }
    if show(ListWhat::Skills) {
        term::heading("Skills", cat.skills.len());
        let width = cat.skills.iter().map(|s| s.name.len()).max().unwrap_or(0);
        for s in &cat.skills {
            term::row(&s.name, width, &s.description);
        }
    }
    report_issues(&cat);
    println!();
}

/// `auto list --json`: everything an agent needs to pick a flow.
pub fn list_json(ws: &Workspace, what: ListWhat) -> Result<()> {
    let cat = Catalog::load(ws);
    let show = |w: ListWhat| what == ListWhat::All || what == w;
    let mut out = serde_json::Map::new();
    out.insert("kind".into(), serde_json::json!("catalog"));
    out.insert(
        "home".into(),
        serde_json::json!(ws.home.display().to_string()),
    );
    out.insert(
        "default_brand".into(),
        serde_json::json!(ws.config.default_brand),
    );
    if show(ListWhat::Flows) {
        let flows: Vec<_> = cat
            .flows
            .iter()
            .map(|f| flow_json(f, false, &cat))
            .collect();
        out.insert("flows".into(), serde_json::Value::Array(flows));
    }
    if show(ListWhat::Prompts) {
        let prompts: Vec<_> = cat
            .prompts
            .iter()
            .map(|p| serde_json::json!({ "name": p.name, "description": p.description, "path": p.path.display().to_string() }))
            .collect();
        out.insert("prompts".into(), serde_json::Value::Array(prompts));
    }
    if show(ListWhat::Skills) {
        let skills: Vec<_> = cat
            .skills
            .iter()
            .map(|s| serde_json::json!({ "name": s.name, "description": s.description, "path": s.path.display().to_string() }))
            .collect();
        out.insert("skills".into(), serde_json::Value::Array(skills));
    }
    let issues: Vec<_> = cat
        .issues
        .iter()
        .map(|i| serde_json::json!({ "path": i.path.display().to_string(), "message": i.message }))
        .collect();
    out.insert("issues".into(), serde_json::Value::Array(issues));
    crate::term::json(&serde_json::Value::Object(out))?;
    Ok(())
}

/// `auto show <flow> --json`: the flow with its prompt and skill texts.
pub fn show_json(ws: &Workspace, name: &str) -> Result<()> {
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(name)?;
    let mut v = flow_json(flow, true, &cat);
    v["default_brand"] = serde_json::json!(ws.config.default_brand);
    if !flow.is_chain() {
        // What the flow's agent can't do of what the flow asks.
        // After its unknown-key warnings, if any.
        let mut all: Vec<serde_json::Value> = v["warnings"].as_array().cloned().unwrap_or_default();
        all.extend(
            crate::compose::flow_gaps(ws, flow)
                .into_iter()
                .map(serde_json::Value::from),
        );
        v["warnings"] = serde_json::Value::Array(all);
    }
    term::json(&v)?;
    Ok(())
}

/// A flow as JSON; with `full`, prompt and skill bodies are included.
fn flow_json(f: &Flow, full: bool, cat: &Catalog) -> serde_json::Value {
    let vars: Vec<_> = f
        .vars
        .iter()
        .map(|v| serde_json::json!({ "name": v.name, "required": v.required, "description": v.description, "default": v.default }))
        .collect();
    let mut v = serde_json::json!({
        "name": f.name,
        "description": f.description,
        "command": run_line(f, cat),
        "prompts": f.prompts.iter().map(|p| p.label()).collect::<Vec<_>>(),
        "skills": f.skills,
        "files": f.files,
        "vars": vars,
        "mode": format!("{:?}", f.mode).to_lowercase(),
        "brand": f.brand,
        "model": f.model,
        "autonomy": f.autonomy.map(|a| a.label()),
        "retries": f.retries,
        "fallback": f.fallback,
        "timeout": f.timeout,
        "check": f.check,
        "allow_commands": f.allow_commands,
        "tools": f.tools,
        "dirs": f.dirs,
        "outputs": f.outputs,
        "must_edit": f.must_edit,
        "max_cost": f.max_cost,
        "kind": if f.is_chain() { "chain" } else { "flow" },
        "source": f.source.display().to_string(),
    });
    if !f.unknown_keys.is_empty() {
        v["warnings"] = serde_json::json!(f.key_warnings());
    }
    if f.is_chain() {
        v["links"] = crate::chain::links_json(f, cat);
        v["requires_vars"] = serde_json::json!(crate::chain::required_vars(f, cat));
    }
    if full {
        let prompts: Vec<_> = crate::catalog::resolve_prompts(cat, f)
            .unwrap_or_default()
            .into_iter()
            .map(|(name, body)| serde_json::json!({ "name": name, "body": body }))
            .collect();
        let skills: Vec<_> = crate::catalog::resolve_skills(cat, f)
            .unwrap_or_default()
            .into_iter()
            .map(|s| serde_json::json!({ "name": s.name, "description": s.description, "body": s.body }))
            .collect();
        v["prompt_texts"] = serde_json::Value::Array(prompts);
        v["skill_texts"] = serde_json::Value::Array(skills);
    }
    v
}

/// The command line that runs `f`: `auto run <name>` when the name is
/// also a built-in command, its required variables, and `--path` when its
/// prompts need a target it doesn't have by default.
fn run_line(f: &Flow, cat: &Catalog) -> String {
    let mut line = crate::cli::run_command(&f.name);
    let required: Vec<String> = if f.is_chain() {
        crate::chain::required_vars(f, cat)
    } else {
        f.vars
            .iter()
            .filter(|v| v.required && v.default.is_none())
            .map(|v| v.name.clone())
            .collect()
    };
    if f.files.is_empty() {
        line.push_str(" --path <file>");
    }
    for v in required {
        line.push_str(&format!(" --var {v}=<{v}>"));
    }
    line
}

/// `auto show <flow>`
pub fn show(ws: &Workspace, name: &str) -> Result<()> {
    let cat = Catalog::load(ws);
    let flow = cat.require_flow(name)?;
    print_flow(ws, &cat, flow);
    Ok(())
}

fn print_flow(ws: &Workspace, cat: &Catalog, flow: &Flow) {
    println!("{} {}", term::accent("◆"), term::accent(&flow.name));
    if !flow.description.is_empty() {
        println!("  {}\n", term::silver(&flow.description));
    }
    for w in flow.key_warnings() {
        term::warn(&w);
    }
    if flow.is_chain() {
        return print_chain(cat, flow);
    }
    let mark = |ok: bool| {
        if ok {
            term::green("✓")
        } else {
            term::red("✗ missing")
        }
    };
    let prompts: Vec<String> = flow
        .prompts
        .iter()
        .map(|p| match p {
            crate::catalog::PromptRef::Named(n) => format!("{n} {}", mark(cat.prompt(n).is_some())),
            inline => inline.label(),
        })
        .collect();
    let skills: Vec<String> = flow
        .skills
        .iter()
        .map(|s| format!("{s} {}", mark(cat.skill(s).is_some())))
        .collect();
    let none = term::muted("—");

    term::kv("prompts", &prompts.join(", "));
    term::kv(
        "skills",
        &if skills.is_empty() {
            none.clone()
        } else {
            skills.join(", ")
        },
    );
    term::kv(
        "files",
        &if flow.files.is_empty() {
            term::muted("(pass --path)")
        } else {
            flow.files.join(", ")
        },
    );
    term::kv(
        "brand",
        flow.brand.as_deref().unwrap_or(&format!(
            "{} {}",
            ws.config.default_brand,
            term::muted("(default)")
        )),
    );
    term::kv("model", flow.model.as_deref().unwrap_or("—"));
    term::kv("mode", &format!("{:?}", flow.mode).to_lowercase());
    let autonomy = flow.autonomy.unwrap_or(ws.config.autonomy);
    term::kv(
        "autonomy",
        &format!(
            "{} {}",
            autonomy.label(),
            term::muted(&format!("({})", autonomy.describe()))
        ),
    );
    if !flow.dirs.is_empty() {
        let list: Vec<String> = flow.dirs.iter().map(ToString::to_string).collect();
        term::kv("folders", &list.join(", "));
    }
    if !flow.allow_commands.is_empty() {
        term::kv("may run", &flow.allow_commands.join(", "));
    }
    if !flow.is_chain() {
        let tools = match &flow.tools {
            Some(list) if list.is_empty() => "none".to_string(),
            Some(list) => list
                .iter()
                .map(|t| t.label())
                .collect::<Vec<_>>()
                .join(", "),
            None => format!(
                "all {}",
                term::muted("(set \"tools\" to load only what it needs)")
            ),
        };
        term::kv("tools", &tools);
    }
    // How a run is judged and recovered — shown only when the flow sets it.
    if let Some(check) = &flow.check {
        term::kv("check", check);
    }
    if !flow.outputs.is_empty() {
        term::kv(
            "outputs",
            &format!(
                "{} {}",
                flow.outputs.join(", "),
                term::muted("(must exist afterwards)")
            ),
        );
    }
    if flow.must_edit {
        term::kv(
            "must edit",
            &format!("yes {}", term::muted("(fails if no target changed)")),
        );
    }
    if let Some(n) = flow.retries {
        term::kv("retries", &n.to_string());
    }
    if !flow.fallback.is_empty() {
        term::kv("fallback", &flow.fallback.join(" → "));
    }
    if let Some(secs) = flow.timeout {
        term::kv("timeout", &format!("{secs}s per agent step"));
    }
    term::kv("source", &flow.source.display().to_string());
    if !flow.vars.is_empty() {
        println!("\n  {}", term::accent("Variables"));
        for v in &flow.vars {
            let need = if v.required {
                term::red("required")
            } else {
                term::muted(
                    &v.default
                        .as_ref()
                        .map_or("optional".into(), |d| format!("default: {d}")),
                )
            };
            println!(
                "  {:<14} {need}  {}",
                term::silver(&format!("--var {}=…", v.name)),
                term::muted(&v.description)
            );
        }
    }
    // What the flow's agent can't do of what the flow asks.
    let gaps = crate::compose::flow_gaps(ws, flow);
    if !gaps.is_empty() {
        println!("\n  {}", term::accent("Warnings"));
        for w in &gaps {
            println!(
                "  {} {}",
                term::paint("!", term::palette::AMBER, true),
                term::muted(w)
            );
        }
    }
}

/// `auto scan` / `auto --scan`
pub fn scan(ws: &mut Workspace, apply: bool, json: bool) -> Result<()> {
    if json {
        return scan_json(ws, apply);
    }
    term::banner();
    println!("\n{}", term::muted("Scanning for agent CLIs…"));
    let results = scan::scan(&ws.config);

    let width = results.iter().map(|d| d.name.len()).max().unwrap_or(0);
    for d in &results {
        let pad = " ".repeat(width.saturating_sub(d.name.len()));
        let default = if d.id == ws.config.default_brand {
            term::accent(" ★ default")
        } else {
            String::new()
        };
        match &d.path {
            Some(path) => println!(
                "  {} {}{pad}  {}  {}{default}",
                term::green("●"),
                term::silver(&d.name),
                d.version.as_deref().unwrap_or("?"),
                term::muted(&path.display().to_string()),
            ),
            None => println!(
                "  {} {}{pad}  {}{default}",
                term::muted("○"),
                term::muted(&d.name),
                term::muted(&format!("not found ({})", d.binary)),
            ),
        }
    }

    let found: Vec<_> = results.iter().filter(|d| d.found()).collect();
    println!(
        "\n  {} of {} agent CLIs available",
        term::accent(&found.len().to_string()),
        results.len()
    );

    let default_ok = found.iter().any(|d| d.id == ws.config.default_brand);
    if !default_ok {
        if let Some(first) = found.first() {
            if apply {
                ws.config.default_brand = first.id.clone();
                term::success(&format!("default brand set to {}", first.id));
            } else {
                term::warn(&format!(
                    "default brand '{}' is not installed — run `auto scan --apply` to switch to '{}'",
                    ws.config.default_brand, first.id
                ));
            }
        }
    }
    if apply {
        // Remember resolved paths for CLIs that live outside PATH.
        for d in &found {
            if which::which(&d.binary).is_err() {
                if let Some(path) = &d.path {
                    ws.config.brand_mut(&d.id).binary = Some(path.display().to_string());
                }
            }
        }
        ws.save()?;
        term::success(&format!("saved {}", ws.config_path().display()));
    }
    Ok(())
}

/// `auto scan --json`: every agent CLI auto knows, found or not (with
/// `--apply`, saved as the text form saves it).
fn scan_json(ws: &mut Workspace, apply: bool) -> Result<()> {
    let results = scan::scan(&ws.config);
    let found: Vec<_> = results.iter().filter(|d| d.found()).collect();
    let mut default = ws.config.default_brand.clone();
    let default_ok = found.iter().any(|d| d.id == default);
    let suggested = (!default_ok)
        .then(|| found.first().map(|d| d.id.clone()))
        .flatten();
    if apply {
        if let Some(first) = &suggested {
            ws.config.default_brand = first.clone();
            default = first.clone();
        }
        for d in &found {
            if which::which(&d.binary).is_err() {
                if let Some(path) = &d.path {
                    ws.config.brand_mut(&d.id).binary = Some(path.display().to_string());
                }
            }
        }
        ws.save()?;
    }
    let agents: Vec<serde_json::Value> = results
        .iter()
        .map(|d| {
            serde_json::json!({
                "id": d.id,
                "name": d.name,
                "found": d.found(),
                "binary": d.binary,
                "path": d.path,
                "version": d.version,
                "custom": d.custom,
                "default": d.id == default,
            })
        })
        .collect();
    term::json(&serde_json::json!({
        "kind": "scan",
        "default_brand": default,
        "default_installed": found.iter().any(|d| d.id == default),
        "suggested_default": if apply { None } else { suggested },
        "applied": apply,
        "agents": agents,
    }))
}

/// `auto config [action]`
pub fn config(ws: &mut Workspace, action: Option<ConfigAction>) -> Result<()> {
    match action.unwrap_or(ConfigAction::Show) {
        ConfigAction::Show => {
            // The path on stderr: stdout is the JSON alone (`| jq` works).
            eprintln!(
                "{}",
                term::muted(&format!("# {}", ws.config_path().display()))
            );
            println!("{}", serde_json::to_string_pretty(&ws.config)?);
        }
        ConfigAction::Path => println!("{}", ws.config_path().display()),
        ConfigAction::Keys => {
            let all = settings::all(&ws.config);
            let width = all.iter().map(|s| s.key.len()).max().unwrap_or(0);
            for s in all {
                let value = settings::get(&ws.config, &s.key)?;
                let shown = if value.is_empty() {
                    term::muted("—")
                } else {
                    value
                };
                println!(
                    "  {:<width$}  {}",
                    term::silver(&s.key),
                    shown,
                    width = width
                );
            }
        }
        ConfigAction::Get { key } => println!("{}", settings::get(&ws.config, &key)?),
        ConfigAction::Set { key, value } => {
            settings::set(&mut ws.config, &key, &value)?;
            ws.save()?;
            term::success(&format!("{key} = {}", settings::get(&ws.config, &key)?));
        }
        ConfigAction::Unset { key } => {
            settings::unset(&mut ws.config, &key)?;
            ws.save()?;
            term::success(&format!("{key} restored to default"));
        }
        ConfigAction::Reset { yes } => {
            if !yes && !confirm("Reset every setting to its default value?")? {
                term::dim("cancelled");
                return Ok(());
            }
            ws.reset()?;
            term::success(&format!(
                "defaults written to {}",
                ws.config_path().display()
            ));
        }
    }
    Ok(())
}

/// `auto init`: create the three folders with a starter flow.
pub fn init(ws: &Workspace) -> Result<()> {
    let created = crate::scaffold::write_starters(ws)?;
    for path in &created {
        term::success(&format!("created {}", path.display()));
    }
    if created.is_empty() {
        term::dim("everything already in place");
    }
    println!(
        "\n  Next: {}",
        term::accent("auto meeting_action_items --path <notes.md> --dry-run")
    );
    Ok(())
}

/// Ask a yes/no question on the terminal (on stderr, so stdout stays
/// clean for JSON). Without a terminal: an error naming `--yes`.
pub fn confirm(question: &str) -> Result<bool> {
    term::confirm(question, "--yes")
}

/// `auto show <chain>`: its links, what each hands over, and its checks.
fn print_chain(cat: &Catalog, flow: &Flow) {
    use crate::catalog::LinkRef;
    let links: Vec<_> = flow.chain.iter().map(LinkRef::spec).collect();
    term::kv(
        "chain",
        &crate::chain::arrow(links.iter().map(|l| l.flow.as_str())),
    );
    for (i, l) in links.iter().enumerate() {
        let target = cat.flow(&l.flow);
        let state = match target {
            Some(f) if f.is_chain() => term::red("✗ is a chain (chains can't nest)"),
            Some(_) => term::green("✓"),
            None => term::red("✗ missing"),
        };
        println!(
            "  {}. {} {state}  {}",
            i + 1,
            term::accent(&l.flow),
            term::muted(target.map_or("", |f| f.description.as_str()))
        );
        if let Some(f) = target.filter(|_| i + 1 < links.len()) {
            let what = if f.outputs.is_empty() {
                "the same files".to_string()
            } else {
                f.outputs.join(", ")
            };
            println!(
                "     {}",
                term::muted(&format!("passes {what} to {}", links[i + 1].flow))
            );
        }
        let mut opts = Vec::new();
        if let Some(c) = &l.check {
            opts.push(format!("check: {c}"));
        }
        for (k, v) in &l.vars {
            opts.push(format!("{k}={v}"));
        }
        if let Some(b) = &l.brand {
            opts.push(format!("agent: {b}"));
        }
        if let Some(m) = &l.model {
            opts.push(format!("model: {m}"));
        }
        if !opts.is_empty() {
            println!("     {}", term::muted(&opts.join(" · ")));
        }
    }
    println!();
    let needs = crate::chain::required_vars(flow, cat);
    if !needs.is_empty() {
        term::kv(
            "needs",
            &needs
                .iter()
                .map(|v| format!("--var {v}=…"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    if let Some(c) = flow.max_cost {
        term::kv("max cost", &format!("${c:.2} for the whole chain"));
    }
    term::kv("source", &flow.source.display().to_string());
}

fn report_issues(cat: &Catalog) {
    for issue in &cat.issues {
        term::warn(&format!(
            "skipped {}: {}",
            issue.path.display(),
            issue.message
        ));
    }
}

/// Validate a brand name given on the command line.
pub fn check_brand(ws: &Workspace, brand: Option<&str>) -> Result<()> {
    if let Some(b) = brand {
        if brands::find(&ws.config, b).is_none() {
            bail!(
                "unknown brand '{b}' (known: {})",
                brands::ids(&ws.config).join(", ")
            );
        }
    }
    Ok(())
}

/// `auto guide`: agent_start_here.md, with its links into the repository
/// made absolute (to this version's files on GitHub): an installed binary
/// has no `docs/` folder next to it.
pub fn guide_text() -> String {
    absolute_links(
        include_str!("../agent_start_here.md"),
        &format!(
            "{}/blob/v{}/",
            env!("CARGO_PKG_REPOSITORY"),
            env!("CARGO_PKG_VERSION")
        ),
    )
}

/// Markdown links to repository files (`](docs/…)`, `](README.md)`) made
/// absolute under `base`; web links and links within the page (`](#…)`)
/// stay as they are.
fn absolute_links(text: &str, base: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("](") {
        let (before, after) = rest.split_at(at + 2);
        out.push_str(before);
        let relative = !(after.starts_with('#')
            || after.starts_with("http://")
            || after.starts_with("https://")
            || after.starts_with("mailto:"));
        if relative {
            out.push_str(base);
            rest = after.strip_prefix("./").unwrap_or(after);
        } else {
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_links_to_this_versions_files() {
        let base = "https://github.com/leondavi/auto/blob/v1.2.3/";
        assert_eq!(
            absolute_links(
                "See [chains](docs/guides/chains.md#recipes), [x](./README.md), [top](#1-find), [web](https://example.com).",
                base
            ),
            "See [chains](https://github.com/leondavi/auto/blob/v1.2.3/docs/guides/chains.md#recipes), \
             [x](https://github.com/leondavi/auto/blob/v1.2.3/README.md), [top](#1-find), [web](https://example.com)."
        );
        let guide = guide_text();
        assert!(!guide.contains("](docs/"), "a relative link is left");
        assert!(guide.contains(&format!(
            "](https://github.com/leondavi/auto/blob/v{}/docs/guides/",
            env!("CARGO_PKG_VERSION")
        )));
    }
}
