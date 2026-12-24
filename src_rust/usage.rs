//! Reading what an agent CLI printed in its machine-readable mode: the
//! final message plus token and cost numbers.
//!
//! Each CLI has its own shape (Claude Code prints one JSON object, Gemini
//! one object with `stats`, Codex a stream of JSON lines), so the parser is
//! deliberately tolerant: it walks whatever JSON it finds and picks the
//! well-known field names. Plain text is returned unchanged with no usage.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Tokens and cost reported by a CLI. `None` means "not reported".
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// Of `input_tokens`, how many were read from the provider's prompt
    /// cache (Claude `cache_read_input_tokens`, Codex `cached_input_tokens`,
    /// Gemini `cached`): billed at a small fraction of the input price.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<u64>,
    /// Of `input_tokens`, how many were written to the prompt cache (Claude
    /// `cache_creation_input_tokens`): billed above the input price, and
    /// paid again by every new conversation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_write_tokens: Option<u64>,
}

impl Usage {
    /// Field-wise sum; a field stays `None` only if both sides are `None`.
    pub fn add(self, other: Usage) -> Usage {
        fn sum<T: std::ops::Add<Output = T>>(a: Option<T>, b: Option<T>) -> Option<T> {
            match (a, b) {
                (Some(x), Some(y)) => Some(x + y),
                (x, None) => x,
                (None, y) => y,
            }
        }
        Usage {
            input_tokens: sum(self.input_tokens, other.input_tokens),
            output_tokens: sum(self.output_tokens, other.output_tokens),
            cost_usd: sum(self.cost_usd, other.cost_usd),
            cache_read_tokens: sum(self.cache_read_tokens, other.cache_read_tokens),
            cache_write_tokens: sum(self.cache_write_tokens, other.cache_write_tokens),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Usage::default()
    }

    /// The token counts only (no cost).
    pub fn tokens(self) -> Usage {
        Usage {
            cost_usd: None,
            ..self
        }
    }

    /// These token counts with `other`'s taken away, field by field: what
    /// was added since `other` was counted. `None` when `other` holds a
    /// count this one lacks or exceeds (then this can't include it). Cost is
    /// left out.
    pub fn tokens_since(self, other: Usage) -> Option<Usage> {
        fn minus(a: Option<u64>, b: Option<u64>) -> Option<Option<u64>> {
            match (a, b) {
                (a, None) => Some(a),
                (Some(a), Some(b)) if a >= b => Some(Some(a - b)),
                _ => None,
            }
        }
        Some(Usage {
            input_tokens: minus(self.input_tokens, other.input_tokens)?,
            output_tokens: minus(self.output_tokens, other.output_tokens)?,
            cost_usd: None,
            cache_read_tokens: minus(self.cache_read_tokens, other.cache_read_tokens)?,
            cache_write_tokens: minus(self.cache_write_tokens, other.cache_write_tokens)?,
        })
    }

    /// This usage's cost with `tokens`' token counts.
    pub fn with_tokens(self, tokens: Usage) -> Usage {
        Usage {
            cost_usd: self.cost_usd,
            ..tokens
        }
    }
}

/// The useful parts of an agent's captured output.
#[derive(Debug, Clone, Default)]
pub struct Parsed {
    /// The agent's final message (or the raw output if it was not JSON).
    pub text: String,
    /// This run's usage. Claude Code's tokens here are its main agent's
    /// alone (its result's `usage`); see `all_agents`.
    pub usage: Usage,
    /// Claude Code's `modelUsage` summed over its models: the tokens of
    /// every agent in the conversation, its subagents included, counted
    /// from the conversation's start (a resumed conversation's include the
    /// one it continued, as its cost does). No cost.
    pub all_agents: Option<Usage>,
    /// The conversation id the CLI reported (Claude/Gemini `session_id`,
    /// Codex `thread_id`), so the conversation can be resumed.
    pub session_id: Option<String>,
    /// Tool calls the CLI refused because they needed an approval nobody
    /// could give (Claude's `permission_denials`), e.g. `Bash(python3 gen.py)`.
    pub denied: Vec<String>,
    /// The CLI stopped itself at the cost cap it was given (Claude Code:
    /// `"subtype": "error_max_budget_usd"`); its conversation was saved.
    pub budget_stop: bool,
    /// The CLI said its run ended in an error (Claude Code's result
    /// `"is_error": true`, e.g. `error_max_turns` or an API error), which
    /// fails the step even when it exited with code 0.
    pub is_error: bool,
}

/// Token-count keys for prompt / input tokens, per CLI family.
const INPUT_KEYS: [&str; 4] = [
    "input_tokens",
    "prompt_tokens",
    "promptTokenCount",
    "prompt",
];
/// Claude's cache keys, beside its `input_tokens`: counted into it (Claude
/// reports them apart), and each kept on its own too.
const CACHE_WRITE_KEY: &str = "cache_creation_input_tokens";
const CACHE_READ_KEY: &str = "cache_read_input_tokens";
const CACHE_KEYS: [&str; 2] = [CACHE_WRITE_KEY, CACHE_READ_KEY];
/// Codex: cached tokens already counted in `input_tokens`.
const CACHED_INPUT_KEY: &str = "cached_input_tokens";
const OUTPUT_KEYS: [&str; 4] = [
    "output_tokens",
    "completion_tokens",
    "candidatesTokenCount",
    "candidates",
];
const COST_KEYS: [&str; 3] = ["total_cost_usd", "cost_usd", "costUSD"];
/// Claude Code's result subtype when `--max-budget-usd` stopped it.
const BUDGET_STOP: &str = "error_max_budget_usd";
/// Keys that hold the final message, in preference order.
const TEXT_KEYS: [&str; 4] = ["result", "response", "text", "message"];

/// Parse captured stdout: a JSON document, JSON lines, or plain text.
pub fn parse(stdout: &str) -> Parsed {
    let trimmed = stdout.trim();
    if let Ok(doc) = serde_json::from_str::<Value>(trimmed) {
        // Claude Code with `--verbose` prints every message of the run as one
        // JSON array: its result is the element of type "result".
        let doc = claude_result_of(&doc).cloned().unwrap_or(doc);
        // No message field: the JSON document itself is the message.
        let mut parsed = from_docs(&[doc]);
        if parsed.text.is_empty() {
            parsed.text = stdout.to_string();
        }
        return parsed;
    }
    let docs: Vec<Value> = trimmed
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .filter(Value::is_object)
        .collect();
    if docs.is_empty() {
        // One JSON document over many lines (Gemini prints it indented),
        // after or before other output: still the CLI's result.
        if let Some(doc) = embedded_doc(trimmed) {
            let mut parsed = from_docs(&[doc]);
            if parsed.text.is_empty() {
                parsed.text = stdout.to_string();
            }
            return parsed;
        }
        return Parsed {
            text: stdout.to_string(),
            ..Default::default()
        };
    }
    from_docs(&docs)
}

/// The last `{"type": "result"}` object of a JSON array (Claude Code's
/// `--output-format json --verbose`).
fn claude_result_of(doc: &Value) -> Option<&Value> {
    doc.as_array()?
        .iter()
        .rev()
        .find(|v| v.get("type").and_then(Value::as_str) == Some("result"))
}

/// The CLI's one JSON document in captured stdout: all of it, or an object
/// that starts a line and carries a result field, found among other output.
pub fn json_doc(stdout: &str) -> Option<Value> {
    let trimmed = stdout.trim();
    serde_json::from_str::<Value>(trimmed)
        .ok()
        .map(|doc| claude_result_of(&doc).cloned().unwrap_or(doc))
        .or_else(|| embedded_doc(trimmed))
}

/// The last object in `text` that starts a line and holds one of the
/// fields a CLI's result has (its message, usage, stats, session or error):
/// so a log line that happens to be JSON is not taken for it.
fn embedded_doc(text: &str) -> Option<Value> {
    const RESULT_KEYS: [&str; 7] = [
        "result",
        "response",
        "usage",
        "stats",
        "session_id",
        "error",
        "total_cost_usd",
    ];
    let starts = text
        .match_indices('{')
        .map(|(i, _)| i)
        .filter(|&i| i == 0 || text[..i].ends_with('\n'));
    let mut found = None;
    for start in starts {
        let mut stream = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Value>();
        if let Some(Ok(v @ Value::Object(_))) = stream.next() {
            if RESULT_KEYS.iter().any(|k| v.get(*k).is_some()) {
                found = Some(v);
            }
        }
    }
    found
}

fn from_docs(docs: &[Value]) -> Parsed {
    let mut usage = Usage::default();
    let mut text = None;
    for doc in docs {
        // Within one document take the first match per field (avoids
        // double counting summaries); across JSON lines, add them up.
        let (write, read) = cache_split(doc);
        usage = usage.add(Usage {
            input_tokens: find_u64(doc, &INPUT_KEYS).map(|n| n + cache_tokens(doc)),
            output_tokens: find_u64(doc, &OUTPUT_KEYS),
            cost_usd: find_f64(doc, &COST_KEYS),
            cache_write_tokens: write,
            cache_read_tokens: read.or_else(|| find_u64(doc, &[CACHED_INPUT_KEY])),
        });
        if let Some(t) = message_text(doc) {
            text = Some(t); // the last message wins
        }
    }
    let all_agents = docs.iter().rev().find_map(model_usage);
    let session_id = docs.iter().find_map(|d| {
        ["session_id", "sessionId", "thread_id"]
            .iter()
            .find_map(|k| d.get(*k).and_then(Value::as_str))
            .filter(|s| !s.is_empty())
            .map(String::from)
    });
    Parsed {
        text: text.unwrap_or_default(),
        usage,
        all_agents,
        session_id,
        denied: docs.iter().flat_map(denials).collect(),
        budget_stop: docs
            .iter()
            .any(|d| d.get("subtype").and_then(Value::as_str) == Some(BUDGET_STOP)),
        is_error: docs
            .iter()
            .any(|d| d.get("is_error").and_then(Value::as_bool) == Some(true)),
    }
}

/// Claude Code's `modelUsage` (`{"<model>": {"inputTokens", "outputTokens",
/// "cacheReadInputTokens", "cacheCreationInputTokens", "costUSD"}}`)
/// summed over its models, the cache counted into input as with `usage`.
/// Unlike `usage` (the main agent's alone) it counts the subagents too.
fn model_usage(doc: &Value) -> Option<Usage> {
    let models = doc.get("modelUsage")?.as_object()?;
    let mut total: Option<Usage> = None;
    for m in models.values().filter(|m| m.is_object()) {
        let n = |k: &str| m.get(k).and_then(Value::as_u64);
        let (read, write) = (n("cacheReadInputTokens"), n("cacheCreationInputTokens"));
        let input = n("inputTokens").map(|i| i + read.unwrap_or(0) + write.unwrap_or(0));
        let one = Usage {
            input_tokens: input,
            output_tokens: n("outputTokens"),
            cost_usd: None,
            cache_read_tokens: read,
            cache_write_tokens: write,
        };
        total = Some(total.map_or(one, |t| t.add(one)));
    }
    total.filter(|t| t.input_tokens.is_some() || t.output_tokens.is_some())
}

/// The tool calls one document says were refused for want of an approval
/// (Claude: `"permission_denials": [{"tool_name", "tool_input"}]`), as
/// `Tool(command)` — or the bare tool name when it had no command.
fn denials(doc: &Value) -> Vec<String> {
    let Some(items) = doc.get("permission_denials").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let tool = item
            .get("tool_name")
            .and_then(Value::as_str)
            .unwrap_or("tool");
        let input = item.get("tool_input");
        let arg = ["command", "file_path", "url", "pattern"]
            .iter()
            .find_map(|k| input.and_then(|i| i.get(*k)).and_then(Value::as_str));
        let line = match arg {
            Some(a) => format!("{tool}({a})"),
            None => tool.to_string(),
        };
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

/// Depth-first search for the first numeric value under any of `keys`.
fn find_u64(v: &Value, keys: &[&str]) -> Option<u64> {
    match v {
        Value::Object(map) => {
            for k in keys {
                if let Some(n) = map.get(*k).and_then(Value::as_u64) {
                    return Some(n);
                }
            }
            map.values().find_map(|child| find_u64(child, keys))
        }
        Value::Array(items) => items.iter().find_map(|child| find_u64(child, keys)),
        _ => None,
    }
}

fn find_f64(v: &Value, keys: &[&str]) -> Option<f64> {
    match v {
        Value::Object(map) => {
            for k in keys {
                if let Some(n) = map.get(*k).and_then(Value::as_f64) {
                    return Some(n);
                }
            }
            map.values().find_map(|child| find_f64(child, keys))
        }
        Value::Array(items) => items.iter().find_map(|child| find_f64(child, keys)),
        _ => None,
    }
}

/// Cache token counts living next to the first `input_tokens` found.
fn cache_tokens(v: &Value) -> u64 {
    match v {
        Value::Object(map) if map.contains_key("input_tokens") => CACHE_KEYS
            .iter()
            .filter_map(|k| map.get(*k).and_then(Value::as_u64))
            .sum(),
        Value::Object(map) => map.values().map(cache_tokens).find(|n| *n > 0).unwrap_or(0),
        _ => 0,
    }
}

/// Claude's cache write and read counts next to the first `input_tokens`
/// found (`None` where the CLI doesn't report them).
fn cache_split(v: &Value) -> (Option<u64>, Option<u64>) {
    match v {
        Value::Object(map) if map.contains_key("input_tokens") => (
            map.get(CACHE_WRITE_KEY).and_then(Value::as_u64),
            map.get(CACHE_READ_KEY).and_then(Value::as_u64),
        ),
        Value::Object(map) => map
            .values()
            .map(cache_split)
            .find(|(w, r)| w.is_some() || r.is_some())
            .unwrap_or_default(),
        _ => (None, None),
    }
}

/// The final message in one document: a top-level text field, or an
/// agent-message item (Codex JSON lines).
fn message_text(doc: &Value) -> Option<String> {
    let map = doc.as_object()?;
    for k in TEXT_KEYS {
        if let Some(s) = map.get(k).and_then(Value::as_str) {
            return Some(with_earlier_results(map, s));
        }
    }
    let item = map.get("item")?.as_object()?;
    let kind = item.get("type").and_then(Value::as_str).unwrap_or("");
    if kind.contains("message") {
        return item.get("text").and_then(Value::as_str).map(str::to_string);
    }
    None
}

/// Claude Code's `result` holds only the last turn's text when work in the
/// background (a subagent) started another turn; the earlier turns' text is
/// in `earlier_results`. All of it is the agent's reply, in order, so an
/// `AUTO_FAILED` line or a findings block in an earlier turn is not missed.
fn with_earlier_results(map: &serde_json::Map<String, Value>, last: &str) -> String {
    let Some(earlier) = map.get("earlier_results").and_then(Value::as_array) else {
        return last.to_string();
    };
    let mut parts: Vec<&str> = earlier
        .iter()
        .filter_map(|e| {
            e.as_str().or_else(|| {
                ["result", "text"]
                    .iter()
                    .find_map(|k| e.get(*k).and_then(Value::as_str))
            })
        })
        .filter(|t| !t.trim().is_empty())
        .collect();
    parts.push(last);
    parts.join("\n\n")
}

/// The first JSON object embedded in free text (agents often wrap JSON in
/// prose or ```json fences). Tries each `{` until one parses.
pub fn find_json_object(text: &str) -> Option<Value> {
    for (start, _) in text.match_indices('{') {
        let tail = &text[start..];
        let mut stream = serde_json::Deserializer::from_str(tail).into_iter::<Value>();
        if let Some(Ok(v @ Value::Object(_))) = stream.next() {
            return Some(v);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_denials_are_kept() {
        let out = r#"{"type":"result","subtype":"success","result":"Done.","session_id":"s1",
            "permission_denials":[
              {"tool_name":"Bash","tool_use_id":"t1","tool_input":{"command":"python3 -I gen.py","description":"x"}},
              {"tool_name":"Bash","tool_use_id":"t2","tool_input":{"command":"python3 -I gen.py"}},
              {"tool_name":"WebFetch","tool_use_id":"t3","tool_input":{"url":"https://example.com"}},
              {"tool_name":"Mystery","tool_use_id":"t4","tool_input":{}}]}"#;
        let p = parse(out);
        assert_eq!(
            p.denied,
            [
                "Bash(python3 -I gen.py)",
                "WebFetch(https://example.com)",
                "Mystery"
            ]
        );
        assert!(parse(r#"{"result":"ok","permission_denials":[]}"#)
            .denied
            .is_empty());
        assert!(parse("plain text").denied.is_empty());
    }

    #[test]
    fn claude_result_object() {
        let out = r#"{"type":"result","result":"Done.","total_cost_usd":0.0123,
            "usage":{"input_tokens":10,"cache_read_input_tokens":90,"output_tokens":42},
            "modelUsage":{"claude-x":{"inputTokens":999,"outputTokens":999,"costUSD":9.9}}}"#;
        let p = parse(out);
        assert_eq!(p.text, "Done.");
        assert_eq!(p.usage.input_tokens, Some(100));
        assert_eq!(p.usage.output_tokens, Some(42));
        assert_eq!(p.usage.cost_usd, Some(0.0123));
        assert_eq!(p.usage.cache_read_tokens, Some(90));
        assert_eq!(p.usage.cache_write_tokens, None);
        // `usage` is the main agent's alone; `modelUsage` counts every
        // agent (its subagents too), kept apart for the step to take its
        // share. Its cost is not read: `total_cost_usd` is the cost.
        let all = p.all_agents.unwrap();
        assert_eq!(all.input_tokens, Some(999));
        assert_eq!(all.output_tokens, Some(999));
        assert_eq!(all.cost_usd, None);
        let p = parse(
            r#"{"result":"ok","usage":{"input_tokens":3,"cache_creation_input_tokens":4000,"cache_read_input_tokens":9000,"output_tokens":5}}"#,
        );
        assert_eq!(p.usage.input_tokens, Some(13003));
        assert_eq!(p.usage.cache_write_tokens, Some(4000));
        assert_eq!(p.usage.cache_read_tokens, Some(9000));
    }

    #[test]
    fn subagent_tokens_are_read_from_model_usage() {
        // Claude Code 2.1.353, trimmed (a run that started five subagents):
        // `usage` 375,382 in / 3,642 out is the main agent's alone.
        let out = r#"{"type":"result","subtype":"success","is_error":false,
            "session_id":"aa47f080-1461-48de-bef4-18749bb61373","total_cost_usd":0.014348654999999997,
            "usage":{"input_tokens":42,"cache_creation_input_tokens":23159,"cache_read_input_tokens":352181,
              "output_tokens":3642,"output_tokens_details":{"thinking_tokens":61},
              "iterations":[{"input_tokens":2,"output_tokens":293,"cache_read_input_tokens":22605,
                "cache_creation_input_tokens":554,"type":"message"}]},
            "modelUsage":{"claude-haiku-5-5":{"inputTokens":72,"outputTokens":7100,
              "cacheReadInputTokens":501408,"cacheCreationInputTokens":46219,"webSearchRequests":0,
              "costUSD":0.014348654999999997,"contextWindow":1000000,"maxOutputTokens":128000}},
            "subagent_stats":{"spawned":5,"completed":5},
            "result":"All six tickets are triaged."}"#;
        let p = parse(out);
        assert_eq!(p.usage.input_tokens, Some(375_382));
        assert_eq!(p.usage.output_tokens, Some(3_642));
        let all = p.all_agents.unwrap();
        assert_eq!(all.input_tokens, Some(547_699));
        assert_eq!(all.output_tokens, Some(7_100));
        assert_eq!(all.cache_read_tokens, Some(501_408));
        assert_eq!(all.cache_write_tokens, Some(46_219));
        // Several models are added up.
        let p = parse(
            r#"{"result":"ok","usage":{"input_tokens":1,"output_tokens":1},"modelUsage":{
              "a":{"inputTokens":10,"outputTokens":5,"cacheReadInputTokens":100},
              "b":{"inputTokens":1,"outputTokens":2,"cacheCreationInputTokens":7}}}"#,
        );
        let all = p.all_agents.unwrap();
        assert_eq!(all.input_tokens, Some(118));
        assert_eq!(all.output_tokens, Some(7));
        assert_eq!(all.cache_read_tokens, Some(100));
        assert_eq!(all.cache_write_tokens, Some(7));
        // Other agents report none.
        assert!(parse(r#"{"response":"Hi","stats":{}}"#)
            .all_agents
            .is_none());
    }

    #[test]
    fn earlier_turns_are_part_of_the_reply() {
        // Background work (a subagent) started another turn: `result` holds
        // the last turn's text, the earlier ones are in `earlier_results`.
        let out = r#"{"type":"result","result":"Final summary.",
            "earlier_results":["Started two helpers.\nAUTO_FAILED: tests missing",{"result":"More."}]}"#;
        let p = parse(out);
        assert_eq!(
            p.text,
            "Started two helpers.\nAUTO_FAILED: tests missing\n\nMore.\n\nFinal summary."
        );
        assert_eq!(
            parse(r#"{"result":"Only.","earlier_results":[]}"#).text,
            "Only."
        );
    }

    #[test]
    fn a_verbose_json_array_is_read_for_its_result() {
        // `claude -p --output-format json --verbose` prints every message.
        let out = r#"[{"type":"system","subtype":"init","session_id":"s9"},
            {"type":"assistant","message":{"content":[{"type":"text","text":"Working"}],
              "usage":{"input_tokens":5000,"output_tokens":900}}},
            {"type":"result","subtype":"error_max_turns","is_error":true,"session_id":"s9",
              "result":"Stopped.","total_cost_usd":0.02,
              "usage":{"input_tokens":10,"cache_read_input_tokens":90,"output_tokens":4},
              "permission_denials":[{"tool_name":"Bash","tool_input":{"command":"rm x"}}]}]"#;
        let p = parse(out);
        assert_eq!(p.text, "Stopped.");
        assert!(p.is_error);
        assert_eq!(p.session_id.as_deref(), Some("s9"));
        assert_eq!(p.usage.input_tokens, Some(100));
        assert_eq!(p.usage.output_tokens, Some(4));
        assert_eq!(p.usage.cost_usd, Some(0.02));
        assert_eq!(p.denied, ["Bash(rm x)"]);
        assert_eq!(json_doc(out).unwrap()["result"], "Stopped.");
        // An array without a result is still kept as text.
        assert_eq!(parse("[1, 2]").text, "[1, 2]");
    }

    #[test]
    fn a_stop_at_the_cost_cap_is_recognised() {
        // As Claude Code 2.1.319 prints it (exit code 1).
        let out = r#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,
            "total_cost_usd":0.0012,"session_id":"c39","errors":["Reached maximum budget ($0.0001)"]}"#;
        let p = parse(out);
        assert!(p.budget_stop);
        assert_eq!(p.session_id.as_deref(), Some("c39"));
        assert_eq!(p.usage.cost_usd, Some(0.0012));
        assert!(!parse(r#"{"type":"result","subtype":"success","result":"ok"}"#).budget_stop);
    }

    #[test]
    fn an_error_result_is_marked() {
        let p = parse(
            r#"{"type":"result","subtype":"error_max_turns","is_error":true,"session_id":"s"}"#,
        );
        assert!(p.is_error);
        assert!(!parse(r#"{"type":"result","is_error":false,"result":"ok"}"#).is_error);
        assert!(!parse("plain").is_error);
    }

    #[test]
    fn a_json_document_after_other_output_is_still_read() {
        let out =
            "warning: something\n{\n  \"response\": \"Hi\",\n  \"stats\": {\"models\": {}}\n}\n";
        let p = parse(out);
        assert_eq!(p.text, "Hi");
        // A log line that is JSON but no result is not taken for one.
        let p = parse("{\"level\": \"info\"} starting\nplain answer\n");
        assert!(p.text.contains("plain answer"));
        assert!(json_doc("no json here").is_none());
    }

    #[test]
    fn gemini_stats_object() {
        let out = r#"{"response":"Hi","stats":{"models":{"gemini-pro":{"tokens":{"prompt":120,"candidates":30,"total":150}}}}}"#;
        let p = parse(out);
        assert_eq!(p.text, "Hi");
        assert_eq!(p.usage.input_tokens, Some(120));
        assert_eq!(p.usage.output_tokens, Some(30));
        assert_eq!(p.usage.cost_usd, None);
    }

    #[test]
    fn codex_json_lines() {
        let out = "{\"type\":\"thread.started\"}\n\
                   {\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"All set\"}}\n\
                   {\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":200,\"cached_input_tokens\":150,\"output_tokens\":50}}\n";
        let p = parse(out);
        assert_eq!(p.text, "All set");
        assert_eq!(
            p.usage.input_tokens,
            Some(200),
            "Codex counts cached tokens in its input"
        );
        assert_eq!(p.usage.cache_read_tokens, Some(150));
        assert_eq!(p.usage.output_tokens, Some(50));
    }

    #[test]
    fn finds_json_in_prose() {
        let v = find_json_object("Sure! ```json\n{\"a\": {\"b\": 1}}\n``` done").unwrap();
        assert_eq!(v["a"]["b"], 1);
        assert!(find_json_object("no json {here").is_none());
    }

    #[test]
    fn json_without_message_field_is_the_message() {
        let p = parse(r#"{"flow": {"name": "x"}}"#);
        assert!(p.text.contains("\"flow\""));
    }

    #[test]
    fn plain_text_passes_through() {
        let p = parse("just words\n");
        assert_eq!(p.text, "just words\n");
        assert!(p.usage.is_empty());
    }
}
