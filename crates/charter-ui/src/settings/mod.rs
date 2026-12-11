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
use charter_editor::SNAPS;
use charter_session::settings::{Settings, Sound};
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
    /// Ask the host to choose a standalone timing tracker binary.
    ChooseTracker(charter_session::Tracker),
    /// Show installation help for a missing timing tracker binary.
    InstallTracker(charter_session::Tracker),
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

/// Where the host found a standalone external binary, or whether it has checked yet.
#[derive(Debug, Default)]
pub(crate) enum BinaryStatus {
    /// The host has not checked yet.
    #[default]
    Unknown,
    /// No usable binary was found.
    Missing,
    /// A release download is this share of the way done.
    Downloading(f32),
    /// A binary whose version check passed.
    Found(std::path::PathBuf),
}

/// Latest host probe and install status for every external executable configurable in Settings.
#[derive(Debug, Default)]
pub(crate) struct ToolsStatus {
    /// `FFmpeg` probe and download state.
    pub(crate) ffmpeg: FfmpegStatus,
    /// `beatthis-cli` probe and download state.
    pub(crate) beatthis: BinaryStatus,
    /// `timingator-cli` probe and download state.
    pub(crate) mapperatorinator: BinaryStatus,
}

impl ToolsStatus {
    /// Probe status of `tracker`.
    pub(crate) const fn tracker(&self, tracker: charter_session::Tracker) -> &BinaryStatus {
        match tracker {
            charter_session::Tracker::BeatThis => &self.beatthis,
            charter_session::Tracker::Mapperatorinator => &self.mapperatorinator,
        }
    }

    /// Mutable probe status of `tracker`.
    pub(crate) const fn tracker_mut(
        &mut self,
        tracker: charter_session::Tracker,
    ) -> &mut BinaryStatus {
        match tracker {
            charter_session::Tracker::BeatThis => &mut self.beatthis,
            charter_session::Tracker::Mapperatorinator => &mut self.mapperatorinator,
        }
    }

    /// Update probe status of `tracker`.
    pub(crate) fn set_tracker(
        &mut self,
        tracker: charter_session::Tracker,
        binary: Option<std::path::PathBuf>,
    ) {
        *self.tracker_mut(tracker) = binary.map_or(BinaryStatus::Missing, BinaryStatus::Found);
    }

    /// Status-bar progress message while any external tool release is downloading.
    pub(crate) fn downloading_label(&self) -> Option<String> {
        if let FfmpegStatus::Downloading(share) = self.ffmpeg {
            return Some(format!("Downloading ffmpeg, {:.0}%", share * 100.0));
        }
        if let BinaryStatus::Downloading(share) = self.beatthis {
            return Some(format!("Downloading beatthis-cli, {:.0}%", share * 100.0));
        }
        if let BinaryStatus::Downloading(share) = self.mapperatorinator {
            return Some(format!("Downloading timingator-cli, {:.0}%", share * 100.0));
        }
        None
    }
}

/// The interface sizes on offer, as factors.
/// Interface size factors offered in display settings.
const SCALES: [f32; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

mod page;

pub(crate) use page::{show, volume};
