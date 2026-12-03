//! Where a new flow is saved. A flow names its prompts and skills, so the
//! three are always written together: one flows, one prompts and one
//! skills folder, which together make a [`Place`].
//!
//! - [`places`]: the quick choices, this auto home first (the default).
//! - [`Place::folder`]: any folder the user picks or types.
//! - [`Place::searched`]: does auto, with the current home, find flows
//!   saved there? If not, [`Place::reach`] says how they will be found and
//!   [`Place::add_to`] adds the folders to the home's config (only when the
//!   user says yes).

use std::path::{Component, Path, PathBuf};

use crate::config::{self, DirKind, Workspace, CONFIG_FILE};
use crate::settings;

/// Where a new flow (and its new prompts and skills) goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Short name for choosers, e.g. "This auto home".
    pub label: String,
    /// One line: what choosing this place means.
    pub about: String,
    /// The folder shown for this place: the auto home, project or folder
    /// the three folders belong to.
    pub base: PathBuf,
    pub flows: PathBuf,
    pub prompts: PathBuf,
    pub skills: PathBuf,
    /// Also write an empty `auto.config.json` into `base` (when it has
    /// none), so auto finds the flow when run in that folder.
    pub marks_home: bool,
}

/// How auto will find flows saved in a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// With the current home, as it is.
    Here,
    /// When auto runs in this folder (it is an auto home).
    From(PathBuf),
    /// Only with `auto --home <folder>`, or once its folders are added to
    /// this home's config.
    Home(PathBuf),
}

impl Place {
    /// This auto home's first folders: where `auto create` always saved.
    pub fn home(ws: &Workspace) -> Place {
        Place {
            label: "This auto home".into(),
            about: "found whenever auto uses this home (the default)".into(),
            base: ws.home.clone(),
            flows: ws.primary_dir(DirKind::Flows),
            prompts: ws.primary_dir(DirKind::Prompts),
            skills: ws.primary_dir(DirKind::Skills),
            marks_home: false,
        }
    }

    /// Any folder as a base: its `flows`, `prompts` and `skills` folders,
    /// or, when it is an auto home, the folders its config names.
    pub fn folder(dir: &Path) -> Place {
        if dir.join(CONFIG_FILE).is_file() {
            return other_home(dir, "Chosen folder", "an auto home you picked");
        }
        Place {
            label: "Chosen folder".into(),
            about: "its flows, prompts and skills folders".into(),
            base: dir.to_path_buf(),
            flows: dir.join("flows"),
            prompts: dir.join("prompts"),
            skills: dir.join("skills"),
            marks_home: false,
        }
    }

    /// A project folder that becomes an auto home of its own.
    fn project(dir: &Path) -> Place {
        Place {
            label: "This project".into(),
            about: "found when you run auto in this folder (adds auto.config.json)".into(),
            marks_home: true,
            ..Place::folder(dir)
        }
    }

    /// The folder of one kind.
    pub fn dir(&self, kind: DirKind) -> &Path {
        match kind {
            DirKind::Flows => &self.flows,
            DirKind::Prompts => &self.prompts,
            DirKind::Skills => &self.skills,
        }
    }

    /// The same three folders (whatever the labels say).
    pub fn same_folders(&self, other: &Place) -> bool {
        DirKind::ALL
            .into_iter()
            .all(|k| same_dir(self.dir(k), other.dir(k)))
    }

    /// The `auto.config.json` a save would add, if any.
    pub fn config_file(&self) -> Option<PathBuf> {
        let file = self.base.join(CONFIG_FILE);
        (self.marks_home && !file.exists()).then_some(file)
    }

    /// Whether auto, with `ws` as its home, finds flows saved here (all
    /// three folders are among the ones it searches).
    pub fn searched(&self, ws: &Workspace) -> bool {
        DirKind::ALL
            .into_iter()
            .all(|k| ws.dirs(k).iter().any(|d| same_dir(d, self.dir(k))))
    }

    /// Like [`Place::searched`], with `user` as the per-user home.
    #[cfg(test)]
    fn searched_with(&self, ws: &Workspace, user: Option<&Path>) -> bool {
        DirKind::ALL.into_iter().all(|k| {
            ws.dirs_layered(k, user)
                .iter()
                .any(|d| same_dir(d, self.dir(k)))
        })
    }

    /// How auto will find flows saved here.
    pub fn reach(&self, ws: &Workspace) -> Reach {
        if self.searched(ws) {
            Reach::Here
        } else if self.marks_home || self.base.join(CONFIG_FILE).is_file() {
            Reach::From(self.base.clone())
        } else {
            Reach::Home(self.base.clone())
        }
    }

    /// Add this place's folders (the ones not searched yet) to `ws`'s
    /// config, in their storable form. Returns whether anything changed.
    /// The caller decides when to save: only after the user said yes.
    pub fn add_to(&self, ws: &mut Workspace) -> bool {
        let mut changed = false;
        for kind in DirKind::ALL {
            let dir = self.dir(kind);
            if ws.dirs(kind).iter().any(|d| same_dir(d, dir)) {
                continue;
            }
            let entry = ws.storable(dir);
            let list = ws.config.dirs_mut(kind);
            if !list.contains(&entry) {
                list.push(entry);
                changed = true;
            }
        }
        changed
    }

    /// The `auto config set …` commands that add this place to `ws`.
    pub fn config_commands(&self, ws: &Workspace) -> Vec<String> {
        let mut after = ws.clone();
        self.add_to(&mut after);
        DirKind::ALL
            .into_iter()
            .filter(|k| after.config.dirs(*k) != ws.config.dirs(*k))
            .filter_map(|k| {
                let value = settings::get(&after.config, k.key()).ok()?;
                Some(format!("auto config set {} \"{value}\"", k.key()))
            })
            .collect()
    }
}

/// The quick choices for saving a new flow, without duplicates:
///
/// 1. this auto home (the default);
/// 2. your personal flows (`~/.auto`), when that's another folder;
/// 3. this project (the folder auto runs in), when it isn't inside the
///    current home;
/// 4. this home's further flows folders.
pub fn places(ws: &Workspace, cwd: &Path) -> Vec<Place> {
    // Tests never see the real per-user home (as in `Workspace::dirs`).
    let user = if cfg!(test) {
        None
    } else {
        config::user_home()
    };
    places_with(ws, cwd, user.as_deref())
}

fn places_with(ws: &Workspace, cwd: &Path, user: Option<&Path>) -> Vec<Place> {
    let mut found = vec![Place::home(ws)];
    if let Some(user) = user.filter(|u| !same_dir(u, &ws.home)) {
        found.push(other_home(
            user,
            "Your personal flows",
            "available from every folder",
        ));
    }
    found.extend(project_place(ws, cwd));
    found.extend(extra_places(ws));
    let mut out: Vec<Place> = Vec::new();
    for p in found {
        if !out.iter().any(|o| o.same_folders(&p)) {
            out.push(p);
        }
    }
    out
}

/// "This project": the auto home of the folder auto runs in, or that
/// folder itself (made a home) when it has none. Not offered inside the
/// current home, nor for the user's home folder or a drive's root, where
/// an `auto.config.json` would change the home of every folder below.
fn project_place(ws: &Workspace, cwd: &Path) -> Option<Place> {
    if inside(cwd, &ws.home) {
        return None;
    }
    if let Some(home) = config::find_marked_ancestor(cwd) {
        return (!same_dir(&home, &ws.home)).then(|| {
            other_home(
                &home,
                "This project",
                "the auto home of the folder you are in",
            )
        });
    }
    let risky = cwd.parent().is_none() || config::user_dir().is_some_and(|h| same_dir(&h, cwd));
    (!risky).then(|| Place::project(cwd))
}

/// The home's further flows folders, each with the prompts and skills
/// folder at the same position (else the first ones).
fn extra_places(ws: &Workspace) -> Vec<Place> {
    let cfg = &ws.config;
    let pick = |kind: DirKind, i: usize| {
        cfg.dirs(kind)
            .get(i)
            .map_or_else(|| ws.primary_dir(kind), |d| ws.resolve(d))
    };
    (1..cfg.flows_dirs.len())
        .map(|i| {
            let flows = ws.resolve(&cfg.flows_dirs[i]);
            Place {
                label: "Also searched".into(),
                about: format!("{} in this home's config", cfg.flows_dirs[i]),
                base: flows.clone(),
                flows,
                prompts: pick(DirKind::Prompts, i),
                skills: pick(DirKind::Skills, i),
                marks_home: false,
            }
        })
        .collect()
}

/// Another auto home's own first folders (not layered with `~/.auto`).
fn other_home(dir: &Path, label: &str, about: &str) -> Place {
    let (home, _) = Workspace::load_or_defaults(Some(dir));
    let own = |kind: DirKind| {
        home.config.dirs(kind).first().map_or_else(
            || dir.join(kind.title().to_lowercase()),
            |d| home.resolve(d),
        )
    };
    Place {
        label: label.into(),
        about: about.into(),
        base: dir.to_path_buf(),
        flows: own(DirKind::Flows),
        prompts: own(DirKind::Prompts),
        skills: own(DirKind::Skills),
        marks_home: false,
    }
}

/// Two paths name the same folder: also relative to absolute, through
/// `..`, and through symlinks when they exist.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    a == b
        || absolute(a) == absolute(b)
        || matches!(
            (a.canonicalize(), b.canonicalize()),
            (Ok(x), Ok(y)) if x == y
        )
}

/// `path` is `dir` or inside it (also through symlinks).
fn inside(path: &Path, dir: &Path) -> bool {
    absolute(path).starts_with(absolute(dir))
        || matches!(
            (path.canonicalize(), dir.canonicalize()),
            (Ok(p), Ok(d)) if p.starts_with(&d)
        )
}

/// `path` made absolute (against the current folder) and tidied.
fn absolute(path: &Path) -> PathBuf {
    tidy(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()))
}

/// `a/b/../c` → `a/c`, without touching the disk (the folder may not
/// exist yet).
pub fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::fs;

    /// A private folder per test: tests run in parallel.
    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("auto-place-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn home(dir: &Path, config: Config) -> Workspace {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(CONFIG_FILE), "{}").unwrap();
        Workspace {
            home: dir.to_path_buf(),
            config,
        }
    }

    #[test]
    fn the_home_comes_first_and_is_the_default() {
        let r = root("first");
        let ws = home(&r.join("home"), Config::default());
        let list = places_with(&ws, &r.join("home/sub"), None);
        assert_eq!(list.len(), 1, "inside the home: no project choice");
        assert_eq!(list[0], Place::home(&ws));
        assert_eq!(list[0].flows, r.join("home/flows"));
    }

    #[test]
    fn offers_the_user_home_and_the_project_outside_the_home() {
        let r = root("outside");
        let ws = home(&r.join("home"), Config::default());
        let user = r.join("user");
        fs::create_dir_all(&user).unwrap();
        let proj = r.join("proj");
        fs::create_dir_all(&proj).unwrap();
        let list = places_with(&ws, &proj, Some(&user));
        let labels: Vec<&str> = list.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(
            labels,
            ["This auto home", "Your personal flows", "This project"]
        );
        assert_eq!(list[1].flows, user.join("flows"));
        assert_eq!(list[2].skills, proj.join("skills"));
        assert!(list[2].marks_home);
        assert_eq!(list[2].config_file(), Some(proj.join(CONFIG_FILE)));
    }

    #[test]
    fn no_duplicates_when_the_user_home_is_this_home() {
        let r = root("dedup");
        let ws = home(&r.join("home"), Config::default());
        let list = places_with(&ws, &r.join("home"), Some(&r.join("home")));
        assert_eq!(list.len(), 1);
        // A project that is an auto home of its own: its folders, no new
        // config file. Twice the same folders: listed once.
        let other = home(&r.join("other"), Config::default());
        let list = places_with(&ws, &other.home.join("deep"), Some(&other.home));
        assert_eq!(list.len(), 2, "{list:?}");
        assert!(!list[1].marks_home);
    }

    #[test]
    fn extra_flows_folders_pair_with_their_prompts_and_skills() {
        let r = root("extra");
        let config = Config {
            flows_dirs: vec!["flows".into(), "team/flows".into(), "solo".into()],
            prompts_dirs: vec!["prompts".into(), "team/prompts".into()],
            ..Config::default()
        };
        let ws = home(&r.join("home"), config);
        let list = places_with(&ws, &ws.home.clone(), None);
        assert_eq!(list.len(), 3);
        assert_eq!(list[1].flows, r.join("home/team/flows"));
        assert_eq!(list[1].prompts, r.join("home/team/prompts"));
        assert_eq!(list[1].skills, r.join("home/skills"));
        assert_eq!(list[2].prompts, r.join("home/prompts"));
        assert!(list.iter().all(|p| p.searched(&ws)));
    }

    #[test]
    fn searched_follows_the_config_and_the_user_home() {
        let r = root("searched");
        let mut ws = home(&r.join("home"), Config::default());
        let user = r.join("user");
        fs::create_dir_all(&user).unwrap();
        assert!(Place::home(&ws).searched(&ws));
        let personal = Place::folder(&user);
        assert!(personal.searched_with(&ws, Some(&user)));
        ws.config.include_user_home = false;
        assert!(!personal.searched_with(&ws, Some(&user)));

        let elsewhere = Place::folder(&r.join("elsewhere"));
        assert!(!elsewhere.searched(&ws));
        assert_eq!(elsewhere.reach(&ws), Reach::Home(r.join("elsewhere")));
        assert_eq!(elsewhere.config_commands(&ws).len(), 3);
        assert!(
            elsewhere.config_commands(&ws)[0].starts_with("auto config set flows_dirs \"flows; ")
        );
        assert!(elsewhere.add_to(&mut ws));
        assert!(elsewhere.searched(&ws));
        assert_eq!(elsewhere.reach(&ws), Reach::Here);
        assert!(!elsewhere.add_to(&mut ws), "added once");
        assert_eq!(ws.config.flows_dirs.len(), 2);
        assert_eq!(
            ws.resolve(&ws.config.flows_dirs[1]),
            r.join("elsewhere/flows")
        );
    }

    #[test]
    fn the_same_folder_however_it_is_written() {
        let here = std::env::current_dir().unwrap();
        assert!(same_dir(
            Path::new("x/../never-made"),
            &here.join("never-made")
        ));
        assert!(!same_dir(Path::new("a"), Path::new("b")));
        assert_eq!(tidy(Path::new("/a/./b/../c")), Path::new("/a/c"));
    }

    #[test]
    fn a_folder_that_is_a_home_uses_its_config() {
        let r = root("folderhome");
        let dir = r.join("h");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(CONFIG_FILE), r#"{"flows_dirs": ["mine"]}"#).unwrap();
        let p = Place::folder(&dir);
        assert_eq!(p.flows, dir.join("mine"));
        assert_eq!(p.prompts, dir.join("prompts"));
        let ws = home(&r.join("home"), Config::default());
        assert_eq!(p.reach(&ws), Reach::From(dir));
    }
}
