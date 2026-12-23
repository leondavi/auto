//! How check placeholders are quoted for cmd.exe, the shell checks run in
//! on Windows: cmd has no single quotes and no backslash escapes, and its
//! only quote is `"`. The rest of the check tests need `sh` (unix only).

use std::path::{Path, PathBuf};

use super::{fill_shell, quote_in, shell_quote, Quote};
use crate::exec::process::run_shell;

/// The quoting each placeholder in `cmd` was found in, in order.
fn quotes_seen(cmd: &str) -> Vec<Quote> {
    let seen = std::cell::RefCell::new(Vec::new());
    fill_shell(cmd, |_, q| {
        seen.borrow_mut().push(q);
        Some(String::new())
    });
    seen.into_inner()
}

#[test]
fn cmd_has_only_double_quotes_and_no_escapes() {
    assert_eq!(quotes_seen("type {{p}}"), [Quote::None]);
    assert_eq!(quotes_seen("type \"{{p}}\\x\""), [Quote::Double]);
    // A single quote is an ordinary character to cmd.
    assert_eq!(quotes_seen("echo '{{p}}'"), [Quote::None]);
    // A backslash escapes nothing: `\"` still closes the quote.
    assert_eq!(quotes_seen("echo \"a\\\"{{p}}"), [Quote::None]);
    // `$(…)` and backticks mean nothing to cmd either.
    assert_eq!(quotes_seen("echo \"$({{p}})\""), [Quote::Double]);
    assert_eq!(quotes_seen("echo \"`{{p}}`\""), [Quote::Double]);
}

#[test]
fn values_are_double_quoted_for_cmd() {
    let path = r"C:\Program Files\my 'odd' (dir)\a.md";
    assert_eq!(shell_quote(path), format!("\"{path}\""));
    assert_eq!(quote_in(path, Quote::None), format!("\"{path}\""));
    // Inside quotes a value stays as it is; a `"` (never in a Windows
    // path) is dropped, as cmd can't escape one there.
    assert_eq!(quote_in(path, Quote::Double), path);
    assert_eq!(quote_in("a\"b", Quote::Double), "ab");
    assert_eq!(shell_quote("a\"b"), "\"a\"\"b\"");
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("auto-cmd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run `cmd` with every placeholder filled with `value`, the way checks are.
fn run_filled(cmd: &str, value: &Path, dir: &Path) -> crate::exec::process::ProcessResult {
    let value = value.display().to_string();
    let filled = fill_shell(cmd, |_, q| Some(quote_in(&value, q)));
    run_shell(&filled, dir, &[], None).unwrap()
}

#[test]
fn a_file_name_with_cmd_metacharacters_stays_one_argument() {
    let dir = temp_dir("meta");
    let file = dir.join("a & echo PWNED (x) ^y.txt");
    std::fs::write(&file, "hello").unwrap();
    for cmd in [
        "type {{p}}",
        "type \"{{p}}\"",
        "if exist \"{{p}}\" (type {{p}})",
    ] {
        let r = run_filled(cmd, &file, &dir);
        assert!(r.success, "{cmd}: {}{}", r.stdout, r.stderr);
        assert_eq!(r.stdout.trim(), "hello", "{cmd}");
        assert!(!r.stdout.contains("PWNED"), "{cmd}: {}", r.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_quoted_value_inside_a_longer_path_still_works() {
    let dir = temp_dir("longer");
    let sub = dir.join("my dir");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("index.json"), "{}").unwrap();
    let r = run_filled("if exist \"{{p}}\\index.json\" (echo found)", &sub, &dir);
    assert!(r.success, "{}{}", r.stdout, r.stderr);
    assert_eq!(r.stdout.trim(), "found");
    let _ = std::fs::remove_dir_all(&dir);
}
