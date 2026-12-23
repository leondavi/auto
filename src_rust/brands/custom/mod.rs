//! Template-driven brands defined in `auto.config.json` under
//! `custom_brands`. This is what makes auto work with *any* agent CLI:
//!
//! ```json
//! { "id": "aider", "binary": "aider",
//!   "args": ["--yes-always", "--model", "{model}", "--message", "{full_prompt}"] }
//! ```
//!
//! Placeholders: `{prompt}`, `{system}`, `{full_prompt}`, `{model}`,
//! `{targets}` (one argument per target file when it's a whole argument,
//! space-separated inside a longer one) and `{path}` (the first target).
//! When no model is set, an argument containing `{model}` is dropped; when
//! it is the bare `{model}`, so is the flag directly before it (if that flag
//! starts with `-`): `--model {model}` and `--model={model}` both vanish,
//! and nothing else does.
//! A template with no prompt placeholder gets the full prompt on stdin —
//! the safer choice for long or multi-line prompts.

use super::{AgentRequest, Brand, Spec};
use crate::config::CustomBrand;

pub struct CustomAdapter {
    spec: CustomBrand,
}

impl CustomAdapter {
    pub fn new(spec: CustomBrand) -> Self {
        CustomAdapter { spec }
    }
}

const PROMPT_PLACEHOLDERS: [&str; 3] = ["{prompt}", "{full_prompt}", "{system}"];

impl Brand for CustomAdapter {
    fn id(&self) -> &str {
        &self.spec.id
    }

    fn display_name(&self) -> &str {
        &self.spec.id
    }

    fn default_binary(&self) -> &str {
        &self.spec.binary
    }

    fn version_args(&self) -> Vec<String> {
        self.spec.version_args.clone()
    }

    fn is_custom(&self) -> bool {
        true
    }

    /// The template has no placeholder for autonomy or allowed commands:
    /// the agent does what its own command line allows.
    fn honors_autonomy(&self) -> bool {
        false
    }

    fn command_rule_gap(
        &self,
        _pattern: &str,
        _autonomy: crate::config::Autonomy,
    ) -> Option<String> {
        Some(format!(
            "{} is a custom agent and gets no command rules: it runs commands as its command line allows",
            self.spec.id
        ))
    }

    /// The prompt on the command line can be longer than the operating
    /// system takes: say so before the run, with the way out (stdin).
    fn argv_problem(&self, req: &AgentRequest) -> Option<String> {
        let args = self.build(req).args;
        let why = argv_too_long(&self.spec.binary, &args)?;
        Some(format!(
            "custom agent {} gets the prompt on its command line, and {why} — leave {{prompt}}, {{full_prompt}} and {{system}} out of its \"args\" so auto sends the prompt on stdin instead (if the CLI reads it there)",
            self.spec.id
        ))
    }

    fn build(&self, req: &AgentRequest) -> Spec {
        let model = req.model.as_deref().unwrap_or("");
        let full = req.full_prompt();
        let targets: Vec<String> = req
            .targets
            .iter()
            .map(|t| t.display().to_string())
            .collect();
        let joined = targets.join(" ");
        let first = targets.first().cloned().unwrap_or_default();
        let values = [
            ("{full_prompt}", full.as_str()),
            ("{prompt}", req.prompt.as_str()),
            ("{system}", req.system.as_deref().unwrap_or("")),
            ("{model}", model),
            ("{targets}", joined.as_str()),
            ("{path}", first.as_str()),
        ];
        let mut args: Vec<String> = Vec::new();
        for tpl in &self.spec.args {
            // A bare "{targets}" becomes one argument per target file.
            if tpl == "{targets}" {
                args.extend(targets.iter().cloned());
                continue;
            }
            if tpl.contains("{model}") && model.is_empty() {
                // A bare value: drop the dangling flag that introduced it.
                // (`--model={model}` carries its own flag: the argument
                // before it belongs to something else.)
                if tpl == "{model}" && args.last().is_some_and(|a| a.starts_with('-')) {
                    args.pop();
                }
                continue;
            }
            args.push(substitute(tpl, &values));
        }
        args.extend(req.extra_args.iter().cloned());
        let uses_prompt = self
            .spec
            .args
            .iter()
            .any(|a| PROMPT_PLACEHOLDERS.iter().any(|p| a.contains(p)));
        Spec {
            args,
            stdin: (!uses_prompt).then_some(full),
            env: vec![],
        }
    }
}

/// Why a command line with `args` would be too long to start on this
/// system, or `None`. Linux takes at most 128 KiB in one argument (and about
/// 2 MB in all); Windows 32,767 characters in all (8,191 through a `.cmd` or
/// `.bat` file); macOS about 1 MB in all, environment included.
fn argv_too_long(binary: &str, args: &[String]) -> Option<String> {
    let total: usize = args.iter().map(|a| a.len() + 1).sum::<usize>() + binary.len();
    let longest = args.iter().map(String::len).max().unwrap_or(0);
    let past = |what: &str, n: usize, max: usize| {
        (n > max).then(|| format!("{what} would be {n} bytes, past the {max} this system allows"))
    };
    if cfg!(windows) {
        let lower = binary.to_ascii_lowercase();
        let max = if lower.ends_with(".cmd") || lower.ends_with(".bat") {
            8_191
        } else {
            32_767
        };
        return past("the command line", total, max);
    }
    if cfg!(target_os = "linux") {
        return past("one argument", longest, 131_071)
            .or_else(|| past("the command line", total, 2_000_000));
    }
    past("the command line", total, 900_000)
}

/// Problems with the custom brands in a config, for `auto.config.json` to
/// be refused with a clear reason instead of failing later: an empty or
/// unusable id (it names folders, e.g. `auto compare`'s copies), the same
/// id twice (ignoring case, as `--brand` does), or no binary.
pub fn validate(brands: &[CustomBrand]) -> anyhow::Result<()> {
    let mut seen: Vec<&str> = Vec::new();
    for b in brands {
        let id = b.id.trim();
        if id.is_empty() {
            anyhow::bail!("a custom brand has an empty \"id\"");
        }
        if id.starts_with('.')
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            anyhow::bail!(
                "custom brand id \"{}\" may use only letters, digits, -, _ and . (and must not start with .)",
                b.id
            );
        }
        if seen.iter().any(|s| s.eq_ignore_ascii_case(id)) {
            anyhow::bail!(
                "custom brand id \"{}\" is used twice (ids are matched ignoring case)",
                b.id
            );
        }
        if b.binary.trim().is_empty() {
            anyhow::bail!("custom brand \"{}\" has an empty \"binary\"", b.id);
        }
        seen.push(id);
    }
    Ok(())
}

/// Replace placeholders in one left-to-right pass, so text inserted for one
/// placeholder is never scanned again (a prompt mentioning `{model}` stays
/// intact).
fn substitute(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    'scan: while !rest.is_empty() {
        for (key, value) in values {
            if let Some(tail) = rest.strip_prefix(key) {
                out.push_str(value);
                rest = tail;
                continue 'scan;
            }
        }
        let ch = rest.chars().next().unwrap_or_default();
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(args: &[&str]) -> CustomAdapter {
        CustomAdapter::new(CustomBrand {
            id: "aider".into(),
            binary: "aider".into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            version_args: vec!["--version".into()],
        })
    }

    #[test]
    fn fills_placeholders_once() {
        let a = adapter(&["--model", "{model}", "--message", "{full_prompt}"]);
        let req = AgentRequest {
            prompt: "use {prompt} and {model}".into(),
            model: Some("m".into()),
            ..Default::default()
        };
        let spec = a.build(&req);
        assert_eq!(
            spec.args,
            ["--model", "m", "--message", "use {prompt} and {model}"]
        );
        assert_eq!(spec.stdin, None);
    }

    #[test]
    fn drops_missing_model_flag() {
        let a = adapter(&["--model", "{model}", "--message", "{full_prompt}"]);
        let req = AgentRequest {
            prompt: "go".into(),
            ..Default::default()
        };
        assert_eq!(a.build(&req).args, ["--message", "go"]);
    }

    #[test]
    fn a_missing_model_drops_only_its_own_argument() {
        // `--model={model}` carries its flag: the flag before it stays.
        let a = adapter(&[
            "--yes-always",
            "--model={model}",
            "--message",
            "{full_prompt}",
        ]);
        let req = AgentRequest {
            prompt: "go".into(),
            ..Default::default()
        };
        assert_eq!(a.build(&req).args, ["--yes-always", "--message", "go"]);
        let with = AgentRequest {
            model: Some("m".into()),
            ..req
        };
        assert_eq!(
            a.build(&with).args,
            ["--yes-always", "--model=m", "--message", "go"]
        );
    }

    #[test]
    fn a_prompt_too_long_for_the_command_line_is_refused_before_the_run() {
        let on_argv = adapter(&["--message", "{full_prompt}"]);
        let short = AgentRequest {
            prompt: "go".into(),
            ..Default::default()
        };
        assert_eq!(on_argv.argv_problem(&short), None);
        let huge = AgentRequest {
            prompt: "x".repeat(3_000_000),
            ..Default::default()
        };
        let why = on_argv.argv_problem(&huge).expect("too long");
        assert!(why.contains("on stdin"), "{why}");
        // On stdin, any length goes.
        assert_eq!(adapter(&["run"]).argv_problem(&huge), None);
    }

    #[test]
    fn custom_brands_are_validated() {
        let b = |id: &str, binary: &str| CustomBrand {
            id: id.into(),
            binary: binary.into(),
            args: vec![],
            version_args: vec![],
        };
        assert!(validate(&[b("aider", "aider"), b("my.agent_2", "x")]).is_ok());
        for (brands, word) in [
            (vec![b("", "x")], "empty"),
            (vec![b("../x", "x")], "letters"),
            (vec![b(".hidden", "x")], "letters"),
            (vec![b("a b", "x")], "letters"),
            (vec![b("aider", "x"), b("Aider", "y")], "twice"),
            (vec![b("aider", " ")], "binary"),
        ] {
            let err = validate(&brands).unwrap_err().to_string();
            assert!(err.contains(word), "{err}");
        }
    }

    #[test]
    fn targets_become_arguments() {
        let a = adapter(&["edit", "{targets}", "--first={path}"]);
        let req = AgentRequest {
            prompt: "go".into(),
            targets: vec!["/x/a.md".into(), "/x/b.md".into()],
            ..Default::default()
        };
        let spec = a.build(&req);
        assert_eq!(spec.args, ["edit", "/x/a.md", "/x/b.md", "--first=/x/a.md"]);
        assert_eq!(spec.stdin.as_deref(), Some("go"));
    }

    #[test]
    fn custom_agents_get_no_autonomy_or_command_rules() {
        let a = adapter(&["run"]);
        assert!(!a.honors_autonomy() && !a.reports_cost() && !a.reads_allow_commands());
        assert!(a
            .command_rule_gap("make *", crate::config::Autonomy::Edits)
            .is_some_and(|w| w.starts_with("aider is a custom agent")));
    }

    #[test]
    fn no_prompt_placeholder_means_stdin() {
        let a = adapter(&["run", "--yes"]);
        let req = AgentRequest {
            prompt: "go".into(),
            ..Default::default()
        };
        assert_eq!(a.build(&req).stdin.as_deref(), Some("go"));
    }
}
