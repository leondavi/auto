//! The UI's tabs ([`Tab`]) and its modes ([`Mode`]): which tab is shown
//! and what the keyboard controls right now (the list, a dialog, an
//! editor). State and key handling live in `app.rs` and its modules.

use super::{LiveNote, ResumeOffer};
use crate::ui::dirs::DirEditor;
use crate::ui::note::NoteEditor;
use crate::ui::text::Input;
use crate::ui::wizard::RunWizard;

/// The top-level tabs, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Flows,
    Runs,
    Create,
    Prompts,
    Skills,
    Brands,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Flows,
        Tab::Runs,
        Tab::Create,
        Tab::Prompts,
        Tab::Skills,
        Tab::Brands,
        Tab::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Flows => "Flows",
            Tab::Runs => "Runs",
            Tab::Create => "Create",
            Tab::Prompts => "Prompts",
            Tab::Skills => "Skills",
            Tab::Brands => "Brands",
            Tab::Settings => "Settings",
        }
    }

    pub(in crate::ui) fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// Modal state: what the keyboard currently controls.
#[derive(Debug, Clone)]
pub enum Mode {
    Normal,
    /// Editing the text value of the selected setting.
    EditSetting(Input),
    /// The Run wizard: what to work on, settings, review, then run the
    /// selected flow (`ui/wizard`).
    RunWizard(Box<RunWizard>),
    /// Managing the folder list of a Directories setting.
    EditDirs(Box<DirEditor>),
    ConfirmReset,
    /// Create tab, `n` on a draft: throw it away?
    ConfirmDiscardDraft,
    ConfirmQuit,
    /// First launch on macOS/Linux: may auto create `~/.auto`?
    ConfirmCreateHome,
    /// First launch on Windows: create a personal folder (path editable)
    /// or keep using the repo folder.
    ChooseHome(Input),
    /// Export the named flow into the agents' native formats.
    ConfirmExport(String),
    /// Teach the agents to write flows (`auto teach`): where?
    ConfirmTeach,
    /// Start the dashboard: in the background, or while the UI is open?
    DashboardStart,
    /// A background dashboard is running: open it or stop it.
    DashboardRunning(crate::dashboard::background::Info),
    /// A run failed or was interrupted: continue it (`auto resume`)?
    ResumeRun(Box<ResumeOffer>),
    /// Typing the note to resume that run with.
    ResumeNote(Box<ResumeOffer>, NoteEditor),
    /// Writing a note for a run in progress (`auto note`; Runs tab, `n`).
    LiveNote(Box<LiveNote>),
    /// A hard note stops the agent: sure? (with what it costs)
    ConfirmHardNote(Box<LiveNote>, String),
    /// Stop this timer (Runs tab, timers, `x`)?
    ConfirmStopTimer(Box<crate::timer::Timer>),
    /// Flush active timers (Runs tab, timers, `F`): the ids of those
    /// started in this folder, and of all, when the dialog opened.
    ConfirmFlushTimers {
        here: Vec<String>,
        all: Vec<String>,
    },
    /// Building or editing a chain (`c` on the Flows tab).
    ChainBuilder(Box<crate::ui::chain_builder::ChainBuilder>),
    /// Create tab, Browse…: picking a folder to save the new flow in.
    SaveFolder(Box<crate::ui::browser::FileBrowser>),
    /// The flow (named) was saved where auto doesn't look from this home:
    /// add that place's folders to the config?
    AddFolders(Box<crate::authoring::Place>, String),
    Help,
}
