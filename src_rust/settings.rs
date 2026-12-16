//! Dotted setting keys (`default_brand`, `brands.claude.model`, …) shared by
//! `auto config get/set/unset` and the settings screen of the UI, so both
//! edit the configuration through exactly the same rules.

use anyhow::{bail, Result};

use crate::brands;
use crate::config::{Autonomy, Config, DirKind};

/// Separator for directory lists on the command line (`a;b;c`). `;` rather
/// than `:` so Windows drive letters (`C:\\…`) survive.
pub const DIR_SEP: char = ';';

/// Group heading of the emphasised directories section.
pub const DIRS_GROUP: &str = "Directories";

/// What kind of value a key holds, which drives how the UI edits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Cycles through a fixed list of choices.
    Choice(Vec<String>),
    /// Free text.
    Text,
    /// Space-separated list of arguments.
    Args,
    /// An ordered list of folders, managed in a dedicated dialog.
    Dirs(DirKind),
}

/// One editable setting.
#[derive(Debug, Clone)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub help: String,
    pub kind: Kind,
    /// Section heading in the UI.
    pub group: String,
}

/// Every editable setting for `config`, in display order.
pub fn all(config: &Config) -> Vec<Setting> {
    let ids = brands::ids(config);
    let mut out: Vec<Setting> = DirKind::ALL
        .iter()
        .map(|kind| {
            let help = match kind {
                DirKind::Flows => "Folders with flow JSON files",
                DirKind::Prompts => "Folders with prompt templates (.md / .txt)",
                DirKind::Skills => "Folders with skills: <name>/SKILL.md or <name>.md",
            };
            setting(
                kind.key(),
                kind.title(),
                &format!("{help}. Searched in order — the first folder wins when two define the same name. Relative paths start at the auto home."),
                Kind::Dirs(*kind),
                DIRS_GROUP,
            )
        })
        .collect();
    out.extend([
        setting(
            "default_brand",
            "Default brand",
            "Agent used when a flow does not pin one",
            Kind::Choice(ids),
            "General",
        ),
        setting(
            "autonomy",
            "Autonomy",
            "plan = read-only · edits = may edit files · full = may run any tool",
            Kind::Choice(
                Autonomy::ALL
                    .iter()
                    .map(|a| a.label().to_string())
                    .collect(),
            ),
            "General",
        ),
        setting(
            "include_user_home",
            "Include ~/.auto",
            "Inside a repository with its own auto home, also list your personal ~/.auto flows, prompts and skills (after the repository's).",
            Kind::Choice(vec!["on".into(), "off".into()]),
            "General",
        ),
        setting(
            "mouse",
            "Mouse",
            "Click and scroll in the UI. Turn off to select text with the mouse as usual.",
            Kind::Choice(vec!["on".into(), "off".into()]),
            "General",
        ),
    ]);
    for brand in brands::registry(config) {
        let id = brand.id();
        let group = format!("Brand · {}", brand.display_name());
        out.push(setting(
            &format!("brands.{id}.binary"),
            "Binary",
            &format!(
                "Executable name or path (default: {})",
                brand.default_binary()
            ),
            Kind::Text,
            &group,
        ));
        out.push(setting(
            &format!("brands.{id}.model"),
            "Model",
            "Model passed to the CLI (empty = CLI default)",
            Kind::Text,
            &group,
        ));
        out.push(setting(
            &format!("brands.{id}.extra_args"),
            "Extra args",
            "Appended to every invocation, space-separated",
            Kind::Args,
            &group,
        ));
    }
    out
}

fn setting(key: &str, label: &str, help: &str, kind: Kind, group: &str) -> Setting {
    Setting {
        key: key.into(),
        label: label.into(),
        help: help.into(),
        kind,
        group: group.into(),
    }
}

/// Current value of `key` as display text (empty when unset).
pub fn get(config: &Config, key: &str) -> Result<String> {
    Ok(match split(key)? {
        Key::Top("default_brand") => config.default_brand.clone(),
        Key::Top("autonomy") => config.autonomy.label().to_string(),
        Key::Top("mouse") => if config.mouse { "on" } else { "off" }.to_string(),
        Key::Top("include_user_home") => if config.include_user_home {
            "on"
        } else {
            "off"
        }
        .to_string(),
        Key::Top(k) if dir_kind(k).is_some() => {
            let kind = dir_kind(k).unwrap_or(DirKind::Flows);
            config.dirs(kind).join(&format!("{DIR_SEP} "))
        }
        Key::Brand(id, field) => {
            let id =
                brands::find(config, id).map_or_else(|| id.to_string(), |b| b.id().to_string());
            let s = config.brand(&id);
            match field {
                "binary" => s.binary.unwrap_or_default(),
                "model" => s.model.unwrap_or_default(),
                "extra_args" => s.extra_args.join(" "),
                _ => bail!("unknown brand field '{field}' (binary, model, extra_args)"),
            }
        }
        Key::Top(other) => bail!("unknown setting '{other}'"),
    })
}

/// Set `key` to `value`. An empty value clears optional settings.
pub fn set(config: &mut Config, key: &str, value: &str) -> Result<()> {
    let value = value.trim();
    match split(key)? {
        Key::Top("default_brand") => {
            if brands::find(config, value).is_none() {
                bail!(
                    "unknown brand '{value}' (known: {})",
                    brands::ids(config).join(", ")
                );
            }
            config.default_brand = value.to_lowercase();
        }
        Key::Top("autonomy") => {
            config.autonomy = Autonomy::parse(value)
                .ok_or_else(|| anyhow::anyhow!("autonomy must be plan, edits or full"))?;
        }
        Key::Top(flag @ ("mouse" | "include_user_home")) => {
            let on = match value.to_lowercase().as_str() {
                "on" | "true" | "yes" | "1" => true,
                "off" | "false" | "no" | "0" => false,
                _ => bail!("{flag} must be on or off"),
            };
            if flag == "mouse" {
                config.mouse = on;
            } else {
                config.include_user_home = on;
            }
        }
        Key::Top(k) if dir_kind(k).is_some() => {
            let kind = dir_kind(k).unwrap_or(DirKind::Flows);
            let dirs = parse_dirs(value);
            if dirs.is_empty() {
                bail!("{k} needs at least one folder");
            }
            *config.dirs_mut(kind) = dirs;
        }
        Key::Brand(id, field) => {
            // Saved under the agent's own id (`brands.Claude.model` is
            // `brands.claude.model`), where runs look for it.
            let Some(id) = brands::find(config, id).map(|b| b.id().to_string()) else {
                bail!(
                    "unknown brand '{id}' (known: {})",
                    brands::ids(config).join(", ")
                );
            };
            let opt = (!value.is_empty()).then(|| value.to_string());
            let s = config.brand_mut(&id);
            match field {
                "binary" => s.binary = opt,
                "model" => s.model = opt,
                "extra_args" => {
                    s.extra_args = value.split_whitespace().map(str::to_string).collect()
                }
                _ => bail!("unknown brand field '{field}' (binary, model, extra_args)"),
            }
        }
        Key::Top(other) => bail!("unknown setting '{other}'"),
    }
    Ok(())
}

/// Restore `key` to its default.
pub fn unset(config: &mut Config, key: &str) -> Result<()> {
    let defaults = Config::default();
    match split(key)? {
        Key::Brand(..) => set(config, key, ""),
        Key::Top(_) => set(config, key, &get(&defaults, key)?),
    }
}

/// Directory-list key, accepting the legacy singular names too.
fn dir_kind(key: &str) -> Option<DirKind> {
    DirKind::from_key(key).or_else(|| DirKind::from_key(&format!("{key}s")))
}

/// Split a `a; b; c` folder list, dropping blanks and duplicates.
pub fn parse_dirs(value: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in value
        .split(DIR_SEP)
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        if !out.iter().any(|o| o == d) {
            out.push(d.to_string());
        }
    }
    out
}

enum Key<'a> {
    Top(&'a str),
    Brand(&'a str, &'a str),
}

fn split(key: &str) -> Result<Key<'_>> {
    let parts: Vec<&str> = key.split('.').collect();
    match parts.as_slice() {
        [top] => Ok(Key::Top(top)),
        ["brands", id, field] => Ok(Key::Brand(id, field)),
        _ => bail!("unknown setting '{key}'"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_brand_fields() {
        let mut cfg = Config::default();
        set(&mut cfg, "brands.gemini.model", "gemini-pro").unwrap();
        set(&mut cfg, "brands.gemini.extra_args", "--a  --b").unwrap();
        assert_eq!(get(&cfg, "brands.gemini.model").unwrap(), "gemini-pro");
        assert_eq!(cfg.brand("gemini").extra_args, ["--a", "--b"]);
        unset(&mut cfg, "brands.gemini.model").unwrap();
        assert_eq!(get(&cfg, "brands.gemini.model").unwrap(), "");
    }

    #[test]
    fn brand_settings_are_saved_under_the_agents_own_id() {
        let mut cfg = Config::default();
        set(&mut cfg, "brands.Claude.model", "opus").unwrap();
        assert!(cfg.brands.contains_key("claude"), "{:?}", cfg.brands.keys());
        assert!(!cfg.brands.contains_key("Claude"));
        assert_eq!(cfg.brand("claude").model.as_deref(), Some("opus"));
        assert_eq!(get(&cfg, "brands.CLAUDE.model").unwrap(), "opus");
        // Saved with the wrong case earlier (or by hand): still found.
        cfg.brands.clear();
        cfg.brand_mut("Codex").model = Some("o3".into());
        assert_eq!(cfg.brand("codex").model.as_deref(), Some("o3"));
    }

    #[test]
    fn validates_values() {
        let mut cfg = Config::default();
        assert!(set(&mut cfg, "default_brand", "nope").is_err());
        assert!(set(&mut cfg, "autonomy", "wild").is_err());
        set(&mut cfg, "autonomy", "full").unwrap();
        unset(&mut cfg, "autonomy").unwrap();
        assert_eq!(cfg.autonomy, Autonomy::Edits);
    }

    #[test]
    fn dir_lists_roundtrip() {
        let mut cfg = Config::default();
        set(&mut cfg, "flows_dirs", "flows; ~/team/flows ;flows").unwrap();
        assert_eq!(cfg.flows_dirs, ["flows", "~/team/flows"]);
        assert_eq!(get(&cfg, "flows_dirs").unwrap(), "flows; ~/team/flows");
        set(&mut cfg, "skills_dir", "s1").unwrap();
        assert_eq!(cfg.skills_dirs, ["s1"]);
        assert!(set(&mut cfg, "prompts_dirs", " ; ").is_err());
        unset(&mut cfg, "flows_dirs").unwrap();
        assert_eq!(cfg.flows_dirs, ["flows"]);
        set(&mut cfg, "mouse", "off").unwrap();
        assert!(!cfg.mouse);
    }

    #[test]
    fn every_listed_setting_is_readable() {
        let cfg = Config::default();
        for s in all(&cfg) {
            get(&cfg, &s.key).unwrap();
        }
    }
}
