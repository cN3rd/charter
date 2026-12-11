#![expect(
    clippy::mod_module_files,
    reason = "the module and its per-concern files share one directory"
)]
//! The settings page and its drawing-only helpers.

use crate::panels::ordinal;
use crate::style::{
    ACCENT_FILL, ON_ACCENT, PANEL, TEXT, WEAK_TEXT, dialog_title, glyph, icon, quiet_icon, switch,
};
use charter_audio::{Gain, Kit};
use charter_core::NoteValue;
use charter_editor::SNAPS;
use charter_session::settings::{GRIDS, Settings, Sound};
use charter_session::{
    AlternateRate, AutosaveSeconds, Direction, SnapshotMinutes, SnapshotsKept, SnippetMs,
    ZoomPercent,
};
use egui::RichText;

/// What the settings window asks of the window around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Play a measure of this metronome sound.
    Preview(Kit),
    /// Open the latency calibration.
    Calibrate,
    /// Ask the user for a folder to keep snapshots in.
    ChooseSnapshotFolder,
    /// Ask the host to choose an `FFmpeg` binary.
    ChooseFfmpeg,
    /// Show installation help for a missing `FFmpeg`.
    InstallFfmpeg,
}

/// Where the host found `FFmpeg`, or whether it has checked yet.
#[derive(Debug, Default)]
pub(crate) enum FfmpegStatus {
    /// The host has not checked yet.
    #[default]
    Unknown,
    /// No usable `FFmpeg` was found.
    Missing,
    /// A release download is this share of the way done.
    Downloading(f32),
    /// A binary whose version check passed.
    Found(std::path::PathBuf),
}

/// The label for this note-value grid in settings and the toolbar.
pub(crate) fn grid_name(grid: NoteValue) -> String {
    if grid == NoteValue::QUARTER {
        "Beats".to_owned()
    } else {
        format!("{} notes", ordinal(grid))
    }
}

/// The interface sizes on offer, as factors.
/// Interface size factors offered in display settings.
const SCALES: [f32; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

mod page;

pub(crate) use page::{grid_choice, show, volume};
