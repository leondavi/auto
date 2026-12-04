//! The short header that says what an auto JSON file is:
//! `"auto": "flow/1"` for a flow, `"auto": "kat/1"` for a KAT packet.
//!
//! - **A header decides**, wherever the file lives: a KAT packet that ends
//!   up in a flows folder is not mistaken for a (broken) flow.
//! - **No header:** a `.json` file in a flows folder is a flow, as before
//!   0.3.0, so every existing flow keeps working unchanged.
//! - **A newer version** (`flow/2`) is refused with a clear message instead
//!   of being half-understood.

use serde_json::Value;

/// The header key.
pub const KEY: &str = "auto";
/// What auto writes into new flow files.
pub const FLOW: &str = "flow/1";
/// What a KAT packet file carries.
pub const KAT: &str = "kat/1";

/// What a file's header says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// No header: decided by the folder (a flows folder means a flow).
    Unmarked,
    Flow,
    Kat,
    /// A header auto can't read: a newer version, or something else.
    Unknown(String),
}

/// Read the header of a parsed JSON document.
pub fn kind(doc: &Value) -> Kind {
    match doc.get(KEY) {
        None => Kind::Unmarked,
        Some(Value::String(s)) => of(s),
        Some(other) => Kind::Unknown(other.to_string()),
    }
}

/// Read a header value (`"flow/1"`, `"kat/1"`).
pub fn of(header: &str) -> Kind {
    match header {
        FLOW => Kind::Flow,
        KAT => Kind::Kat,
        other => Kind::Unknown(other.to_string()),
    }
}

/// The header of a JSON file on disk (`Unmarked` when it can't be read).
pub fn file_kind(path: &std::path::Path) -> Kind {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .map_or(Kind::Unmarked, |doc| kind(&doc))
}

/// Is this file a KAT packet (any `kat/` version)? Kept out of flow
/// listings, even when it is from a newer auto.
pub fn is_kat_file(path: &std::path::Path) -> bool {
    match file_kind(path) {
        Kind::Kat => true,
        Kind::Unknown(h) => h.starts_with("kat/"),
        _ => false,
    }
}

/// Why a header can't be read, worded for `auto list`.
pub fn unknown_message(header: &str) -> String {
    let newer = ["flow/", "kat/"]
        .iter()
        .any(|p| header.starts_with(p) && header != FLOW && header != KAT);
    if newer {
        format!(
            "this file says \"auto\": \"{header}\" — it was made by a newer version of auto; update auto to use it"
        )
    } else {
        format!(
            "unknown file header \"auto\": \"{header}\" — a flow has \"auto\": \"{FLOW}\" (or no header at all)"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn headers_decide_and_missing_means_unmarked() {
        assert_eq!(kind(&json!({"description": "x"})), Kind::Unmarked);
        assert_eq!(kind(&json!({"auto": "flow/1"})), Kind::Flow);
        assert_eq!(kind(&json!({"auto": "kat/1"})), Kind::Kat);
        assert_eq!(
            kind(&json!({"auto": "flow/2"})),
            Kind::Unknown("flow/2".into())
        );
        assert!(matches!(kind(&json!({"auto": 1})), Kind::Unknown(_)));
    }

    #[test]
    fn a_newer_version_says_so() {
        assert!(unknown_message("flow/2").contains("newer version"));
        assert!(unknown_message("recipe").contains("unknown file header"));
    }
}
