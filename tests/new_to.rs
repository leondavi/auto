//! `auto new <name> --to <dir>`, end to end: the real binary writes the
//! blank flow into the chosen folder and says how auto will find it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A home, a user home and a work folder of their own per test.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = std::env::temp_dir().join(format!("auto-new-to-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["home/flows", "home/prompts", "user", "work", "history"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("home/auto.config.json"), "{}\n").unwrap();
        Fixture { root }
    }

    fn auto(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_auto"))
            .arg("--home")
            .arg(self.root.join("home"))
            .args(args)
            .current_dir(self.root.join("work"))
            .env("AUTO_HISTORY_DIR", self.root.join("history"))
            // A user home of its own: never the real ~/.auto.
            .env("HOME", self.root.join("user"))
            .env("USERPROFILE", self.root.join("user"))
            .env_remove("AUTO_HOME")
            .env_remove("AUTO_DEPTH")
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn arg(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn new_to_a_plain_folder_says_how_to_add_or_run_it() {
    let f = Fixture::new("plain");
    let dir = f.path("elsewhere");
    let out = f.auto(&["new", "by_hand", "--to", arg(&dir)]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(dir.join("flows/by_hand.json").is_file());
    assert!(dir.join("prompts/by_hand.md").is_file());
    assert!(!f.path("home/flows/by_hand.json").exists());
    assert!(
        !dir.join("auto.config.json").exists(),
        "a plain folder stays plain"
    );
    assert!(said.contains("not one of auto's folders here"), "{said}");
    assert!(
        said.contains("auto config set flows_dirs \"flows; "),
        "{said}"
    );
    assert!(said.contains("auto --home "), "{said}");

    // The same name there again: refused, nothing overwritten.
    fs::write(dir.join("prompts/by_hand.md"), "mine").unwrap();
    let again = f.auto(&["new", "by_hand", "--to", arg(&dir)]);
    assert!(!again.status.success());
    assert!(text(&again).contains("already exists"), "{}", text(&again));
    assert_eq!(
        fs::read_to_string(dir.join("prompts/by_hand.md")).unwrap(),
        "mine"
    );

    // Following the advice (the printed commands): the flow is found.
    for line in said
        .lines()
        .filter_map(|l| l.trim().strip_prefix("auto config set "))
    {
        let (key, value) = line.split_once(' ').unwrap();
        let set = f.auto(&["config", "set", key, value.trim_matches('"')]);
        assert!(set.status.success(), "{}", text(&set));
    }
    let shown = f.auto(&["show", "by_hand"]);
    assert!(shown.status.success(), "{}", text(&shown));
}

#[test]
fn new_to_an_auto_home_says_where_to_run_it() {
    let f = Fixture::new("home");
    let other = f.path("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(
        other.join("auto.config.json"),
        r#"{"flows_dirs": ["mine"]}"#,
    )
    .unwrap();
    let out = f.auto(&["new", "theirs", "--to", arg(&other)]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        other.join("mine/theirs.json").is_file(),
        "its config decides"
    );
    assert!(
        said.contains("auto finds it when you run auto in"),
        "{said}"
    );
    assert!(said.contains(&format!("cd {}", other.display())), "{said}");
}

#[test]
fn new_without_to_or_to_the_home_writes_into_the_home() {
    let f = Fixture::new("default");
    let out = f.auto(&["new", "plain"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(f.path("home/flows/plain.json").is_file());
    let home = f.path("home");
    let out = f.auto(&["new", "again", "--to", arg(&home)]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(f.path("home/flows/again.json").is_file());
    assert!(
        said.contains("--dry-run") && !said.contains("auto config set"),
        "{said}"
    );
}
