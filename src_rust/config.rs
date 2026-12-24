//! Configuration: where auto keeps its flows, prompts and skills, which
//! agent brand runs them, and per-brand overrides.
//!
//! The config lives in `auto.config.json` inside the *auto home* (the repo
//! directory by default). Every field has a sensible default, so a missing or
//! partial file is never an error — `auto config reset` simply writes the
//! defaults back out.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer, Serialize};

/// File name of the configuration inside the auto home.
pub const CONFIG_FILE: &str = "auto.config.json";

/// Environment variable that pins the auto home explicitly.
pub const HOME_ENV: &str = "AUTO_HOME";

/// How much freedom the agent gets while running a flow headlessly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Autonomy {
    /// Read-only / plan mode: the agent may look but not touch.
    Plan,
    /// The agent may edit files but must ask before running commands.
    #[default]
    Edits,
    /// The agent may edit files and run any tool without asking.
    Full,
}

impl Autonomy {
    pub const ALL: [Autonomy; 3] = [Autonomy::Plan, Autonomy::Edits, Autonomy::Full];

    pub fn label(self) -> &'static str {
        match self {
            Autonomy::Plan => "plan",
            Autonomy::Edits => "edits",
            Autonomy::Full => "full",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Autonomy::Plan => "read-only, no changes",
            Autonomy::Edits => "may edit files",
            Autonomy::Full => "may edit files and run any tool",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|a| a.label().eq_ignore_ascii_case(s))
    }
}

/// Per-brand overrides. Every field is optional; empty means "brand default".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrandSettings {
    /// Explicit binary path or name (otherwise the brand's default name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
    /// Model passed with the brand's model flag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Extra arguments appended to every invocation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
}

/// A user-defined brand driven purely by an argument template. This is how
/// auto supports *any* agent CLI without code changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomBrand {
    /// Identifier used with `--brand` and `default_brand`.
    pub id: String,
    /// Binary name or path.
    pub binary: String,
    /// Argument template. Placeholders: `{prompt}`, `{system}`, `{model}`,
    /// `{full_prompt}` (system + prompt). Arguments containing `{model}` are
    /// dropped when no model is configured.
    pub args: Vec<String>,
    /// Arguments used to query the version during `--scan`.
    #[serde(default = "default_version_args")]
    pub version_args: Vec<String>,
}

fn default_version_args() -> Vec<String> {
    vec!["--version".into()]
}

/// The three kinds of content directories auto searches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirKind {
    Flows,
    Prompts,
    Skills,
}

impl DirKind {
    pub const ALL: [DirKind; 3] = [DirKind::Flows, DirKind::Prompts, DirKind::Skills];

    /// Setting key, e.g. `flows_dirs`.
    pub fn key(self) -> &'static str {
        match self {
            DirKind::Flows => "flows_dirs",
            DirKind::Prompts => "prompts_dirs",
            DirKind::Skills => "skills_dirs",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            DirKind::Flows => "Flows",
            DirKind::Prompts => "Prompts",
            DirKind::Skills => "Skills",
        }
    }

    pub fn from_key(key: &str) -> Option<DirKind> {
        DirKind::ALL.into_iter().find(|k| k.key() == key)
    }
}

/// The full configuration document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Folders holding flow JSON files, searched in order; when two folders
    /// define the same name, the earlier one wins. Relative paths resolve
    /// against the auto home. A single string is accepted too.
    #[serde(alias = "flows_dir", deserialize_with = "one_or_many")]
    pub flows_dirs: Vec<String>,
    /// Folders holding prompt files.
    #[serde(alias = "prompts_dir", deserialize_with = "one_or_many")]
    pub prompts_dirs: Vec<String>,
    /// Folders holding skills.
    #[serde(alias = "skills_dir", deserialize_with = "one_or_many")]
    pub skills_dirs: Vec<String>,
    /// Brand used when neither the flow nor `--brand` names one.
    pub default_brand: String,
    /// Default autonomy for headless runs.
    pub autonomy: Autonomy,
    /// Per-brand overrides keyed by brand id.
    pub brands: BTreeMap<String, BrandSettings>,
    /// Additional template-driven brands.
    pub custom_brands: Vec<CustomBrand>,
    /// Enable mouse control in the UI (turn off to select text natively).
    pub mouse: bool,
    /// When this home isn't `~/.auto`, also search `~/.auto`'s folders
    /// (after this home's own), so personal flows stay available inside
    /// repositories that carry their own.
    pub include_user_home: bool,
}

/// Accept either `"dir"` or `["dir", ...]`.
fn one_or_many<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(d)? {
        OneOrMany::One(s) => vec![s],
        OneOrMany::Many(v) => v,
    })
}

impl Default for Config {
    fn default() -> Self {
        Config {
            flows_dirs: vec!["flows".into()],
            prompts_dirs: vec!["prompts".into()],
            skills_dirs: vec!["skills".into()],
            default_brand: "claude".into(),
            autonomy: Autonomy::Edits,
            brands: BTreeMap::new(),
            custom_brands: Vec::new(),
            mouse: true,
            include_user_home: true,
        }
    }
}

impl Config {
    /// Settings for `brand`, falling back to an empty default. The id is
    /// matched ignoring case, so settings saved as `brands.Claude` (by an
    /// older auto, or by hand) still reach `claude`.
    pub fn brand(&self, brand: &str) -> BrandSettings {
        self.brands
            .get(brand)
            .or_else(|| {
                self.brands
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(brand))
                    .map(|(_, v)| v)
            })
            .cloned()
            .unwrap_or_default()
    }

    /// Mutable settings for `brand`, inserting an empty entry if needed.
    pub fn brand_mut(&mut self, brand: &str) -> &mut BrandSettings {
        self.brands.entry(brand.to_string()).or_default()
    }

    /// The configured folders of one kind.
    pub fn dirs(&self, kind: DirKind) -> &Vec<String> {
        match kind {
            DirKind::Flows => &self.flows_dirs,
            DirKind::Prompts => &self.prompts_dirs,
            DirKind::Skills => &self.skills_dirs,
        }
    }

    pub fn dirs_mut(&mut self, kind: DirKind) -> &mut Vec<String> {
        match kind {
            DirKind::Flows => &mut self.flows_dirs,
            DirKind::Prompts => &mut self.prompts_dirs,
            DirKind::Skills => &mut self.skills_dirs,
        }
    }

    /// Drop brand entries that carry no overrides, keeping the file tidy.
    pub fn prune(&mut self) {
        self.brands.retain(|_, s| *s != BrandSettings::default());
    }
}

/// Every top-level key of `auto.config.json` (aliases included).
const CONFIG_KEYS: &[&str] = &[
    "flows_dirs",
    "flows_dir",
    "prompts_dirs",
    "prompts_dir",
    "skills_dirs",
    "skills_dir",
    "default_brand",
    "autonomy",
    "brands",
    "custom_brands",
    "mouse",
    "include_user_home",
];

/// Every key of one `brands.<id>` entry.
const BRAND_KEYS: &[&str] = &["binary", "model", "extra_args"];

/// One warning per key of the config file `text` that auto doesn't know,
/// with the nearest known key, as flows get: a misspelt `"default_brnad"`
/// would otherwise be ignored without a word.
pub fn key_warnings(text: &str) -> Vec<String> {
    let Ok(serde_json::Value::Object(doc)) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let warn = |key: &str, shown: &str, known: &[&str]| {
        let hint = crate::catalog::closest(key, known)
            .map(|near| format!(" (did you mean \"{near}\"?)"))
            .unwrap_or_default();
        format!("{CONFIG_FILE} has a key auto doesn't know, \"{shown}\"{hint}: it is ignored")
    };
    let mut out: Vec<String> = doc
        .keys()
        .filter(|k| !CONFIG_KEYS.contains(&k.as_str()))
        .map(|k| warn(k, k, CONFIG_KEYS))
        .collect();
    if let Some(serde_json::Value::Object(brands)) = doc.get("brands") {
        for (id, settings) in brands {
            let Some(settings) = settings.as_object() else {
                continue;
            };
            for k in settings
                .keys()
                .filter(|k| !BRAND_KEYS.contains(&k.as_str()))
            {
                out.push(warn(k, &format!("brands.{id}.{k}"), BRAND_KEYS));
            }
        }
    }
    out
}

/// A loaded configuration together with the home directory it belongs to.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub home: PathBuf,
    pub config: Config,
}

impl Workspace {
    /// Locate the auto home and load its config (defaults if absent).
    pub fn load(explicit_home: Option<&Path>) -> Result<Self> {
        let home = resolve_home(explicit_home);
        let path = home.join(CONFIG_FILE);
        let config: Config = if path.is_file() {
            let raw =
                fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
            serde_json::from_str(&raw).with_context(|| format!("parsing {}", path.display()))?
        } else {
            Config::default()
        };
        crate::brands::custom::validate(&config.custom_brands)
            .with_context(|| format!("checking {}", path.display()))?;
        Ok(Workspace { home, config })
    }

    /// Like [`Workspace::load`], but a config file that cannot be parsed
    /// yields the defaults plus the error — so `auto config reset` and the
    /// UI can repair a broken file instead of refusing to start.
    pub fn load_or_defaults(explicit_home: Option<&Path>) -> (Self, Option<anyhow::Error>) {
        match Workspace::load(explicit_home) {
            Ok(ws) => (ws, None),
            Err(e) => {
                let home = resolve_home(explicit_home);
                (
                    Workspace {
                        home,
                        config: Config::default(),
                    },
                    Some(e),
                )
            }
        }
    }

    pub fn config_path(&self) -> PathBuf {
        self.home.join(CONFIG_FILE)
    }

    /// Persist the current config as pretty JSON. Written to a temporary
    /// file and renamed over the old one, so a crash or a full disk never
    /// leaves half a file (which would stop every command until reset).
    pub fn save(&mut self) -> Result<()> {
        self.config.prune();
        let json = serde_json::to_string_pretty(&self.config)?;
        let path = self.config_path();
        write_replacing(&path, &(json + "\n"))
            .with_context(|| format!("writing {}", path.display()))
    }

    /// Restore every setting to its default value and persist it.
    pub fn reset(&mut self) -> Result<()> {
        self.config = Config::default();
        self.save()
    }

    /// Every folder of `kind`, resolved, in search order: this home's own
    /// folders, then (if enabled) the per-user home's.
    pub fn dirs(&self, kind: DirKind) -> Vec<PathBuf> {
        // Tests never see the real per-user home: its flows would change
        // their results (the layering itself is tested with a fake one).
        let user = if cfg!(test) { None } else { user_home() };
        self.dirs_layered(kind, user.as_deref())
    }

    pub(crate) fn dirs_layered(&self, kind: DirKind, user: Option<&Path>) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self
            .config
            .dirs(kind)
            .iter()
            .map(|d| self.resolve(d))
            .collect();
        let Some(user) =
            user.filter(|u| self.config.include_user_home && *u != self.home && u.is_dir())
        else {
            return out;
        };
        // The user home's own config decides its folders (no further layering).
        let user_config = fs::read_to_string(user.join(CONFIG_FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Config>(&t).ok())
            .unwrap_or_default();
        let user_ws = Workspace {
            home: user.to_path_buf(),
            config: user_config,
        };
        for d in user_ws.config.dirs(kind) {
            let p = user_ws.resolve(d);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// The first folder of `kind` — where `auto init` writes starters.
    pub fn primary_dir(&self, kind: DirKind) -> PathBuf {
        self.dirs(kind)
            .into_iter()
            .next()
            .unwrap_or_else(|| self.home.join(kind.title().to_lowercase()))
    }

    /// The form to store for a folder the user picked: relative to the auto
    /// home when inside it, `~/…` when inside the user's home, else absolute.
    pub fn storable(&self, dir: &Path) -> String {
        if let Ok(rel) = dir.strip_prefix(&self.home) {
            if rel.as_os_str().is_empty() {
                return ".".into();
            }
            return rel.to_string_lossy().replace('\\', "/");
        }
        if let Some(home) = user_dir() {
            if let Ok(rel) = dir.strip_prefix(&home) {
                return format!("~/{}", rel.to_string_lossy().replace('\\', "/"));
            }
        }
        dir.display().to_string()
    }

    /// Resolve a possibly relative, possibly `~`-prefixed path against home.
    pub fn resolve(&self, raw: &str) -> PathBuf {
        let expanded = expand_tilde(raw);
        if expanded.is_absolute() {
            expanded
        } else {
            self.home.join(expanded)
        }
    }
}

/// Replace `path` with `text` atomically: a temporary file beside it, made
/// durable, then renamed over it. A link (a config kept in a dotfiles
/// repository, say) is followed, so the file it points to is replaced and
/// the link stays; the file keeps its permissions.
fn write_replacing(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let path = if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::canonicalize(path)?
    } else {
        path.to_path_buf()
    };
    let name = path.file_name().map_or_else(
        || CONFIG_FILE.to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let written = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        if let Ok(meta) = fs::metadata(&path) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        // Windows: the rename fails while a reader has the file open.
        let mut renamed = fs::rename(&tmp, &path);
        for _ in 0..4 {
            if renamed.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            renamed = fs::rename(&tmp, &path);
        }
        renamed
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// The settings to save when `mine` was edited from `base` (as loaded)
/// while `disk` may have changed meanwhile (`auto config set` in another
/// terminal): what changed here, over what is on disk now. Brands are
/// merged one by one.
pub fn merge_changes(disk: &Config, base: &Config, mine: &Config) -> Config {
    use serde_json::Value;
    let as_map = |c: &Config| match serde_json::to_value(c) {
        Ok(Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    let (base_m, mine_m) = (as_map(base), as_map(mine));
    let mut out = as_map(disk);
    for (key, value) in &mine_m {
        let before = base_m.get(key);
        if before == Some(value) {
            continue;
        }
        match (key.as_str(), before, value, out.get_mut(key)) {
            ("brands", Some(Value::Object(b)), Value::Object(m), Some(Value::Object(d))) => {
                for (id, v) in m {
                    if b.get(id) != Some(v) {
                        d.insert(id.clone(), v.clone());
                    }
                }
                for id in b.keys().filter(|id| !m.contains_key(*id)) {
                    d.remove(id);
                }
            }
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    serde_json::from_value(Value::Object(out)).unwrap_or_else(|_| mine.clone())
}

/// The user's home directory: `HOME`, or on Windows `USERPROFILE`, which
/// is where OpenSSH, the AWS CLI and Node-based agents (Claude Code) keep
/// their files there, whatever `HOME` says (Cygwin, MSYS or a `H:\` home
/// drive set it to another folder). Each falls back to the other; an empty
/// value counts as unset.
pub fn user_dir() -> Option<PathBuf> {
    user_dir_from(cfg!(windows), |k| std::env::var_os(k))
}

/// [`user_dir`] with the platform and environment given (tests).
pub(crate) fn user_dir_from(
    windows: bool,
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let get = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if windows {
        get("USERPROFILE").or_else(|| get("HOME"))
    } else {
        get("HOME").or_else(|| get("USERPROFILE"))
    }
}

/// The per-user auto home.
///
/// - macOS / Linux: `~/.auto` (created on first use; the UI asks first).
/// - Windows: the folder the user picked on the UI's first launch,
///   remembered in `%APPDATA%\auto\home.txt`. If they chose to keep using
///   the repo folder instead, there is none. An existing
///   `%USERPROFILE%\.auto` from earlier versions is still used.
pub fn user_home() -> Option<PathBuf> {
    if cfg!(windows) {
        return match home_choice() {
            Some(HomeChoice::Folder(dir)) => Some(dir),
            Some(HomeChoice::Repo) => None,
            None => default_user_home().filter(|d| d.is_dir()),
        };
    }
    default_user_home()
}

/// `~/.auto` (`%USERPROFILE%\.auto` on Windows): where a personal home goes
/// unless the user picks another folder.
pub fn default_user_home() -> Option<PathBuf> {
    user_dir().map(|h| h.join(".auto"))
}

/// What a Windows user chose on first launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeChoice {
    /// Keep flows in this personal folder.
    Folder(PathBuf),
    /// No personal folder: use the repo (or current) folder only.
    Repo,
}

const REPO_CHOICE: &str = "repo";

/// Where the Windows choice is remembered (`%APPDATA%\auto\home.txt`).
fn home_choice_file() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|a| PathBuf::from(a).join("auto").join("home.txt"))
}

fn parse_home_choice(text: &str) -> Option<HomeChoice> {
    match text.trim() {
        "" => None,
        REPO_CHOICE => Some(HomeChoice::Repo),
        dir => Some(HomeChoice::Folder(PathBuf::from(dir))),
    }
}

/// The remembered choice (Windows only; `None` = never asked).
pub fn home_choice() -> Option<HomeChoice> {
    let file = home_choice_file()?;
    parse_home_choice(&fs::read_to_string(file).ok()?)
}

/// Remember the user's choice so the UI doesn't ask again (Windows only).
pub fn save_home_choice(choice: &HomeChoice) -> Result<()> {
    let Some(file) = home_choice_file() else {
        return Ok(());
    };
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let text = match choice {
        HomeChoice::Folder(dir) => dir.display().to_string(),
        HomeChoice::Repo => REPO_CHOICE.to_string(),
    };
    fs::write(&file, text + "\n").with_context(|| format!("writing {}", file.display()))
}

/// Expand a leading `~`, `~/` or `~\` to the user's home directory.
pub fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(home) = user_dir() {
        if raw == "~" {
            return home;
        }
        if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
            return home.join(rest);
        }
    }
    PathBuf::from(raw)
}

/// Find the auto home, in priority order:
///
/// 1. the `--home` flag,
/// 2. `$AUTO_HOME`,
/// 3. the nearest ancestor of the current directory containing
///    `auto.config.json` (a bare `flows/` folder is too common a name),
/// 4. the nearest such ancestor of the executable (a repo checkout),
/// 5. the per-user home `~/.auto` (installed copies; seeded on first use).
///
/// A relative `--home` or `$AUTO_HOME` is made absolute against the current
/// folder: the home's folders (skills, say) are handed to agents, and
/// Claude Code's permission rules only name absolute paths.
pub fn resolve_home(explicit: Option<&Path>) -> PathBuf {
    if let Some(p) = explicit {
        return absolute(p);
    }
    if let Some(env) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
        return absolute(Path::new(&env));
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some(found) = find_marked_ancestor(&cwd) {
        return found;
    }
    if let Some(found) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(find_marked_ancestor))
    {
        return found;
    }
    user_home().unwrap_or(cwd)
}

/// `p` against the current folder, without `.` or `..` (not resolved on
/// disk, so a symlinked home keeps the name it was given).
fn absolute(p: &Path) -> PathBuf {
    let joined = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    crate::compose::normalize(&joined)
}

pub(crate) fn find_marked_ancestor(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join(CONFIG_FILE).is_file())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_windows_home_choice() {
        assert_eq!(parse_home_choice(""), None);
        assert_eq!(parse_home_choice("repo\n"), Some(HomeChoice::Repo));
        assert_eq!(
            parse_home_choice("C:\\Users\\me\\auto\r\n"),
            Some(HomeChoice::Folder(PathBuf::from("C:\\Users\\me\\auto")))
        );
    }

    #[test]
    fn a_relative_home_is_made_absolute() {
        let cwd = std::env::current_dir().unwrap();
        let parent = cwd.parent().unwrap().to_path_buf();
        assert_eq!(resolve_home(Some(Path::new(".."))), parent);
        assert_eq!(resolve_home(Some(Path::new("./h/../x"))), cwd.join("x"));
        let abs = cwd.join("given");
        assert_eq!(resolve_home(Some(&abs)), abs);
    }

    #[test]
    fn unknown_config_keys_are_named_with_the_nearest_one() {
        let w = key_warnings(
            r#"{"default_brnad":"gemini","flows_dir":"x","brands":{"claude":{"modle":"opus","model":"x"}}}"#,
        );
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(
            w[0].contains(r#""default_brnad" (did you mean "default_brand"?)"#),
            "{w:?}"
        );
        assert!(
            w[1].contains(r#""brands.claude.modle" (did you mean "model"?)"#),
            "{w:?}"
        );
        // Every key auto writes itself is known.
        let saved = serde_json::to_string(&Config::default()).unwrap();
        assert!(key_warnings(&saved).is_empty());
        assert!(key_warnings("not json").is_empty());
    }

    #[test]
    fn partial_config_fills_defaults() {
        let cfg: Config = serde_json::from_str(r#"{"default_brand":"gemini"}"#).unwrap();
        assert_eq!(cfg.default_brand, "gemini");
        assert_eq!(cfg.flows_dirs, ["flows"]);
        assert!(cfg.mouse);
        assert_eq!(cfg.autonomy, Autonomy::Edits);
    }

    #[test]
    fn dirs_accept_legacy_string_and_lists() {
        let cfg: Config =
            serde_json::from_str(r#"{"flows_dir":"a","prompts_dirs":["b","~/c"]}"#).unwrap();
        assert_eq!(cfg.flows_dirs, ["a"]);
        assert_eq!(cfg.prompts_dirs, ["b", "~/c"]);
        assert_eq!(cfg.skills_dirs, ["skills"]);
    }

    #[test]
    fn layers_the_user_home_after_the_repository() {
        let root = std::env::temp_dir().join(format!("auto-layer-{}", std::process::id()));
        let (repo, user) = (root.join("repo"), root.join("user"));
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&user).unwrap();
        let mut ws = Workspace {
            home: repo.clone(),
            config: Config::default(),
        };
        assert_eq!(
            ws.dirs_layered(DirKind::Flows, Some(&user)),
            [repo.join("flows"), user.join("flows")]
        );
        ws.config.include_user_home = false;
        assert_eq!(
            ws.dirs_layered(DirKind::Flows, Some(&user)),
            [repo.join("flows")]
        );
        // The user home itself is not layered onto itself.
        let me = Workspace {
            home: user.clone(),
            config: Config::default(),
        };
        assert_eq!(
            me.dirs_layered(DirKind::Flows, Some(&user)),
            [user.join("flows")]
        );
    }

    #[test]
    fn storable_prefers_relative_paths() {
        let ws = Workspace {
            home: PathBuf::from("/x/auto"),
            config: Config::default(),
        };
        assert_eq!(ws.storable(Path::new("/x/auto/team/flows")), "team/flows");
        assert_eq!(ws.storable(Path::new("/elsewhere/f")), "/elsewhere/f");
    }

    #[test]
    fn prune_drops_empty_brand_entries() {
        let mut cfg = Config::default();
        cfg.brand_mut("claude");
        cfg.brand_mut("gemini").model = Some("pro".into());
        cfg.prune();
        assert!(!cfg.brands.contains_key("claude"));
        assert!(cfg.brands.contains_key("gemini"));
    }

    #[test]
    fn saving_replaces_the_file_whole_and_keeps_a_link() {
        let root = std::env::temp_dir().join(format!("auto-config-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let mut ws = Workspace {
            home: root.clone(),
            config: Config::default(),
        };
        ws.config.default_brand = "gemini".into();
        ws.save().unwrap();
        assert_eq!(
            Workspace::load(Some(&root)).unwrap().config.default_brand,
            "gemini"
        );
        let leftovers: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "no temporary file is left behind");
        // A config kept elsewhere (a dotfiles repository) and linked in.
        #[cfg(unix)]
        {
            let real = root.join("dotfiles.json");
            fs::rename(root.join(CONFIG_FILE), &real).unwrap();
            std::os::unix::fs::symlink(&real, root.join(CONFIG_FILE)).unwrap();
            ws.config.default_brand = "codex".into();
            ws.save().unwrap();
            let link = fs::symlink_metadata(root.join(CONFIG_FILE)).unwrap();
            assert!(link.file_type().is_symlink(), "the link stays a link");
            assert!(fs::read_to_string(&real).unwrap().contains("codex"));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn changes_made_elsewhere_survive_a_save() {
        let base = Config::default();
        // Here: the autonomy changed. Elsewhere, since: the default brand
        // and a brand's model.
        let mut mine = base.clone();
        mine.autonomy = Autonomy::Full;
        mine.brand_mut("codex").model = Some("o3".into());
        let mut disk = base.clone();
        disk.default_brand = "gemini".into();
        disk.brand_mut("claude").model = Some("opus".into());
        let merged = merge_changes(&disk, &base, &mine);
        assert_eq!(merged.autonomy, Autonomy::Full);
        assert_eq!(merged.default_brand, "gemini");
        assert_eq!(merged.brand("claude").model.as_deref(), Some("opus"));
        assert_eq!(merged.brand("codex").model.as_deref(), Some("o3"));
        // A brand cleared here is cleared there too.
        let mut cleared = disk.clone();
        cleared.brands.remove("claude");
        let merged = merge_changes(&disk, &disk, &cleared);
        assert!(!merged.brands.contains_key("claude"));
    }
}
