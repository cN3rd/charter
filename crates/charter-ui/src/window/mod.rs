#![expect(
    clippy::mod_module_files,
    reason = "the module and its per-concern files share one directory"
)]
//! The editor window's state and action routing.
//!
//! `mod.rs` keeps the public window types and shared helpers. Concern modules add
//! focused `Window` impl blocks for files, playback, typing actions, clipboard,
//! artwork, timing, action dispatch, and per-frame UI drawing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use charter_audio::playback::{Loaded, OfFile};
use charter_audio::{Peaks, Spectrum};

#[cfg(test)]
use charter_document::ResolvedTime;
use charter_document::Tick;
#[cfg(test)]
use charter_plugin::RulesetPlugin;
use egui::Ui;

use charter_editor::Song;
use charter_editor::editing::editable_lanes;
use charter_editor::editing::file_name;
use charter_editor::timing_search::Finding;

use crate::artwork::Artwork;
use crate::new_song::{self, NO_AUDIO};
use crate::notefield::{self, Zoom};
use crate::settings;
use crate::{import, keys, latency, minimap, panels, style, timing_panel};
use charter_session::Direction;
#[cfg(test)]
use charter_session::Picture;
use charter_session::{Leaving, Restoring, Session, Settings};

/// The extensions of the audio files a song can play.
const AUDIO: [&str; 7] = ["ogg", "mp3", "wav", "flac", "aac", "m4a", "mp4"];

/// The editor window's state.
#[derive(Debug, Default)]
pub struct Window {
    /// View state belonging to the session's current song.
    open: Option<SongView>,
    /// The title last given to the host's window.
    shown_title: String,
    /// The host's latest external binary checks, for the settings page.
    tools: settings::ToolsStatus,
    /// How the host says to get `FFmpeg`.
    ffmpeg_help: FfmpegHelp,
    /// How the host says to get `beatthis-cli`.
    beatthis_help: TrackerHelp,
    /// How the host says to get `timingator-cli`.
    mapperatorinator_help: TrackerHelp,
    /// The timing window.
    sync: charter_timing::TimingWindow,
    /// The frame clock this frame, in seconds.
    frame_time: f64,
    /// The latency calibration window.
    calibration: latency::Calibration,
    /// The import timing window.
    import: import::Import,
    /// Fonts for what the bundled ones cannot draw, such as CJK titles, named.
    fallback_fonts: Vec<(String, Arc<egui::FontData>)>,
    /// What the keyboard shortcuts are filtered to.
    help_filter: String,
    /// Spectrum tiles prepared for drawing on the notefield.
    spectrum: Option<OfFile<notefield::Tiles>>,
    /// Concurrent view interactions and their drafts.
    activities: ViewActivities,
}

mod apply;
mod artwork;
#[cfg(test)]
mod clipboard;
mod files;
mod formats;
mod frame;
mod open_song;
mod playback;
mod state;
mod timing;

#[cfg(test)]
use charter_editor::editing::fresh_timing;
#[cfg(test)]
use charter_editor::{ChartIndex, LayerIndex};
#[cfg(test)]
use charter_session::LoopRegion;
#[cfg(test)]
use charter_session::Note;
#[cfg(test)]
use charter_session::Request;
use charter_session::{Action, Answer, FfmpegHelp, FfmpegOffer, Outcome, Tracker, TrackerHelp};
use open_song::SongView;
pub(in crate::window) use state::{ArtworkPreviews, LocalActivity, Modal, Typing, ViewActivities};

impl Window {
    /// Discard per-song drawing state when the session installs a song.
    fn sync_song_view(&mut self, session: &Session) {
        let generation = session.generation();
        if self.open.as_ref().map(|view| view.generation) == Some(generation) {
            return;
        }

        self.open = session.opened().map(|_| {
            let zoom = Zoom::default().by(session.settings().zoom.percent() / 100.0);
            SongView::new(generation, zoom)
        });
    }

    /// Discard drafts that belonged to the previous song after a model replacement.
    fn sync_file_view(&mut self, session: &Session) {
        if self.open.as_ref().map_or(0, |view| view.generation) == session.generation() {
            return;
        }
        self.activities.finish_new_song();
        self.activities.finish_format();
        self.activities.set_open(LocalActivity::ResetTiming, false);
        self.import.invalidate();
        self.sync_song_view(session);
    }

    /// This window offering the host's `FFmpeg` installation help.
    #[must_use]
    pub fn with_ffmpeg_help(self, ffmpeg_help: FfmpegHelp) -> Self {
        Self {
            ffmpeg_help,
            ..self
        }
    }

    /// This window offering the host's installation help for external timing trackers.
    #[must_use]
    pub fn with_tracker_help(
        self,
        beatthis_help: TrackerHelp,
        mapperatorinator_help: TrackerHelp,
    ) -> Self {
        Self {
            beatthis_help,
            mapperatorinator_help,
            ..self
        }
    }

    /// Host help configured for `tracker`.
    pub(crate) const fn tracker_help(&self, tracker: Tracker) -> &TrackerHelp {
        match tracker {
            Tracker::BeatThis => &self.beatthis_help,
            Tracker::Mapperatorinator => &self.mapperatorinator_help,
        }
    }

    /// This window drawing what its own fonts cannot, such as CJK song titles, in `fonts`: each
    /// a name and a font file's bytes, tried in order. The host finds them among the system's.
    #[must_use]
    pub fn with_fallback_fonts(self, fonts: Vec<(String, Vec<u8>)>) -> Self {
        let fallback_fonts = fonts
            .into_iter()
            .map(|(name, bytes)| (name, Arc::new(egui::FontData::from_owned(bytes))))
            .collect();
        Self {
            fallback_fonts,
            ..self
        }
    }

    /// Show whether and where the host found a usable `FFmpeg` binary.
    pub(crate) fn ffmpeg_found(&mut self, binary: Option<PathBuf>, offer: bool) {
        if matches!(&self.tools.ffmpeg, settings::FfmpegStatus::Unknown)
            && binary.is_none()
            && offer
        {
            self.activities.set_open(LocalActivity::Ffmpeg, true);
        }
        if binary.is_some() {
            self.activities.set_open(LocalActivity::Ffmpeg, false);
        }
        self.tools.ffmpeg = binary.map_or(
            settings::FfmpegStatus::Missing,
            settings::FfmpegStatus::Found,
        );
    }

    /// Show the share of an `FFmpeg` release downloaded by the host.
    pub(crate) fn ffmpeg_progress(&mut self, share: f32) {
        self.tools.ffmpeg = settings::FfmpegStatus::Downloading(share.clamp(0.0, 1.0));
    }

    /// Show why the host could not install `FFmpeg` and allow the help to be reopened.
    fn show_ffmpeg_failed(&mut self) {
        self.activities.set_open(LocalActivity::Ffmpeg, false);
        self.tools.ffmpeg = settings::FfmpegStatus::Missing;
    }

    /// Set the installed release as the chosen path, pending the host's version check.
    fn show_ffmpeg_installed(&mut self) {
        self.activities.set_open(LocalActivity::Ffmpeg, false);
        self.tools.ffmpeg = settings::FfmpegStatus::Unknown;
    }

    /// Show the share of a standalone tracker release downloaded by the host.
    pub(crate) fn tracker_progress(&mut self, tracker: Tracker, share: f32) {
        *self.tools.tracker_mut(tracker) =
            settings::BinaryStatus::Downloading(share.clamp(0.0, 1.0));
    }

    /// Reset a tracker's install UI after a failure so install help can be reopened.
    fn show_tracker_install_failed(&mut self, tracker: Tracker) {
        self.activities
            .set_open(LocalActivity::InstallTracker(tracker), false);
        *self.tools.tracker_mut(tracker) = settings::BinaryStatus::Missing;
    }

    /// Mark a tracker as pending re-probe after installing its release binary.
    fn show_tracker_installed(&mut self, tracker: Tracker) {
        self.activities
            .set_open(LocalActivity::InstallTracker(tracker), false);
        *self.tools.tracker_mut(tracker) = settings::BinaryStatus::Unknown;
    }

    /// A window with no song open.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes what the host did, the one way anything reaches the window from outside it. Each
    /// variant of [`Answer`] stands for one thing the host finished, whether the window asked for
    /// it through a [`Request`] or the host noticed it by itself.
    pub fn answer(&mut self, session: &mut Session, answer: Answer) {
        let outcome = session.answer(answer);
        self.sync_file_view(session);
        self.sync_draft_audio(session);
        self.sync_draft_tags(session);
        match outcome {
            Some(Outcome::SpectrumReady { file, spectrum }) => self.spectrum_ready(&file, spectrum),
            Some(Outcome::TimingFileRead(text)) => self.timing_file_read(&text),
            Some(Outcome::FfmpegFound { binary, offer }) => self.ffmpeg_found(binary, offer),
            Some(Outcome::TrackerFound { tracker, binary }) => {
                if binary.is_some() {
                    self.activities
                        .set_open(LocalActivity::InstallTracker(tracker), false);
                }
                self.tools.set_tracker(tracker, binary);
            }
            Some(Outcome::FfmpegFailed) => self.show_ffmpeg_failed(),
            Some(Outcome::FfmpegInstalled) => self.show_ffmpeg_installed(),
            Some(Outcome::FfmpegProgress(share)) => self.ffmpeg_progress(share),
            Some(Outcome::TrackerInstallFailed(tracker)) => {
                self.show_tracker_install_failed(tracker);
            }
            Some(Outcome::TrackerInstalled(tracker)) => self.show_tracker_installed(tracker),
            Some(Outcome::TrackerInstallProgress { tracker, share }) => {
                self.tracker_progress(tracker, share);
            }
            None
            | Some(Outcome::LayerRenamed | Outcome::ChartOpened | Outcome::TimingEdited(_)) => {}
        }
    }
}

#[cfg(test)]
use charter_session::Clipped;

/// What the audio strip draws of `file`, the audio the song plays, when `settings` want the
/// strip: its frequencies if they ask for those and they are ready, else its waveform.
fn shown_strip<'a>(
    settings: &Settings,
    waveform: Option<&'a OfFile<Arc<Peaks>>>,
    spectrum: Option<&'a mut OfFile<notefield::Tiles>>,
    file: Option<&Path>,
) -> Option<notefield::Strip<'a>> {
    let frequencies = spectrum
        .filter(|_| settings.frequencies && settings.waveform)
        .filter(|analysis| file == Some(analysis.file.as_path()))
        .map(|analysis| &mut analysis.value)
        .map(notefield::Strip::Frequencies);
    frequencies.or_else(|| {
        waveform
            .filter(|_| settings.waveform)
            .and_then(|analysis| analysis.for_file(file))
            .map(|peaks| notefield::Strip::Waveform(peaks.as_ref()))
    })
}

#[cfg(test)]
pub(crate) mod test_support {
    pub(crate) use std::path::{Path, PathBuf};
    pub(crate) use std::sync::Arc;

    pub(crate) use std::error::Error;

    pub(crate) use charter_document::{
        Chart, LaneCount, LaneIndex, LaneSpan, NoteValue, Position, Tick, ValidDocument,
    };
    pub(crate) use egui::accesskit::Role;
    pub(crate) use egui_kittest::Harness;
    pub(crate) use egui_kittest::kittest::{NodeT, Queryable};

    pub(crate) use super::*;
    pub(crate) use crate::flip::Flip;
    pub(crate) use charter_audio::{Gain, Kit, Tone};
    pub(crate) use charter_session::Saved;
    pub(crate) use charter_session::Sound;
    pub(crate) use charter_session::{AudioJob, InstallJob, TimingAssets, TimingJob, TrackerHelp};

    /// View and model kept side by side for in-memory egui tests.
    #[derive(Debug)]
    pub(crate) struct Editor {
        pub(crate) session: Session,
        pub(crate) window: Window,
        requests: Vec<Request>,
    }

    impl Editor {
        pub(crate) fn new(plugins: &'static [&'static dyn RulesetPlugin]) -> Self {
            Self {
                session: Session::new(plugins),
                window: Window::new(),
                requests: Vec::new(),
            }
        }

        pub(crate) fn ui(&mut self, ui: &mut Ui) {
            self.window.ui(ui, &mut self.session);
        }

        pub(crate) fn with_settings(mut self, settings: Settings) -> Self {
            self.session = self.session.with_settings(settings);
            self
        }

        pub(crate) fn without_file_drops(mut self) -> Self {
            self.session = std::mem::take(&mut self.session).without_file_drops();
            self
        }

        pub(crate) fn song(&self) -> Option<&Song> {
            self.session.song()
        }
        pub(crate) fn path(&self) -> Option<&Path> {
            self.session.opened()?.editing.path.as_deref()
        }
        pub(crate) fn settings(&self) -> &Settings {
            self.session.settings()
        }
        pub(crate) fn message(&self) -> Option<&str> {
            self.session.message()
        }
        pub(crate) fn take_requests(&mut self) -> Vec<Request> {
            let mut requests = std::mem::take(&mut self.requests);
            requests.extend(self.session.take_requests());
            // The test host has no decoder; automatic loading is not a user command.
            requests.retain(|request| !matches!(request, Request::LoadAudio { .. }));
            requests
        }
        pub(crate) fn audio_copy_for(&self, path: &Path) -> Option<(PathBuf, PathBuf)> {
            self.session.opened()?.editing.audio_copy_for(path)
        }
        pub(crate) fn recoverable(&self) -> Option<&charter_editor::OpenSong> {
            self.session.recovery().map(|(open, _)| open)
        }
        pub(crate) fn with_ffmpeg_help(mut self, ffmpeg_help: FfmpegHelp) -> Self {
            self.window.ffmpeg_help = ffmpeg_help;
            self
        }
        pub(crate) fn with_tracker_help(
            mut self,
            beatthis: TrackerHelp,
            mapperatorinator: TrackerHelp,
        ) -> Self {
            self.window =
                std::mem::take(&mut self.window).with_tracker_help(beatthis, mapperatorinator);
            self
        }
        pub(crate) fn with_fallback_fonts(mut self, fonts: Vec<(String, Vec<u8>)>) -> Self {
            self.window = std::mem::take(&mut self.window).with_fallback_fonts(fonts);
            self
        }
        pub(crate) fn songs_importable(&self) -> bool {
            Window::songs_importable(&self.session)
        }

        pub(crate) fn song_exportable(&self) -> bool {
            Window::song_exportable(&self.session)
        }

        pub(crate) fn may_replace(&self, file: &Path) -> bool {
            self.session
                .opened()
                .is_some_and(|open| open.editing.artwork.may_replace(file))
        }

        pub(crate) fn modified(&self) -> bool {
            self.session.modified()
        }

        pub(crate) fn artwork_write_for(&self, path: &Path) -> Option<(PathBuf, Vec<u8>)> {
            self.window.artwork_write_for(&self.session, path)
        }

        pub(crate) fn audio_file(&self) -> Option<PathBuf> {
            self.session.opened()?.editing.audio_file()
        }

        pub(crate) fn answer_audio(&mut self, result: AudioJob) {
            self.session.update(Action::CheckAudio);
            let ticket = self.session.audio_ticket().expect("song has audio");
            self.answer(Answer::Audio { ticket, result });
        }

        pub(crate) fn answer_timing(&mut self, result: TimingJob) {
            let ticket = self.session.timing_ticket().expect("search is pending");
            self.answer(Answer::Timing { ticket, result });
        }

        pub(crate) fn answer_ffmpeg(&mut self, result: InstallJob) {
            let ticket = self.session.ffmpeg_ticket().expect("install is pending");
            self.answer(Answer::Ffmpeg { ticket, result });
        }

        pub(crate) fn answer_tracker_install(&mut self, tracker: Tracker, result: InstallJob) {
            let ticket = self
                .session
                .tracker_install_ticket(tracker)
                .expect("tracker install is pending");
            self.answer(Answer::TrackerInstall {
                ticket,
                tracker,
                result,
            });
        }

        pub(crate) fn strip(&mut self) -> Option<notefield::Strip<'_>> {
            self.window.strip(&self.session)
        }

        pub(crate) fn strip_visible(&self) -> bool {
            let file = self
                .session
                .opened()
                .and_then(|open| open.editing.audio_file());
            self.session.settings().waveform
                && (self.session.settings().frequencies
                    && self
                        .window
                        .spectrum
                        .as_ref()
                        .and_then(|spectrum| spectrum.for_file(file.as_deref()))
                        .is_some()
                    || self
                        .session
                        .analysis()
                        .waveform
                        .as_ref()
                        .and_then(|waveform| waveform.for_file(file.as_deref()))
                        .is_some())
        }

        pub(crate) fn title(&self) -> String {
            self.window.title(&self.session)
        }

        pub(crate) fn answer_save_changes(&mut self, answer: panels::SaveChanges) {
            self.window.answer_save_changes(&mut self.session, answer);
        }

        pub(crate) fn apply(&mut self, action: Action) {
            self.window.apply(&mut self.session, action);
        }

        pub(crate) fn answer(&mut self, answer: Answer) {
            self.window.answer(&mut self.session, answer);
        }

        pub(crate) fn is_playing(&self) -> bool {
            self.session.playback().is_playing()
        }
    }

    impl std::ops::Deref for Editor {
        type Target = Window;
        fn deref(&self) -> &Window {
            &self.window
        }
    }
    impl std::ops::DerefMut for Editor {
        fn deref_mut(&mut self) -> &mut Window {
            &mut self.window
        }
    }

    /// Whether a test sends a key or pointer down or up.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Press {
        /// The key or pointer goes down.
        Down,
        /// The key or pointer comes up.
        Up,
    }

    /// The format chapter, embedded at compile time so the tests do no I/O.
    pub(crate) const SPEC: &str = include_str!("../../../../docs/src/format.md");

    /// The format chapter's full example song.
    pub(crate) fn example() -> &'static [u8] {
        let start = SPEC
            .rfind("```json\n")
            .unwrap()
            .saturating_add("```json\n".len());
        let end = start.saturating_add(
            SPEC.as_bytes()[start..]
                .windows(3)
                .position(|part| part == b"```")
                .unwrap(),
        );
        &SPEC.as_bytes()[start..end]
    }

    pub(crate) fn window(app: Editor) -> Harness<'static, Editor> {
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_ui_state(|ui, app: &mut Editor| app.ui(ui), app);
        harness.run();
        harness
    }

    pub(crate) fn with_demo() -> Harness<'static, Editor> {
        let mut app = Editor::new(&[]);
        app.answer(Answer::Opened {
            path: PathBuf::from("demo.json"),
            bytes: charter_stepmania::demo::song().to_json().unwrap(),
        });
        window(app)
    }

    /// A file dropped on the window, held in memory.
    #[derive(Debug)]
    pub(crate) struct Dropped(pub(crate) &'static str, pub(crate) Vec<u8>);

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &Path {
            Path::new(self.0)
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            Ok(self.1.clone())
        }
    }

    /// Accepts every `sm` document, standing in for the StepMania plugin.
    #[derive(Debug)]
    pub(crate) struct AnySm;

    #[expect(
        clippy::missing_trait_methods,
        reason = "a test plugin: the trait's defaults for every optional method"
    )]
    impl RulesetPlugin for AnySm {
        fn id(&self) -> &'static str {
            "sm"
        }

        fn check(
            &self,
            _: charter_document::DocumentView<'_>,
        ) -> Result<(), Box<dyn Error + Send + Sync>> {
            Ok(())
        }

        fn demo_song(&self) -> Option<ValidDocument> {
            Some(charter_stepmania::demo::song())
        }
    }

    /// Refuses an `sm` document with a note on the fourth lane, which no format rule does.
    #[derive(Debug)]
    pub(crate) struct NoFourthLane;

    #[expect(
        clippy::missing_trait_methods,
        reason = "a test plugin: the trait's defaults for every optional method"
    )]
    impl RulesetPlugin for NoFourthLane {
        fn id(&self) -> &'static str {
            "sm"
        }

        fn check(
            &self,
            document: charter_document::DocumentView<'_>,
        ) -> Result<(), Box<dyn Error + Send + Sync>> {
            let fourth = Some(LaneSpan::new(LaneIndex::new(3), LaneCount::ONE));
            let on_fourth = |chart: &Chart| {
                chart
                    .objects
                    .iter()
                    .any(|object| object.position.lanes() == fourth)
            };
            if document.charts.iter().any(on_fourth) {
                return Err("a note on lane 4".into());
            }
            Ok(())
        }
    }

    pub(crate) const PLUGINS: &[&dyn RulesetPlugin] = &[&AnySm];

    pub(crate) fn editable_demo() -> Harness<'static, Editor> {
        let mut app = Editor::new(PLUGINS);
        app.apply(Action::OpenDemo);
        window(app)
    }

    /// The lanes of the open chart's objects on `tick`, lowest first.
    pub(crate) fn lanes_at(harness: &Harness<'_, Editor>, tick: i32) -> Vec<u16> {
        let song = harness.state().song().unwrap();
        let chart = song.chart().unwrap();
        let mut lanes: Vec<u16> = chart
            .objects
            .iter()
            .filter(|object| object.tick == Tick::new(tick))
            .filter_map(|object| match object.position {
                Position::Lane { index, .. } => Some(u16::from(index)),
                Position::Plane { .. } => None,
            })
            .collect();
        lanes.sort_unstable();
        lanes
    }

    pub(crate) fn cursor_shows(harness: &Harness<'_, Editor>, position: &str) -> bool {
        harness
            .query_by_label(&format!("Cursor at {position}"))
            .is_some()
    }

    /// Presses and releases each of `keys` in turn, all in the next frame, as a fast typist does
    /// when frames are slow. Queued events would each get a frame of their own.
    pub(crate) fn tap_in_one_frame(harness: &mut Harness<'_, Editor>, keys: &[egui::Key]) {
        for &key in keys {
            for pressed in [true, false] {
                harness.input_mut().events.push(egui::Event::Key {
                    key,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                    physical_key: None,
                });
            }
        }
    }

    /// A key event as a keyboard sends it: what the layout makes of the key under `modifiers`,
    /// and where the key sits.
    pub(crate) fn keyboard(
        key: egui::Key,
        place: egui::Key,
        press: Press,
        modifiers: egui::Modifiers,
    ) -> egui::Event {
        egui::Event::Key {
            key,
            pressed: matches!(press, Press::Down),
            repeat: false,
            modifiers,
            physical_key: Some(place),
        }
    }

    /// What starts on `lane` at `tick` in the open chart, as the format writes it.
    pub(crate) fn note_at(
        harness: &Harness<'_, Editor>,
        tick: i32,
        lane: u16,
    ) -> Option<serde_json::Value> {
        let song = harness.state().song()?;
        let chart = song.chart()?;
        chart
            .objects
            .iter()
            .find(|object| {
                object.tick == Tick::new(tick)
                    && matches!(object.position, Position::Lane { index, .. } if index == LaneIndex::new(lane))
            })
            .map(|object| {
                serde_json::json!({ "kind": object.kind.to_string(), "shape": object.shape })
            })
    }

    pub(crate) fn tap() -> serde_json::Value {
        serde_json::json!({ "kind": "tap", "shape": "instant" })
    }

    pub(crate) fn hold(duration: u32) -> serde_json::Value {
        serde_json::json!({ "kind": "hold", "shape": { "sustain": { "duration": duration } } })
    }

    pub(crate) fn mine() -> serde_json::Value {
        serde_json::json!({ "kind": "mine", "shape": "instant" })
    }

    /// Presses the lane key for `lane` under Shift, which a US layout reports as a symbol.
    pub(crate) fn shift_down(harness: &Harness<'_, Editor>, symbol: egui::Key, place: egui::Key) {
        let shift = egui::Modifiers::SHIFT;
        harness.event(egui::Event::ModifiersChanged(shift));
        harness.event(keyboard(symbol, place, Press::Down, shift));
    }

    /// An `sm` song with one four-lane chart of taps walking across the lanes a sixteenth apart.
    pub(crate) fn four_taps() -> Vec<u8> {
        let tap = |tick: i32, lane: u16| {
            serde_json::json!({ "tick": tick, "position": { "lane": { "index": lane } },
                                "kind": "tap", "shape": "instant" })
        };
        let song = serde_json::json!({
            "format_version": 0,
            "ruleset": { "id": "sm", "version": "1" },
            "metadata": { "title": "Four", "artist": "a", "audio": "a.ogg" },
            "timing": { "offset_seconds": 0.0, "events": [ { "tick": 0, "kind": { "bpm": 120.0 } } ] },
            "charts": [ { "name": "Easy", "lanes": 4,
                          "objects": [tap(0, 0), tap(240, 1), tap(480, 2), tap(720, 3)] } ]
        });
        serde_json::to_vec(&song).unwrap()
    }

    pub(crate) fn editable_four_taps() -> Harness<'static, Editor> {
        let mut app = Editor::new(PLUGINS);
        app.answer(Answer::Opened {
            path: (Path::new("four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        window(app)
    }

    pub(crate) fn note_count(harness: &Harness<'_, Editor>) -> usize {
        let song = harness.state().song().unwrap();
        song.chart().unwrap().objects.len()
    }

    pub(crate) fn nothing_selected(harness: &Harness<'_, Editor>) -> bool {
        harness.query_by_label_contains("selected").is_none()
    }

    /// Types `text` over the song panel's field `label`, then presses Enter.
    pub(crate) fn retype(harness: &mut Harness<'_, Editor>, label: &str, text: &str) {
        harness
            .get_by_role_and_label(Role::TextInput, label)
            .focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.key_press(egui::Key::Backspace);
        harness
            .get_by_role_and_label(Role::TextInput, label)
            .type_text(text);
        harness.key_press(egui::Key::Enter);
        harness.run();
    }

    pub(crate) fn metadata(harness: &Harness<'_, Editor>) -> charter_document::Metadata {
        let song = harness.state().song().unwrap();
        song.document().metadata.clone()
    }

    pub(crate) fn picture(bytes: &[u8]) -> Picture {
        (
            bytes.to_vec(),
            charter_session::Preview {
                size: [4, 4],
                rgba: [255, 0, 0, 255].repeat(16),
            },
        )
    }

    pub(crate) fn artwork_name(harness: &Harness<'_, Editor>) -> Option<String> {
        metadata(harness).artwork.map(|path| path.to_string())
    }

    /// Where the middle of `lane` meets the line of `tick` on screen, `below` points lower.
    pub(crate) fn spot(
        harness: &Harness<'_, Editor>,
        lane: u16,
        tick: i32,
        below: f32,
    ) -> egui::Pos2 {
        let area = harness.get_by_label("Notefield").rect();
        let app = harness.state();
        let song = app.song().unwrap();
        let chart = song.chart().unwrap();
        let timing = song.timing();
        let lanes = chart.lanes.map_or(0, u16::from);
        let field = notefield::Field::new(
            area,
            lanes,
            timing.time_at(song.cursor()),
            app.open.as_ref().unwrap().zoom,
            app.strip_visible(),
        );
        let x = field
            .columns
            .span(LaneIndex::new(lane), LaneCount::ONE)
            .center();
        egui::pos2(x, field.view.y(timing.time_at(Tick::new(tick))) + below)
    }

    pub(crate) fn press(
        harness: &Harness<'_, Editor>,
        pos: egui::Pos2,
        press: Press,
        modifiers: egui::Modifiers,
    ) {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: matches!(press, Press::Down),
            modifiers,
        });
    }

    pub(crate) fn click(
        harness: &mut Harness<'_, Editor>,
        pos: egui::Pos2,
        modifiers: egui::Modifiers,
    ) {
        harness.hover_at(pos);
        harness.event(egui::Event::ModifiersChanged(modifiers));
        press(harness, pos, Press::Down, modifiers);
        press(harness, pos, Press::Up, modifiers);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        harness.run();
    }

    pub(crate) fn drag(
        harness: &mut Harness<'_, Editor>,
        from: egui::Pos2,
        to: egui::Pos2,
        modifiers: egui::Modifiers,
    ) {
        harness.hover_at(from);
        harness.event(egui::Event::ModifiersChanged(modifiers));
        press(harness, from, Press::Down, modifiers);
        for step in 1..=4 {
            harness
                .hover_at(from.lerp(to, f32::from(u16::try_from(step).unwrap_or(u16::MAX)) / 4.0));
        }
        press(harness, to, Press::Up, modifiers);
        harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        harness.run();
    }

    pub(crate) fn lane_x(harness: &Harness<'_, Editor>, lane: u16) -> f32 {
        field(harness)
            .columns
            .span(LaneIndex::new(lane), LaneCount::ONE)
            .center()
    }

    pub(crate) fn select_note(harness: &mut Harness<'_, Editor>, lane: u16, tick: i32) {
        let pos = on_line(harness, lane_x(harness, lane), tick);
        click(harness, pos, egui::Modifiers::NONE);
    }

    /// The one request the window made since the last were taken.
    pub(crate) fn request(harness: &mut Harness<'_, Editor>) -> Request {
        let mut requests = harness.state_mut().take_requests();
        assert_eq!(requests.len(), 1, "{requests:?}");
        requests.remove(0)
    }

    /// Whether `bytes` hold a song whose open chart has a tap on `lane` at `tick`.
    pub(crate) fn holds_tap(bytes: &[u8], tick: i32, lane: u16) -> bool {
        let song = ValidDocument::from_json(bytes).unwrap();
        song.charts[0].objects.iter().any(|object| {
            object.tick == Tick::new(tick)
                && object.position.lanes()
                    == Some(LaneSpan::new(LaneIndex::new(lane), LaneCount::ONE))
        })
    }

    /// The four taps with one more placed, so there is something to lose.
    pub(crate) fn edited_four_taps() -> Harness<'static, Editor> {
        let mut harness = editable_four_taps();
        harness.key_press(egui::Key::Num4);
        harness.run();
        harness
    }

    /// Asks to close the window as its close button does, and runs the one frame that answers.
    pub(crate) fn close(harness: &mut Harness<'_, Editor>) {
        let root = harness.input_mut().viewports.entry(egui::ViewportId::ROOT);
        root.or_default().events.push(egui::ViewportEvent::Close);
        harness.step();
    }

    /// Whether the last frame sent `command` to the host's window.
    pub(crate) fn sent(harness: &Harness<'_, Editor>, command: &egui::ViewportCommand) -> bool {
        let output = harness
            .output()
            .viewport_output
            .get(&egui::ViewportId::ROOT);
        output.is_some_and(|viewport| viewport.commands.contains(command))
    }

    pub(crate) fn asks_to_save(harness: &Harness<'_, Editor>) -> bool {
        harness
            .query_by_label("Save changes to four.json?")
            .is_some()
    }

    /// Shows the settings page named `name`.
    pub(crate) fn settings_page(harness: &mut Harness<'_, Editor>, name: &str) {
        harness.get_by_label(name).click();
        harness.run();
    }

    /// The demo, open for editing with the notefield running `direction`.
    pub(crate) fn turned_demo(direction: Direction) -> Harness<'static, Editor> {
        let settings = Settings {
            direction,
            ..Settings::default()
        };
        let mut app = Editor::new(PLUGINS).with_settings(settings);
        app.apply(Action::OpenDemo);
        window(app)
    }

    /// Where the middle of `lane` meets the line of `tick` on screen, however the notefield runs.
    pub(crate) fn turned_spot(harness: &Harness<'_, Editor>, lane: u16, tick: i32) -> egui::Pos2 {
        let area = harness.get_by_label("Notefield").rect();
        let app = harness.state();
        let song = app.song().unwrap();
        let chart = song.chart().unwrap();
        let timing = song.timing();
        let lanes = chart.lanes.map_or(0, u16::from);
        let flip = Flip {
            area,
            direction: app.settings().direction,
        };
        let field = notefield::Field::new(
            flip.field(),
            lanes,
            timing.time_at(song.cursor()),
            app.open.as_ref().unwrap().zoom,
            app.strip_visible(),
        );
        let x = field
            .columns
            .span(LaneIndex::new(lane), LaneCount::ONE)
            .center();
        flip.pos(egui::pos2(x, field.view.y(timing.time_at(Tick::new(tick)))))
    }

    /// Clicks what `label` names in the song panel, scrolled into view first, since the panel
    /// runs past the bottom of the test's window.
    pub(crate) fn click_in_panel(harness: &mut Harness<'_, Editor>, label: &str) {
        harness.get_by_label(label).scroll_to_me();
        harness.run();
        harness.get_by_label(label).click();
        harness.run();
    }

    pub(crate) fn bpm_field<'a>(harness: &'a Harness<'_, Editor>) -> egui_kittest::Node<'a> {
        harness.get_by_role_and_label(Role::TextInput, "BPM")
    }

    /// Types `text` over whatever the BPM field holds, then presses `key`.
    pub(crate) fn enter_bpm(harness: &mut Harness<'_, Editor>, text: &str, key: egui::Key) {
        bpm_field(harness).focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        bpm_field(harness).type_text(text);
        harness.run();
        harness.key_press(key);
        harness.run();
    }

    /// The tick and BPM of the change in effect at the cursor.
    pub(crate) fn bpm_at_cursor(harness: &Harness<'_, Editor>) -> Option<(i64, String)> {
        let song = harness.state().song()?;
        let (tick, bpm) = song.bpm()?;
        let tick = serde_json::to_value(tick).ok()?.as_i64()?;
        let value = f64::from(bpm);
        let one = (value * 10.0).round() / 10.0;
        let shown = if (value - one).abs() < 1e-5 {
            charter_document::Bpm::try_from(one)
                .map_or_else(|_| bpm.to_string(), |bpm| bpm.to_string())
        } else {
            bpm.to_string()
        };
        Some((tick, shown))
    }

    /// The tick and time of the first note after the start of the open chart.
    pub(crate) fn first_note(harness: &Harness<'_, Editor>) -> (Tick, f64) {
        let song = harness.state().song().unwrap();
        let chart = song.chart().unwrap();
        let note = chart
            .objects
            .iter()
            .find(|note| note.tick > Tick::new(0))
            .unwrap();
        (note.tick, song.timing().time_at(note.tick).seconds())
    }

    pub(crate) fn meter_field<'a>(harness: &'a Harness<'_, Editor>) -> egui_kittest::Node<'a> {
        harness.get_by_role_and_label(Role::TextInput, "Meter")
    }

    pub(crate) fn section_field<'a>(harness: &'a Harness<'_, Editor>) -> egui_kittest::Node<'a> {
        harness.get_by_role_and_label(Role::TextInput, "Section here")
    }

    /// Types `text` over whatever the section field holds, then presses `key`.
    pub(crate) fn enter_section(harness: &mut Harness<'_, Editor>, text: &str, key: egui::Key) {
        section_field(harness).focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        section_field(harness).type_text(text);
        harness.run();
        harness.key_press(key);
        harness.run();
    }

    pub(crate) fn marker_texts(harness: &Harness<'_, Editor>) -> Vec<String> {
        let song = harness.state().song().unwrap();
        let markers = &song.document().document().markers;
        markers.iter().map(|marker| marker.text.clone()).collect()
    }

    pub(crate) fn four_taps_at(path: &str) -> Harness<'static, Editor> {
        let mut app = Editor::new(PLUGINS);
        app.answer(Answer::Opened {
            path: (Path::new(path)).to_path_buf(),
            bytes: four_taps(),
        });
        window(app)
    }

    /// Four taps whose audio the host has loaded.
    pub(crate) fn playable() -> Harness<'static, Editor> {
        let mut harness = four_taps_at("/songs/four.json");
        harness.state_mut().answer_audio(AudioJob::Ready {
            file: (Path::new("/songs/a.ogg")).to_path_buf(),
            seconds: 60.0,
        });
        harness.run();
        harness
    }

    pub(crate) fn space(harness: &mut Harness<'_, Editor>) {
        harness.key_press(egui::Key::Space);
        harness.run();
    }

    /// Moves the playhead of a playing song to `seconds`, as the host reports each frame.
    pub(crate) fn play_to(harness: &mut Harness<'_, Editor>, seconds: f64) {
        harness.state_mut().answer(Answer::Playhead(seconds));
        harness.run();
    }

    pub(crate) fn playable_with(settings: Settings) -> Harness<'static, Editor> {
        let mut app = Editor::new(PLUGINS).with_settings(settings);
        app.answer(Answer::Opened {
            path: (Path::new("/songs/four.json")).to_path_buf(),
            bytes: four_taps(),
        });
        let mut harness = window(app);
        harness.state_mut().answer_audio(AudioJob::Ready {
            file: (Path::new("/songs/a.ogg")).to_path_buf(),
            seconds: 2.0,
        });
        harness.run();
        harness
    }

    pub(crate) fn clicks_played(harness: &mut Harness<'_, Editor>) -> Vec<(f64, Tone)> {
        space(harness);
        let Request::Play { clicks, .. } = request(harness) else {
            panic!("expected play");
        };
        clicks
    }

    /// Four taps whose two seconds of audio have loaded, with the timing window open.
    pub(crate) fn listening(settings: Settings) -> Harness<'static, Editor> {
        let mut harness = playable_with(settings);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::T);
        harness.run();
        harness.state_mut().take_requests();
        harness
    }

    /// Where a play started, what it loops and what clicks over it.
    type Played = (f64, Option<(f64, f64)>, Vec<(f64, Tone)>);

    pub(crate) fn played(harness: &mut Harness<'_, Editor>) -> Played {
        let requests = harness.state_mut().take_requests();
        let play = requests.into_iter().rev().find_map(|request| {
            if let Request::Play {
                from,
                looping,
                clicks,
                ..
            } = request
            {
                Some((
                    from.seconds(),
                    looping.map(|region| (region.start().seconds(), region.end().seconds())),
                    clicks,
                ))
            } else {
                None
            }
        });
        play.expect("a play")
    }

    /// Four lanes at 120 BPM that change to 150 BPM at the second beat, with a section at the
    /// first eighth.
    pub(crate) fn timed_song() -> Harness<'static, Editor> {
        let song = serde_json::json!({
            "format_version": 0,
            "ruleset": { "id": "sm", "version": "0.1.0" },
            "metadata": { "title": "Timed", "artist": "a", "audio": "a.ogg" },
            "timing": { "offset_seconds": 0.0, "events": [
                { "tick": 0, "kind": { "bpm": 120.0 } },
                { "tick": 960, "kind": { "bpm": 150.0 } }
            ] },
            "markers": [ { "tick": 480, "kind": "section", "text": "Drop" } ],
            "charts": [ { "name": "Easy", "lanes": 4 } ]
        });
        let mut app = Editor::new(PLUGINS);
        app.answer(Answer::Opened {
            path: (Path::new("timed.json")).to_path_buf(),
            bytes: serde_json::to_vec(&song).unwrap(),
        });
        window(app)
    }

    pub(crate) fn field(harness: &Harness<'_, Editor>) -> notefield::Field {
        let area = harness.get_by_label("Notefield").rect();
        let app = harness.state();
        let song = app.song().unwrap();
        let chart = song.chart().unwrap();
        let lanes = chart.lanes.map_or(0, u16::from);
        let fixed = app
            .settings()
            .lane_width
            .and_then(|width| u16::try_from(width.get()).ok())
            .map(f32::from);
        notefield::Field::sized(
            area,
            lanes,
            (
                song.timing().time_at(song.cursor()),
                app.open.as_ref().unwrap().zoom,
            ),
            (app.strip_visible(), fixed),
        )
    }

    /// Where the line of `tick` crosses the column at `x`.
    pub(crate) fn on_line(harness: &Harness<'_, Editor>, x: f32, tick: i32) -> egui::Pos2 {
        let field = field(harness);
        let song = harness.state().song().unwrap();
        let y = field.view.y(song.timing().time_at(Tick::new(tick)));
        egui::pos2(x, y)
    }

    pub(crate) fn event_ticks(harness: &Harness<'_, Editor>) -> Vec<Tick> {
        let song = harness.state().song().unwrap();
        let timing = song.timing();
        let mut ticks: Vec<_> = timing
            .anchors
            .iter()
            .map(|anchor| anchor.tick)
            .chain(timing.events.iter().map(|event| event.tick))
            .collect();
        ticks.sort_unstable();
        ticks
    }

    /// The timing window open over `timed_song`, laid out a bar a row, as the gesture tests
    /// measure their spots.
    pub(crate) fn syncing() -> Harness<'static, Editor> {
        let mut harness = timed_song();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::T);
        harness.run();
        harness
            .state_mut()
            .sync
            .set_layout(charter_timing::rows::Layout::Bars);
        harness.run();
        harness
    }

    /// Where `tick` lies across its bar's row in the timing window, a bar a row with a tenth of
    /// the bar before showing ahead of its downbeat.
    pub(crate) fn in_row(harness: &Harness<'_, Editor>, tick: i32) -> egui::Pos2 {
        let song = harness.state().song().unwrap();
        let measure = song.timing().measures_from(Tick::new(tick)).next().unwrap();
        let row = harness
            .get_by_label(&format!("Measure {}", measure.number))
            .rect();
        let lead = charter_timing::rows::LEAD_IN;
        let across =
            crate::cast::f64_f32((measure.fraction(Tick::new(tick)) + lead) / (1.0 + lead));
        egui::pos2(row.left() + across * row.width(), row.top() + 30.0)
    }

    pub(crate) fn seconds_at(harness: &Harness<'_, Editor>, tick: i32) -> f64 {
        let song = harness.state().song().unwrap();
        song.timing().time_at(Tick::new(tick)).seconds()
    }

    pub(crate) fn anchor_seconds(harness: &Harness<'_, Editor>) -> Vec<f64> {
        let song = harness.state().song().unwrap();
        song.anchors()
            .iter()
            .map(|pin| pin.seconds.seconds())
            .collect()
    }

    #[expect(
        clippy::non_ascii_literal,
        reason = "the test clicks the Reset timing menu label with its ellipsis"
    )]
    pub(crate) fn reset_from_the_menu(harness: &mut Harness<'_, Editor>) {
        harness.query_all_by_label("Timing").next().unwrap().click();
        harness.run();
        harness.get_by_label("Reset timing…").click();
        harness.run();
    }

    #[expect(
        clippy::non_ascii_literal,
        reason = "the test clicks the Find timing menu label with its ellipsis"
    )]
    pub(crate) fn find_from_the_menu(harness: &mut Harness<'_, Editor>) {
        harness.query_all_by_label("Timing").next().unwrap().click();
        harness.run();
        harness.get_by_label("Find timing with Beat This!…").click();
        harness.run();
    }

    /// The timed song with its audio loaded and one strong onset `seconds` in.
    pub(crate) fn syncing_with_an_onset(seconds: f64) -> Harness<'static, Editor> {
        let mut harness = syncing();
        let file = harness.state().audio_file().unwrap();
        harness.state_mut().answer_audio(AudioJob::Ready {
            file: file.clone(),
            seconds: 60.0,
        });
        let onset = charter_audio::Onset {
            seconds,
            strength: 1.0,
        };
        harness.state_mut().answer_audio(AudioJob::OnsetsReady {
            file,
            onsets: vec![onset].into(),
        });
        harness.run();
        harness.state_mut().take_requests();
        harness
    }

    /// Reads `offset,bpm` as a timing, standing in for a game's timing format.
    #[derive(Debug)]
    pub(crate) struct Importer;

    #[expect(
        clippy::missing_trait_methods,
        reason = "a test plugin: the trait's defaults for every optional method"
    )]
    impl RulesetPlugin for Importer {
        fn id(&self) -> &'static str {
            "importer"
        }

        fn check(
            &self,
            _: charter_document::DocumentView<'_>,
        ) -> Result<(), Box<dyn Error + Send + Sync>> {
            Ok(())
        }

        fn timing_format(&self) -> Option<charter_plugin::TimingFormat> {
            Some(charter_plugin::TimingFormat {
                name: "test timing",
                extensions: &["tim"],
                example: "0,120",
            })
        }

        fn import_timing(
            &self,
            text: &str,
            _: &ValidDocument,
        ) -> Result<charter_plugin::ImportedTiming, Box<dyn Error + Send + Sync>> {
            let (offset, bpm) = text.trim().split_once(',').ok_or("no comma")?;
            let timing = serde_json::from_value(serde_json::json!({
                "anchors": [ { "tick": 0, "seconds": offset.parse::<f64>()? } ],
                "tempo": bpm.parse::<f64>()?,
                "events": []
            }))?;
            Ok(charter_plugin::ImportedTiming {
                timing,
                left_out: vec!["kiai time".to_owned()],
            })
        }
    }

    /// Reads the same text differently depending on the destination game's ruleset.
    #[derive(Debug)]
    pub(crate) struct ContextImporter;

    #[expect(
        clippy::missing_trait_methods,
        reason = "a test plugin: the trait's defaults for every optional method"
    )]
    impl RulesetPlugin for ContextImporter {
        fn id(&self) -> &'static str {
            "context-importer"
        }

        fn check(
            &self,
            _: charter_document::DocumentView<'_>,
        ) -> Result<(), Box<dyn Error + Send + Sync>> {
            Ok(())
        }

        fn timing_format(&self) -> Option<charter_plugin::TimingFormat> {
            Some(charter_plugin::TimingFormat {
                name: "context timing",
                extensions: &["tim"],
                example: "0,120",
            })
        }

        fn import_timing(
            &self,
            text: &str,
            into: &ValidDocument,
        ) -> Result<charter_plugin::ImportedTiming, Box<dyn Error + Send + Sync>> {
            let bpm = if into.document().ruleset.id.as_str() == "ttr" {
                "208.1"
            } else {
                "150"
            };
            Importer.import_timing(&format!("{text},{bpm}"), into)
        }
    }

    pub(crate) const IMPORTING: &[&dyn RulesetPlugin] = &[&AnySm, &Importer];
    pub(crate) const CONTEXT_IMPORTING: &[&dyn RulesetPlugin] = &[
        &charter_stepmania::Plugin,
        &charter_ttr::Plugin,
        &ContextImporter,
    ];

    #[expect(
        clippy::non_ascii_literal,
        reason = "the import test opens the Import timing menu label with its ellipsis"
    )]
    pub(crate) fn importing() -> Harness<'static, Editor> {
        let mut app = Editor::new(IMPORTING);
        app.apply(Action::OpenDemo);
        let mut harness = window(app);
        // The menu, which comes before the song panel's section of the same name.
        harness.query_all_by_label("Timing").next().unwrap().click();
        harness.run();
        harness.get_by_label("Import timing…").click();
        harness.run();
        harness
    }

    pub(crate) fn moments(harness: &Harness<'_, Editor>) -> Vec<f64> {
        let song = harness.state().song().unwrap();
        song.anchors()
            .iter()
            .map(|pin| pin.seconds.seconds())
            .collect()
    }

    pub(crate) fn peaks() -> Arc<Peaks> {
        let frames = vec![[0.25, -0.25]; 4000];
        Arc::new(Peaks::of(&charter_audio::Track::from_frames(1000, frames)))
    }

    /// The four taps edited and serialized for a restore-dialog test.
    pub(crate) fn autosaved_four_taps() -> (Harness<'static, Editor>, Vec<u8>) {
        let harness = edited_four_taps();
        let open = harness.state().session.opened().unwrap();
        let bytes = open.editing.autosave().unwrap();
        (harness, bytes)
    }

    pub(crate) fn restore_prompt(harness: &Harness<'_, Editor>) -> bool {
        harness
            .query_by_label("Restore unsaved changes to four.json?")
            .is_some()
    }

    /// The StepMania and Tap Tap Revenge plugins, which start songs.
    pub(crate) const GAMES: &[&dyn RulesetPlugin] =
        &[&charter_stepmania::Plugin, &charter_ttr::Plugin];

    pub(crate) fn new_song_dialog() -> Harness<'static, Editor> {
        let mut harness = window(Editor::new(GAMES));
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        harness.run();
        harness
    }

    pub(crate) fn dialog_open(harness: &Harness<'_, Editor>) -> bool {
        harness.query_by_label("Create").is_some()
    }

    pub(crate) fn charts(harness: &Harness<'_, Editor>) -> Vec<(String, Option<LaneCount>)> {
        let song = harness.state().song().unwrap();
        let charts = &song.document().document().charts;
        charts
            .iter()
            .map(|chart| (chart.name.clone(), chart.lanes))
            .collect()
    }

    pub(crate) fn lanes(n: u16) -> Option<LaneCount> {
        LaneCount::new(n)
    }

    pub(crate) fn created() -> Harness<'static, Editor> {
        let mut harness = new_song_dialog();
        harness.get_by_label("Create").click();
        harness.run();
        harness
    }

    /// A file dropped on the window that only a path stands for.
    #[derive(Debug)]
    pub(crate) struct DroppedPath(pub(crate) &'static str);

    impl egui::DroppedFile for DroppedPath {
        fn path(&self) -> &Path {
            Path::new(self.0)
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            Err("not read in tests".to_owned())
        }
    }

    /// Drops the file at `path` on the window, and forgets the tags it asks the host for.
    pub(crate) fn drop_file(harness: &mut Harness<'_, Editor>, path: &'static str) {
        drop_keeping_requests(harness, path);
        let state = harness.state_mut();
        for request in state.take_requests() {
            if !matches!(request, Request::ReadTags { .. }) {
                state.requests.push(request);
            }
        }
    }

    pub(crate) fn drop_keeping_requests(harness: &mut Harness<'_, Editor>, path: &'static str) {
        harness
            .input_mut()
            .dropped_files
            .push(Arc::new(DroppedPath(path)));
        harness.run();
    }

    pub(crate) fn read_tags(
        harness: &mut Harness<'_, Editor>,
        path: &str,
        title: &str,
        artist: &str,
    ) {
        let file = Path::new(path);
        let (title, artist) = (Some(title.to_owned()), Some(artist.to_owned()));
        harness.state_mut().answer(Answer::TagsRead {
            file: (file).to_path_buf(),
            title,
            artist,
        });
        harness.run();
    }

    pub(crate) fn field_value(harness: &Harness<'_, Editor>, label: &str) -> Option<String> {
        harness
            .get_by_role_and_label(Role::TextInput, label)
            .value()
    }

    pub(crate) fn facts(harness: &Harness<'_, Editor>) -> (String, String) {
        let song = harness.state().song().unwrap();
        let metadata = &song.document().document().metadata;
        (metadata.title.clone(), metadata.artist.clone())
    }

    pub(crate) const OFFER: &str = "Do you want to import song metadata from tags?";

    pub(crate) fn offset_field<'a>(harness: &'a Harness<'_, Editor>) -> egui_kittest::Node<'a> {
        harness.get_by_role_and_label(Role::TextInput, "Offset")
    }

    pub(crate) fn offset(harness: &Harness<'_, Editor>) -> serde_json::Value {
        let song = harness.state().song().unwrap();
        serde_json::to_value(song.document().timing().time_at(Tick::new(0)).seconds()).unwrap()
    }

    pub(crate) fn enter_offset(harness: &mut Harness<'_, Editor>, text: &str) {
        offset_field(harness).focus();
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        offset_field(harness).type_text(text);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
    }

    pub(crate) fn no_audio(harness: &Harness<'_, Editor>) -> bool {
        harness.query_by_label_contains("No audio yet").is_some()
    }

    pub(crate) fn audio(harness: &Harness<'_, Editor>) -> String {
        let song = harness.state().song().unwrap();
        song.document()
            .document()
            .metadata
            .audio
            .as_str()
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use crate::window::test_support::*;

    #[test]
    fn named_key_press_and_release_set_the_event_state() {
        let down = keyboard(
            egui::Key::Num1,
            egui::Key::Num1,
            Press::Down,
            egui::Modifiers::NONE,
        );
        let up = keyboard(
            egui::Key::Num1,
            egui::Key::Num1,
            Press::Up,
            egui::Modifiers::NONE,
        );
        assert!(matches!(down, egui::Event::Key { pressed: true, .. }));
        assert!(matches!(up, egui::Event::Key { pressed: false, .. }));
    }

    #[test]
    fn a_loop_region_requires_its_end_after_its_start() {
        let start = ResolvedTime::from_seconds(0.5).unwrap();
        let end = ResolvedTime::from_seconds(1.5).unwrap();
        let region = LoopRegion::new(start, end).unwrap();
        assert_eq!((region.start(), region.end()), (start, end));
        assert_eq!(LoopRegion::new(start, start), None);
        assert_eq!(LoopRegion::new(end, start), None);
    }

    #[test]
    fn a_preview_that_is_not_a_time_says_so() {
        let mut harness = editable_demo();
        retype(&mut harness, "Preview", "soon");
        assert!(
            harness
                .query_by_label_contains("soon is not a time")
                .is_some()
        );
        assert_eq!(metadata(&harness).preview, None);
    }
    #[test]
    fn space_before_the_audio_is_ready_says_so() {
        let mut harness = four_taps_at("/songs/four.json");
        space(&mut harness);
        assert_eq!(harness.state_mut().take_requests(), []);
        assert!(harness.query_by_label_contains("still loading").is_some());
    }
    #[test]
    fn a_message_can_be_dismissed() {
        let mut harness = editable_demo();
        space(&mut harness);
        harness.get_by_label("Dismiss").click();
        harness.run();
        assert_eq!(harness.state().message(), None);
        assert!(harness.query_by_label("Dismiss").is_none());
    }
}
