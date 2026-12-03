//! A folder named in `dirs` (flows, chains, chain links) or on the command
//! line (`--dir`, `--read-dir`): a plain path the agent may read and write,
//! or `{"path": "…", "read_only": true}`, a folder it may only read.
//!
//! Plain folders are written back as plain strings, so flows, run records
//! and chain links from before read-only folders existed look the same.

use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirSpec {
    /// As written: may hold `{{placeholders}}` or `~`, and be relative.
    pub path: String,
    /// The agent may read the folder but must not change anything in it.
    pub read_only: bool,
}

impl DirSpec {
    pub fn read_write(path: impl Into<String>) -> DirSpec {
        DirSpec {
            path: path.into(),
            read_only: false,
        }
    }

    pub fn read_only(path: impl Into<String>) -> DirSpec {
        DirSpec {
            path: path.into(),
            read_only: true,
        }
    }
}

/// `--dir` folders followed by `--read-dir` folders.
pub fn from_flags(dirs: &[String], read_dirs: &[String]) -> Vec<DirSpec> {
    dirs.iter()
        .map(DirSpec::read_write)
        .chain(read_dirs.iter().map(DirSpec::read_only))
        .collect()
}

/// Add `spec` to `list` unless it is there already. The same folder named
/// both ways stays read-only: the stricter of the two wins.
pub fn merge(list: &mut Vec<DirSpec>, spec: &DirSpec) {
    match list.iter_mut().find(|d| d.path == spec.path) {
        Some(d) => d.read_only |= spec.read_only,
        None => list.push(spec.clone()),
    }
}

impl fmt::Display for DirSpec {
    /// `logs`, or `data (read-only)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.read_only {
            write!(f, "{} (read-only)", self.path)
        } else {
            f.write_str(&self.path)
        }
    }
}

impl Serialize for DirSpec {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.read_only {
            serde_json::json!({ "path": self.path, "read_only": true }).serialize(s)
        } else {
            s.serialize_str(&self.path)
        }
    }
}

impl<'de> Deserialize<'de> for DirSpec {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<DirSpec, D::Error> {
        const SHAPE: &str =
            "a \"dirs\" entry is a folder path or {\"path\": \"…\", \"read_only\": true}";
        match Value::deserialize(d)? {
            Value::String(path) => Ok(DirSpec::read_write(path)),
            Value::Object(map) => {
                let mut spec = DirSpec::default();
                let mut has_path = false;
                for (key, value) in map {
                    match (key.as_str(), value) {
                        ("path", Value::String(p)) => {
                            spec.path = p;
                            has_path = true;
                        }
                        ("read_only" | "readonly", Value::Bool(b)) => spec.read_only = b,
                        ("path" | "read_only" | "readonly", _) => {
                            return Err(D::Error::custom(format!(
                                "\"{key}\" has the wrong type: {SHAPE}"
                            )))
                        }
                        _ => {
                            return Err(D::Error::custom(format!(
                                "unknown key \"{key}\" in a \"dirs\" entry: {SHAPE}"
                            )))
                        }
                    }
                }
                if !has_path {
                    return Err(D::Error::custom(format!("missing \"path\": {SHAPE}")));
                }
                Ok(spec)
            }
            _ => Err(D::Error::custom(SHAPE)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_strings_and_objects_round_trip() {
        let dirs: Vec<DirSpec> = serde_json::from_str(
            r#"["../logs", {"path": "/data", "read_only": true}, {"path": "x"}]"#,
        )
        .unwrap();
        assert_eq!(
            dirs,
            [
                DirSpec::read_write("../logs"),
                DirSpec::read_only("/data"),
                DirSpec::read_write("x"),
            ]
        );
        // Plain folders stay plain strings (older versions read them).
        assert_eq!(
            serde_json::to_string(&dirs).unwrap(),
            r#"["../logs",{"path":"/data","read_only":true},"x"]"#
        );
        assert_eq!(dirs[1].to_string(), "/data (read-only)");
    }

    #[test]
    fn mistakes_are_named() {
        let err = |json: &str| {
            serde_json::from_str::<DirSpec>(json)
                .unwrap_err()
                .to_string()
        };
        assert!(err(r#"{"path": "a", "read-only": true}"#).contains("unknown key \"read-only\""));
        assert!(err(r#"{"read_only": true}"#).contains("missing \"path\""));
        assert!(err(r#"{"path": "a", "read_only": "yes"}"#).contains("wrong type"));
        assert!(err("3").contains("folder path"));
    }

    #[test]
    fn read_only_wins_when_merged() {
        let mut list = from_flags(&["a".into()], &["b".into()]);
        merge(&mut list, &DirSpec::read_only("a"));
        merge(&mut list, &DirSpec::read_write("b"));
        merge(&mut list, &DirSpec::read_write("c"));
        assert_eq!(
            list,
            [
                DirSpec::read_only("a"),
                DirSpec::read_only("b"),
                DirSpec::read_write("c")
            ]
        );
    }
}
