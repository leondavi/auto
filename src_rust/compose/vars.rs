//! Template variables: declared defaults, `--var` values, path variables
//! resolved against the work folder, and `{{placeholder}}` rendering.

use super::*;

/// `flow` with `defaults` as its own declared defaults (a variable it
/// doesn't declare is added). Its own `"path"` setting wins.
pub(super) fn with_defaults(flow: &Flow, defaults: &[VarDefault]) -> Flow {
    let mut flow = flow.clone();
    for d in defaults {
        match flow.vars.iter_mut().find(|v| v.name == d.name) {
            Some(v) => {
                v.default = Some(d.value.clone());
                v.path = v.path.or(d.path);
            }
            None => flow.vars.push(catalog::flow::VarDecl {
                name: d.name.clone(),
                default: Some(d.value.clone()),
                path: d.path,
                ..catalog::flow::VarDecl::default()
            }),
        }
    }
    flow
}

/// Every `{{placeholder}}` still in `text` (after rendering, nothing
/// should be left in a path).
pub(super) fn leftovers(text: &str) -> Vec<String> {
    unresolved(text, &BTreeMap::new())
}

/// A rendered output or folder path must not keep a placeholder: it came
/// from a value used as written, and would make a folder named `{{cwd}}`.
pub(super) fn unfilled_path(flow: &str, what: &str, rendered: &str) -> Result<()> {
    if let Some(key) = leftovers(rendered).first() {
        bail!(
            "flow '{flow}' {what} became '{rendered}', which still has {{{{{key}}}}} in it — \
             a --var value is used as written, so give the path itself"
        );
    }
    Ok(())
}

/// Variables whose value still has a placeholder after resolving: an error
/// for a path (it would name a folder `{{cwd}}`), a warning otherwise (a
/// `--var` value is used as written; a default may refer to nothing).
pub(super) fn unfilled_vars(
    flow: &Flow,
    given: &[(String, String)],
    resolved: &[(String, String)],
    var_paths: &[PathBuf],
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    for (name, value) in resolved {
        let Some(key) = leftovers(value).into_iter().next() else {
            continue;
        };
        let as_given = given.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v);
        let is_path = var_paths.iter().any(|p| p.display().to_string() == *value);
        match (is_path, as_given) {
            (true, None) if !vars.contains_key(&key) => {
                return Err(Missing::var(
                    &key,
                    format!(
                        "flow '{}' variable '{name}' is a path made with {{{{{key}}}}}, which has no value — pass --var {key}=…",
                        flow.name
                    ),
                ))
            }
            (true, Some(raw)) => bail!(
                "--var {name}={raw} is a path, but a --var value is used as written, so its \
                 {{{{{key}}}}} would stay in the path — give the path itself"
            ),
            (true, None) => bail!(
                "flow '{}' variable '{name}' is a path, but its value {value} still has \
                 {{{{{key}}}}} in it (a default that refers back to itself?)",
                flow.name
            ),
            (false, Some(raw)) => warnings.push(format!(
                "--var {name}={raw} is used as written: the {{{{{key}}}}} in it is not filled in"
            )),
            (false, None) => warnings.push(format!(
                "variable '{name}' is '{value}': nothing fills its {{{{{key}}}}}"
            )),
        }
    }
    Ok(())
}

/// A check command with a placeholder nothing fills: a warning only, since
/// the braces may be the command's own (`docker inspect --format
/// '{{.State}}'`); the check runs with them as written.
pub fn check_placeholders(
    label: &str,
    cmd: &str,
    vars: &BTreeMap<String, String>,
) -> Option<String> {
    let left = leftovers(&render(cmd, vars));
    if left.is_empty() {
        return None;
    }
    let list: Vec<String> = left.iter().map(|k| format!("{{{{{k}}}}}")).collect();
    Some(format!(
        "{label} has {}, which no value fills: it runs with the braces as written \
         (fine when they are the command's own, as in docker's --format '{{{{.State}}}}'; \
         otherwise pass --var or fix the name)",
        list.join(", ")
    ))
}

/// Template variables available to prompts as `{{name}}`.
pub(super) fn variables(
    flow: &Flow,
    targets: &[PathBuf],
    workdir: &Path,
    extra: &[(String, String)],
) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    let list: Vec<String> = targets.iter().map(|p| p.display().to_string()).collect();
    vars.insert(
        "files".into(),
        list.iter()
            .map(|p| format!("- {p}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    vars.insert("path".into(), list.first().cloned().unwrap_or_default());
    vars.insert("flow".into(), flow.name.clone());
    vars.insert("cwd".into(), workdir.display().to_string());
    for (k, v) in extra {
        vars.insert(k.clone(), v.clone());
    }
    vars
}

/// The flow's declared variables merged with `--var` values: defaults fill
/// gaps, and a missing required variable is an error that lists them all.
/// Undeclared `--var`s are kept too (flows don't have to declare).
pub fn flow_vars(flow: &Flow, given: &[(String, String)]) -> Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut missing = Vec::new();
    for decl in &flow.vars {
        let value = given
            .iter()
            .rev()
            .find(|(k, _)| *k == decl.name)
            .map(|(_, v)| v.clone());
        match value.or_else(|| decl.default.clone()) {
            Some(v) => out.push((decl.name.clone(), v)),
            None if decl.required => missing.push(decl),
            None => {}
        }
    }
    if !missing.is_empty() {
        let lines: Vec<String> = missing
            .iter()
            .map(|d| {
                let desc = if d.description.is_empty() {
                    String::new()
                } else {
                    format!(" — {}", d.description)
                };
                format!("  --var {}=…{desc}", d.name)
            })
            .collect();
        return Err(Missing::Vars {
            names: missing.iter().map(|d| d.name.clone()).collect(),
            message: format!(
                "flow '{}' needs {}:\n{}",
                flow.name,
                if missing.len() == 1 {
                    "a value"
                } else {
                    "values"
                },
                lines.join("\n")
            ),
        }
        .into());
    }
    // The last value given wins, as for a declared variable.
    for (k, v) in given {
        if flow.vars.iter().any(|d| d.name == *k) {
            continue;
        }
        match out.iter_mut().find(|(n, _)| n == k) {
            Some(kept) => kept.1.clone_from(v),
            None => out.push((k.clone(), v.clone())),
        }
    }
    Ok(out)
}

/// Why a path outside the work folder needs access.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Target,
    Output,
    Var,
}

/// Is an undeclared variable's value a path? Only with evidence, because
/// many values contain `/` without being paths (`origin/main`, `feature/x`,
/// `owner/repo`): path syntax (`./a`, `../a`, `~/a`, `/a`, `C:\a`), a file
/// name with an extension (`out/deck.html`), or a first folder that exists
/// where auto runs (`reports/2026` when `reports/` exists).
pub fn path_value(value: &str, cwd: &Path) -> bool {
    let v = value.trim();
    if !looks_like_path(v) {
        return false;
    }
    let explicit = ["./", "../", "~", ".\\", "..\\"]
        .iter()
        .any(|p| v.starts_with(p))
        || v.starts_with('/')
        || Path::new(v).is_absolute();
    // The last part is a file name: `deck.html`, `out/notes.md` (not `main`).
    let last = v.rsplit(['/', '\\']).next().unwrap_or(v);
    let file_name = last.contains('.') && looks_like_path(last);
    // The first folder exists here: `reports/2026` with a `reports/` folder.
    let first = v.split(['/', '\\']).next().unwrap_or(v);
    let known_folder = !first.is_empty() && cwd.join(first).is_dir();
    explicit || file_name || known_folder || cwd.join(v).exists()
}

/// Does a variable value look like a file path? (`out/deck.html`,
/// `~/x`, `./a`, `deck.html` — but not `dark`, `v1.2` or URLs.)
pub fn looks_like_path(value: &str) -> bool {
    let v = value.trim();
    if v.is_empty() || v.contains("://") || v.contains(char::is_whitespace) {
        return false;
    }
    if v.contains('/') || v.contains('\\') || v.starts_with('~') || v.starts_with('.') {
        return true;
    }
    // A file name with an extension that has a letter: deck.html, notes.md.
    match v.rsplit_once('.') {
        Some((stem, ext)) => {
            !stem.is_empty()
                && (1..=6).contains(&ext.len())
                && ext.chars().all(|c| c.is_ascii_alphanumeric())
                && ext.chars().any(|c| c.is_ascii_alphabetic())
        }
        None => false,
    }
}

/// Say when a `--var` value was taken for a path by guessing (the flow
/// doesn't declare `"path"` for it), so a rewrite is never silent.
pub(super) fn guessed_paths(
    flow: &Flow,
    given: &[(String, String)],
    resolved: &[(String, String)],
) -> Vec<String> {
    given
        .iter()
        .enumerate()
        // A variable given twice: only its last value is used.
        .filter(|(i, (name, _))| !given[i + 1..].iter().any(|(later, _)| later == name))
        .map(|(_, given)| given)
        .filter(|(name, _)| {
            flow.vars
                .iter()
                .find(|d| &d.name == name)
                .is_none_or(|d| d.path.is_none())
        })
        .filter_map(|(name, value)| {
            let (_, now) = resolved.iter().find(|(n, _)| n == name)?;
            (now != value).then(|| {
                format!(
                    "--var {name}={value} was taken as a path ({now}); if it isn't one, declare \"{name}\": {{\"path\": false}} in the flow's vars"
                )
            })
        })
        .collect()
}

/// Make path-valued variables absolute (relative to where auto was run,
/// like `--path`): the agent works in another folder and would otherwise
/// write to the wrong place. Returns the value and, for a path, the path.
///
/// With an isolated copy (`isolated`, as `auto compare` gives each agent),
/// a path inside the original folder points to the same place in the copy,
/// so agents never write into the real tree or over each other.
pub(super) fn resolve_path_var(
    flow: &Flow,
    name: &str,
    value: String,
    cwd: &Path,
    isolated: Option<&Path>,
) -> (String, Option<PathBuf>) {
    let declared = flow
        .vars
        .iter()
        .find(|d| d.name == name)
        .and_then(|d| d.path);
    let is_path = match declared {
        Some(path) => path,
        None => path_value(&value, cwd),
    };
    if !is_path {
        return (value, None);
    }
    let mut p = absolutize(cwd, &crate::config::expand_tilde(value.trim()));
    if let (Some(copy), Ok(rel)) = (isolated, p.strip_prefix(cwd)) {
        p = copy.join(rel);
    }
    (p.display().to_string(), Some(p))
}

/// The flow's variables, resolved. A default may use placeholders
/// (`"out": {"default": "{{path}}.review.md"}`): the built-ins (`path`,
/// `files`, `cwd`, `flow`, `skill_dir:…`) and other variables, each filled
/// in once that variable is itself resolved (so a path is already
/// absolute). Values given with `--var` are taken literally. A default
/// that refers back to itself through others is kept as written.
pub(super) fn resolve_vars(
    flow: &Flow,
    given: &[(String, String)],
    vars: Vec<(String, String)>,
    builtins: &BTreeMap<String, String>,
    cwd: &Path,
    isolated: Option<&Path>,
) -> (Vec<(String, String)>, Vec<PathBuf>) {
    let is_default = |name: &str| !given.iter().any(|(g, _)| g == name);
    let names: Vec<&str> = vars.iter().map(|(k, _)| k.as_str()).collect();
    let mut done: Vec<Option<(String, Option<PathBuf>)>> = vec![None; vars.len()];
    let pending = |done: &[Option<_>], key: &str| {
        names
            .iter()
            .position(|n| *n == key)
            .is_some_and(|j| done[j].is_none())
    };
    loop {
        let mut progress = false;
        for (i, (name, value)) in vars.iter().enumerate() {
            if done[i].is_some() {
                continue;
            }
            let expand = is_default(name);
            let refs = unresolved(value, &BTreeMap::new());
            if expand && refs.iter().any(|r| r != name && pending(&done, r)) {
                continue; // wait for the variables it refers to
            }
            let value = if expand {
                let mut known = builtins.clone();
                for (j, d) in done.iter().enumerate() {
                    if let Some((v, _)) = d {
                        known.insert(names[j].to_string(), v.clone());
                    }
                }
                render(value, &known)
            } else {
                value.clone()
            };
            done[i] = Some(resolve_path_var(flow, name, value, cwd, isolated));
            progress = true;
        }
        if !progress {
            break;
        }
    }
    let mut out = Vec::new();
    let mut paths = Vec::new();
    for ((name, raw), d) in vars.into_iter().zip(done) {
        let (value, path) = d.unwrap_or_else(|| resolve_path_var(flow, &name, raw, cwd, isolated));
        paths.extend(path);
        out.push((name, value));
    }
    (out, paths)
}

/// Placeholders in `template` that `vars` can't fill.
pub fn unresolved(template: &str, vars: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let key = after[..end].trim();
        let plausible = !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-:.".contains(c));
        if plausible && !vars.contains_key(key) && !out.iter().any(|k| k == key) {
            out.push(key.to_string());
        }
        rest = &after[end + 2..];
    }
    out
}

/// Replace `{{ name }}` placeholders. Unknown placeholders are left intact.
pub fn render(template: &str, vars: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = after[..end].trim();
                match vars.get(key) {
                    Some(value) => out.push_str(value),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Parse `key=value` for `--var`.
pub fn parse_var(raw: &str) -> Result<(String, String), String> {
    raw.split_once('=')
        .map(|(k, v)| (k.trim().to_string(), v.to_string()))
        .filter(|(k, _)| !k.is_empty())
        .ok_or_else(|| format!("expected key=value, got '{raw}'"))
}

/// Warnings for `--var` keys that none of `flows` declares or uses (as
/// `{{key}}` or `$AUTO_VAR_KEY` in a prompt, skill, check, output, folder,
/// variable default or chain link, or in `extra`, such as `--check`): a
/// misspelt key (`theem`) would otherwise be ignored without a word.
pub fn unused_vars(
    cat: &Catalog,
    flows: &[&Flow],
    given: &[(String, String)],
    extra: &[&str],
) -> Vec<String> {
    let mut texts: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
    let mut declared: Vec<String> = Vec::new();
    for f in flows {
        declared.extend(f.vars.iter().map(|v| v.name.clone()));
        let prompts = catalog::resolve_prompts(cat, f).unwrap_or_default();
        texts.extend(prompts.into_iter().map(|(_, body)| body));
        let skills = catalog::resolve_skills(cat, f).unwrap_or_default();
        texts.extend(skills.iter().map(|s| s.body.clone()));
        texts.extend(f.check.iter().chain(&f.workdir).cloned());
        texts.extend(
            f.outputs
                .iter()
                .chain(&f.extra_args)
                .chain(&f.allow_commands)
                .cloned(),
        );
        texts.extend(f.dirs.iter().map(|d| d.path.clone()));
        texts.extend(f.vars.iter().filter_map(|v| v.default.clone()));
        for link in &f.chain {
            let spec = link.spec();
            texts.extend(spec.check);
            texts.extend(spec.vars.into_values());
        }
    }
    let compact: Vec<String> = texts
        .iter()
        .map(|t| t.chars().filter(|c| !c.is_whitespace()).collect())
        .collect();
    let env_name = |k: &str| -> String {
        k.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect()
    };
    let used = |k: &str| {
        let placeholder = format!("{{{{{k}}}}}");
        let env = format!("AUTO_VAR_{}", env_name(k));
        compact.iter().any(|t| t.contains(&placeholder)) || texts.iter().any(|t| t.contains(&env))
    };
    // What the key was probably meant to be: a declared variable or a
    // placeholder the texts use.
    let mut known = declared.clone();
    for t in &texts {
        known.extend(leftovers(t).into_iter().filter(|k| !k.contains(':')));
    }
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    let names: Vec<&str> = flows.iter().map(|f| f.name.as_str()).collect();
    let mut out = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for (key, _) in given {
        if seen.contains(&key.as_str()) || declared.contains(key) || used(key) {
            continue;
        }
        seen.push(key);
        let hint = catalog::closest(key, &known)
            .filter(|near| near != key)
            .map(|near| format!(" (did you mean {near}?)"))
            .unwrap_or_default();
        let who = match names.as_slice() {
            [one] => format!("{one} doesn't declare it or use"),
            many => format!("none of {} declares it or uses", many.join(", ")),
        };
        out.push(format!(
            "--var {key} is not used: {who} {{{{{key}}}}}{hint}, so its value is ignored"
        ));
    }
    out
}
