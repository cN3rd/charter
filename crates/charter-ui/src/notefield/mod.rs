#![expect(
    clippy::mod_module_files,
    reason = "the module and its per-concern files share one directory"
)]
//! The notefield view and interaction model.
//!
//! [`show`], [`Zoom`] and [`View`] live here; drawing, gestures, context menus, spectrum tiles
//! and wheel math each have their own file.

use charter_audio::{Peaks, Spectrum};
use charter_document::{
    Chart, Kind, LaneCount, LaneIndex, LaneOffset, MarkerKind, Measure, NoteValue, Object,
    Position, ResolvedTime, Shape, Tick, TickOffset, Ticks, TicksPerBeat, TimingView,
};
use charter_editor::{NoteAt, Selecting, Song, Step};
use egui::{self, FontId, Pos2, Rangef, Rect, Sense, Stroke, StrokeKind, Ui, Visuals, pos2, vec2};

use crate::flip::{Canvas, Flip};
use crate::style;
use crate::{Action, Note};
use charter_session::{Direction, LaneWidth};

/// Grid, audio, marker and object drawing.
mod draw;
/// Pointer gestures, handle hit-testing and drag actions.
mod gesture;
/// Right-click note editing menu.
mod menu;
/// Spectrogram tile cache and heat colours.
mod spectrum;
/// Mouse wheel step accumulation.
mod wheel;

use draw::{
    backdrop, cursor_plate, draw_object, drop_guide, events, ghost, grid, header,
    hold_preview_rect, markers, now_line, selection_box, waveform,
};
use gesture::{anchored, grab, handle_at, pointer, snap_line};
use menu::menu;
use spectrum::frequencies;
use wheel::measure_steps;

use draw::ObjectOrder;
pub(crate) use draw::kind_colours;
use gesture::Gesture;
pub(crate) use spectrum::Tiles;
pub(crate) use wheel::wheel_steps;

#[cfg(test)]
use gesture::{hit, hit_on_layers, let_go, panned, started};
#[cfg(test)]
use menu::{menu_items, patterns};
#[cfg(test)]
use spectrum::{COARSEST, TILE, heat, level_for, tile_image, tile_span};

/// How tall a second of audio is on screen, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zoom(f32);

impl Default for Zoom {
    /// Where a song opens: a 16th stream at 150 BPM sits about 25 points apart.
    fn default() -> Self {
        Self(Self::USUAL)
    }
}

impl Zoom {
    /// Usual scale in points per second.
    const USUAL: f32 = 240.0;
    /// Highest permitted scale, in points per second.
    pub(crate) const CLOSEST: f32 = 3000.0;
    /// Lowest permitted scale, in points per second.
    pub(crate) const FARTHEST: f32 = 30.0;
    /// How much one zoom step scales by.
    pub(crate) const STEP: f32 = 1.25;

    /// The vertical scale in screen points per audio second.
    pub(crate) const fn points_per_second(self) -> f32 {
        self.0
    }

    /// How close the zoom is, against where a song opens.
    pub(crate) fn percent(self) -> f32 {
        self.0 / Self::USUAL * 100.0
    }

    /// This zoom scaled by `factor`, as far as it goes either way.
    #[must_use]
    pub(crate) fn by(self, factor: f32) -> Self {
        Self((self.0 * factor).clamp(Self::FARTHEST, Self::CLOSEST))
    }
}

/// Where audio times fall on screen in one frame: later times lower, the cursor on the now line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    /// Screen height of the cursor's now line, in points.
    pub(crate) now_y: f32,
    /// Cursor position in the audio.
    cursor: ResolvedTime,
    /// Vertical scale of the audio timeline.
    zoom: Zoom,
}

impl View {
    /// A timeline with `cursor` aligned to `now_y`.
    pub(crate) const fn new(now_y: f32, cursor: ResolvedTime, zoom: Zoom) -> Self {
        Self {
            now_y,
            cursor,
            zoom,
        }
    }

    /// Where `at` is drawn.
    pub(crate) fn y(self, at: ResolvedTime) -> f32 {
        self.y_of(at.seconds())
    }

    /// Where audio `seconds` into the song is drawn.
    pub(crate) fn y_of(self, seconds: f64) -> f32 {
        let below = (seconds - self.cursor.seconds()) * f64::from(self.zoom.points_per_second());
        let below = crate::cast::f64_f32(below);
        self.now_y + below
    }

    /// The audio time drawn at height `y`.
    pub(crate) fn seconds_at(self, y: f32) -> ResolvedTime {
        let seconds = self.cursor.seconds()
            + f64::from(y - self.now_y) / f64::from(self.zoom.points_per_second());
        ResolvedTime::from_seconds(seconds).unwrap_or(self.cursor)
    }
}

/// The line of a grid `step` ticks apart from tick 0 that is drawn nearest to `at`.
pub(crate) use charter_editor::editing::nearest_line;

/// The first tick an object on which is hit at or after `at`.
pub(crate) fn earliest_tick_from(timing: TimingView<'_>, at: ResolvedTime) -> Tick {
    let latest = timing.latest_tick_by(at);
    if timing.time_at(latest) >= at {
        return latest;
    }
    Ticks::new(1)
        .and_then(|one| latest.checked_add(one))
        .unwrap_or(latest)
}

/// Width of the ruler, where bar numbers and markers sit.
const RULER_W: f32 = 64.0;
/// Share of the canvas the audio strip takes, within its narrowest and widest.
const WAVE_SHARE: f32 = 0.1;
/// Narrowest the audio strip draws, in points.
const WAVE_MIN_W: f32 = 110.0;
/// Widest the audio strip draws, in points.
const WAVE_MAX_W: f32 = 200.0;
/// Widest a note lane grows, in points.
const LANE_W: f32 = 144.0;
/// Narrowest a lane goes while there is room for the cursor plate beside the lanes, in points.
const LANE_AUTO_W: f32 = 92.0;
/// Room kept beside the lanes for the cursor plate, while the lanes can spare it.
const PLATE_W: f32 = 240.0;
/// Preferred minimum width of each note lane, in points, below which the audio strip yields.
const LANE_MIN_W: f32 = 20.0;
/// How near a lane key's edge the pointer grabs it, in points either side.
const EDGE_GRAB: f32 = 5.0;
/// Narrowest useful lane width when there is room, in points.
const LANE_FLOOR_W: f32 = 4.0;
/// Space above the timeline for lane labels, in points.
const HEADER_H: f32 = 26.0;
/// How far down the notefield the now line sits.
const NOW_AT: f32 = 0.2;
/// How far past the edges of the notefield objects are still drawn, so a note half off screen
/// shows its visible half.
const MARGIN: f32 = 20.0;
/// Most beat lines drawn in one measure, for meters with absurdly many beats.
const MOST_BEATS: usize = 64;

/// Where each notefield column sits across the window.
pub(crate) struct Columns {
    /// Screen range reserved for measure numbers and markers.
    ruler: Rangef,
    /// Screen range timing marks span: the ruler and the audio strip.
    timing: Rangef,
    /// The waveform strip, empty when there is no waveform.
    wave: Rangef,
    /// Screen range spanning all note lanes.
    lanes: Rangef,
    /// Width of one lane after fitting the columns into the window, in points.
    lane_w: f32,
}

impl Columns {
    /// Centres the ruler, the audio strip and the lanes in `across`. The lanes take what the
    /// ruler, the audio and the cursor plate leave, up to [`LANE_W`]; short of room the plate
    /// yields first, then the lanes narrow, the audio strip disappears and the ruler yields
    /// before the lanes leave the canvas. Timing marks share the ruler and the audio strip.
    #[cfg(test)]
    fn laid_out(across: Rangef, lanes: u16, wave: bool) -> Self {
        Self::laid_out_at(across, lanes, wave, None)
    }

    /// The columns, with every lane `fixed` points wide where the author chose a width, as far
    /// as the canvas has room for it.
    fn laid_out_at(across: Rangef, lanes: u16, wave: bool, fixed: Option<f32>) -> Self {
        let count = f32::from(lanes);
        let available = across.span().max(0.0);
        let wave_w = (available * WAVE_SHARE).clamp(WAVE_MIN_W, WAVE_MAX_W);
        let wave_w = if wave && available >= RULER_W + wave_w + LANE_MIN_W * count {
            wave_w
        } else {
            0.0
        };
        // ponytail: below four points per lane, even this floor yields; add horizontal scrolling
        // if editing charts in such tiny canvases becomes necessary.
        let room = available - RULER_W - wave_w;
        let beside_plate = ((room - PLATE_W) / count).min(LANE_W);
        let floor = LANE_FLOOR_W.min(available / count.max(1.0));
        let (lane_w, reserve) = if lanes == 0 {
            (0.0, 0.0)
        } else if let Some(fixed) = fixed {
            let lane_w = fixed.min(room / count).max(floor);
            let spare = room - lane_w * count;
            (lane_w, if spare >= PLATE_W { PLATE_W } else { 0.0 })
        } else if beside_plate >= LANE_AUTO_W {
            (beside_plate, PLATE_W)
        } else {
            ((room / count).min(LANE_AUTO_W).max(floor), 0.0)
        };
        let ruler = RULER_W.min((available - wave_w - lane_w * count).max(0.0));
        let total = ruler + wave_w + lane_w * count;
        let left = (across.min + (available - reserve - total) / 2.0).max(across.min);
        let ruler = Rangef::new(left, left + ruler);
        let waveform = Rangef::new(ruler.max, ruler.max + wave_w);
        Self {
            ruler,
            timing: Rangef::new(ruler.min, waveform.max),
            wave: waveform,
            lanes: Rangef::new(waveform.max, waveform.max + lane_w * count),
            lane_w,
        }
    }

    /// The lanes a lane position covers.
    pub(crate) fn span(&self, index: LaneIndex, width: LaneCount) -> Rangef {
        let left = self.lanes.min + f32::from(u16::from(index)) * self.lane_w;
        Rangef::new(left, left + f32::from(u16::from(width)) * self.lane_w)
    }

    /// The middle of the span timing marks cross, where they are grabbed.
    #[cfg(test)]
    pub(crate) fn timing_x(&self) -> f32 {
        self.timing.center()
    }

    /// The middle of the ruler, where markers are grabbed.
    #[cfg(test)]
    pub(crate) fn ruler_x(&self) -> f32 {
        self.ruler.center()
    }

    /// The middle of the cursor's handle, where the ruler meets the audio strip.
    pub(crate) const fn handle_x(&self) -> f32 {
        self.ruler.max
    }

    /// Every column on the time axis.
    fn timeline(&self) -> Rangef {
        Rangef::new(self.ruler.min, self.lanes.max)
    }
}

/// Where the notefield draws things in one frame.
pub(crate) struct Field {
    /// Fitted horizontal positions of the notefield columns.
    pub(crate) columns: Columns,
    /// Vertical drawing range below the header, in points.
    rows: Rangef,
    /// Timeline placing the cursor at the now line.
    pub(crate) view: View,
    /// Number of lanes in the open chart.
    lanes: u16,
}

impl Field {
    /// The notefield filling `area` for a chart of `lanes` lanes, with the cursor at `now`.
    #[cfg(test)]
    pub(crate) fn new(area: Rect, lanes: u16, now: ResolvedTime, zoom: Zoom, wave: bool) -> Self {
        Self::sized(area, lanes, (now, zoom), (wave, None))
    }

    /// The notefield filling `area` for a chart of `lanes` lanes, with the cursor at `now`, and
    /// every lane `fixed` points wide where the author chose a width.
    pub(crate) fn sized(
        area: Rect,
        lanes: u16,
        (now, zoom): (ResolvedTime, Zoom),
        (wave, fixed): (bool, Option<f32>),
    ) -> Self {
        let rows = Rangef::new(area.top() + HEADER_H, area.bottom());
        Self {
            columns: Columns::laid_out_at(area.x_range(), lanes, wave, fixed),
            rows,
            view: View::new(rows.min + rows.span() * NOW_AT, now, zoom),
            lanes,
        }
    }

    /// The lane whose key's trailing edge `pos` is on, in the row above the chart, which drags
    /// to set every lane's width.
    pub(crate) fn lane_edge_at(&self, pos: Pos2) -> Option<LaneIndex> {
        let head = Rangef::new(self.rows.min - HEADER_H, self.rows.min);
        if !head.contains(pos.y) {
            return None;
        }
        (0..self.lanes).map(LaneIndex::new).find(|lane| {
            let edge = self.columns.span(*lane, LaneCount::ONE).max;
            (pos.x - edge).abs() <= EDGE_GRAB
        })
    }

    /// The middle of the row the lanes' keys sit in, above the chart.
    #[cfg(test)]
    pub(crate) fn head_y(&self) -> f32 {
        self.rows.min - HEADER_H / 2.0
    }

    /// The lane under `x`, if the chart has one there.
    fn lane_at(&self, x: f32) -> Option<LaneIndex> {
        let lanes = self.columns.lanes;
        if !lanes.contains(x) || self.lanes == 0 || self.columns.lane_w <= 0.0 {
            return None;
        }
        let across = ((x - lanes.min) / self.columns.lane_w).floor();
        let lane = crate::cast::f32_u16(across).min(self.lanes.saturating_sub(1));
        Some(LaneIndex::new(lane))
    }

    /// The ticks and lanes a box covers, from a corner at `x` and `at` to `pos`, if it
    /// reaches a lane.
    fn boxed(
        &self,
        timing: TimingView<'_>,
        (x, at): (f32, ResolvedTime),
        pos: Pos2,
    ) -> Option<((Tick, Tick), (LaneIndex, LaneIndex))> {
        let lanes = self.lanes_between(x.min(pos.x), x.max(pos.x))?;
        let y = self.view.y(at);
        let (top, bottom) = (y.min(pos.y), y.max(pos.y));
        let ticks = (
            earliest_tick_from(timing, self.view.seconds_at(top)),
            timing.latest_tick_by(self.view.seconds_at(bottom)),
        );
        Some((ticks, lanes))
    }

    /// The first and last lanes a box spanning `left` to `right` reaches, if it reaches any.
    fn lanes_between(&self, left: f32, right: f32) -> Option<(LaneIndex, LaneIndex)> {
        let lanes = self.columns.lanes;
        if self.lanes == 0 || right < lanes.min || left > lanes.max {
            return None;
        }
        let inside = Rangef::new(lanes.min, lanes.max - 0.5);
        let first = self.lane_at(left.clamp(inside.min, inside.max))?;
        let last = self.lane_at(right.clamp(inside.min, inside.max))?;
        Some((first, last))
    }
}

/// Draws the open chart, and turns the wheel, zoom gestures, clicks and drags over it into
/// actions. Gives the seconds of audio it shows, earliest first, when there is a chart.
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the frame in drawing order"
)]
pub(crate) fn show(
    ui: &mut Ui,
    song: &Song,
    Shown {
        zoom,
        direction,
        strip,
        colour_notes_by_layer,
        lane_width,
    }: Shown<'_>,
    State {
        scrolled,
        gesture,
        order: object_order,
        lane_w: drawn_lane_w,
    }: &mut State,
    actions: &mut Vec<Action>,
) -> Option<(f64, f64)> {
    let Some(chart) = song.chart() else {
        ui.weak("This song has no charts yet.");
        return None;
    };
    let lanes = chart.lanes.map_or(0, u16::from);
    let planar = chart
        .objects
        .iter()
        .filter(|object| matches!(object.position, Position::Plane { .. }))
        .count();
    ui.horizontal(|ui| {
        ui.set_min_height(36.0);
        ui.add_space(8.0);
        // The chart being edited owns the coral, from this mark to the rule over its lanes.
        let (mark, _) = ui.allocate_exact_size(egui::Vec2::splat(10.0), Sense::hover());
        ui.painter().rect_filled(mark, 2.0, style::ACCENT);
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(chart.name.as_str())
                .size(20.0)
                .family(style::titles(ui))
                .color(style::TEXT),
        );
        let lane_words = chart
            .lanes
            .map_or_else(|| "no lanes".to_owned(), |count| format!("{count} lanes"));
        let about = song.plugin().map_or_else(
            || lane_words.clone(),
            |game| format!("{} \u{b7} {lane_words}", game.name()),
        );
        ui.label(
            egui::RichText::new(about)
                .size(12.0)
                .color(style::WEAK_TEXT),
        );
        if planar > 0 {
            let ruleset = &song.document().document().ruleset.id;
            let (objects, need) = if planar == 1 {
                ("object", "needs")
            } else {
                ("objects", "need")
            };
            ui.weak(format!(
                "{planar} {objects} on the plane {need} the {ruleset} plugin to be drawn"
            ));
        }
    });
    // An id of its own, so a drag survives a message appearing above the notefield mid-drag.
    let (_, allocated_area) = ui.allocate_space(ui.available_size());
    let response = ui.interact(
        allocated_area,
        ui.scope_id().with("notefield"),
        Sense::click_and_drag(),
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::GenericContainer, true, "Notefield"));
    if response.hovered() {
        let (steps, measures, zoom_delta) = ui.input(|input| {
            let [steps_left, measures_left] = scrolled;
            let steps = wheel_steps(&input.events, steps_left);
            let measures = measure_steps(&input.events, measures_left);
            (steps, measures, input.zoom_delta())
        });
        let way = |amount: i32| {
            if amount > 0 {
                Step::Later
            } else {
                Step::Earlier
            }
        };
        actions.extend(std::iter::repeat_n(
            Action::Move(way(steps)),
            usize::try_from(steps.unsigned_abs()).unwrap_or(usize::MAX),
        ));
        actions.extend(std::iter::repeat_n(
            Action::MoveMeasure(way(measures)),
            usize::try_from(measures.unsigned_abs()).unwrap_or(usize::MAX),
        ));
        if (zoom_delta - 1.0).abs() > f32::EPSILON {
            actions.push(Action::ZoomBy(zoom_delta));
        }
    }
    let flip = Flip {
        area: response.rect,
        direction,
    };
    let painter = Canvas::new(ui.painter_at(response.rect), flip);
    let area = flip.field();
    let timing = song.timing();
    let field = Field::sized(
        area,
        lanes,
        (timing.time_at(song.cursor()), zoom),
        (strip.is_some(), lane_width),
    );
    *drawn_lane_w = field.columns.lane_w;
    let (columns, rows, view) = (&field.columns, field.rows, field.view);
    // ponytail: every visible item still resolves its time from tick 0, which is slow once a
    // timing map holds thousands of events; walk the map once per frame when that shows.
    let first = timing.latest_tick_by(view.seconds_at(rows.min - MARGIN));
    let last = timing.latest_tick_by(view.seconds_at(rows.max + MARGIN));
    header(
        &painter,
        columns,
        lanes,
        Rangef::new(area.top(), rows.min),
        ui.visuals(),
    );
    let clipped = painter.clipped(Rect::from_x_y_ranges(area.x_range(), rows));
    backdrop(&clipped, columns, lanes, rows);
    if columns.wave.span() > 0.0 {
        match strip {
            Some(Strip::Waveform(peaks)) => waveform(&clipped, columns, view, rows, peaks),
            Some(Strip::Frequencies(tiles)) => {
                frequencies(&clipped, ui.ctx(), (columns, view, rows), tiles);
            }
            None => {}
        }
    }
    grid(&clipped, columns, song, view, rows);
    let tags = markers(&clipped, columns, song, view, rows, (first, last));
    events(&clipped, columns, song, (view, rows), (first, last), tags);
    let band = Rect::from_x_y_ranges(columns.timeline(), view.now_y - 12.0..=view.now_y + 12.0);
    clipped.rect_filled(band, 0.0, style::NOW_BAND);
    // ponytail: cached by viewport ticks, so smooth scrolling still invalidates each tick range;
    // move to a wider time bucket if profiling says this remains hot.
    let shown = object_order.indices(song, (first, last)).to_vec();
    // Two or more notes chosen stay boxed, as the marquee that chose them drew them.
    let several = song.selection().nth(1).is_some();
    if let Some(chosen) =
        selection_box(song, &chart.objects, &shown, (columns, timing, view)).filter(|_| several)
    {
        let chosen = chosen.expand2(vec2(4.0, 2.0));
        clipped.rect_filled(chosen, 2.0, style::MARQUEE_FILL);
        clipped.dashed_rect(chosen, Stroke::new(1.0, style::FOCUS));
    }
    for &index in &shown {
        let Some(object) = chart.objects.get(index) else {
            continue;
        };
        let (layer_view, colour) = song.layer_look(object);
        if layer_view == charter_document::LayerView::Hidden {
            continue;
        }
        let selected = song.is_selected(object);
        let glyph = match (song.plugin(), chart.lanes) {
            (Some(plugin), Some(lane_count)) => plugin.note_glyph(object, lane_count),
            _ => None,
        };
        draw_object(
            &clipped,
            columns,
            timing,
            view,
            object,
            (glyph, selected),
            (layer_view, colour, colour_notes_by_layer),
        );
    }

    actions.extend(pointer(
        ui,
        &response,
        song,
        &field,
        flip,
        (first, last),
        gesture,
    ));
    menu(ui, &response, song, (&field, flip, (first, last)), actions);
    let latest = ui.input(|input| input.pointer.latest_pos().map(|at| flip.back(at)));
    let line = |pos: Pos2| snap_line(song, view, pos);
    if let Some(Gesture::Marquee { x, seconds, .. }) = gesture.as_ref()
        && let Some(latest) = latest
    {
        let corner = pos2(*x, view.y(*seconds));
        clipped.rect(
            Rect::from_two_pos(corner, latest),
            0.0,
            style::MARQUEE_FILL,
            Stroke::new(1.0, style::MARQUEE),
            StrokeKind::Inside,
        );
    }
    if let Some(Gesture::Hold { lane, from }) = gesture.as_ref()
        && let Some(to) = latest.and_then(line)
        && let Some(rect) = hold_preview_rect(columns, timing, view, *lane, *from, to)
    {
        clipped.rect_filled(rect, 2.0, style::HOLD.gamma_multiply(0.7));
        clipped.rect_stroke(
            rect,
            2.0,
            Stroke::new(1.0, style::SELECTED),
            StrokeKind::Outside,
        );
    }
    if let Some(Gesture::MoveTiming { .. } | Gesture::MoveMarker { .. }) = gesture.as_ref()
        && let Some(latest) = latest
    {
        let free = matches!(gesture.as_ref(), Some(Gesture::MoveTiming { from }) if anchored(song.timing(), *from));
        drop_guide(&clipped, columns, (song, free), view, latest.y);
    }
    if let Some(moving @ Gesture::MoveNotes { .. }) = gesture.as_ref()
        && let Some(latest) = latest
        && let Some(by) = line(latest).and_then(|to| {
            let keep_time = ui.input(|input| input.modifiers.shift);
            moving.moved_by(&field, to, latest, keep_time)
        })
    {
        for object in chart
            .objects
            .iter()
            .filter(|object| song.is_selected(object))
        {
            ghost(&clipped, (columns, timing, view), object, by, (first, last));
        }
    }
    pointer_icon(
        ui,
        &response,
        (song, &field, gesture.as_ref()),
        (flip, direction),
        (first, last),
    );
    now_line(&clipped, columns, view.now_y);
    let upright = matches!(direction, Direction::Up | Direction::Down);
    cursor_plate(
        &painter.clipped(area),
        columns,
        song,
        (view.now_y, area.right(), upright),
    );
    let (top, bottom) = (view.seconds_at(rows.min), view.seconds_at(rows.max));
    let (earlier, later) = if top <= bottom {
        (top, bottom)
    } else {
        (bottom, top)
    };
    Some((earlier.seconds(), later.seconds()))
}

/// What the notefield keeps between frames, and nothing else does: the touchpad scrolling not yet
/// turned into whole steps, the drag under way, and the paint order last worked out.
///
/// Its host holds one of these and hands it to [`show`]; the fields are the notefield's own, so
/// nothing outside can leave them disagreeing.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// Touchpad scrolling not yet turned into cursor steps, and into measures under Shift.
    scrolled: [f32; 2],
    /// A drag across the notefield in progress.
    gesture: Option<Gesture>,
    /// Cached visible-object paint order.
    order: ObjectOrder,
    /// How wide each lane drew last, which the lane width steps start from.
    lane_w: f32,
}

/// The lane width nearest `points`, within the widths a lane can be given.
pub(crate) fn lane_width_near(points: f32) -> LaneWidth {
    let whole = (LaneWidth::MIN..=LaneWidth::MAX)
        .rev()
        .find(|width| u16::try_from(*width).is_ok_and(|width| f32::from(width) <= points + 0.5))
        .unwrap_or(LaneWidth::MIN);
    LaneWidth::from(whole)
}

impl State {
    /// How wide each lane drew last, in points.
    pub(crate) const fn lane_width(&self) -> f32 {
        self.lane_w
    }
}

/// How the notefield is shown: how close, which way it runs, and the waveform of the song's
/// audio when there is one to draw.
#[derive(Debug)]
pub(crate) struct Shown<'a> {
    /// Vertical scale in screen points per audio second.
    pub zoom: Zoom,
    /// Whether later notes appear above or below the now line.
    pub direction: Direction,
    /// What the strip beside the lanes shows of the song's audio, if anything.
    pub strip: Option<Strip<'a>>,
    /// Tint whole notes by layer instead of marking their leading edge.
    pub colour_notes_by_layer: bool,
    /// The width the author gave every lane, or `None` for lanes that fill the canvas.
    pub lane_width: Option<f32>,
}

/// The pointer's shape over the notefield: a hand over notes it can move and while moving them,
/// a resize across the lanes on a lane key's edge, and along the time axis on a handle.
fn pointer_icon(
    ui: &Ui,
    response: &egui::Response,
    (song, field, gesture): (&Song, &Field, Option<&Gesture>),
    (flip, direction): (Flip, Direction),
    (first, last): (Tick, Tick),
) {
    let (hovered, modifiers) = ui.input(|input| {
        let hovered = input.pointer.hover_pos().map(|at| flip.back(at));
        (hovered, input.modifiers)
    });
    if matches!(
        gesture,
        Some(Gesture::MoveNotes { .. } | Gesture::Pan { .. })
    ) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if gesture.is_none()
        && response.hovered()
        && hovered.is_some_and(|at| {
            grab(song, field, at, (first, last), modifiers, |at| {
                snap_line(song, field.view, at)
            })
            .is_some()
        })
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let horizontal = matches!(direction, Direction::Left | Direction::Right);
    // Lanes run across the time axis, so their edges resize the other way to the handles on it.
    if matches!(gesture, Some(Gesture::LaneWidth { .. }))
        || (gesture.is_none()
            && response.hovered()
            && hovered.is_some_and(|at| field.lane_edge_at(at).is_some()))
    {
        ui.ctx().set_cursor_icon(if horizontal {
            egui::CursorIcon::ResizeVertical
        } else {
            egui::CursorIcon::ResizeHorizontal
        });
    } else if gesture.is_some()
        || hovered.is_some_and(|at| response.hovered() && handle_at(song, field, at).is_some())
    {
        let icon = if horizontal {
            egui::CursorIcon::ResizeHorizontal
        } else {
            egui::CursorIcon::ResizeVertical
        };
        if !matches!(
            gesture,
            Some(
                Gesture::Marquee { .. }
                    | Gesture::Hold { .. }
                    | Gesture::MoveNotes { .. }
                    | Gesture::Pan { .. }
                    | Gesture::LaneWidth { .. }
            )
        ) {
            ui.ctx().set_cursor_icon(icon);
        }
    }
}

/// What the audio strip beside the lanes draws.
#[derive(Debug)]
pub enum Strip<'a> {
    /// Peak amplitude for each visible audio interval.
    Waveform(&'a Peaks),
    /// How loud each band of pitch is over time, low on the strip's left and high on its right.
    Frequencies(&'a mut Tiles),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_lanes_fit_even_when_the_canvas_is_narrower_than_the_columns() {
        for width in [130.0, 80.0, 16.0] {
            let across = Rangef::new(10.0, 10.0 + width);
            let columns = Columns::laid_out(across, 8, true);
            for lane in 0_u16..8 {
                let span = columns.span(LaneIndex::new(lane), LaneCount::ONE);
                assert!(
                    span.min >= across.min && span.max <= across.max + 0.001 && span.span() > 0.0,
                    "{width}-point canvas: lane {lane} spans {span:?}, beyond {across:?}"
                );
            }
            assert_eq!(columns.wave.span(), 0.0, "{width}-point canvas");
            assert!(columns.ruler.min >= across.min && columns.timing.max <= across.max + 0.001);
        }
    }
}
