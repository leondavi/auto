//! Finding the first line of a long check output that reports a failure
//! (a compiler's first error, the first failed test), and the lines after
//! it, for a retry that is shown only the output's end.

/// How many lines after the first failure a retry is shown, and at most
/// how many characters of them.
const CONTEXT_LINES: usize = 10;
const CONTEXT_CHARS: usize = 800;

/// Whole words (lower case) that mark a line reporting a failure in most
/// test runners, compilers and linters. Only whole words count, so
/// `thiserror`, `test_error_message` or `src/error.rs` don't.
const FAILURE_WORDS: [&str; 18] = [
    "error",
    "errors",
    "fail",
    "failed",
    "failing",
    "failure",
    "failures",
    "fatal",
    "panic",
    "panicked",
    "traceback",
    "exception",
    "assertion",
    // jest, mocha, vitest and others mark a failed test with a sign.
    "✗",
    "✕",
    "✘",
    "×",
    "●",
];

/// Summaries saying nothing failed (lower case).
const QUIET: [&str; 9] = [
    "0 failed",
    "0 errors",
    "0 error",
    "failed: 0",
    "errors: 0",
    "no errors",
    "0 failing",
    "0 failures",
    "failures: 0",
];

/// Lines that report progress or a passed test, whatever words they hold
/// (a crate named `thiserror`, a test named `test_error_message`).
const PASSING_STARTS: [&str; 14] = [
    "compiling ",
    "checking ",
    "downloading ",
    "downloaded ",
    "fresh ",
    "running ",
    "pass ",
    "ok ",
    "--- pass",
    "=== run",
    "warning",
    "✓",
    "✔",
    "√",
];

/// Whether `line` reports a failure.
fn reports_failure(line: &str) -> bool {
    let trimmed = line.trim();
    let low = trimmed.to_lowercase();
    if low.ends_with(" ok")
        || trimmed.contains(" PASSED")
        || trimmed.ends_with("PASSED")
        || PASSING_STARTS.iter().any(|s| low.starts_with(s))
        || QUIET.iter().any(|w| low.contains(w))
    {
        return false;
    }
    // pytest's lines that explain a failure: `E       AssertionError: …`.
    if trimmed.starts_with("E   ") || line.starts_with("E   ") {
        return true;
    }
    trimmed.split_whitespace().any(|token| {
        // `error[E0308]:`, `FAILED`, `(failed)`: the word without the
        // punctuation around it.
        let word = token
            .split('[')
            .next()
            .unwrap_or_default()
            .trim_matches(|c: char| c.is_ascii_punctuation() && c != '_');
        if FAILURE_WORDS.contains(&word.to_lowercase().as_str()) {
            return true;
        }
        // An exception's name as Python, Java or JavaScript print it:
        // `AssertionError: …`, `java.lang.NullPointerException`.
        let name = token.trim_end_matches(':');
        let last = name.rsplit('.').next().unwrap_or_default();
        (token.ends_with(':') || token == trimmed || name.contains('.'))
            && last.starts_with(|c: char| c.is_ascii_uppercase())
            && last.chars().all(|c| c.is_ascii_alphanumeric())
            && (last.ends_with("Error") || last.ends_with("Exception"))
    })
}

/// The first line reporting a failure before the last `shown` characters
/// (which the retry sees anyway), as `line N: …`, and the lines after it
/// (at most [`CONTEXT_LINES`], [`CONTEXT_CHARS`] characters): a compiler
/// error's `--> src/lib.rs:10` and a failed test's assertion are there.
pub(super) fn first_failure(text: &str, shown: usize) -> Option<(String, Option<String>)> {
    let cut = text.len().saturating_sub(
        text.char_indices()
            .rev()
            .nth(shown.saturating_sub(1))
            .map_or(0, |(i, _)| text.len() - i),
    );
    let lines: Vec<&str> = text.lines().collect();
    let mut at = 0;
    for (n, line) in lines.iter().enumerate() {
        if at >= cut {
            return None;
        }
        at += line.len() + 1;
        if reports_failure(line) {
            let first: String = line.trim().chars().take(300).collect();
            let mut context = String::new();
            for next in lines.iter().skip(n + 1).take(CONTEXT_LINES) {
                if context.chars().count() + next.chars().count() + 1 > CONTEXT_CHARS {
                    let room = CONTEXT_CHARS.saturating_sub(context.chars().count());
                    context.extend(next.chars().take(room));
                    break;
                }
                context.push_str(next);
                context.push('\n');
            }
            let context = context.trim_end();
            let context = (!context.trim().is_empty()).then(|| context.to_string());
            return Some((format!("line {}: {first}", n + 1), context));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{first_failure, reports_failure};

    /// The first failure of `text` when all of it comes before the end shown.
    fn first(text: &str) -> Option<String> {
        first_failure(text, 1).map(|(line, _)| line)
    }

    #[test]
    fn cargo_build_output_points_at_the_first_error_not_a_crate_name() {
        let out = "   Compiling thiserror v1.0.63\n   Compiling my-crate v0.1.0 (/work)\n\
                   warning: unused import: `std::error::Error`\n  --> src/error.rs:1:5\n\
                   error[E0308]: mismatched types\n  --> src/lib.rs:10:5\n   |\n10 |     1u8\n   |     ^^^ expected `u32`\n\
                   error: could not compile `my-crate` (lib) due to 1 previous error\n";
        let (line, context) = first_failure(out, 1).unwrap();
        assert_eq!(line, "line 5: error[E0308]: mismatched types");
        let context = context.unwrap();
        assert!(context.starts_with("  --> src/lib.rs:10:5"), "{context}");
        assert!(context.contains("expected `u32`"));
    }

    #[test]
    fn cargo_test_output_points_at_the_failed_test() {
        let out = "running 3 tests\ntest tests::error_message_is_kept ... ok\ntest tests::fails_cleanly ... ok\n\
                   test tests::adds ... FAILED\n\nfailures:\n\n---- tests::adds stdout ----\n\
                   thread 'tests::adds' panicked at src/lib.rs:12:9:\nassertion `left == right` failed\n";
        let (line, context) = first_failure(out, 1).unwrap();
        assert_eq!(line, "line 4: test tests::adds ... FAILED");
        assert!(context.unwrap().contains("panicked at src/lib.rs:12:9"));
    }

    #[test]
    fn pytest_passed_lines_are_not_failures() {
        let out = "tests/test_api.py::test_error_message PASSED                [ 33%]\n\
                   tests/test_api.py::test_raises_on_failure PASSED           [ 66%]\n\
                   tests/test_api.py::test_sum FAILED                         [100%]\n\n\
                   =================================== FAILURES ===================================\n\
                   ___________________________________ test_sum ___________________________________\n\
                   >       assert add(1, 2) == 4\nE       assert 3 == 4\n";
        assert_eq!(
            first(out).unwrap(),
            "line 3: tests/test_api.py::test_sum FAILED                         [100%]"
        );
        // Without -v, pytest's own explanation lines.
        let short = "collected 3 items\n\ntests/test_api.py ..F\n\n>       assert add(1, 2) == 4\nE       assert 3 == 4\n";
        assert_eq!(first(short).unwrap(), "line 6: E       assert 3 == 4");
    }

    #[test]
    fn jest_passing_suites_and_tests_are_not_failures() {
        let out = "PASS src/error.test.js\n  ✓ handles an error (3 ms)\nFAIL src/sum.test.js\n  ✕ adds (5 ms)\n\n  ● adds\n\n    expect(received).toBe(expected)\n";
        let (line, context) = first_failure(out, 1).unwrap();
        assert_eq!(line, "line 3: FAIL src/sum.test.js");
        assert!(context.unwrap().contains("toBe(expected)"));
    }

    #[test]
    fn unittest_verbose_ok_lines_are_not_failures() {
        let out = "test_error_message (tests.test_api.Api.test_error_message) ... ok\n\
                   test_sum (tests.test_api.Api.test_sum) ... FAIL\n\n\
                   ======================================================================\n\
                   FAIL: test_sum (tests.test_api.Api.test_sum)\n\
                   Traceback (most recent call last):\nAssertionError: 3 != 4\n";
        assert_eq!(
            first(out).unwrap(),
            "line 2: test_sum (tests.test_api.Api.test_sum) ... FAIL"
        );
    }

    #[test]
    fn exception_names_and_go_output() {
        assert!(reports_failure("AssertionError: 3 != 4"));
        assert!(reports_failure(
            "Exception in thread \"main\" java.lang.NullPointerException"
        ));
        assert!(reports_failure("--- FAIL: TestSum (0.00s)"));
        assert!(!reports_failure("--- PASS: TestError (0.00s)"));
        assert!(!reports_failure("ok  \texample.com/errors\t0.01s"));
        assert!(!reports_failure("test result: ok. 12 passed; 0 failed"));
        assert!(!reports_failure("  --> src/error.rs:3:9"));
        assert!(!reports_failure("def test_error_handling():"));
    }

    #[test]
    fn context_is_bounded() {
        let mut out = String::from("error: the first problem\n");
        for i in 0..50 {
            out.push_str(&format!("{i} {}\n", "x".repeat(200)));
        }
        let (_, context) = first_failure(&out, 1).unwrap();
        let context = context.unwrap();
        assert!(context.chars().count() <= 800, "{}", context.len());
        assert!(context.lines().count() <= 10);
        // Nothing after the failure: no context.
        let (_, none) = first_failure("error: the last line\n", 1).unwrap();
        assert!(none.is_none());
    }
}
