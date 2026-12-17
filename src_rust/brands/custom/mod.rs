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
//! When no model is set, an argument containing `{model}` is dropped
//! together with the flag directly before it (if that flag starts with `-`).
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
                // Drop the dangling flag that introduced the missing value.
                if args.last().is_some_and(|a| a.starts_with('-')) {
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
