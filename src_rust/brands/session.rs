//! Agent conversations ("sessions"): how each CLI starts a conversation with
//! an id auto chose, resumes one, or forks it — and the command a person
//! types to get back in (the "resume line"). Custom brands have none.
//!
//! Verified against the installed CLIs (Claude Code 2.1, Gemini CLI 0.44,
//! Copilot CLI 1.0): `--session-id`, `--resume`, `--continue`,
//! `--fork-session` (Claude only). Codex is from its docs: `exec resume`.

use crate::brands::AgentRequest;

/// Which conversation an agent step runs in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Session {
    /// A new conversation; the CLI picks the id.
    #[default]
    New,
    /// A new conversation with this id (so it can always be resumed).
    Assign(String),
    /// Continue this conversation (`fork`: in a copy, leaving it untouched;
    /// `into`: the copy's id, where the CLI lets auto choose it).
    Resume {
        id: String,
        fork: bool,
        into: Option<String>,
    },
    /// Continue the most recent conversation in the folder.
    Last { fork: bool, into: Option<String> },
}

/// What a brand's CLI can do with conversations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Caps {
    /// Accepts an id for a new conversation.
    pub assign: bool,
    /// Can resume a conversation without a person.
    pub resume: bool,
    /// Can resume into a copy (the original stays untouched).
    pub fork: bool,
}

pub fn caps(brand: &str) -> Caps {
    match brand {
        "claude" => Caps {
            assign: true,
            resume: true,
            fork: true,
        },
        "gemini" | "copilot" => Caps {
            assign: true,
            resume: true,
            fork: false,
        },
        "codex" => Caps {
            assign: false,
            resume: true,
            fork: false,
        },
        _ => Caps::default(),
    }
}

/// Flags that put a headless run in the right conversation. Codex is
/// handled in its own `build` (resuming changes its subcommand).
pub fn args(brand: &str, s: &Session) -> Vec<String> {
    let own = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    match (brand, s) {
        (_, Session::New) => vec![],
        ("claude", Session::Assign(id))
        | ("gemini", Session::Assign(id))
        | ("copilot", Session::Assign(id)) => own(&["--session-id", id]),
        ("claude", Session::Resume { id, fork, into }) => {
            let mut a = own(&["--resume", id]);
            fork_flags(*fork, into, &mut a);
            a
        }
        ("claude", Session::Last { fork, into }) => {
            let mut a = own(&["--continue"]);
            fork_flags(*fork, into, &mut a);
            a
        }
        ("gemini", Session::Resume { id, .. }) | ("copilot", Session::Resume { id, .. }) => {
            own(&["--resume", id])
        }
        ("gemini", Session::Last { .. }) => own(&["--resume", "latest"]),
        ("copilot", Session::Last { .. }) => own(&["--continue"]),
        _ => vec![],
    }
}

/// Claude: `--fork-session`, and the copy's id when auto chose it.
fn fork_flags(fork: bool, into: &Option<String>, a: &mut Vec<String>) {
    if fork {
        a.push("--fork-session".into());
        if let Some(id) = into {
            a.extend(["--session-id".into(), id.clone()]);
        }
    }
}

/// The id auto chooses for this step's conversation, when the CLI accepts
/// one: a new conversation, or the copy a fork makes.
pub fn choose_id(brand: &str, s: &Session) -> Session {
    let c = caps(brand);
    match s {
        Session::New if c.assign => Session::Assign(crate::ids::uuid_v4()),
        Session::Resume {
            id,
            fork: true,
            into: None,
        } if c.fork => Session::Resume {
            id: id.clone(),
            fork: true,
            into: Some(crate::ids::uuid_v4()),
        },
        Session::Last {
            fork: true,
            into: None,
        } if c.fork => Session::Last {
            fork: true,
            into: Some(crate::ids::uuid_v4()),
        },
        other => other.clone(),
    }
}

/// The id of the conversation a step will run in, when known up front.
pub fn known_id(s: &Session) -> Option<String> {
    match s {
        Session::Assign(id) => Some(id.clone()),
        Session::Resume { into: Some(id), .. } | Session::Last { into: Some(id), .. } => {
            Some(id.clone())
        }
        Session::Resume {
            id, fork: false, ..
        } => Some(id.clone()),
        _ => None,
    }
}

/// Add the session flags to a built argument list (before `extra_args`).
pub fn apply(brand: &str, req: &AgentRequest, args: &mut Vec<String>) {
    args.extend(self::args(brand, &req.session));
}

/// The command that reopens a conversation, from its folder.
pub fn resume_line(brand: &str, id: &str, cwd: &str) -> Option<String> {
    let cmd = match brand {
        "claude" => format!("claude --resume {id}"),
        "gemini" => format!("gemini --resume {id}"),
        "copilot" => format!("copilot --resume {id}"),
        "codex" => format!("codex resume {id}"),
        _ => return None,
    };
    Some(format!("cd {} && {cmd}", quote(cwd)))
}

/// Arguments that open the CLI interactively with a first message (and,
/// when auto assigned one, a known conversation id).
pub fn interactive(brand: &str, first: &str, s: &Session) -> Option<Vec<String>> {
    let mut a: Vec<String> = match brand {
        "claude" | "codex" => vec![first.to_string()],
        "gemini" => vec!["-i".into(), first.into()],
        "copilot" => vec!["-i".into(), first.into()],
        _ => return None,
    };
    a.extend(args(brand, s));
    Some(a)
}

pub fn quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-~".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_sessions_per_brand() {
        let fork = Session::Resume {
            id: "abc".into(),
            fork: true,
            into: None,
        };
        assert_eq!(args("claude", &fork), ["--resume", "abc", "--fork-session"]);
        assert_eq!(
            args(
                "claude",
                &Session::Last {
                    fork: true,
                    into: None
                }
            ),
            ["--continue", "--fork-session"]
        );
        assert_eq!(
            args("gemini", &Session::Assign("u".into())),
            ["--session-id", "u"]
        );
        assert_eq!(
            args(
                "copilot",
                &Session::Last {
                    fork: false,
                    into: None
                }
            ),
            ["--continue"]
        );
        assert!(args("custom", &fork).is_empty());
        assert_eq!(
            resume_line("claude", "abc", "/a b").unwrap(),
            "cd '/a b' && claude --resume abc"
        );
        assert_eq!(
            interactive("gemini", "hi", &Session::Assign("u".into())).unwrap(),
            ["-i", "hi", "--session-id", "u"]
        );
    }

    #[test]
    fn auto_chooses_ids_for_new_conversations_and_claude_forks() {
        let Session::Assign(id) = choose_id("claude", &Session::New) else {
            panic!("claude takes --session-id");
        };
        assert_eq!(known_id(&Session::Assign(id.clone())), Some(id));
        assert_eq!(choose_id("codex", &Session::New), Session::New);
        let fork = choose_id(
            "claude",
            &Session::Last {
                fork: true,
                into: None,
            },
        );
        let into = known_id(&fork).expect("the fork's id is chosen");
        assert_eq!(
            args("claude", &fork),
            [
                "--continue",
                "--fork-session",
                "--session-id",
                into.as_str()
            ]
        );
        // Gemini can't fork: nothing to choose, and the original id is used.
        let r = Session::Resume {
            id: "g1".into(),
            fork: false,
            into: None,
        };
        assert_eq!(choose_id("gemini", &r), r);
        assert_eq!(known_id(&r), Some("g1".into()));
    }
}
