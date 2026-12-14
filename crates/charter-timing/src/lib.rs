//! The timing window: the song's audio laid out either by bars or by fixed spans of time, so a
//! correct map lines its beats up down the rows and a wrong one shows. Every BPM change is an
//! anchor, pinning a beat to a moment of the audio; the tempo between anchors follows from where
//! they are. The window measures the map against the onsets its host found, and the interaction
//! follows the Beatline specification: the verb is visible, Shift means finer, Ctrl switches from
//! the beat to the audio.
//!
//! The window reads a song and draws it; what the user asks of it comes back as [`Command`]s,
//! which its host carries out, since the host owns the song, its history and its playback. The
//! host says through [`TimingWindow::refused`] when an edit could not be made. Pointer,
//! keyboard and row painting internals live in private modules; the crate root keeps the public
//! surface and per-frame shared state.

mod accuracy;
mod draw;
pub mod grid;
mod keyboard;
mod panel;
mod pointer;
pub mod rows;

use charter_audio::{Onset, Peaks};
use charter_document::{Bpm, ResolvedTime, Tick, TimeShift, Timing, TimingView};
use charter_editor::{Pin, Refusal, Scale, Song};
use charter_session::Edit;
use charter_style as style;
use egui::Pos2;

use crate::accuracy::{Fitted, Issue, Residual, Rounding};
use crate::grid::{Grid, RESOLUTIONS};
use crate::rows::{Bars, BarsPerRow, Layout, ROW, SecondsPerRow};

pub(crate) use crate::pointer::Gesture;

/// What the timing window asks its host to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Make an edit to the song's timing, as one step.
    Edit(Edit),
    /// Put the cursor on the tick and play from there, unless the song is playing already.
    PlayFrom(Tick),
    /// Play from this audio moment with the metronome on, to hear an edit.
    Audition(ResolvedTime),
    /// Play, or pause.
    TogglePlay,
    /// Loop the ticks from the first to the second with the metronome, or stop looping them
    /// when they loop already.
    Loop {
        /// First tick of the loop, inclusive.
        from: Tick,
        /// Tick where playback returns to the start.
        to: Tick,
    },
    /// Switch between the usual playback speed and the alternate one.
    ToggleRate,
    /// Turn the metronome on or off.
    ToggleMetronome,
    /// Mute the metronome while a key is held, or unmute it.
    MuteMetronome(bool),
}

/// How long nudges of the same anchors keep joining one step, in seconds.
const NUDGE_MERGE: f64 = 0.8;
/// How long a refused edit's blocking anchor pulses, in seconds: twice.
const PULSE: f64 = 0.8;
/// The shortest and longest lead-in an audition plays before the anchor, in seconds.
const AUDITION: (f64, f64) = (0.150, 0.600);
/// How much slower than the pointer a Shift-drag moves.
const FINE: f64 = 10.0;

/// The timing window: whether it shows, how it lays the song out, and what the user is doing in
/// it.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "settings the user turns on and off individually"
)]
pub struct TimingWindow {
    /// Whether the timing window is visible.
    open: bool,
    /// Subdivision used for beat lines and snapping.
    grid: Grid,
    /// Whether the rows lay the song out by bar or by audio time.
    layout: Layout,
    /// Number of bars displayed per row in the bar layout.
    bars_per_row: BarsPerRow,
    /// How many seconds a row holds in the time layout.
    seconds_per_row: SecondsPerRow,
    /// Whether added and moved beats snap to the grid.
    snap_grid: bool,
    /// Whether moments snap to an onset within 25 ms.
    snap_onset: bool,
    /// How strong an onset has to be, from 0 to 1, to count.
    sensitivity: f32,
    /// Whether adding an anchor plays from a beat before it.
    audition: bool,
    /// Whether the rows follow the playhead while the song plays.
    follow: bool,
    /// Anchor under keyboard focus, by its tick.
    focus: Option<Tick>,
    /// The selected anchors, a run of neighbours in tick order, kept so by [`Self::select`].
    selection: Vec<Tick>,
    /// Active pointer operation in the timing rows.
    gesture: Gesture,
    /// The anchor an edit ran into, and when, to pulse it.
    pulse: Option<(Tick, f64)>,
    /// Why the last edit did not happen.
    status: Option<String>,
    /// A fit waiting on Enter or Esc, and what it does in words.
    preview: FitPreview,
    /// The anchors last nudged, and when, so a run of nudges joins one step.
    nudge_run: NudgeRun,
    /// The issue last gone to.
    issue: Option<usize>,
    /// Whether the window has the keyboard: after a click in it, until a click elsewhere.
    keys: bool,
    /// Whether the keys are listed.
    help: bool,
    /// Whether the metronome is muted while Shift+C is held.
    muting: MuteHold,
    /// Inspector values being typed but not yet committed.
    drafts: panel::Drafts,
    /// Where the open context menu started, while the pointer moves over its buttons.
    menu: ContextMenu,
    /// A tick whose row to scroll to, as the second row.
    scroll_to: Option<Tick>,
    /// Measurements reused while timing, grid and onsets stay unchanged.
    cache: Option<Cache>,
    /// Generation of the song whose transient interactions are held here.
    generation: Option<u64>,
}

impl Default for TimingWindow {
    fn default() -> Self {
        Self {
            open: false,
            grid: Grid::default(),
            layout: Layout::default(),
            bars_per_row: BarsPerRow::default(),
            seconds_per_row: SecondsPerRow::default(),
            snap_grid: true,
            snap_onset: true,
            sensitivity: 0.1,
            audition: true,
            follow: false,
            focus: None,
            selection: Vec::new(),
            gesture: Gesture::Idle,
            pulse: None,
            status: None,
            preview: FitPreview::default(),
            nudge_run: NudgeRun::default(),
            issue: None,
            keys: true,
            help: false,
            muting: MuteHold::Released,
            drafts: panel::Drafts::default(),
            menu: ContextMenu::default(),
            scroll_to: None,
            cache: None,
            generation: None,
        }
    }
}

/// What an adjustment moved, so a later one can tell whether it continues the same run.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Adjusted {
    /// These anchors were shifted in the audio.
    Anchors(Vec<Tick>),
    /// The tempo after the last anchor was changed.
    Tail,
}

/// A run of related audio nudges that can merge into one undo step.
#[derive(Clone, Debug, PartialEq)]
struct LastNudge {
    /// What the last adjustment moved.
    what: Adjusted,
    /// Frame timestamp when the nudge happened.
    at: f64,
}

/// A fit is only applicable to the timing and anchors from which it was calculated.
#[derive(Debug)]
struct ProposedFit {
    /// Proposed map after fitting.
    fitted: Fitted,
    /// Explanation shown beside the preview.
    about: String,
    /// Inputs from which this proposal was calculated.
    source: FitSource,
}

/// Inputs that must still match before a proposed fit can be accepted.
#[derive(Debug)]
struct FitSource {
    /// Timing and onset measurements used for the fit.
    key: CacheKey,
    /// Focus or selection fitted.
    targets: Vec<Tick>,
}

impl FitSource {
    /// Snapshot the inputs used to calculate a fit.
    fn new(
        timing: &Timing,
        targets: Vec<Tick>,
        onsets: &[Onset],
        grid: Grid,
        sensitivity: f32,
    ) -> Self {
        Self {
            key: CacheKey {
                timing: timing.clone(),
                grid,
                sensitivity,
                onsets: onsets.into(),
            },
            targets,
        }
    }
}

/// Proposed fit waiting on acceptance or dismissal.
#[derive(Debug, Default)]
struct FitPreview(
    /// Proposed fit, if one is active.
    Option<ProposedFit>,
);

impl FitPreview {
    /// Replace the previous proposal.
    fn offer(&mut self, fitted: Fitted, about: String, source: FitSource) {
        self.0 = Some(ProposedFit {
            fitted,
            about,
            source,
        });
    }

    /// Proposal visible to the inspector.
    const fn current(&self) -> Option<&ProposedFit> {
        self.0.as_ref()
    }

    /// Whether a proposal is pending.
    const fn is_some(&self) -> bool {
        self.0.is_some()
    }

    /// Accept the proposal and end its activity.
    fn take(&mut self) -> Option<Fitted> {
        self.0.take().map(|preview| preview.fitted)
    }

    /// Dismiss the proposal without editing.
    fn discard(&mut self) {
        self.0 = None;
    }

    /// Discard a fit if its timing, onset, settings or targets changed.
    fn retain_for(&mut self, key: &CacheKey, targets: &[Tick]) {
        if self
            .0
            .as_ref()
            .is_some_and(|preview| preview.source.key != *key || preview.source.targets != targets)
        {
            self.discard();
        }
    }

    /// Discard when the selection changes during this frame.
    fn retain_for_selection(&mut self, targets: &[Tick]) {
        if self
            .0
            .as_ref()
            .is_some_and(|preview| preview.source.targets != targets)
        {
            self.discard();
        }
    }
}

/// One run of compatible timing nudges, ended by refusal or a different selection.
#[derive(Debug, Default)]
struct NudgeRun {
    /// Last adjustment and its merge time.
    last: Option<LastNudge>,
    /// Most recently observed song revision.
    revision: Option<u64>,
    /// Number of adjustments issued since observing that revision.
    emitted: u64,
}

impl NudgeRun {
    /// Decide whether a new adjustment continues this run.
    fn adjust(&mut self, what: Adjusted, now: f64) -> bool {
        let merges = self
            .last
            .as_ref()
            .is_some_and(|last| last.what == what && now - last.at < NUDGE_MERGE);
        self.last = Some(LastNudge { what, at: now });
        self.emitted = self.emitted.saturating_add(1);
        merges
    }

    /// End the run after a refusal, selection change or close.
    fn end(&mut self) {
        self.last = None;
        self.emitted = 0;
    }

    /// End a run after an external edit or undo, but permit the one edit just emitted.
    fn observe_revision(&mut self, revision: u64) {
        if self.revision.is_some_and(|previous| {
            revision < previous || revision > previous.saturating_add(self.emitted)
        }) {
            self.end();
        }
        self.revision = Some(revision);
        self.emitted = 0;
    }
}

/// Momentary metronome mute: the held key must release the host even when the window closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MuteHold {
    /// The key is up and the host is not momentarily muted.
    #[default]
    Released,
    /// The key is down and the host is momentarily muted.
    Held,
}

impl MuteHold {
    /// Mute exactly once when the key is pressed.
    fn hold(&mut self, commands: &mut Vec<Command>) {
        if *self == Self::Released {
            *self = Self::Held;
            commands.push(Command::MuteMetronome(true));
        }
    }

    /// Unmute exactly once on key release, window close or missing song.
    fn release(&mut self, commands: &mut Vec<Command>) {
        if *self == Self::Held {
            *self = Self::Released;
            commands.push(Command::MuteMetronome(false));
        }
    }
}

/// Press location and anchor retained while a context menu floats away from its row.
#[derive(Debug, Default)]
struct ContextMenu {
    /// Anchor and press position held while the pointer moves over the menu.
    target: Option<(Option<Tick>, Pos2)>,
}

impl ContextMenu {
    /// Remember the row and anchor that opened the menu.
    const fn begin(&mut self, anchor: Option<Tick>, at: Pos2) {
        self.target = Some((anchor, at));
    }

    /// Use the remembered press while the menu remains open.
    fn target_or(&self, anchor: Option<Tick>, at: Option<Pos2>) -> (Option<Tick>, Option<Pos2>) {
        self.target
            .map_or((anchor, at), |(tick, pos)| (tick, Some(pos)))
    }

    /// End the menu when the window closes or its anchor disappears.
    const fn end(&mut self) {
        self.target = None;
    }

    /// An anchor removed by undo or another edit cannot remain a menu target.
    fn retain_for(&mut self, pins: &[Pin]) {
        if self.target.is_some_and(|(tick, _)| {
            tick.is_some_and(|tick| !pins.iter().any(|pin| pin.tick == tick))
        }) {
            self.end();
        }
    }
}

/// Inputs that make cached timing measurements stale when any of them changes.
#[derive(Debug, PartialEq)]
struct CacheKey {
    /// Timing map the measurements were computed for.
    timing: Timing,
    /// Grid resolution the measurements were computed for.
    grid: Grid,
    /// Minimum onset strength the measurements were computed for.
    sensitivity: f32,
    /// Onsets the measurements were computed for.
    onsets: Box<[Onset]>,
}

/// What the rows are measured against, worked out again only when the timing, grid, onset
/// sensitivity or onsets change.
#[derive(Debug)]
struct Cache {
    /// Values that decide whether these measurements are still current.
    key: CacheKey,
    /// Anchors measured with this timing map.
    pins: Vec<Pin>,
    /// Audio deviations from the timing grid, in milliseconds.
    residuals: Vec<Residual>,
    /// Timing problems inferred from the residuals and anchors.
    issues: Vec<Issue>,
}

/// Everything a frame of the window works from.
pub(crate) struct Frame<'a> {
    /// Validated timing map for this frame.
    timing: TimingView<'a>,
    /// Anchors of the current map, in tick order.
    pins: &'a [Pin],
    /// Tempo after the last anchor.
    tail: Bpm,
    /// Mapping between ticks and visible row positions.
    bars: Bars<'a>,
    /// Audio onsets to draw and snap against.
    onsets: &'a [Onset],
    /// Onset deviations from the grid, in milliseconds.
    residuals: &'a [Residual],
    /// Detected timing problems for the issue list.
    issues: &'a [Issue],
    /// Whether the song's plugin allows edits.
    editable: bool,
    /// Editor playhead position, in ticks.
    cursor: Tick,
    /// Frame timestamp, in seconds, for feedback and merged edits.
    now: f64,
}

impl Frame<'_> {
    /// Tempo in effect at `tick`, falling back to the tail after the last anchor.
    fn bpm_at(&self, tick: Tick) -> Bpm {
        self.timing.bpm_at(tick).unwrap_or(self.tail)
    }
}

/// What the host gives the window each frame.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// Song open in the editor, if any.
    pub song: Option<&'a Song>,
    /// Identity of the currently open song, changed on install or reopen.
    pub generation: u64,
    /// Audio envelope, when decoding has completed.
    pub peaks: Option<&'a Peaks>,
    /// Detected audio transients, sorted by time.
    pub onsets: &'a [Onset],
    /// Whether the audio is currently playing.
    pub playing: bool,
    /// The calibrated audio latency, in milliseconds, shown in the status line.
    pub latency_ms: f64,
}

impl TimingWindow {
    /// Forget interactions targeting an old song, without changing window preferences.
    fn observe_generation(&mut self, generation: u64, commands: &mut Vec<Command>) {
        if self
            .generation
            .is_some_and(|previous| previous != generation)
        {
            self.gesture = Gesture::Idle;
            self.preview.discard();
            self.nudge_run.end();
            self.muting.release(commands);
            self.menu.end();
            self.drafts.discard();
            self.focus = None;
            self.selection.clear();
            self.pulse = None;
            self.status = None;
            self.issue = None;
            self.scroll_to = None;
            self.cache = None;
        }
        self.generation = Some(generation);
    }

    /// Whether the timing window is visible.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Shows or hides the timing window.
    pub fn set_open(&mut self, open: bool) {
        if !open {
            self.gesture = Gesture::Idle;
            self.preview.discard();
            self.nudge_run.end();
            self.menu.end();
            self.drafts.discard();
        }
        self.open = open;
    }

    /// Subdivision used for beat lines and snapping.
    #[must_use]
    pub const fn grid(&self) -> Grid {
        self.grid
    }

    /// Sets the row layout.
    pub const fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
    }

    /// Whether the window takes the keyboard's commands, so the editor window leaves them.
    #[must_use]
    pub const fn has_keyboard(&self) -> bool {
        self.open && self.keys
    }

    /// Takes that `edit` was refused for `why`: the anchor it ran into pulses, and the status
    /// line says so.
    pub fn refused(&mut self, edit: &Edit, why: &Refusal, timing: TimingView<'_>, now: f64) {
        let reason = match why {
            Refusal::Crosses(tick) => {
                self.pulse = Some((*tick, now));
                format!(
                    "Would cross the anchor at {}",
                    style::clock(timing.time_at(*tick).seconds())
                )
            }
            other @ (Refusal::ReadOnly
            | Refusal::NoChart
            | Refusal::Document(_)
            | Refusal::Game(_)
            | Refusal::OnlyTempo
            | Refusal::NotWhole
            | Refusal::FirstTempo
            | Refusal::Occupied
            | Refusal::OffTheChart
            | Refusal::LayerHidden(_)
            | Refusal::LayerGhosted(_)
            | Refusal::LayerLocked(_)
            | Refusal::OnLayer(_)
            | Refusal::LayerName(_)
            | Refusal::DuplicateLayerName(_)
            | Refusal::NoSuchLayer
            | Refusal::NoFreeLayerName
            | Refusal::LastLayer) => {
                let first = other.to_string();
                let mut letters = first.chars();
                if let Some(letter) = letters.next() {
                    letter.to_uppercase().chain(letters).collect()
                } else {
                    first
                }
            }
        };
        // A refused nudge ends the run, so the next one starts a fresh undo step. A refused tail
        // change deliberately does not: the tail run carries on, since the refusal changed
        // nothing and `can_merge_timing` still decides whether the merge is allowed.
        if matches!(edit, Edit::Nudge { .. }) {
            self.nudge_run.end();
        }
        self.status = Some(reason);
    }

    /// Fits the focused anchor, or the selection, to the onsets, as a preview to apply or
    /// discard.
    fn fit(&mut self, frame: &Frame<'_>, rounding: Rounding) {
        let range = self.range(frame);
        let Some(range) = range else {
            self.status = Some("Focus or select anchors to fit".to_owned());
            return;
        };
        let at_tail = range.end().saturating_add(1) == frame.pins.len();
        let count = range.end().saturating_sub(*range.start()).saturating_add(1);
        let fitted = accuracy::fit(
            frame.timing,
            (frame.pins, frame.tail),
            range,
            frame.residuals,
            rounding,
        );
        match fitted {
            Some(fitted) => {
                let before = frame.tail;
                let about = if at_tail {
                    format!("Tail {before} → {} BPM", fitted.tail)
                } else {
                    format!("{count} anchors fitted")
                };
                let source = FitSource::new(
                    &frame.timing,
                    self.targets(),
                    frame.onsets,
                    self.grid,
                    self.sensitivity,
                );
                self.preview.offer(fitted, about, source);
                self.status = None;
            }
            None => self.status = Some("No onsets to fit to there".to_owned()),
        }
    }

    /// The indexes among the anchors of the selection, or of the focused anchor alone.
    fn range(&self, frame: &Frame<'_>) -> Option<std::ops::RangeInclusive<usize>> {
        let index = |tick: Tick| frame.pins.iter().position(|pin| pin.tick == tick);
        match (self.selection.first(), self.selection.last()) {
            (Some(&first), Some(&last)) if self.selection.len() > 1 => {
                Some(index(first)?..=index(last)?)
            }
            _ => {
                let at = index(self.focus?)?;
                Some(at..=at)
            }
        }
    }

    /// The anchors a key or command acts on: the selection, or the focused one.
    fn targets(&self) -> Vec<Tick> {
        if self.selection.is_empty() {
            self.focus.into_iter().collect()
        } else {
            self.selection.clone()
        }
    }

    /// The ticks from the first selected anchor to the last, or from a lone selected anchor to the
    /// next.
    fn selected_span(&self, frame: &Frame<'_>) -> Option<(Tick, Tick)> {
        let (first, last) = (*self.selection.first()?, *self.selection.last()?);
        let to = if first == last {
            frame.pins.iter().find(|pin| pin.tick > first)?.tick
        } else {
            last
        };
        Some((first, to))
    }

    /// Focuses the issue at `at` and scrolls its anchor into view.
    fn go_to_issue(&mut self, frame: &Frame<'_>, at: usize) {
        let Some(issue) = frame.issues.get(at) else {
            return;
        };
        self.issue = Some(at);
        let tick = panel::issue_tick(issue);
        self.scroll_to = Some(tick);
        if frame.pins.iter().any(|pin| pin.tick == tick) {
            self.focus = Some(tick);
            self.select([tick]);
        }
    }

    /// Selects and scrolls to the anchor at `tick`.
    fn focus_on(&mut self, tick: Tick) {
        self.focus = Some(tick);
        self.select([tick]);
        self.scroll_to = Some(tick);
    }

    /// Selects `ticks`, in tick order and without repeats.
    ///
    /// [`Self::range`], [`Self::selected_span`] and `pointer::moving_bounds` all take the first
    /// and last selected anchors as the ends of the run, so nothing may leave one out of order.
    fn select(&mut self, ticks: impl IntoIterator<Item = Tick>) {
        let previous = self.targets();
        self.selection = ticks.into_iter().collect();
        self.selection.sort_unstable();
        self.selection.dedup();
        if previous != self.targets() {
            self.nudge_run.end();
        }
        if self.preview.is_some() {
            let targets = self.targets();
            self.preview.retain_for_selection(&targets);
        }
    }

    /// Selects every anchor between `a` and `b`, inclusive.
    fn select_between(&mut self, frame: &Frame<'_>, a: Tick, b: Tick) {
        let (low, high) = if a <= b { (a, b) } else { (b, a) };
        self.select(
            frame
                .pins
                .iter()
                .map(|pin| pin.tick)
                .filter(|tick| *tick >= low && *tick <= high),
        );
    }

    /// Nudges the targets `by` seconds, joining the step before when they were nudged a moment
    /// ago.
    fn nudge(&mut self, by: f64, now: f64, commands: &mut Vec<Command>) {
        let ticks = self.targets();
        if ticks.is_empty() {
            return;
        }
        let Some(by) = TimeShift::from_seconds(by) else {
            return;
        };
        let merge = self.adjusting(Adjusted::Anchors(ticks.clone()), now);
        commands.push(Command::Edit(Edit::Nudge { ticks, by, merge }));
    }

    /// Whether an adjustment of `what` at `now` continues the last one, so the two become one
    /// undo step. Takes this adjustment as the latest either way.
    fn adjusting(&mut self, what: Adjusted, now: f64) -> bool {
        self.nudge_run.adjust(what, now)
    }

    /// An anchor at `seconds`, snapped to an onset and its beat to the grid as the toolbar says,
    /// unless `plain`, refused too close to another; played from a beat before when auditioning.
    fn add(&mut self, frame: &Frame<'_>, seconds: f64, plain: bool, commands: &mut Vec<Command>) {
        let seconds = if self.snap_onset && !plain {
            accuracy::snap(frame.onsets, self.sensitivity, seconds).unwrap_or(seconds)
        } else {
            seconds
        };
        let Some(at) = ResolvedTime::from_seconds(seconds) else {
            return;
        };
        let tick = frame.timing.latest_tick_by(at);
        let tick = if self.snap_grid {
            self.grid.nearest(frame.timing, tick)
        } else {
            tick
        };
        let half = self
            .grid
            .step(frame.timing.ticks_per_beat())
            .map_or(0, |step| i64::from(u32::from(step)).div_euclid(2));
        let close = frame
            .pins
            .iter()
            .find(|pin| tick.offset_to(pin.tick).get().abs() < half.max(1));
        if let Some(close) = close {
            self.pulse = Some((close.tick, frame.now));
            self.status = Some(format!(
                "Too close to the anchor at {}",
                style::clock(frame.timing.time_at(close.tick).seconds())
            ));
            return;
        }
        commands.push(Command::Edit(Edit::Sync { tick, seconds: at }));
        self.focus_on(tick);
        self.status = None;
        if self.audition
            && let Some(from) = audition_from(frame, at, tick)
        {
            commands.push(Command::Audition(from));
        }
    }
}

/// Audio moment up to a beat before `tick`, when it can be represented.
fn audition_from(frame: &Frame<'_>, at: ResolvedTime, tick: Tick) -> Option<ResolvedTime> {
    let beat = frame.timing.tempo_at(tick).seconds();
    ResolvedTime::from_seconds(at.seconds() - beat.clamp(AUDITION.0, AUDITION.1))
}

/// Draws the timing window over `inputs` while it is open, and answers its input with
/// `commands`.
pub fn show(
    ctx: &egui::Context,
    inputs: Inputs<'_>,
    window: &mut TimingWindow,
    commands: &mut Vec<Command>,
) {
    window.observe_generation(inputs.generation, commands);
    if !window.open {
        window.set_open(false);
        window.muting.release(commands);
        return;
    }
    let now = ctx.input(|input| input.time);
    if window.pulse.is_some_and(|(_, at)| now - at > PULSE) {
        window.pulse = None;
    } else if window.pulse.is_some() {
        ctx.request_repaint();
    }
    let mut open = window.open;
    let shown = egui::Window::new("Timing")
        .open(&mut open)
        .default_size([1040.0, 640.0])
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .min_size([560.0, 300.0])
        .collapsible(false)
        .show(ctx, |ui| {
            let Some(song) = inputs.song else {
                window.muting.release(commands);
                window.gesture = Gesture::Idle;
                window.preview.discard();
                window.nudge_run.end();
                window.menu.end();
                window.drafts.discard();
                window.selection.clear();
                window.focus = None;
                ui.weak("Open a song to map its timing.");
                return;
            };
            let cache = refreshed(window.cache.take(), song, inputs.onsets, window);
            window.nudge_run.observe_revision(song.revision());
            settle(window, &cache.pins, &cache.key);
            let frame = frame(song, inputs.onsets, (&cache, window.layout), now);
            egui::Panel::top("timing toolbar")
                .show(ui, |ui| panel::toolbar(ui, window, &frame, commands));
            let mut hovering = false;
            egui::Panel::bottom("timing status").show(ui, |ui| {
                panel::status(ui, window, &frame, (hovering, inputs.latency_ms));
            });
            // A width of its own, so the rows keep theirs as the inspector's numbers come and go.
            egui::Panel::right("timing inspector")
                .resizable(false)
                .exact_size(260.0)
                .show(ui, |ui| panel::inspector(ui, window, &frame, commands));
            egui::CentralPanel::default().show(ui, |ui| {
                if inputs.peaks.is_none() {
                    ui.colored_label(
                        style::WARN,
                        "The waveform shows once the song's audio loads.",
                    );
                }
                if window.help {
                    keyboard::help(ui);
                }
                hovering = draw::rows(ui, window, &frame, inputs, commands);
            });
            if window.keys && !ui.ctx().egui_wants_keyboard_input() {
                keyboard::keyboard(ui.ctx(), window, &frame, commands);
            }
            window.cache = Some(cache);
        });
    window.set_open(open);
    if !open {
        window.muting.release(commands);
    }
    if let Some(shown) = shown {
        let rect = shown.response.rect;
        let pressed = ctx.input(|input| {
            input
                .pointer
                .any_pressed()
                .then(|| input.pointer.press_origin())
                .flatten()
        });
        if let Some(at) = pressed {
            window.keys = rect.contains(at);
        }
    }
}

/// `cache`, or what the rows are measured against worked out again when it is of another
/// timing, grid or set of onsets.
fn refreshed(cache: Option<Cache>, song: &Song, onsets: &[Onset], window: &TimingWindow) -> Cache {
    let timing = song.timing();
    let fresh = cache.filter(|cache| {
        cache.key.timing == *timing
            && cache.key.grid == window.grid
            && (cache.key.sensitivity - window.sensitivity).abs() <= f32::EPSILON
            && cache.key.onsets.as_ref() == onsets
    });
    fresh.unwrap_or_else(|| {
        let pins = song.anchors();
        let residuals = accuracy::residuals(timing, window.grid, onsets, window.sensitivity);
        let issues = accuracy::issues(timing, &pins, &residuals, (onsets, window.sensitivity));
        Cache {
            key: CacheKey {
                timing: (*timing).clone(),
                grid: window.grid,
                sensitivity: window.sensitivity,
                onsets: onsets.into(),
            },
            pins,
            residuals,
            issues,
        }
    })
}

/// Keeps the focus and selection on anchors that are there, after edits moved or removed some.
fn settle(window: &mut TimingWindow, pins: &[Pin], key: &CacheKey) {
    window.menu.retain_for(pins);
    window
        .selection
        .retain(|tick| pins.iter().any(|pin| pin.tick == *tick));
    if window
        .focus
        .is_some_and(|tick| !pins.iter().any(|pin| pin.tick == tick))
    {
        window.focus = window.selection.first().copied();
    }
    let targets = window.targets();
    window.preview.retain_for(key, &targets);
}

/// The frame's context: the timing as it stands, its anchors, and what it is measured against.
fn frame<'a>(
    song: &'a Song,
    onsets: &'a [Onset],
    (cache, layout): (&'a Cache, Layout),
    now: f64,
) -> Frame<'a> {
    let timing = song.timing();
    let first = ResolvedTime::from_seconds(0.0)
        .map_or(Tick::new(0), |zero| timing.latest_tick_by(zero))
        .min(Tick::new(0));
    let mut last = song.end().max(song.cursor());
    if let Some(anchor) = timing.anchors.last() {
        last = last.max(anchor.tick);
    }
    if let Some(event) = timing.events.last() {
        last = last.max(event.tick);
    }
    Frame {
        timing,
        tail: song.tail_bpm(),
        pins: &cache.pins,
        bars: Bars::new(timing, first, last, 4).laid_out(layout),
        onsets,
        residuals: &cache.residuals,
        issues: &cache.issues,
        editable: song.read_only().is_none(),
        cursor: song.cursor(),
        now,
    }
}

/// Deterministic property tests with no regression files.
#[cfg(test)]
fn proptest_config() -> proptest::test_runner::Config {
    proptest::test_runner::Config {
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0),
        ..proptest::test_runner::Config::default()
    }
}

#[cfg(test)]
pub(crate) mod test_support {

    use charter_document::ValidDocument;
    use charter_plugin::RulesetPlugin;
    use egui::{Modifiers, vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    use crate::*;

    #[derive(Debug)]
    struct TestRuleset;

    #[expect(
        clippy::missing_trait_methods,
        reason = "a test plugin: the trait's defaults for every optional method"
    )]
    impl RulesetPlugin for TestRuleset {
        fn id(&self) -> &'static str {
            "test"
        }

        fn check(
            &self,
            _: charter_document::DocumentView<'_>,
        ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
            Ok(())
        }
    }

    pub(crate) struct WindowTest {
        pub(super) song: Song,
        pub(super) generation: u64,
        pub(super) window: TimingWindow,
        pub(super) commands: Vec<Command>,
        pub(super) onsets: Vec<Onset>,
    }

    impl WindowTest {
        pub(crate) fn ui(&mut self, ui: &egui::Ui) {
            show(
                ui.ctx(),
                Inputs {
                    song: Some(&self.song),
                    generation: self.generation,
                    peaks: None,
                    onsets: &self.onsets,
                    playing: false,
                    latency_ms: 0.0,
                },
                &mut self.window,
                &mut self.commands,
            );
        }
    }

    pub(crate) fn timing_harness() -> Harness<'static, WindowTest> {
        let value = json!({
            "format_version": 1,
            "ruleset": { "id": "test", "version": "1" },
            "metadata": { "title": "t", "artist": "a", "audio": "a.ogg" },
            "timing": {
                "anchors": [
                    { "tick": 0, "seconds": 0.0 },
                    { "tick": 960, "seconds": 0.5 },
                    { "tick": 1920, "seconds": 1.0 }
                ],
                "tempo": 120.0,
                "events": []
            }
        });
        let document = ValidDocument::from_json(&serde_json::to_vec(&value).unwrap()).unwrap();
        let state = WindowTest {
            song: Song::new(document, &[&TestRuleset]),
            generation: 0,
            window: TimingWindow {
                open: true,
                layout: Layout::Bars,
                ..TimingWindow::default()
            },
            commands: Vec::new(),
            onsets: Vec::new(),
        };
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(vec2(1280.0, 800.0))
            .build_ui_state(|ui, state: &mut WindowTest| state.ui(ui), state);
        harness.run();
        harness
    }

    pub(crate) fn row_point(harness: &Harness<'_, WindowTest>, tick: i32) -> Pos2 {
        let rect = harness.get_by_label("Measure 0").rect();
        let fraction = f64::from(tick) / 3840.0;
        let across = rows::float_to_f32((fraction + rows::LEAD_IN) / (1.0 + rows::LEAD_IN));
        egui::pos2(rect.left() + across * rect.width(), rect.top() + 30.0)
    }

    pub(crate) fn pointer(
        harness: &Harness<'_, WindowTest>,
        pos: Pos2,
        pressed: bool,
        modifiers: Modifiers,
    ) {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        });
    }

    pub(super) fn click(harness: &mut Harness<'_, WindowTest>, pos: Pos2, modifiers: Modifiers) {
        harness.hover_at(pos);
        harness.event(egui::Event::ModifiersChanged(modifiers));
        pointer(harness, pos, true, modifiers);
        pointer(harness, pos, false, modifiers);
        harness.step();
        harness.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        harness.step();
    }

    pub(crate) fn drag(
        harness: &mut Harness<'_, WindowTest>,
        from: Pos2,
        to: Pos2,
        modifiers: Modifiers,
    ) {
        let initial_row = harness.get_by_label("Measure 0").rect();
        let across = (to.x - initial_row.left()) / initial_row.width();
        harness.hover_at(from);
        harness.event(egui::Event::ModifiersChanged(modifiers));
        pointer(harness, from, true, modifiers);
        harness.run();
        harness.hover_at(from.lerp(to, 0.5));
        harness.run_steps(4);
        let row_after_drag_start = harness.get_by_label("Measure 0").rect();
        let to = egui::pos2(
            row_after_drag_start.left() + across * row_after_drag_start.width(),
            to.y,
        );
        for step in 3..=4 {
            harness.hover_at(from.lerp(to, rows::float_to_f32(f64::from(step)) / 4.0));
        }
        pointer(harness, to, false, modifiers);
        harness.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        harness.step();
    }
}

#[cfg(test)]
mod tests {
    use charter_audio::Onset;
    use charter_document::{Bpm, Tick, ValidDocument};
    use charter_editor::Song;
    use egui::{Key, Modifiers};

    use egui_kittest::kittest::Queryable;
    use serde_json::json;

    use super::*;
    use crate::test_support::*;

    #[test]
    fn selecting_anchors_out_of_order_still_leaves_the_run_its_ends() {
        let mut window = TimingWindow::default();
        window.select([
            Tick::new(1920),
            Tick::new(0),
            Tick::new(960),
            Tick::new(960),
        ]);

        assert_eq!(
            window.selection,
            [Tick::new(0), Tick::new(960), Tick::new(1920)],
            "the run is held in tick order, without repeats"
        );
        // `range`, `selected_span` and `pointer::moving_bounds` all read the run's ends this way,
        // so an anchor arriving out of order would give them a backwards range.
        assert_eq!(window.selection.first().copied(), Some(Tick::new(0)));
        assert_eq!(window.selection.last().copied(), Some(Tick::new(1920)));
    }

    #[test]
    fn nudges_merge_for_the_same_selection_until_a_refusal_resets_them() {
        let mut harness = timing_harness();
        let by = TimeShift::from_seconds(0.001).unwrap();
        let at = row_point(&harness, 960);
        click(&mut harness, at, Modifiers::NONE);
        harness.key_press(Key::ArrowRight);
        harness.step();
        harness.key_press(Key::ArrowRight);
        harness.step();
        assert_eq!(
            harness.state().commands,
            [
                Command::Edit(Edit::Nudge {
                    ticks: vec![Tick::new(960)],
                    by,
                    merge: false
                }),
                Command::Edit(Edit::Nudge {
                    ticks: vec![Tick::new(960)],
                    by,
                    merge: true
                })
            ]
        );
        let edit = Edit::Nudge {
            ticks: vec![Tick::new(960)],
            by,
            merge: true,
        };
        let state = harness.state_mut();
        let timing = state.song.timing();
        let now = state.window.nudge_run.last.as_ref().unwrap().at;
        state
            .window
            .refused(&edit, &Refusal::Crosses(Tick::new(1920)), timing, now);
        harness.key_press(Key::ArrowRight);
        harness.step();
        assert_eq!(
            harness.state().commands.last(),
            Some(&Command::Edit(Edit::Nudge {
                ticks: vec![Tick::new(960)],
                by,
                merge: false
            }))
        );
        assert_eq!(harness.state().window.pulse, Some((Tick::new(1920), now)));
        assert!(
            harness
                .query_by_label_contains("Would cross the anchor")
                .is_some()
        );
    }

    #[test]
    fn closing_a_window_discards_its_fit_and_nudge_but_keeps_preferences() {
        let mut window = TimingWindow {
            open: true,
            snap_grid: false,
            ..TimingWindow::default()
        };
        window.preview.offer(
            Fitted {
                pins: Vec::new(),
                tail: Bpm::try_from(120.0).unwrap(),
                before_ms: 0.0,
                after_ms: 0.0,
            },
            "fit".to_owned(),
            FitSource::new(
                &Timing {
                    anchors: Vec::new(),
                    tempo: Bpm::try_from(120.0).unwrap(),
                    events: Vec::new(),
                },
                vec![Tick::new(960)],
                &[],
                window.grid,
                window.sensitivity,
            ),
        );
        let mut commands = Vec::new();
        window.focus = Some(Tick::new(960));
        window.nudge(0.001, 1.0, &mut commands);
        window.set_open(false);
        window.set_open(true);
        assert!(!window.preview.is_some());
        window.nudge(0.001, 1.1, &mut commands);
        assert!(matches!(
            commands.last(),
            Some(Command::Edit(Edit::Nudge { merge: false, .. }))
        ));
        assert!(!window.snap_grid);
    }

    #[test]
    fn closing_while_muting_unmutes_the_host() {
        let mut window = TimingWindow {
            open: true,
            muting: MuteHold::Held,
            ..TimingWindow::default()
        };
        let mut commands = Vec::new();
        window.set_open(false);
        show(
            &egui::Context::default(),
            Inputs {
                song: None,
                generation: 0,
                peaks: None,
                onsets: &[],
                playing: false,
                latency_ms: 0.0,
            },
            &mut window,
            &mut commands,
        );
        assert_eq!(commands, [Command::MuteMetronome(false)]);
        assert_eq!(window.muting, MuteHold::Released);
    }

    #[test]
    fn undo_ends_an_earlier_nudge_run_even_when_the_anchors_return() {
        let mut harness = timing_harness();
        let state = harness.state_mut();
        state.window.focus = Some(Tick::new(960));
        state.window.nudge(0.001, 1.0, &mut state.commands);
        let mut changed = (*state.song.timing()).clone();
        changed.anchors[1].seconds = charter_document::Origin::try_from(0.501).unwrap();
        state.song.replace_timing(changed).unwrap();
        state.song.undo().unwrap();
        harness.run();
        let resumed = harness.state_mut();
        resumed.window.nudge(0.001, 1.1, &mut resumed.commands);
        assert!(matches!(
            resumed.commands.last(),
            Some(Command::Edit(Edit::Nudge { merge: false, .. }))
        ));
    }

    #[test]
    fn two_nudges_in_one_frame_can_both_be_recorded_before_the_next_frame() {
        let mut harness = timing_harness();
        let state = harness.state_mut();
        state.window.focus = Some(Tick::new(960));
        state.window.nudge(0.001, 1.0, &mut state.commands);
        state.window.nudge(0.001, 1.01, &mut state.commands);
        for seconds in [0.501, 0.502] {
            let mut changed = (*state.song.timing()).clone();
            changed.anchors[1].seconds = charter_document::Origin::try_from(seconds).unwrap();
            state.song.replace_timing(changed).unwrap();
        }
        harness.run();
        let resumed = harness.state_mut();
        resumed.window.nudge(0.001, 1.1, &mut resumed.commands);
        assert!(matches!(
            resumed.commands.last(),
            Some(Command::Edit(Edit::Nudge { merge: true, .. }))
        ));
    }

    #[test]
    fn a_menu_for_an_anchor_removed_by_undo_does_not_target_the_old_anchor() {
        let harness = timing_harness();
        let state = harness.state();
        let cache = state.window.cache.as_ref().unwrap();
        let mut window = TimingWindow {
            menu: ContextMenu {
                target: Some((Some(Tick::new(960)), Pos2::ZERO)),
            },
            ..TimingWindow::default()
        };
        let remaining: Vec<Pin> = cache
            .pins
            .iter()
            .copied()
            .filter(|pin| pin.tick != Tick::new(960))
            .collect();
        settle(&mut window, &remaining, &cache.key);
        assert!(window.menu.target.is_none());
    }

    #[test]
    fn a_missing_onset_for_a_fit_explains_why_no_edit_was_made() {
        let mut harness = timing_harness();
        let at = row_point(&harness, 960);
        click(&mut harness, at, Modifiers::NONE);
        harness.key_press(Key::F);
        harness.step();
        assert_eq!(harness.state().commands, []);
        assert!(
            harness
                .query_by_label_contains("No onsets to fit")
                .is_some()
        );
    }

    #[test]
    fn empty_chart_rows_reach_late_anchors_and_timing_events() {
        let value = json!({
            "format_version": 1,
            "ruleset": { "id": "test", "version": "1" },
            "metadata": { "title": "t", "artist": "a", "audio": "a.ogg" },
            "timing": {
                "anchors": [
                    { "tick": 0, "seconds": 0.0 },
                    { "tick": 38400, "seconds": 20.0 }
                ],
                "tempo": 120.0,
                "events": [
                    { "tick": 76800, "kind": { "time_signature": [3, 4] } }
                ]
            },
            "charts": [{ "name": "Empty", "lanes": 4 }]
        });
        let document = ValidDocument::from_json(&serde_json::to_vec(&value).unwrap()).unwrap();
        let song = Song::new(document, &[]);
        let window = TimingWindow::default();
        let cache = refreshed(None, &song, &[], &window);
        let frame = frame(&song, &[], (&cache, Layout::Bars), 0.0);

        for tick in [Tick::new(38400), Tick::new(76800)] {
            assert!(
                frame
                    .bars
                    .measures()
                    .iter()
                    .any(|measure| measure.start == tick),
                "no row for {tick:?}"
            );
        }
        assert!(
            frame
                .bars
                .rows(BarsPerRow::One, SecondsPerRow::default())
                .len()
                >= 21
        );
    }

    #[test]
    fn changed_onsets_with_the_same_count_refresh_residuals() {
        let value = json!({
            "format_version": 1,
            "ruleset": { "id": "test", "version": "1" },
            "metadata": { "title": "t", "artist": "a", "audio": "a.ogg" },
            "timing": {
                "anchors": [{ "tick": 0, "seconds": 0.0 }],
                "tempo": 120.0,
                "events": []
            }
        });
        let document = ValidDocument::from_json(&serde_json::to_vec(&value).unwrap()).unwrap();
        let song = Song::new(document, &[]);
        let window = TimingWindow::default();
        let onset = |seconds| Onset {
            seconds,
            strength: 1.0,
        };
        let previous = refreshed(None, &song, &[onset(0.5)], &window);
        assert_eq!(previous.residuals.len(), 1);

        let current = refreshed(Some(previous), &song, &[onset(0.51)], &window);
        assert_eq!(current.residuals.len(), 1);
        assert!((current.residuals[0].ms - 10.0).abs() < 1e-6);
    }

    #[test]
    fn a_refused_edit_capitalises_its_reason_and_accepts_an_empty_plugin_error() {
        let harness = timing_harness();
        let mut window = TimingWindow::default();
        let edit = Edit::TailBpm {
            bpm: Bpm::try_from(120.0).unwrap(),
            merge: false,
        };
        window.refused(
            &edit,
            &Refusal::ReadOnly,
            harness.state().song.timing(),
            0.0,
        );
        assert_eq!(window.status.as_deref(), Some("The song is read only"));
        let blank = Refusal::Game(Box::new(std::io::Error::other("")));
        window.refused(&edit, &blank, harness.state().song.timing(), 0.0);
        assert_eq!(window.status.as_deref(), Some(""));
    }
}
/// Proofs for Kani, run with `cargo kani -p charter-timing`.
#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn an_empty_selection_targets_the_focused_anchor_if_there_is_one() {
        let mut window = TimingWindow::default();
        let tick = Tick::new(kani::any());
        window.focus = Some(tick);
        assert_eq!(window.targets(), vec![tick]);
        window.focus = None;
        assert!(window.targets().is_empty());
    }

    #[kani::proof]
    fn a_selection_targets_its_members_instead_of_the_focused_anchor() {
        let mut window = TimingWindow::default();
        let selected = Tick::new(kani::any());
        window.focus = Some(Tick::new(kani::any()));
        window.selection = vec![selected];
        assert_eq!(window.targets(), vec![selected]);
    }
}
