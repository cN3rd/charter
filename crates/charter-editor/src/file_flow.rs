//! Decisions about replacing, saving and naming the open song.

use std::path::{Path, PathBuf};

/// Where a requested save goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveLocation {
    /// To the song's existing file, if it has one.
    InPlace,
    /// To a file chosen by the user.
    Elsewhere,
}

/// Answer to the question about replacing unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveDecision {
    /// Save the current song before continuing.
    Save,
    /// Continue without saving.
    DontSave,
    /// Keep the current song.
    Cancel,
}

/// Next step after answering the unsaved-changes question.
#[derive(Debug, PartialEq, Eq)]
pub enum Next<T> {
    /// No further action is needed.
    None,
    /// Ask the host to save the current song.
    Save,
    /// Carry out the held operation.
    Continue(T),
}

/// An operation held while unsaved changes are dealt with.
#[derive(Debug, Default)]
pub enum FileFlow<T> {
    /// No operation is waiting.
    #[default]
    Idle,
    /// Waiting for the user's choice.
    Asking(T),
    /// Waiting for the host's save result.
    Saving(T),
}

impl<T> FileFlow<T> {
    /// Whether the unsaved-changes question is open.
    pub const fn is_asking(&self) -> bool {
        matches!(self, Self::Asking(_))
    }

    /// Hold `operation` if the current song has changes, or continue now.
    pub fn before_replace(&mut self, modified: bool, operation: T) -> Option<T> {
        if modified {
            *self = Self::Asking(operation);
            None
        } else {
            Some(operation)
        }
    }

    /// Apply the user's answer to the question, if one is open.
    pub fn answer(&mut self, decision: SaveDecision) -> Next<T> {
        if !self.is_asking() {
            return Next::None;
        }
        let Self::Asking(operation) = std::mem::take(self) else {
            return Next::None;
        };
        match decision {
            SaveDecision::Save => {
                *self = Self::Saving(operation);
                Next::Save
            }
            SaveDecision::DontSave => Next::Continue(operation),
            SaveDecision::Cancel => Next::None,
        }
    }

    /// Continue a held operation only after a successful save.
    pub fn saved(&mut self, success: bool) -> Option<T> {
        if !matches!(self, Self::Saving(_)) {
            return None;
        }
        match std::mem::take(self) {
            Self::Saving(operation) if success => Some(operation),
            Self::Idle | Self::Asking(_) | Self::Saving(_) => None,
        }
    }
}

/// Whether a save can write to the current file instead of asking where.
#[must_use]
pub fn writes_in_place(path: Option<&Path>, location: SaveLocation) -> bool {
    path.is_some() && location == SaveLocation::InPlace
}

/// Most songs the recent list keeps.
pub const RECENT: usize = 10;

/// Keep the most recently opened paths first, with at most [`RECENT`] entries.
pub fn remember(recent: &mut Vec<PathBuf>, path: &Path) {
    forget(recent, path);
    recent.insert(0, path.to_path_buf());
    recent.truncate(RECENT);
}

/// Remove a recent path known not to exist.
pub fn forget(recent: &mut Vec<PathBuf>, path: &Path) {
    recent.retain(|saved| saved != path);
}

/// The title shown by the host for an open or empty window.
#[must_use]
pub fn title(name: Option<&str>, modified: bool) -> String {
    name.map_or_else(
        || "charter".to_owned(),
        |name| format!("{}{name} - charter", if modified { "*" } else { "" }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_answer_does_not_consume_an_unanswered_replacement_question() {
        for success in [false, true] {
            let mut flow = FileFlow::default();
            flow.before_replace(true, "close");
            assert_eq!(flow.saved(success), None);
            assert_eq!(flow.answer(SaveDecision::DontSave), Next::Continue("close"));
        }
    }

    #[test]
    fn a_late_question_answer_does_not_discard_an_operation_waiting_for_save() {
        let mut flow = FileFlow::default();
        flow.before_replace(true, "open");
        assert_eq!(flow.answer(SaveDecision::Save), Next::Save);
        assert_eq!(flow.answer(SaveDecision::Cancel), Next::None);
        assert_eq!(flow.saved(true), Some("open"));
    }

    #[test]
    fn replacing_dirty_work_waits_for_a_successful_save() {
        let mut flow = FileFlow::default();
        assert_eq!(flow.before_replace(true, "open"), None);
        assert!(flow.is_asking());
        assert_eq!(flow.answer(SaveDecision::Save), Next::Save);
        assert_eq!(flow.saved(false), None);
        assert_eq!(flow.saved(true), None);
        assert!(!flow.is_asking());
        assert_eq!(flow.before_replace(true, "close"), None);
        assert_eq!(flow.answer(SaveDecision::Save), Next::Save);
        assert_eq!(flow.saved(true), Some("close"));
    }

    #[test]
    fn discarding_continues_but_cancelling_keeps_the_current_song() {
        let mut flow = FileFlow::default();
        assert_eq!(flow.before_replace(true, "close"), None);
        assert_eq!(flow.answer(SaveDecision::DontSave), Next::Continue("close"));
        assert_eq!(flow.before_replace(true, "open"), None);
        assert_eq!(flow.answer(SaveDecision::Cancel), Next::None);
        assert_eq!(flow.before_replace(false, "demo"), Some("demo"));
    }

    #[test]
    fn recent_paths_move_to_front_and_missing_paths_are_forgotten() {
        let mut recent = Vec::new();
        for i in 0..11 {
            remember(&mut recent, Path::new(&format!("{i}.json")));
        }
        remember(&mut recent, Path::new("2.json"));
        assert_eq!(recent.len(), RECENT);
        assert_eq!(recent[0], Path::new("2.json"));
        assert!(!recent.contains(&PathBuf::from("0.json")));
        forget(&mut recent, Path::new("2.json"));
        assert!(!recent.contains(&PathBuf::from("2.json")));
    }

    #[test]
    fn save_and_title_follow_the_songs_file_and_dirty_state() {
        let path = Path::new("song.json");
        assert!(writes_in_place(Some(path), SaveLocation::InPlace));
        assert!(!writes_in_place(None, SaveLocation::InPlace));
        assert!(!writes_in_place(Some(path), SaveLocation::Elsewhere));
        assert_eq!(title(None, true), "charter");
        assert_eq!(title(Some("song.json"), true), "*song.json - charter");
        assert_eq!(title(Some("song.json"), false), "song.json - charter");
    }
}
