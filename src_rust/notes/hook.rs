//! Claude Code delivery: per-run hooks, passed with `--settings '<json>'`
//! (the user's own settings files are never touched), that run the hidden
//! `auto __note-hook` command after each tool call, before each tool call
//! and before the agent finishes.
//!
//! The hook command is the auto binary itself, so nothing depends on `sh`
//! or Python (it works on Windows too). It must be quick and must never
//! fail the agent: on any problem it prints nothing and exits 0.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::Result;
use serde_json::json;

use super::store::Store;
use super::{Level, UnitKey, UnitState, PREFIX};

/// The hidden subcommand Claude Code's hooks call.
pub const SUBCOMMAND: &str = "__note-hook";
/// Longest wait for the notes file's lock (the agent waits meanwhile).
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// Seconds Claude Code gives a hook before giving up on it.
const HOOK_TIMEOUT: u64 = 10;

/// Which hook is asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// After a tool call: soft notes.
    Post,
    /// Before a tool call: `now` notes refuse it.
    Pre,
    /// The agent is about to finish: soft and `now` notes keep it going.
    Stop,
}

impl Event {
    fn parse(s: &str) -> Option<Event> {
        match s {
            "post" => Some(Event::Post),
            "pre" => Some(Event::Pre),
            "stop" => Some(Event::Stop),
            _ => None,
        }
    }

    fn arg(self) -> &'static str {
        match self {
            Event::Post => "post",
            Event::Pre => "pre",
            Event::Stop => "stop",
        }
    }

    /// Does a note of `level` go out at this event?
    fn takes(self, level: Level) -> bool {
        match self {
            Event::Post => level == Level::Soft,
            Event::Pre => level == Level::Now,
            Event::Stop => matches!(level, Level::Soft | Level::Now),
        }
    }

    /// How the delivery is recorded.
    fn how(self) -> &'static str {
        match self {
            Event::Post => "after a tool call",
            Event::Pre => "refused the next tool call",
            Event::Stop => "before the agent finished",
        }
    }
}

/// The `--settings` JSON that installs the three hooks for one unit.
pub fn settings_json(exe: &Path, notes: &Path, unit: UnitKey) -> String {
    let entry = |event: Event| {
        json!({
            "type": "command",
            "command": command(exe, notes, unit, event),
            "timeout": HOOK_TIMEOUT,
        })
    };
    json!({
        "hooks": {
            "PostToolUse": [{"matcher": "*", "hooks": [entry(Event::Post)]}],
            "PreToolUse": [{"matcher": "*", "hooks": [entry(Event::Pre)]}],
            "Stop": [{"hooks": [entry(Event::Stop)]}],
        }
    })
    .to_string()
}

/// The shell command one hook runs.
fn command(exe: &Path, notes: &Path, unit: UnitKey, event: Event) -> String {
    let mut cmd = format!(
        "{} {SUBCOMMAND} --notes {} --unit {}",
        quote(&exe.display().to_string()),
        quote(&notes.display().to_string()),
        unit.unit
    );
    if let Some(link) = unit.link {
        cmd.push_str(&format!(" --link {link}"));
    }
    cmd.push_str(&format!(" --event {}", event.arg()));
    cmd
}

/// Quote a path for the shell Claude Code runs hooks in: POSIX single
/// quotes on Unix; double quotes on Windows, which Git Bash, cmd and
/// PowerShell all accept (Windows paths can't contain `"`).
pub fn quote(s: &str) -> String {
    if cfg!(windows) {
        format!("\"{s}\"")
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// `auto __note-hook …`, handled before anything else (no config, no auto
/// home): `Some` when this process is the hook.
pub fn intercept() -> Option<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some(SUBCOMMAND) {
        return None;
    }
    drain_stdin();
    let now = crate::history::now_ms();
    if let Some(out) = parse(&args[1..]).and_then(|a| deliver(&a, now).ok().flatten()) {
        // Never a panic, even when nobody reads the answer.
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{out}");
    }
    Some(ExitCode::SUCCESS)
}

/// Read (and ignore) all the JSON Claude Code sends, however large (a big
/// tool output), so it never writes into a closed pipe.
fn drain_stdin() {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return;
    }
    let _ = std::io::copy(&mut stdin.lock(), &mut std::io::sink());
}

/// The hook's arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct HookArgs {
    pub notes: PathBuf,
    pub unit: UnitKey,
    pub event: Event,
}

fn parse(args: &[String]) -> Option<HookArgs> {
    let (mut notes, mut unit, mut link, mut event) = (None, None, None, None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next()?;
        match flag.as_str() {
            "--notes" => notes = Some(PathBuf::from(value)),
            "--unit" => unit = value.parse().ok(),
            "--link" => link = value.parse().ok(),
            "--event" => event = Event::parse(value),
            _ => return None,
        }
    }
    Some(HookArgs {
        notes: notes?,
        unit: UnitKey { link, unit: unit? },
        event: event?,
    })
}

/// Hand the unit the notes this event delivers, marking them delivered:
/// the JSON for Claude Code, or `None` when there is nothing to say.
pub fn deliver(a: &HookArgs, now: u64) -> Result<Option<String>> {
    let store = Store::at(a.notes.clone());
    // Most tool calls find nothing to deliver: don't take the lock for them.
    match store.read() {
        Some(file) if !pending(&file, a).is_empty() => {}
        _ => return Ok(None),
    }
    let texts = store.update(LOCK_WAIT, |file| {
        let ids = pending(file, a);
        let mut texts = Vec::new();
        for note in file.notes.iter_mut().filter(|n| ids.contains(&n.id)) {
            note.mark(a.unit, a.event.how(), now);
            texts.push(note.text.clone());
        }
        texts
    })?;
    Ok((!texts.is_empty()).then(|| output(a.event, &texts)))
}

/// Ids of the notes this event delivers to the unit.
fn pending(file: &super::NotesFile, a: &HookArgs) -> Vec<u32> {
    if file.refused.is_some() {
        return Vec::new();
    }
    let unit = file.unit(a.unit).cloned().unwrap_or(UnitState {
        link: a.unit.link,
        unit: a.unit.unit,
        ..UnitState::default()
    });
    if unit.refused.is_some() {
        return Vec::new();
    }
    file.notes
        .iter()
        .filter(|n| a.event.takes(n.level) && n.applies_to(&unit) && !n.delivered_to(a.unit))
        .map(|n| n.id)
        .collect()
}

/// What the hook prints for `texts`.
pub fn output(event: Event, texts: &[String]) -> String {
    let notes: Vec<String> = texts
        .iter()
        .map(|t| format!("{PREFIX}{}", t.trim()))
        .collect();
    let notes = notes.join("\n\n");
    match event {
        Event::Post => json!({
            "hookSpecificOutput": {
                "hookEventName": "PostToolUse",
                "additionalContext": notes,
            }
        }),
        Event::Pre => json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": format!(
                    "{notes}\n\n(This tool call was not run, so you can take the note into account first.)"
                ),
            }
        }),
        Event::Stop => json!({
            "decision": "block",
            "reason": format!("{notes}\n\n(Take this into account before you finish.)"),
        }),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_its_own_command_line() {
        let args: Vec<String> = [
            "--notes",
            "/a b/n.json",
            "--unit",
            "2",
            "--link",
            "1",
            "--event",
            "pre",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            parse(&args),
            Some(HookArgs {
                notes: PathBuf::from("/a b/n.json"),
                unit: UnitKey {
                    link: Some(1),
                    unit: 2
                },
                event: Event::Pre,
            })
        );
        assert_eq!(parse(&args[..3]), None, "a flag without a value");
        assert_eq!(parse(&["--bogus".into(), "1".into()]), None);
    }

    #[cfg(unix)]
    #[test]
    fn settings_json_has_three_hooks_with_quoted_paths() {
        let s = settings_json(
            Path::new("/Applications/My Apps/auto"),
            Path::new("/Users/me/Library/Application Support/auto/runs/notes/r1.json"),
            UnitKey {
                link: None,
                unit: 3,
            },
        );
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        let post = v["hooks"]["PostToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert_eq!(
            post,
            "'/Applications/My Apps/auto' __note-hook --notes \
             '/Users/me/Library/Application Support/auto/runs/notes/r1.json' --unit 3 --event post"
        );
        assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "*");
        assert!(v["hooks"]["Stop"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("--event stop"));
        assert_eq!(quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn output_per_event() {
        let texts = vec!["use tabs".to_string()];
        let post: serde_json::Value = serde_json::from_str(&output(Event::Post, &texts)).unwrap();
        assert_eq!(post["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        assert_eq!(
            post["hookSpecificOutput"]["additionalContext"],
            "Note from the person running auto: use tabs"
        );
        let pre: serde_json::Value = serde_json::from_str(&output(Event::Pre, &texts)).unwrap();
        assert_eq!(pre["hookSpecificOutput"]["permissionDecision"], "deny");
        assert!(pre["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap()
            .starts_with("Note from the person running auto: use tabs"));
        let stop: serde_json::Value = serde_json::from_str(&output(Event::Stop, &texts)).unwrap();
        assert_eq!(stop["decision"], "block");
    }
}
