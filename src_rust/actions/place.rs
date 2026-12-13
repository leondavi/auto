//! `--to <dir>` on `auto create` and `auto new`: which place a new flow is
//! saved in, and, when auto won't find it from here, how it will be found.

use std::path::Path;

use anyhow::{Context, Result};

use crate::authoring::place::{self, Place, Reach};
use crate::config::{expand_tilde, Workspace};
use crate::term;

/// The place `--to <dir>` names: the folder as a base (its `flows`,
/// `prompts` and `skills`). Without `--to`, this home.
pub fn from_arg(ws: &Workspace, to: Option<&Path>) -> Result<Place> {
    let Some(dir) = to else {
        return Ok(Place::home(ws));
    };
    let dir = expand_tilde(&dir.to_string_lossy());
    let dir = std::path::absolute(&dir).with_context(|| format!("reading {}", dir.display()))?;
    Ok(Place::folder(&place::tidy(&dir)))
}

/// Print how to run the new flow: the usual command when auto finds it
/// from here, else where to run auto from or how to add the folders.
pub fn print_how_to_run(ws: &Workspace, place: &Place, flow: &str) {
    let run = |prefix: &str| format!("{prefix}auto {flow} --path <file>");
    match place.reach(ws) {
        Reach::Here => println!(
            "\n  Run it: {}   ·   preview: {}",
            term::accent(&run("")),
            term::accent(&format!("auto {flow} --dry-run --path <file>"))
        ),
        Reach::From(dir) => println!(
            "\n  auto finds it when you run auto in {}:\n    {}",
            dir.display(),
            term::accent(&run(&format!("cd {} && ", quoted(&dir))))
        ),
        Reach::Home(dir) => {
            println!(
                "\n  {} is not one of auto's folders here ({}). To add it:",
                dir.display(),
                ws.home.display()
            );
            for command in place.config_commands(ws) {
                println!("    {}", term::accent(&command));
            }
            println!(
                "  or run it with: {}",
                term::accent(&format!(
                    "auto --home {} {flow} --path <file>",
                    quoted(&dir)
                ))
            );
        }
    }
}

/// A path for a shell command line (quoted when it has spaces).
fn quoted(path: &Path) -> String {
    let text = path.display().to_string();
    if text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text
    }
}
