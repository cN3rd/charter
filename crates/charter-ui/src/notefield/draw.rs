use super::{
    Canvas, Columns, FontId, Kind, LaneCount, LaneIndex, LaneOffset, MOST_BEATS, MarkerKind,
    Measure, NoteValue, Object, Peaks, Position, Rangef, Rect, Shape, Song, Stroke, StrokeKind,
    Tick, TickOffset, Ticks, TicksPerBeat, TimingView, View, Visuals, egui, nearest_line, pos2,
    style, vec2,
};
use egui::Align2;

/// Cached order of the visible note objects, lower rows first.
#[derive(Debug, Default)]
pub(crate) struct ObjectOrder {
    /// The song and viewport this order describes.
    key: Option<ObjectOrderKey>,
    /// Object indices in paint order.
    indices: Vec<usize>,
}

/// The song and viewport facts that make an object order reusable.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ObjectOrderKey {
    /// Song revision: changes when notes change.
    revision: u64,
    /// History position: catches layer edits and chart switches; cheap enough for now.
    history_step: usize,
    /// Open chart name.
    chart: String,
    /// First visible tick.
    first: Tick,
    /// Last visible tick.
    last: Tick,
    /// Current object count.
    objects: usize,
    /// Current layer count.
    layers: usize,
}

impl ObjectOrder {
    /// Draw lower rows first, preserving note order within each row.
    pub(crate) fn indices(&mut self, song: &Song, (first, last): (Tick, Tick)) -> &[usize] {
        let Some(chart) = song.chart() else {
            self.key = None;
            self.indices.clear();
            return &self.indices;
        };
        let matches = self.key.as_ref().is_some_and(|key| {
            key.revision == song.revision()
                && key.history_step == song.history_step()
                && key.chart == chart.name
                && key.first == first
                && key.last == last
                && key.objects == chart.objects.len()
                && key.layers == chart.layers.len()
        });
        if matches {
            return &self.indices;
        }
        self.indices.clear();
        self.indices.extend(reaching(&chart.objects, first, last));
        self.indices.sort_by_key(|index| {
            std::cmp::Reverse(
                chart
                    .objects
                    .get(*index)
                    .and_then(|object| chart.layer_index(object))
                    .unwrap_or(0),
            )
        });
        self.key = Some(ObjectOrderKey {
            revision: song.revision(),
            history_step: song.history_step(),
            chart: chart.name.clone(),
            first,
            last,
            objects: chart.objects.len(),
            layers: chart.layers.len(),
        });
        &self.indices
    }
}

/// Names the ruler and the audio strip, and keys each lane with its number in the coral of the
/// chart being edited, under which a coral rule runs across the lanes.
pub(super) fn header(
    painter: &Canvas,
    columns: &Columns,
    lanes: u16,
    row: Rangef,
    visuals: &Visuals,
) {
    let caption = |x: f32, text: &str| {
        painter.text(
            pos2(x, row.center()),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(12.0),
            visuals.weak_text_color(),
        );
    };
    caption(columns.ruler.min + 8.0, "Bar");
    if columns.wave.span() > 0.0 {
        caption(columns.wave.min + 8.0, "Audio");
    }
    for lane in 0..lanes {
        let span = columns.span(LaneIndex::new(lane), LaneCount::ONE);
        let key = Rect::from_center_size(pos2(span.center(), row.center()), vec2(18.0, 16.0));
        painter.rect_filled(key, 3.0, style::KEY_TINT);
        painter.text(
            key.center(),
            Align2::CENTER_CENTER,
            lane.saturating_add(1).to_string(),
            FontId::monospace(10.5),
            style::ACCENT,
        );
    }
    if lanes > 0 {
        let rule = Rect::from_x_y_ranges(columns.lanes, row.max - 3.0..=row.max);
        painter.rect_filled(rule, 0.0, style::ACCENT);
    }
}

/// Fills the timeline columns and draws the borders between lanes and gutters.
pub(super) fn backdrop(painter: &Canvas, columns: &Columns, lanes: u16, rows: Rangef) {
    painter.rect_filled(
        Rect::from_x_y_ranges(columns.ruler, rows),
        0.0,
        style::COLUMN_BG,
    );
    painter.rect_filled(
        Rect::from_x_y_ranges(columns.lanes, rows),
        0.0,
        style::LANES_BG,
    );
    for lane in 1..lanes {
        let x = columns.span(LaneIndex::new(lane), LaneCount::ONE).min;
        painter.vline(x, rows, Stroke::new(1.0, style::BEAT_LINE));
    }
    if columns.wave.span() > 0.0 {
        painter.rect_filled(
            Rect::from_x_y_ranges(columns.wave, rows),
            0.0,
            style::WAVE_BG,
        );
    }
    for x in [
        columns.ruler.min,
        columns.wave.min,
        columns.lanes.min,
        columns.lanes.max,
    ] {
        painter.vline(x, rows, Stroke::new(1.0, style::DIVIDER));
    }
}

/// The audio under each row of `rows`, a point apart: the row, and the lowest and highest
/// sample in the time it covers.
pub(super) fn wave_rows(peaks: &Peaks, view: View, rows: Rangef) -> Vec<(f32, f32, f32)> {
    let mut drawn = Vec::new();
    let mut y = rows.min.floor();
    while y < rows.max {
        let (from, to) = (
            view.seconds_at(y).seconds(),
            view.seconds_at(y + 1.0).seconds(),
        );
        let extent = peaks.between(from.min(to), from.max(to));
        drawn.push((y, extent.low, extent.high));
        y += 1.0;
    }
    drawn
}

/// The song's audio in its strip, one line a row across the extent of the audio it covers, so
/// it lines up with the notes whatever the tempo.
pub(super) fn waveform(
    painter: &Canvas,
    columns: &Columns,
    view: View,
    rows: Rangef,
    peaks: &Peaks,
) {
    let (middle, half) = (columns.wave.center(), columns.wave.span() / 2.0 - 3.0);
    // A bar every third row, each the loudest of its rows, so the strip reads as a stack of
    // lines with dark between them, as a meter does, rather than a solid shape.
    let rows_of = wave_rows(peaks, view, rows);
    for chunk in rows_of.chunks(3) {
        let Some(&(y, _, _)) = chunk.first() else {
            continue;
        };
        let low = chunk.iter().map(|row| row.1).fold(f32::INFINITY, f32::min);
        let high = chunk
            .iter()
            .map(|row| row.2)
            .fold(f32::NEG_INFINITY, f32::max);
        if high - low < 0.004 {
            continue;
        }
        let across = Rangef::new(
            middle + low.clamp(-1.0, 1.0) * half,
            middle + high.clamp(-1.0, 1.0) * half,
        );
        painter.hline(across, y + 0.5, Stroke::new(1.0, style::WAVE));
    }
}

/// A line of the grid inside a measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    /// A line coinciding with a quarter-note beat.
    Beat,
    /// A line of a finer grid between two beats.
    Between,
}

/// The lines inside `measure`, anchored at tick zero like editing snaps: one on every `grid`th
/// note, quarter-note lines marked as beats. A grid the resolution does not hold in whole ticks
/// draws the beats alone.
pub(super) fn lines_in(
    measure: &Measure,
    resolution: TicksPerBeat,
    grid: NoteValue,
) -> Vec<(Tick, Line)> {
    let beat = resolution.note_length(NoteValue::QUARTER);
    let step = resolution.note_length(grid).or(beat);
    let (Some(beat), Some(step), Some(end)) =
        (beat, step, measure.start.checked_add(measure.length))
    else {
        return Vec::new();
    };
    let (beat, step) = (i64::from(u32::from(beat)), u32::from(step));
    let per_beat = usize::try_from(beat.checked_div(i64::from(step)).unwrap_or(1))
        .unwrap_or(1)
        .max(1);
    let Some(step) = Ticks::new(step) else {
        return Vec::new();
    };
    std::iter::successors(measure.start.next_on(step), |tick| tick.checked_add(step))
        .take_while(|tick| *tick < end)
        .take(MOST_BEATS.saturating_mul(per_beat))
        .map(|tick| {
            let line = if i64::from(tick).rem_euclid(beat) == 0 {
                Line::Beat
            } else {
                Line::Between
            };
            (tick, line)
        })
        .collect()
}

/// Measure boundaries and the song's snap lines over the visible time, with measure numbers.
/// Quarter-note lines draw brighter than the finer snap lines.
pub(super) fn grid(painter: &Canvas, columns: &Columns, song: &Song, view: View, rows: Rangef) {
    let timing = song.timing();
    let finest = song.snap();
    let resolution = song.document().document().ticks_per_beat;
    let ruler = painter.clipped(Rect::from_x_y_ranges(columns.ruler, rows));
    let first = timing.latest_tick_by(view.seconds_at(rows.min));
    let finer = finest > NoteValue::QUARTER;
    for measure in timing.measures_from(first) {
        let y = view.y(timing.time_at(measure.start));
        if y > rows.max {
            break;
        }
        painter.hline(columns.timeline(), y, Stroke::new(1.0, style::MEASURE_LINE));
        // Beside an audio strip, which names the markers, the number leads the ruler as a
        // transport counts bars; without one it keeps clear of the marker names on the ruler.
        let (label, align) = if columns.wave.span() > 0.0 {
            (pos2(columns.ruler.min + 8.0, y + 4.0), Align2::LEFT_TOP)
        } else {
            (pos2(columns.ruler.max - 14.0, y + 2.0), Align2::RIGHT_TOP)
        };
        let number = if measure.number >= 0 {
            format!("{:03}", measure.number)
        } else {
            measure.number.to_string()
        };
        ruler.text(label, align, number, FontId::monospace(12.0), style::TEXT);
        // Beats and the lines between them cross the audio and the lanes; on the ruler they
        // are ticks at its edge, as a rule's divisions are, clear of the bar numbers.
        let across = Rangef::new(columns.wave.min, columns.lanes.max);
        for (tick, line) in lines_in(&measure, resolution, finest) {
            let line_y = view.y(timing.time_at(tick));
            let (color, tick_length) = match line {
                Line::Beat if finer => (style::BEAT_LINE_STRONG, 8.0),
                Line::Beat => (style::BEAT_LINE, 8.0),
                Line::Between => (style::SIXTEENTH_LINE, 4.0),
            };
            painter.hline(across, line_y, Stroke::new(1.0, color));
            let mark = Rangef::new(columns.ruler.max - tick_length, columns.ruler.max);
            painter.hline(mark, line_y, Stroke::new(1.0, style::MEASURE_LINE));
        }
    }
}

/// Where the names of markers and timing points sit: on the audio strip where there is one, and
/// on the ruler otherwise.
fn label_column(columns: &Columns) -> Rangef {
    if columns.wave.span() > 0.0 {
        columns.wave
    } else {
        columns.ruler
    }
}

/// A tag's ground: its colour laid faintly over the strip.
fn tag_fill(colour: egui::Color32) -> egui::Color32 {
    colour.gamma_multiply(0.2)
}

/// Sections, bookmarks and plugin markers as lines across the time axis, each named in a tag of
/// its colour on the audio strip. Gives the tags drawn, for the timing labels to keep clear of.
pub(super) fn markers(
    painter: &Canvas,
    columns: &Columns,
    song: &Song,
    view: View,
    rows: Rangef,
    (first, last): (Tick, Tick),
) -> Vec<Rect> {
    let timing = song.timing();
    let column = label_column(columns);
    let strip = painter.clipped(Rect::from_x_y_ranges(column, rows));
    let markers = &song.document().document().markers;
    let mut labels = Vec::new();
    for marker in between(markers, |marker| marker.tick, first, last) {
        let colour = match marker.kind {
            MarkerKind::Section => style::SECTION,
            MarkerKind::Bookmark => style::BOOKMARK,
            MarkerKind::Other(_) => style::OTHER,
        };
        let y = view.y(timing.time_at(marker.tick));
        // Across the ruler and the audio, where markers are named, clear of the notes; a
        // bookmark, a note to oneself rather than a part of the song, in dashes.
        let line = Stroke::new(1.5, colour);
        if matches!(marker.kind, MarkerKind::Bookmark) {
            painter.dashed_hline(columns.timing, y, line);
        } else {
            painter.hline(columns.timing, y, line);
        }
        if marker.text.is_empty() {
            continue;
        }
        let at = pos2(column.min + 6.0, y + 4.0);
        if let Some(rect) = strip.tag_if_clear(
            at,
            Align2::LEFT_TOP,
            &marker.text,
            FontId::proportional(11.5),
            (colour, tag_fill(colour)),
            &labels,
        ) {
            labels.push(rect);
        }
    }
    labels
}

/// The chart's timing events across the ruler and the audio strip, each named with its value on
/// the strip, clear of the bar numbers.
pub(super) fn events(
    painter: &Canvas,
    columns: &Columns,
    song: &Song,
    (view, rows): (View, Rangef),
    (first, last): (Tick, Tick),
    mut labels: Vec<Rect>,
) {
    let timing = song.timing();
    let gutter = painter.clipped(Rect::from_x_y_ranges(columns.timing, rows));
    let label_x = label_column(columns).min + 6.0;
    // Anchors carry the tempo, and a drag here moves them: each draws its line and the tempo
    // from it on, above the line, clear of the details of an event at the same tick.
    for anchor in between(&timing.anchors, |anchor| anchor.tick, first, last) {
        let y = view.y(timing.time_at(anchor.tick));
        painter.dashed_hline(columns.timing, y, Stroke::new(1.5, style::ANCHOR));
        if let Some(bpm) = timing.bpm_at(anchor.tick) {
            let at = pos2(label_x, y - 3.0);
            if let Some(rect) = gutter.tag_if_clear(
                at,
                Align2::LEFT_BOTTOM,
                &bpm,
                FontId::monospace(11.0),
                (style::ANCHOR, tag_fill(style::ANCHOR)),
                &labels,
            ) {
                labels.push(rect);
            }
        }
    }
    let shown = between(&timing.events, |event| event.tick, first, last);
    // Every event at a tick is one timing point, as osu! has them: one line, its values
    // beneath it.
    for point in shown.chunk_by(|a, b| a.tick == b.tick) {
        let Some(event) = point.first() else {
            continue;
        };
        let y = view.y(timing.time_at(event.tick));
        painter.hline(columns.timing, y, Stroke::new(2.0, style::TIMING_MARK));
        let mut point_labels = Vec::new();
        // ponytail: the first 256 details only; at 13 points a row the rest are off any screen.
        for (row, detail) in (0..=u8::MAX).zip(timing.events_at(event.tick)) {
            let text = match &detail.kind {
                charter_document::TimingKind::Stop(pause) => format!("stop {pause} s"),
                charter_document::TimingKind::Delay(pause) => format!("delay {pause} s"),
                charter_document::TimingKind::Warp(ticks) => format!("warp {ticks} ticks"),
                charter_document::TimingKind::TimeSignature(meter) => meter.to_string(),
                charter_document::TimingKind::Other { name, value } => format!("{name} {value}"),
            };
            let at = pos2(label_x, y + 3.0 + 13.0 * f32::from(row));
            if let Some(rect) = gutter.text_if_clear(
                at,
                Align2::LEFT_TOP,
                &text,
                FontId::monospace(11.0),
                style::TEXT,
                &labels,
            ) {
                point_labels.push(rect);
            }
        }
        labels.extend(point_labels);
    }
}

/// The colours a note of `kind` draws in: its head, and the body of a sustain.
pub(crate) fn kind_colours(kind: &Kind) -> (egui::Color32, egui::Color32) {
    match kind {
        Kind::Tap | Kind::Lift | Kind::Hold => (style::TAP, style::HOLD),
        Kind::Roll => (style::ROLL, style::ROLL.gamma_multiply(0.5)),
        Kind::Mine => (style::MINE, style::MINE.gamma_multiply(0.5)),
        Kind::Fake => (style::FAKE, style::FAKE.gamma_multiply(0.5)),
        Kind::Other(_) => (style::OTHER, style::OTHER.gamma_multiply(0.5)),
    }
}

/// Note-kind colours, optionally tinted by layer and dimmed for reference notes.
pub(super) fn object_colours(
    kind: &Kind,
    view: charter_document::LayerView,
    colour: Option<charter_document::LayerColour>,
    tinted: bool,
) -> (egui::Color32, egui::Color32) {
    let (head, body) = kind_colours(kind);
    let (head, body) = if tinted {
        colour.map_or((head, body), |colour| {
            let colour = style::layer_colour(colour);
            (colour, colour.gamma_multiply(0.65))
        })
    } else {
        (head, body)
    };
    if view == charter_document::LayerView::Ghosted {
        (head.gamma_multiply(0.35), body.gamma_multiply(0.35))
    } else {
        (head, body)
    }
}

/// Draws a lane object's head and any sustained body, highlighting selected heads.
pub(super) fn draw_object(
    painter: &Canvas,
    columns: &Columns,
    timing: TimingView<'_>,
    view: View,
    object: &Object,
    (glyph, selected): (Option<&str>, bool),
    (layer_view, colour, tinted): (
        charter_document::LayerView,
        Option<charter_document::LayerColour>,
        bool,
    ),
) {
    let Position::Lane { index, width } = object.position else {
        return;
    };
    let start = view.y(timing.time_at(object.tick));
    let end = view.y(timing.time_at(object.shape.end(object.tick).unwrap_or(object.tick)));
    let across = columns
        .span(index, width)
        .shrink((columns.lane_w * 0.12).max(2.0));
    let (head, body) = object_colours(&object.kind, layer_view, colour, tinted);
    match &object.shape {
        Shape::Instant => {}
        Shape::Sustain { .. } => {
            let tail = Rect::from_two_pos(
                pos2(across.min + across.span() * 0.25, start),
                pos2(across.max - across.span() * 0.25, end),
            );
            painter.rect_filled(tail, 2.0, body);
        }
        Shape::Path { points } => {
            let mut line = vec![pos2(across.center(), start)];
            for point in points.as_slice() {
                if let Position::Lane {
                    index: point_lane,
                    width: point_width,
                } = point.position
                {
                    line.push(pos2(
                        columns.span(point_lane, point_width).center(),
                        view.y(timing.time_at(point.tick)),
                    ));
                }
            }
            painter.line(line, Stroke::new(4.0, body));
        }
    }
    let rect = Rect::from_x_y_ranges(across, start - 5.0..=start + 5.0);
    // A selected note lights up and is ringed in the aqua of what is chosen.
    let head = if selected { style::SELECTED } else { head };
    if selected {
        painter.rect_stroke(
            rect.expand(2.0),
            5.0,
            Stroke::new(2.0, style::FOCUS),
            StrokeKind::Outside,
        );
    }
    match object.kind {
        Kind::Mine => {
            painter.circle_stroke(rect.center(), 6.0, Stroke::new(2.0, head));
        }
        Kind::Lift => {
            painter.rect_stroke(rect, 3.0, Stroke::new(2.0, head), StrokeKind::Inside);
        }
        Kind::Tap | Kind::Hold | Kind::Roll | Kind::Fake | Kind::Other(_) => {
            painter.rect_filled(rect, 3.0, head);
        }
    }
    if let Some(colour) = colour
        && !tinted
    {
        let colour = style::layer_colour(colour);
        painter.left_stripe(
            rect,
            if layer_view == charter_document::LayerView::Ghosted {
                colour.gamma_multiply(0.35)
            } else {
                colour
            },
        );
    }
    if let Some(glyph) = glyph {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(11.0),
            egui::Color32::BLACK,
        );
    }
    for child in &object.children {
        if let Position::Lane {
            index: child_lane,
            width: child_width,
        } = child.position
        {
            let centre = pos2(
                columns.span(child_lane, child_width).center(),
                view.y(timing.time_at(child.tick)),
            );
            painter.circle_filled(centre, 3.0, style::TEXT);
        }
    }
}

/// The body a hold would have if released on `to`, without covering its existing head.
pub(super) fn hold_preview_rect(
    columns: &Columns,
    timing: TimingView<'_>,
    view: View,
    lane: LaneIndex,
    from: Tick,
    to: Tick,
) -> Option<Rect> {
    if from == to {
        return None;
    }
    let across = columns
        .span(lane, LaneCount::ONE)
        .shrink((columns.lane_w * 0.12).max(2.0));
    Some(Rect::from_two_pos(
        pos2(
            across.min + across.span() * 0.25,
            view.y(timing.time_at(from)),
        ),
        pos2(
            across.max - across.span() * 0.25,
            view.y(timing.time_at(to)),
        ),
    ))
}

/// Where a dragged note will land, `by` ticks later and lanes across: its head outlined, and
/// its tail when it lasts, when that shows between the ticks `first` and `last`.
pub(super) fn ghost(
    painter: &Canvas,
    (columns, timing, view): (&Columns, TimingView<'_>, View),
    object: &Object,
    (ticks, lanes): (TickOffset, LaneOffset),
    (first, last): (Tick, Tick),
) {
    let Position::Lane { index, width } = object.position else {
        return;
    };
    let Some(index) = index.checked_offset(lanes) else {
        return;
    };
    let shift = |tick: Tick| tick.checked_offset(ticks);
    let end = object.shape.end(object.tick).and_then(shift);
    let (Some(start), Some(end)) = (shift(object.tick), end) else {
        return;
    };
    if start > last || end < first {
        return;
    }
    let across = columns
        .span(index, width)
        .shrink((columns.lane_w * 0.12).max(2.0));
    let (head, tail) = (view.y(timing.time_at(start)), view.y(timing.time_at(end)));
    if end > start {
        let body = Rect::from_two_pos(
            pos2(across.min + across.span() * 0.25, head),
            pos2(across.max - across.span() * 0.25, tail),
        );
        painter.rect_filled(body, 2.0, style::SELECTED.gamma_multiply(0.35));
    }
    let rect = Rect::from_x_y_ranges(across, head - 5.0..=head + 5.0);
    painter.rect_filled(rect, 3.0, style::SELECTED.gamma_multiply(0.35));
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.5, style::SELECTED),
        StrokeKind::Inside,
    );
}

/// Where a dragged handle will land, the snap line nearest `y`: a line across the time axis in
/// the focus aqua, apart from the coral cursor, with its position in the ruler.
pub(super) fn drop_guide(
    painter: &Canvas,
    columns: &Columns,
    (song, free): (&Song, bool),
    view: View,
    y: f32,
) {
    let timing = song.timing();
    let (at, label) = if free {
        (y, style::clock(view.seconds_at(y).seconds()))
    } else {
        let Some(step) = song
            .document()
            .document()
            .ticks_per_beat
            .note_length(song.snap())
        else {
            return;
        };
        let tick = nearest_line(timing, view.seconds_at(y), step);
        (
            view.y(timing.time_at(tick)),
            timing.grid_position(tick).to_string(),
        )
    };
    painter.hline(columns.timeline(), at, Stroke::new(1.5, style::FOCUS));
    painter.text(
        pos2(columns.ruler.min + 6.0, at - 3.0),
        Align2::LEFT_BOTTOM,
        label,
        FontId::monospace(11.0),
        style::FOCUS,
    );
}

/// What holds at the cursor, as its card lists it: each fact's name, what it says, and the dot
/// that marks it, where one does.
fn cursor_facts(song: &Song) -> Vec<(&'static str, String, Option<egui::Color32>)> {
    let document = song.document().document();
    let section = document
        .markers
        .iter()
        .filter(|marker| marker.kind == MarkerKind::Section && marker.tick <= song.cursor())
        .max_by_key(|marker| marker.tick)
        .map(|marker| marker.text.clone());
    let own = song.chart().is_some_and(|chart| chart.timing.is_some());
    let tempo = song.bpm().map(|(_, bpm)| {
        let whose = if own { "chart" } else { "song" };
        format!("{:.3} · {whose}", f64::from(bpm))
    });
    let layer = song
        .layers()
        .get(song.active_layer().get())
        .map(|row| (row.name.clone(), style::layer_colour(row.colour)));
    let selected = song.selection().count();
    let mut facts: Vec<(&str, String, Option<egui::Color32>)> = Vec::new();
    if let Some(section) = section {
        facts.push(("Section", section, Some(style::SECTION)));
    }
    if let Some(tempo) = tempo {
        facts.push(("Tempo", tempo, None));
    }
    if let Some(notes) = song
        .chart()
        .and_then(|chart| notes_at(&chart.objects, song.cursor()))
    {
        facts.push(("Notes", notes, None));
    }
    if let Some((name, colour)) = layer {
        facts.push(("Layer", name, Some(colour)));
    }
    if selected > 0 {
        let noun = if selected == 1 { "note" } else { "notes" };
        facts.push(("Selected", format!("{selected} {noun}"), Some(style::FOCUS)));
    }
    facts
}

/// What notes start on `tick`, as the cursor's card says it: their kinds, then their lanes, as in
/// `Tap, lanes 2 and 3`. Nothing when no note starts there.
pub(super) fn notes_at(objects: &[Object], tick: Tick) -> Option<String> {
    let mut kinds: Vec<&str> = Vec::new();
    let mut lanes: Vec<u16> = Vec::new();
    for object in objects.iter().filter(|object| object.tick == tick) {
        let kind = match &object.kind {
            Kind::Tap => "tap",
            Kind::Hold => "hold",
            Kind::Roll => "roll",
            Kind::Mine => "mine",
            Kind::Lift => "lift",
            Kind::Fake => "fake",
            Kind::Other(key) => key.as_str(),
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
        if let Position::Lane { index, .. } = object.position {
            lanes.push(u16::from(index).saturating_add(1));
        }
    }
    let first = kinds.first()?;
    lanes.sort_unstable();
    lanes.dedup();
    let mut words = String::new();
    let mut initial = first.chars();
    words.extend(initial.next().map(|letter| letter.to_ascii_uppercase()));
    words.push_str(initial.as_str());
    for kind in kinds.iter().skip(1) {
        words.push_str(", ");
        words.push_str(kind);
    }
    let named: Vec<String> = lanes.iter().map(ToString::to_string).collect();
    let on_lanes = match named.split_last() {
        None => String::new(),
        Some((only, [])) => format!(", lane {only}"),
        Some((last, rest)) => format!(", lanes {} and {last}", rest.join(", ")),
    };
    words.push_str(&on_lanes);
    Some(words)
}

/// The box around the selected notes among `shown`, the indices of the notes on screen, from
/// their first lane to their last and their first head to their last end.
pub(super) fn selection_box(
    song: &Song,
    objects: &[Object],
    shown: &[usize],
    (columns, timing, view): (&Columns, TimingView<'_>, View),
) -> Option<Rect> {
    shown
        .iter()
        .filter_map(|index| objects.get(*index))
        .filter(|object| song.is_selected(object))
        .filter_map(|object| {
            let Position::Lane { index, width } = object.position else {
                return None;
            };
            let start = view.y(timing.time_at(object.tick));
            let end = view.y(timing.time_at(object.shape.end(object.tick).unwrap_or(object.tick)));
            Some(Rect::from_x_y_ranges(
                columns.span(index, width),
                start.min(end) - 6.0..=start.max(end) + 6.0,
            ))
        })
        .reduce(Rect::union)
}

/// Where in `objects`, sorted by tick, are those whose spans reach into `first..=last`.
pub(super) fn reaching(
    objects: &[Object],
    first: Tick,
    last: Tick,
) -> impl Iterator<Item = usize> + '_ {
    let until = objects.partition_point(|object| object.tick <= last);
    (0..until).filter(move |&index| {
        objects
            .get(index)
            .is_some_and(|object| object.shape.end(object.tick).is_none_or(|end| end >= first))
    })
}

/// The part of `items`, sorted by tick, that sits on `first..=last`.
fn between<T>(items: &[T], tick: impl Fn(&T) -> Tick, first: Tick, last: Tick) -> &[T] {
    let from = items.partition_point(|item| tick(item) < first);
    let to = items.partition_point(|item| tick(item) <= last);
    items.get(from..to).unwrap_or_default()
}

/// The cursor: a line across every column on the time axis, with a handle on the ruler.
pub(super) fn now_line(painter: &Canvas, columns: &Columns, now_y: f32) {
    painter.hline(columns.timeline(), now_y, Stroke::new(2.0, style::NOW_LINE));
    // A dot to grab, ringed so it stands clear of the ruler and the audio under it.
    let handle = pos2(columns.handle_x(), now_y);
    painter.circle_filled(handle, 7.0, style::CANVAS);
    painter.circle_filled(handle, 5.5, style::NOW_LINE);
}

/// The cursor's plate beside the lanes: where the cursor is, large on the coral, and under it a
/// card of what holds there. Drawn only with room for it between the lanes and `right`.
pub(super) fn cursor_plate(
    painter: &Canvas,
    columns: &Columns,
    song: &Song,
    (now_y, right, upright): (f32, f32, bool),
) {
    let left = columns.lanes.max + 24.0;
    if !upright || right - left < 160.0 {
        return;
    }
    painter.hline(
        Rangef::new(columns.lanes.max, left),
        now_y,
        Stroke::new(2.0, style::NOW_LINE),
    );
    let timing = song.timing();
    let at = timing.grid_position(song.cursor());
    let bar_beat = format!("{}.{}", at.measure, at.beat);
    let time = style::clock(timing.time_at(song.cursor()).seconds());
    let (big, small) = (FontId::monospace(18.0), FontId::monospace(11.0));
    let bar_beat_w = painter.text_size(&bar_beat, big.clone()).x;
    let time_w = painter.text_size(&time, small.clone()).x;
    let plate = Rect::from_min_size(
        pos2(left, now_y - 14.0),
        vec2(12.0 + bar_beat_w + 8.0 + time_w + 12.0, 28.0),
    );
    painter.rect_filled(plate, 4.0, style::ACCENT_FILL);
    painter.text(
        pos2(plate.left() + 12.0, now_y),
        Align2::LEFT_CENTER,
        &bar_beat,
        big,
        style::ON_ACCENT,
    );
    painter.text(
        pos2(plate.left() + 12.0 + bar_beat_w + 8.0, now_y + 1.0),
        Align2::LEFT_CENTER,
        &time,
        small,
        style::ON_ACCENT,
    );
    let facts = cursor_facts(song);
    if facts.is_empty() {
        return;
    }
    let rows = f32::from(u8::try_from(facts.len()).unwrap_or(u8::MAX));
    let card = Rect::from_min_size(
        pos2(left, plate.bottom() + 16.0),
        vec2(182.0, 12.0 + rows * 22.0),
    );
    painter.rect_filled(card, 6.0, style::RAISED);
    let font = FontId::proportional(12.0);
    for (row, (name, value, dot)) in (0_u8..).zip(facts) {
        let y = card.top() + 6.0 + 11.0 + f32::from(row) * 22.0;
        painter.text(
            pos2(card.left() + 12.0, y),
            Align2::LEFT_CENTER,
            name,
            font.clone(),
            style::WEAK_TEXT,
        );
        let mut x = card.left() + 74.0;
        if let Some(colour) = dot {
            painter.circle_filled(pos2(x + 3.5, y), 3.5, colour);
            x += 14.0;
        }
        painter.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            &value,
            font.clone(),
            style::TEXT,
        );
    }
}

#[cfg(test)]
mod tests {
    use charter_document::{LaneOffset, TickOffset};
    use charter_plugin::RulesetPlugin;
    use egui::{Modifiers, MouseWheelUnit, TouchPhase, Vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::super::*;
    use super::*;
    use charter_audio::Track;
    use charter_stepmania::demo;

    fn wheel(unit: MouseWheelUnit, down: f32, modifiers: Modifiers) -> egui::Event {
        egui::Event::MouseWheel {
            unit,
            delta: Vec2::new(0.0, -down),
            phase: TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers,
        }
    }

    #[test]
    fn a_sustain_reaching_through_the_view_counts_as_visible() {
        let objects: Vec<Object> = serde_json::from_value(serde_json::json!([
            { "tick": 0, "position": { "lane": { "index": 0 } }, "kind": "hold",
              "shape": { "sustain": { "duration": 10000 } } },
            { "tick": 100, "position": { "lane": { "index": 1 } }, "kind": "tap", "shape": "instant" },
            { "tick": 4500, "position": { "lane": { "index": 1 } }, "kind": "tap", "shape": "instant" },
            { "tick": 6000, "position": { "lane": { "index": 1 } }, "kind": "tap", "shape": "instant" },
        ]))
        .unwrap();
        let mut raw = demo::song().into_document();
        raw.charts[0].objects = objects;
        let valid = charter_document::ValidDocument::new(raw).unwrap();
        let live = &valid.document().charts[0].objects;
        let shown: Vec<_> = reaching(live, Tick::new(4000), Tick::new(5000)).collect();
        assert_eq!(shown, [0, 2]);
    }

    #[test]
    fn fractions_of_a_line_add_up_to_a_step() {
        let mut remainder = 0.0;
        let quarter = wheel(MouseWheelUnit::Line, 0.25, Modifiers::NONE);
        let events = [quarter.clone(), quarter.clone(), quarter.clone()];
        assert_eq!(wheel_steps(&events, &mut remainder), 0);
        assert_eq!(wheel_steps(&[quarter], &mut remainder), 1);
    }

    fn common_measure() -> Measure {
        Measure {
            number: 0,
            start: Tick::new(0),
            length: Ticks::new(3840).unwrap(),
            meter: charter_document::TimeSignature::default(),
        }
    }

    fn grid_of(n: u16) -> NoteValue {
        NoteValue::new(n).unwrap()
    }

    #[test]
    fn a_measure_of_four_four_has_three_beat_lines_inside_it() {
        let resolution = TicksPerBeat::new(960).unwrap();
        let lines = lines_in(&common_measure(), resolution, grid_of(4));
        let beats: Vec<_> = (1..4)
            .map(|beat| (Tick::new(beat * 960), Line::Beat))
            .collect();
        assert_eq!(lines, beats);
    }

    /// The lines of a 4/4 measure at 960 ticks a beat on a grid of `grid`: each `step` ticks
    /// apart, every `per_beat`th a beat.
    fn assert_fills(grid: u16, step: i32, per_beat: i32) {
        let resolution = TicksPerBeat::new(960).unwrap();
        let lines = lines_in(&common_measure(), resolution, grid_of(grid));
        assert_eq!(
            lines.len(),
            usize::try_from(4_i32.saturating_mul(per_beat).saturating_sub(1)).unwrap()
        );
        for (place, (tick, line)) in (1_i32..).zip(&lines) {
            assert_eq!(*tick, Tick::new(place.saturating_mul(step)));
            let expected = if place.rem_euclid(per_beat) == 0 {
                Line::Beat
            } else {
                Line::Between
            };
            assert_eq!(*line, expected, "grid {grid}, place {place}");
        }
    }

    #[test]
    fn sixteenth_lines_fill_a_four_four_measure_to_sixteen_places_every_fourth_a_beat() {
        assert_fills(16, 240, 4);
    }

    #[test]
    fn finer_grids_put_their_lines_between_the_beats_each_beat_still_marked() {
        assert_fills(8, 480, 2);
        assert_fills(12, 320, 3);
        assert_fills(24, 160, 6);
        assert_fills(32, 120, 8);
        assert_fills(48, 80, 12);
    }

    #[test]
    fn grid_lines_keep_the_editing_snap_origin_across_measure_boundaries() {
        for (start, snap, first, step, line) in [
            (100, 16, 240, 240, Line::Between),
            (1440, 12, 1600, 320, Line::Between),
            (1440, 4, 1920, 960, Line::Beat),
            (-100, 16, 0, 240, Line::Beat),
        ] {
            let measure = Measure {
                start: Tick::new(start),
                ..common_measure()
            };
            let lines = lines_in(&measure, TicksPerBeat::new(960).unwrap(), grid_of(snap));
            assert_eq!(lines.first(), Some(&(Tick::new(first), line)));
            assert!(
                lines
                    .iter()
                    .all(|(tick, _)| i64::from(*tick).rem_euclid(i64::from(step)) == 0)
            );
        }
    }

    #[test]
    fn a_grid_finer_than_the_resolution_holds_draws_the_beats_alone() {
        let resolution = TicksPerBeat::new(4).unwrap();
        let lines = lines_in(&common_measure(), resolution, grid_of(48));
        assert!(lines.iter().all(|(_, line)| *line == Line::Beat));
    }

    #[test]
    fn a_wheel_notch_steps_once_and_touchpad_scrolling_adds_up() {
        let mut remainder = 0.0;
        let notch = wheel(MouseWheelUnit::Line, 1.0, Modifiers::NONE);
        assert_eq!(wheel_steps(&[notch], &mut remainder), 1);
        let nudge = wheel(MouseWheelUnit::Point, -15.0, Modifiers::NONE);
        assert_eq!(
            wheel_steps(&[nudge.clone(), nudge.clone()], &mut remainder),
            0
        );
        assert_eq!(wheel_steps(&[nudge], &mut remainder), -1);
        let zoom = wheel(MouseWheelUnit::Line, 1.0, Modifiers::COMMAND);
        assert_eq!(wheel_steps(&[zoom], &mut remainder), 0);
    }

    fn song() -> Song {
        Song::new(demo::song(), &[])
    }

    #[test]
    fn a_hidden_layer_is_not_hit_even_where_its_note_was_drawn() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        song.set_layer_view(
            charter_editor::LayerIndex::new(0),
            charter_document::LayerView::Hidden,
        )
        .unwrap();
        let field = field(&song);
        let chart = song.chart().unwrap();
        let note = chart
            .objects
            .iter()
            .find(|o| matches!(o.position, Position::Lane { .. }))
            .unwrap();
        let Position::Lane { index, width } = note.position else {
            panic!("the chosen note has a lane")
        };
        let at = pos2(
            field.columns.span(index, width).center(),
            field.view.y(song.timing().time_at(note.tick)),
        );
        assert_eq!(
            hit_on_layers(
                &song,
                &field,
                song.timing(),
                at,
                (Tick::new(0), Tick::new(3840))
            ),
            None
        );
    }

    #[test]
    fn ghosted_notes_dim_but_shown_notes_keep_their_kind_colour() {
        let (shown, _) =
            object_colours(&Kind::Tap, charter_document::LayerView::Shown, None, false);
        let (ghost, _) = object_colours(
            &Kind::Tap,
            charter_document::LayerView::Ghosted,
            None,
            false,
        );
        assert_eq!(shown, style::TAP);
        assert!(ghost.r() < shown.r());
        assert!(ghost.g() < shown.g());
        let (tinted, _) = object_colours(
            &Kind::Tap,
            charter_document::LayerView::Shown,
            Some(charter_document::LayerColour::Pink),
            true,
        );
        assert_eq!(
            tinted,
            style::layer_colour(charter_document::LayerColour::Pink)
        );
    }

    #[test]
    fn layer_stripe_fills_the_left_edge_of_the_head_in_every_scroll_direction() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        song.add_layer().unwrap();
        let field = field(&song);
        let chart = song.chart().unwrap();
        let object = chart
            .objects
            .iter()
            .find(|note| matches!(note.position, Position::Lane { .. }))
            .unwrap();
        for direction in Direction::ALL {
            let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 800.0));
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let canvas = Canvas::new(ui.painter_at(area), Flip { area, direction });
                draw_object(
                    &canvas,
                    &field.columns,
                    song.timing(),
                    field.view,
                    object,
                    (None, false),
                    (
                        charter_document::LayerView::Shown,
                        Some(charter_document::LayerColour::Blue),
                        false,
                    ),
                );
            });
            let rects: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let egui::Shape::Rect(rect) = &shape.shape {
                        Some((rect.rect, rect.fill))
                    } else {
                        None
                    }
                })
                .collect();
            let layer = style::layer_colour(charter_document::LayerColour::Blue);
            let stripes: Vec<_> = rects
                .iter()
                .filter(|(_, fill)| *fill == layer)
                .map(|(rect, _)| *rect)
                .collect();
            output.textures_delta.clear();
            assert!(
                stripes.iter().any(|stripe| {
                    (stripe.width() - 4.0).abs() < 0.01
                        && rects.iter().any(|(head, fill)| {
                            // The lane-dark gutter behind the stripe is not the head.
                            *fill != style::LANES_BG
                                && (head.height() - stripe.height()).abs() < 0.01
                                && (head.left() - stripe.left()).abs() < 0.01
                                && head.width() > stripe.width()
                        })
                }),
                "{direction:?}: {stripes:?}"
            );
        }
    }

    #[test]
    fn a_plugin_glyph_is_drawn_on_its_note_head() {
        let song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        let field = field(&song);
        let chart = song.chart().unwrap();
        let object = &chart.objects[0];
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 800.0));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let canvas = Canvas::new(
                ui.painter_at(area),
                Flip {
                    area,
                    direction: Direction::Up,
                },
            );
            draw_object(
                &canvas,
                &field.columns,
                song.timing(),
                field.view,
                object,
                (Some("M"), false),
                (charter_document::LayerView::Shown, None, false),
            );
        });
        let painted = output.shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "M"),
        );
        output.textures_delta.clear();
        assert!(painted);
    }

    #[test]
    fn hidden_layer_notes_disappear_from_the_rendered_notefield() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        let painted_taps = |drawing_song: &Song| {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                show(
                    ui,
                    drawing_song,
                    Shown {
                        zoom: Zoom::default(),
                        direction: Direction::Up,
                        strip: None,
                        colour_notes_by_layer: false,
                        lane_width: None,
                    },
                    &mut State::default(),
                    &mut Vec::new(),
                );
            });
            let count = output.shapes.iter().filter(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == style::TAP)
            }).count();
            output.textures_delta.clear();
            count
        };
        assert!(painted_taps(&song) > 0);
        song.set_layer_view(
            charter_editor::LayerIndex::new(0),
            charter_document::LayerView::Hidden,
        )
        .unwrap();
        assert_eq!(painted_taps(&song), 0);
    }

    #[test]
    fn note_menu_moves_selection_to_another_layer() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        song.add_layer().unwrap();
        let first = song
            .chart()
            .unwrap()
            .objects
            .iter()
            .find(|o| matches!(o.position, Position::Lane { .. }))
            .unwrap();
        let Position::Lane { index, .. } = first.position else {
            panic!("the chosen note has a lane")
        };
        song.select(
            [NoteAt {
                tick: first.tick,
                lane: index,
                kind: first.kind.clone(),
            }],
            Selecting::Replace,
        );
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, (song, actions): &mut (Song, Vec<Action>)| {
                menu_items(ui, song, (Some(LaneIndex::new(0)), Tick::new(0)), actions);
            },
            (song, Vec::new()),
        );
        harness.run();
        harness.get_by_label("Move to layer").click();
        harness.run();
        harness.get_by_label("Layer 1").click();
        harness.run();
        assert!(harness.state().1.contains(&Action::MoveSelectionToLayer(
            charter_editor::LayerIndex::new(0)
        )));
    }

    #[test]
    fn lower_layers_are_painted_before_higher_ones() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        song.add_layer().unwrap();
        song.set_active_layer(charter_editor::LayerIndex::new(0));
        song.toggle(Tick::new(1_000_000), LaneIndex::new(0), Kind::Tap)
            .unwrap();
        let mut order = ObjectOrder::default();
        let indices = order.indices(&song, (Tick::new(0), Tick::new(1_000_000)));
        let chart = song.chart().unwrap();
        let layers: Vec<_> = indices
            .iter()
            .map(|index| chart.layer_index(&chart.objects[*index]).unwrap())
            .collect();
        assert_eq!(layers.first(), Some(&1));
        assert_eq!(layers.last(), Some(&0));
    }

    #[test]
    fn cached_object_order_key_includes_layer_history() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        let mut order = ObjectOrder::default();
        order.indices(&song, (Tick::new(0), Tick::new(1_000_000)));
        let first = order.key.clone();
        song.add_layer().unwrap();
        order.indices(&song, (Tick::new(0), Tick::new(1_000_000)));
        assert_ne!(order.key, first);
    }

    #[test]
    fn shift_scrolling_a_touchpad_adds_up_to_whole_measures() {
        let nudge = egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -10.0),
            modifiers: Modifiers::SHIFT,
            phase: TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        let mut remainder = 0.0;
        let steps: Vec<i32> =
            std::iter::repeat_with(|| measure_steps(std::slice::from_ref(&nudge), &mut remainder))
                .take(4)
                .collect();
        assert_eq!(steps, [0, 0, 0, 1]);
    }

    #[test]
    fn zoom_grows_and_shrinks_by_a_quarter_within_bounds() {
        let start = Zoom::default();
        let closer = start.by(Zoom::STEP);
        assert!((closer.points_per_second() - start.points_per_second() * 1.25).abs() < 1e-3);
        let closest = (0..50).fold(start, |zoom, _| zoom.by(Zoom::STEP));
        let widest = closest.points_per_second();
        assert!((closest.by(Zoom::STEP).points_per_second() - widest).abs() < 1e-3);
        let farthest = (0..100).fold(closest, |zoom, _| zoom.by(Zoom::STEP.recip()));
        assert!(farthest.points_per_second() > 0.0);
    }

    #[test]
    fn zoom_opens_at_a_hundred_percent_and_scales_within_bounds() {
        let zoom = Zoom::default();
        assert!((zoom.percent() - 100.0).abs() < 1e-3);
        assert!((zoom.by(2.0).percent() - 200.0).abs() < 1e-3);
        assert!((zoom.by(2.0).by(1e6).points_per_second() - 3000.0).abs() < 1e-3);
    }

    #[test]
    fn later_audio_sits_lower_by_the_zoom_per_second() {
        let song = song();
        let timing = song.timing();
        let view = View::new(100.0, timing.time_at(Tick::new(0)), Zoom::default());
        let beat_later = view.y(timing.time_at(Tick::new(960)));
        let per_second = Zoom::default().points_per_second();
        assert!(
            (beat_later - (100.0 + 0.4 * per_second)).abs() < 1e-3,
            "{beat_later}"
        );
        assert!(view.y(timing.time_at(Tick::new(-960))) < 100.0);
    }

    #[test]
    fn a_height_turns_back_into_the_time_drawn_there() {
        let song = song();
        let timing = song.timing();
        let view = View::new(100.0, timing.time_at(Tick::new(960)), Zoom::default());
        let y = view.y(timing.time_at(Tick::new(1920)));
        let drawn = view.seconds_at(y);
        assert!((drawn.seconds() - 0.8).abs() < 1e-6);
    }

    #[test]
    fn a_hold_preview_spans_the_beats_it_will_cover_in_either_direction() {
        let song = song();
        let timing = song.timing();
        let view = View::new(100.0, timing.time_at(Tick::new(0)), Zoom::default());
        let columns = Columns::laid_out(Rangef::new(0.0, 600.0), 4, false);
        let later = hold_preview_rect(
            &columns,
            timing,
            view,
            LaneIndex::new(0),
            Tick::new(0),
            Tick::new(960),
        )
        .unwrap();
        assert!((later.top() - 100.0).abs() < 0.01);
        assert!((later.bottom() - 196.0).abs() < 0.01);
        assert!(later.left() >= columns.lanes.min);
        let earlier = hold_preview_rect(
            &columns,
            timing,
            view,
            LaneIndex::new(0),
            Tick::new(960),
            Tick::new(0),
        )
        .unwrap();
        assert_eq!(later, earlier);
        assert!(
            hold_preview_rect(
                &columns,
                timing,
                view,
                LaneIndex::new(0),
                Tick::new(0),
                Tick::new(0),
            )
            .is_none()
        );
    }

    #[test]
    fn a_time_snaps_to_the_nearest_line_of_the_grid() {
        let song = song();
        let timing = song.timing();
        let sixteenth = Ticks::new(240).unwrap();
        let at = |seconds| ResolvedTime::from_seconds(seconds).unwrap();
        assert_eq!(nearest_line(timing, at(0.26), sixteenth), Tick::new(720));
        assert_eq!(nearest_line(timing, at(0.24), sixteenth), Tick::new(480));
        assert_eq!(nearest_line(timing, at(-0.01), sixteenth), Tick::new(0));
    }

    #[test]
    fn the_earliest_tick_from_a_time_skips_what_a_stop_left_behind() {
        let song = song();
        let timing = song.timing();
        let at = |seconds| ResolvedTime::from_seconds(seconds).unwrap();
        assert_eq!(earliest_tick_from(timing, at(0.5)), Tick::new(1200));
        assert_eq!(earliest_tick_from(timing, at(0.50001)), Tick::new(1201));
        let stop = Tick::new(30720);
        let paused = at(timing.time_at(stop).seconds() + 0.25);
        assert_eq!(earliest_tick_from(timing, paused), Tick::new(30721));
    }

    #[test]
    fn the_cursor_card_names_the_kinds_and_lanes_of_the_notes_on_its_line() {
        let objects: Vec<Object> = serde_json::from_value(serde_json::json!([
            { "tick": 0, "position": { "lane": { "index": 2 } }, "kind": "tap", "shape": "instant" },
            { "tick": 480, "position": { "lane": { "index": 1 } }, "kind": "tap", "shape": "instant" },
            { "tick": 480, "position": { "lane": { "index": 2 } }, "kind": "tap", "shape": "instant" },
            { "tick": 480, "position": { "lane": { "index": 0 } }, "kind": "mine", "shape": "instant" },
        ]))
        .unwrap();
        assert_eq!(
            notes_at(&objects, Tick::new(0)).as_deref(),
            Some("Tap, lane 3")
        );
        assert_eq!(
            notes_at(&objects, Tick::new(480)).as_deref(),
            Some("Tap, mine, lanes 1, 2 and 3")
        );
        assert_eq!(notes_at(&objects, Tick::new(960)), None);
    }

    #[test]
    fn the_selection_box_spans_every_selected_note_on_screen_and_nothing_without_one() {
        let mut song = song();
        let field = field(&song);
        let geometry = (&field.columns, song.timing(), field.view);
        let objects = song.chart().unwrap().objects.clone();
        let shown: Vec<usize> = (0..objects.len()).collect();
        assert_eq!(selection_box(&song, &objects, &shown, geometry), None);
        song.select_all();
        let all_selected = (&field.columns, song.timing(), field.view);
        let chosen = selection_box(&song, &objects, &shown, all_selected).unwrap();
        for object in &objects {
            if let Position::Lane { index, width } = object.position {
                let x = field.columns.span(index, width).center();
                let y = field.view.y(song.timing().time_at(object.tick));
                assert!(chosen.contains(pos2(x, y)), "{chosen:?} misses {object:?}");
            }
        }
    }

    #[test]
    fn a_lane_width_the_author_gives_holds_until_the_canvas_runs_out() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.001;
        let set = Columns::laid_out_at(Rangef::new(0.0, 1300.0), 4, true, Some(60.0));
        assert!(near(set.lane_w, 60.0), "{}", set.lane_w);
        let wide = Columns::laid_out_at(Rangef::new(0.0, 600.0), 4, true, Some(320.0));
        assert!(
            wide.lanes.max <= 600.001 && wide.lane_w > 92.0,
            "{:?}",
            wide.lanes
        );
    }

    #[test]
    fn timing_marks_share_the_ruler_and_audio_and_the_lanes_fill_what_is_left() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.001;
        let with = Columns::laid_out(Rangef::new(0.0, 1300.0), 3, true);
        assert!(near(with.ruler.span(), 64.0));
        assert!(near(with.wave.min, with.ruler.max) && near(with.lanes.min, with.wave.max));
        assert!(near(with.timing.min, with.ruler.min) && near(with.timing.max, with.wave.max));
        assert!(
            (110.0..=200.0).contains(&with.wave.span()),
            "{:?}",
            with.wave
        );
        assert!((92.0..=144.0).contains(&with.lane_w), "{}", with.lane_w);
        let wide = Columns::laid_out(Rangef::new(0.0, 3000.0), 4, true);
        assert!(near(wide.lane_w, 144.0));
        let without = Columns::laid_out(Rangef::new(0.0, 1300.0), 4, false);
        assert!(without.wave.span() < f32::EPSILON);
        assert!(near(without.timing.max, without.ruler.max));
        assert!(near(without.lanes.min, without.ruler.max));
    }

    #[test]
    fn a_tile_holds_a_row_a_frame_and_coarser_levels_keep_each_run_s_loudest() {
        let mut frames = vec![[0_u8; Spectrum::BANDS]; TILE + 10];
        // A short sound in one frame and one band.
        frames[3][5] = 255;
        let image = tile_image(&frames, 0, 0).unwrap();
        assert_eq!(image.resolution(), [Spectrum::BANDS, TILE]);
        assert_eq!(image.pixels()[3 * Spectrum::BANDS + 5], heat(255));
        assert_eq!(
            tile_image(&frames, 0, 1).unwrap().resolution(),
            [Spectrum::BANDS, 10]
        );
        assert!(tile_image(&frames, 0, 2).is_none());
        let coarse = tile_image(&frames, 2, 0).unwrap();
        assert_eq!(coarse.resolution()[1], (TILE + 10).div_ceil(4));
        assert_eq!(
            coarse.pixels()[5],
            heat(255),
            "the loudest of frames 0 to 3"
        );
    }

    #[test]
    fn tiles_line_up_with_the_frames_times_and_the_zoom_picks_their_detail() {
        let (from, to) = tile_span(0, 1, TILE);
        let expected = (crate::cast::usize_f64(TILE) - 0.5) / Spectrum::PER_SECOND;
        assert!((from - expected).abs() < 1e-12);
        let long = crate::cast::usize_f64(TILE) / Spectrum::PER_SECOND;
        assert!((to - from - long).abs() < 1e-12);
        assert_eq!(level_for(400.0), 0);
        assert_eq!(level_for(200.0), 0);
        assert_eq!(level_for(150.0), 1);
        assert_eq!(level_for(30.0), 3);
        assert_eq!(level_for(0.1), COARSEST);
    }

    #[test]
    fn silence_is_clear_and_the_loudest_is_bright_and_solid() {
        assert_eq!(heat(0).a(), 0);
        assert_eq!(heat(255).a(), 255);
        assert!(heat(255).r() > heat(128).r());
    }

    #[test]
    fn each_row_of_the_waveform_shows_the_audio_it_covers() {
        // A second of silence, then a second at half volume, at 1000 frames a second.
        let mut frames = vec![[0.0, 0.0]; 1000];
        frames.extend((0..1000).map(|frame| {
            if frame % 2 == 0 {
                [0.5, 0.5]
            } else {
                [-0.5, -0.5]
            }
        }));
        let peaks = Peaks::of(&Track::from_frames(1000, frames));
        let now = song().timing().time_at(Tick::new(0));
        let view = View::new(0.0, now, Zoom::default());
        let rows = wave_rows(&peaks, view, Rangef::new(0.0, view.y_of(2.0)));
        let at = |seconds: f64| {
            let y = view.y_of(seconds);
            rows.iter()
                .find(|row| (row.0 - y).abs() < 1.0)
                .map(|row| (row.1, row.2))
                .unwrap()
        };
        assert_eq!(at(0.5), (0.0, 0.0));
        let loud = at(1.5);
        assert!(
            (loud.0 + 0.5).abs() < 1e-6 && (loud.1 - 0.5).abs() < 1e-6,
            "{loud:?}"
        );
    }

    #[test]
    fn a_box_over_a_chart_without_lanes_reaches_no_lane() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let now = song().timing().time_at(Tick::new(0));
        let field = Field::new(area, 0, now, Zoom::default(), false);
        assert_eq!(field.lanes_between(0.0, 800.0), None);
    }

    #[test]
    fn a_box_past_either_side_of_the_lanes_reaches_the_lane_on_that_side() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let now = song().timing().time_at(Tick::new(0));
        let field = Field::new(area, 4, now, Zoom::default(), false);
        let lanes = field.columns.lanes;
        let (first, last) = (LaneIndex::new(0), LaneIndex::new(3));
        assert_eq!(field.lanes_between(0.0, 800.0), Some((first, last)));
        assert_eq!(
            field.lanes_between(lanes.max, lanes.max + 5.0),
            Some((last, last))
        );
        assert_eq!(field.lanes_between(0.0, lanes.min - 1.0), None);
        assert_eq!(field.lanes_between(lanes.max + 1.0, 800.0), None);
    }

    #[test]
    fn the_latest_tick_by_a_time_waits_out_a_stop() {
        let song = song();
        let timing = song.timing();
        assert_eq!(
            timing.latest_tick_by(ResolvedTime::from_seconds(0.5).unwrap()),
            Tick::new(1200)
        );
        let stop = Tick::new(30720);
        let paused = ResolvedTime::from_seconds(timing.time_at(stop).seconds() + 0.25).unwrap();
        assert_eq!(timing.latest_tick_by(paused), stop);
    }

    fn field(song: &Song) -> Field {
        Field::new(
            Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)),
            4,
            song.timing().time_at(song.cursor()),
            Zoom::default(),
            false,
        )
    }

    fn demo_with_markers(second_tick: i32) -> Song {
        let mut document = serde_json::to_value(demo::song().document().clone()).unwrap();
        document["markers"] = serde_json::json!([
            { "tick": 480, "kind": "section", "text": "A long first section name" },
            { "tick": second_tick, "kind": "section", "text": "Next section" }
        ]);
        let document =
            charter_document::ValidDocument::from_json(&serde_json::to_vec(&document).unwrap())
                .unwrap();
        Song::new(document, &[])
    }

    #[test]
    fn nearby_marker_labels_skip_overlaps_after_flip_but_keep_both_lines() {
        for (second_tick, vertical_labels) in [(520, 1), (720, 2)] {
            let song = demo_with_markers(second_tick);
            for direction in Direction::ALL {
                let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
                let flip = Flip { area, direction };
                let field = Field::new(
                    flip.field(),
                    4,
                    song.timing().time_at(song.cursor()),
                    Zoom::default(),
                    false,
                );
                let ctx = egui::Context::default();
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let canvas = Canvas::new(ui.painter_at(area), flip);
                    markers(
                        &canvas,
                        &field.columns,
                        &song,
                        field.view,
                        field.rows,
                        (Tick::new(0), Tick::new(960)),
                    );
                });
                let labels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| {
                        if let egui::Shape::Text(text) = &shape.shape {
                            Some(text.galley.text().to_owned())
                        } else {
                            None
                        }
                    })
                    .collect();
                let lines = output
                    .shapes
                    .iter()
                    .filter(|shape| {
                        if let egui::Shape::Path(path) = &shape.shape {
                            path.stroke.color == egui::epaint::ColorMode::Solid(style::SECTION)
                        } else {
                            false
                        }
                    })
                    .count();
                output.textures_delta.clear();
                let expected = if matches!(direction, Direction::Up | Direction::Down) {
                    vertical_labels
                } else {
                    1
                };
                assert_eq!(
                    labels.len(),
                    expected,
                    "{direction:?} at {second_tick}: {labels:?}"
                );
                assert_eq!(labels[0], "A long first section name");
                assert_eq!(lines, 2, "{direction:?} at {second_tick}");
            }
        }
    }

    /// The demo song with `events` ahead of its own timing events.
    fn demo_with_events(events: impl IntoIterator<Item = serde_json::Value>) -> Song {
        let mut document = serde_json::to_value(demo::song().document().clone()).unwrap();
        let timing_events = document["timing"]["events"].as_array_mut().unwrap();
        for (at, event) in events.into_iter().enumerate() {
            timing_events.insert(at, event);
        }
        let document =
            charter_document::ValidDocument::from_json(&serde_json::to_vec(&document).unwrap())
                .unwrap();
        Song::new(document, &[])
    }

    fn demo_with_close_anchors() -> Song {
        let mut document = serde_json::to_value(demo::song().document().clone()).unwrap();
        document["timing"]["anchors"] = serde_json::json!([
            { "tick": 0, "seconds": 0.0 },
            { "tick": 2880, "seconds": 1.0 },
            { "tick": 2920, "seconds": 1.014 }
        ]);
        let document =
            charter_document::ValidDocument::from_json(&serde_json::to_vec(&document).unwrap())
                .unwrap();
        Song::new(document, &[])
    }

    #[test]
    fn events_at_one_tick_draw_one_timing_point_with_both_details() {
        let song = demo_with_events([
            serde_json::json!({"tick": 0, "kind": {"stop": 0.25}}),
            serde_json::json!({"tick": 0, "kind": {"delay": 0.125}}),
        ]);
        let labels = event_labels(&song);
        assert!(
            labels.iter().any(|label| label == "stop 0.25 s"),
            "{labels:?}"
        );
        assert!(
            labels.iter().any(|label| label == "delay 0.125 s"),
            "{labels:?}"
        );
    }

    #[test]
    fn nearby_timing_points_keep_both_lines_but_only_clear_details() {
        let song = demo_with_events([
            serde_json::json!({"tick": 1920,
                "kind": {"other": {"name": "sm.first", "value": null}}}),
            serde_json::json!({"tick": 1960,
                "kind": {"other": {"name": "sm.second", "value": null}}}),
        ]);
        for direction in Direction::ALL {
            let (labels, lines) = timing_labels_and_lines(&song, direction, style::TIMING_MARK);
            let details: Vec<_> = labels
                .into_iter()
                .filter(|label| label.starts_with("sm.first") || label.starts_with("sm.second"))
                .collect();
            assert_eq!(details, ["sm.first null"], "{direction:?}");
            // The song's tempo anchor shares the timing-line colour with both events.
            assert_eq!(lines, 3, "{direction:?}");
        }
    }

    #[test]
    fn a_timing_point_of_hundreds_of_events_draws_its_first_details() {
        let event = |n: u16| {
            let kind = serde_json::json!({"other": {"name": format!("sm.e{n}"), "value": null}});
            serde_json::json!({"tick": 0, "kind": kind})
        };
        let song = demo_with_events((0..300).map(event));
        let labels = event_labels(&song);
        assert!(
            labels.iter().any(|label| label == "sm.e0 null"),
            "{labels:?}"
        );
    }

    #[test]
    fn each_tempo_anchor_draws_a_timing_point_naming_its_tempo() {
        // Tempo lives in the anchors rather than in timing events, and a drag in the gutter
        // moves them, so the gutter shows them too.
        let song = Song::new(demo::song(), &[]);
        let timing = song.timing();
        let tempo = timing.bpm_at(timing.anchors[0].tick).unwrap().to_string();
        let labels = event_labels(&song);
        assert!(labels.contains(&tempo), "{labels:?} lacks {tempo}");
    }

    #[test]
    fn nearby_tempo_anchors_keep_their_lines_without_overprinting_their_bpm() {
        let song = demo_with_close_anchors();
        for direction in Direction::ALL {
            let (labels, lines) = timing_labels_and_lines(&song, direction, style::ANCHOR);
            assert_eq!(labels.len(), 2, "{direction:?}: {labels:?}");
            assert_eq!(labels[0], "180");
            assert_eq!(lines, 3, "{direction:?}");
        }
    }

    /// The text of every label [`events`] draws over the first measure of `song`.
    fn event_labels(song: &Song) -> Vec<String> {
        timing_labels_and_lines(song, Direction::Up, style::TIMING_MARK).0
    }

    fn timing_labels_and_lines(
        song: &Song,
        direction: Direction,
        line_colour: egui::Color32,
    ) -> (Vec<String>, usize) {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let flip = Flip { area, direction };
        let field = Field::new(
            flip.field(),
            4,
            song.timing().time_at(song.cursor()),
            Zoom::default(),
            false,
        );
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let canvas = Canvas::new(ui.painter_at(area), flip);
            events(
                &canvas,
                &field.columns,
                song,
                (field.view, field.rows),
                (Tick::new(0), Tick::new(3840)),
                Vec::new(),
            );
        });
        let labels = output
            .shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Text(text) = &shape.shape else {
                    return None;
                };
                Some(text.galley.text().to_owned())
            })
            .collect();
        // One line to a height, however many dashes draw it.
        let mut heights: Vec<u32> = output
            .shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Path(path) = &shape.shape else {
                    return None;
                };
                if path.stroke.color != egui::epaint::ColorMode::Solid(line_colour) {
                    return None;
                }
                let first = path.points.first()?;
                let across = if matches!(direction, Direction::Up | Direction::Down) {
                    first.y
                } else {
                    first.x
                };
                Some((across * 10.0).round().to_bits())
            })
            .collect();
        heights.sort_unstable();
        heights.dedup();
        output.textures_delta.clear();
        (labels, heights.len())
    }

    #[test]
    fn a_read_only_song_allows_scrubbing_but_not_dragging_timing_or_markers() {
        let song = song();
        let field = field(&song);
        let now = field.view.now_y;
        let handle = pos2(field.columns.handle_x(), now);
        assert_eq!(
            handle_at(&song, &field, handle),
            Some(Gesture::Scrub {
                seconds: ResolvedTime::from_seconds(0.0).unwrap(),
                y: now
            })
        );
        assert_eq!(
            handle_at(&song, &field, pos2(field.columns.timing_x(), now)),
            None
        );
        assert_eq!(
            handle_at(&song, &field, pos2(field.columns.ruler_x(), now)),
            None
        );
        let mut actions = Vec::new();
        let lane = field.columns.span(LaneIndex::new(1), LaneCount::ONE);
        let origin = pos2(lane.center(), field.rows.min - 2.0);
        assert_eq!(
            started(
                &song,
                &field,
                (origin, Modifiers::COMMAND),
                (Tick::new(0), Tick::new(3840)),
                &mut actions,
            ),
            None
        );
        assert!(actions.is_empty());
    }

    #[test]
    fn a_marker_drag_keeps_its_target_when_a_bookmark_is_inserted_before_it() {
        let mut song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        let from = Tick::new(30_720);
        let destination = Tick::new(31_680);
        song.jump_to(from);
        let field = field(&song);
        let origin = pos2(
            field.columns.ruler_x(),
            field.view.y(song.timing().time_at(from)),
        );
        let gesture = started(
            &song,
            &field,
            (origin, Modifiers::NONE),
            (Tick::new(0), Tick::new(38_400)),
            &mut Vec::new(),
        );
        assert!(matches!(gesture, Some(Gesture::MoveMarker { .. })));

        song.jump_to(Tick::new(960));
        song.toggle_bookmark().unwrap();
        let drop = pos2(origin.x, field.view.y(song.timing().time_at(destination)));
        let action = let_go(gesture, (Some(drop), false), &field, song.timing(), |pos| {
            snap_line(&song, field.view, pos)
        })
        .unwrap();
        let Action::MoveMarker { key, to } = action else {
            panic!("the drag moves a marker");
        };
        song.move_marker(&key, to).unwrap();

        let markers = &song.document().document().markers;
        assert_eq!(
            markers
                .iter()
                .find(|marker| marker.text == "Verse")
                .map(|marker| marker.tick),
            Some(destination)
        );
        assert!(
            markers
                .iter()
                .any(|marker| marker.tick == Tick::new(960) && marker.kind == MarkerKind::Bookmark)
        );
    }

    #[test]
    fn a_drag_above_the_rows_cannot_place_a_hold_but_can_box_the_lanes() {
        let song = Song::new(demo::song(), &[&charter_stepmania::Plugin]);
        let field = field(&song);
        let second = field.columns.span(LaneIndex::new(1), LaneCount::ONE);
        let origin = pos2(second.center(), field.rows.min - 3.0);
        let mut actions = Vec::new();
        assert_eq!(
            started(
                &song,
                &field,
                (origin, Modifiers::COMMAND),
                (Tick::new(0), Tick::new(3840)),
                &mut actions,
            ),
            None
        );
        assert!(actions.is_empty());
        let box_drag = started(
            &song,
            &field,
            (origin, Modifiers::NONE),
            (Tick::new(0), Tick::new(3840)),
            &mut actions,
        );
        assert!(matches!(box_drag, Some(Gesture::Marquee { .. })));
        let line = |at: Pos2| snap_line(&song, field.view, at);
        let dropped = let_go(
            box_drag,
            (
                Some(pos2(field.columns.lanes.max, field.view.now_y + 96.0)),
                false,
            ),
            &field,
            song.timing(),
            line,
        );
        assert!(matches!(dropped, Some(Action::SelectBetween { .. })));
    }

    #[test]
    fn panning_without_a_snap_uses_the_tick_at_the_audio_time() {
        let song = song();
        let field = field(&song);
        let y = field.view.now_y;
        let pos = pos2(field.columns.lanes.center(), y - 48.0);
        assert_eq!(
            panned(
                &field,
                song.timing(),
                None,
                (ResolvedTime::from_seconds(0.0).unwrap(), y),
                pos
            ),
            Some(Tick::new(480))
        );
        assert_eq!(
            panned(
                &field,
                song.timing(),
                Ticks::new(240),
                (ResolvedTime::from_seconds(0.0).unwrap(), y),
                pos2(pos.x, y - 51.0)
            ),
            Some(Tick::new(480))
        );
    }

    #[test]
    fn a_non_finite_pan_position_has_no_target_tick() {
        let song = song();
        let field = field(&song);
        let y = field.view.now_y;
        let pos = pos2(field.columns.lanes.center(), f32::NAN);
        assert_eq!(
            panned(
                &field,
                song.timing(),
                None,
                (ResolvedTime::from_seconds(0.0).unwrap(), y),
                pos
            ),
            None
        );
    }

    #[test]
    fn moved_notes_keep_their_time_under_shift_and_stop_at_the_last_lane() {
        let song = song();
        let field = field(&song);
        let moving = Gesture::MoveNotes {
            tick: Tick::new(0),
            lane: LaneIndex::new(1),
            room: (LaneOffset::new(-1), LaneOffset::new(1)),
        };
        let far_right = pos2(field.columns.lanes.max + 50.0, field.view.now_y + 100.0);
        assert_eq!(
            moving.moved_by(&field, Tick::new(960), far_right, true),
            Some((TickOffset::new(0), LaneOffset::new(1)))
        );
        assert_eq!(
            moving.moved_by(&field, Tick::new(960), far_right, false),
            Some((TickOffset::new(960), LaneOffset::new(1)))
        );
        assert_eq!(
            moving.moved_by(
                &field,
                Tick::new(0),
                pos2(field.columns.lanes.min - 50.0, far_right.y),
                false
            ),
            Some((TickOffset::new(0), LaneOffset::new(-1)))
        );
        let from_first_tick = Gesture::MoveNotes {
            tick: Tick::new(i32::MIN),
            lane: LaneIndex::new(1),
            room: (LaneOffset::new(-1), LaneOffset::new(1)),
        };
        assert_eq!(
            from_first_tick.moved_by(&field, Tick::new(i32::MAX), far_right, false),
            Some((TickOffset::new(4_294_967_295), LaneOffset::new(1)))
        );
    }

    #[test]
    fn a_hold_is_hit_through_its_body_but_not_beyond_its_tail() {
        let song = song();
        let field = field(&song);
        let chart = song.chart().unwrap();
        let timing = song.timing();
        let x = field
            .columns
            .span(LaneIndex::new(3), LaneCount::ONE)
            .center();
        let at = |tick| pos2(x, field.view.y(timing.time_at(Tick::new(tick))));
        assert_eq!(
            hit(
                &chart.objects,
                &field,
                timing,
                at(960),
                (Tick::new(0), Tick::new(3840)),
            ),
            Some(NoteAt {
                tick: Tick::new(0),
                lane: LaneIndex::new(3),
                kind: Kind::Hold,
            })
        );
        assert_eq!(
            hit(
                &chart.objects,
                &field,
                timing,
                at(2400),
                (Tick::new(0), Tick::new(3840)),
            ),
            None
        );
    }

    #[test]
    fn an_anchor_drops_at_audio_time_but_a_meter_and_marker_drop_on_grid_lines() {
        let song = song();
        let field = field(&song);
        let pos = pos2(field.columns.timing_x(), field.view.now_y + 98.0);
        let line = |at: Pos2| snap_line(&song, field.view, at);
        let anchor = let_go(
            Some(Gesture::MoveTiming { from: Tick::new(0) }),
            (Some(pos), false),
            &field,
            song.timing(),
            line,
        );
        assert!(matches!(
            anchor,
            Some(Action::MovePointTo(from, seconds))
                if from == Tick::new(0) && (seconds.seconds() - 98.0 / 240.0).abs() < 1e-6
        ));
        let meter = let_go(
            Some(Gesture::MoveTiming {
                from: Tick::new(92160),
            }),
            (Some(pos), false),
            &field,
            song.timing(),
            line,
        );
        assert!(
            matches!(
                meter,
                Some(Action::MoveTiming { from, to })
                    if from == Tick::new(92160) && to == Tick::new(960)
            ),
            "{meter:?}"
        );
        let key = song.document().document().markers[1].key();
        assert!(matches!(
            let_go(
                Some(Gesture::MoveMarker { key: key.clone() }),
                (Some(pos), false),
                &field,
                song.timing(),
                line
            ),
            Some(Action::MoveMarker { key: moved, to })
                if moved == key && to == Tick::new(960)
        ));
    }

    #[test]
    fn sideways_shift_wheel_scrolls_measures_without_consuming_plain_steps() {
        let sideways = egui::Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(-20.0, 0.0),
            modifiers: Modifiers::SHIFT,
            phase: TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        let mut measures = 0.0;
        let mut steps = 0.0;
        assert_eq!(
            measure_steps(std::slice::from_ref(&sideways), &mut measures),
            0
        );
        assert_eq!(
            measure_steps(std::slice::from_ref(&sideways), &mut measures),
            1
        );
        assert_eq!(wheel_steps(&[sideways], &mut steps), 0);
        assert_eq!(
            wheel_steps(
                &[wheel(MouseWheelUnit::Line, -1.0, Modifiers::NONE)],
                &mut steps
            ),
            -1
        );
        assert_eq!(
            measure_steps(
                &[wheel(MouseWheelUnit::Line, 1.0, Modifiers::COMMAND)],
                &mut measures
            ),
            0
        );
    }

    #[test]
    fn a_moved_note_ghost_is_drawn_at_its_destination_only_when_visible() {
        let song = song();
        let field = field(&song);
        let chart = song.chart().unwrap();
        let object = chart
            .objects
            .iter()
            .find(|object| object.tick == Tick::new(0)
                && matches!(object.position, Position::Lane { index, .. } if index == LaneIndex::new(3)))
            .unwrap();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let canvas = Canvas::new(
                ui.painter_at(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                Flip {
                    area: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)),
                    direction: Direction::Up,
                },
            );
            ghost(
                &canvas,
                (&field.columns, song.timing(), field.view),
                object,
                (TickOffset::new(960), LaneOffset::new(-1)),
                (Tick::new(0), Tick::new(3840)),
            );
            ghost(
                &canvas,
                (&field.columns, song.timing(), field.view),
                object,
                (TickOffset::new(960), LaneOffset::new(-1)),
                (Tick::new(10000), Tick::new(11000)),
            );
        });
        let painted: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.fill == style::SELECTED.gamma_multiply(0.35) => {
                    Some(rect.rect)
                }
                egui::Shape::Noop
                | egui::Shape::Band(_)
                | egui::Shape::Clear(_)
                | egui::Shape::Vec(_)
                | egui::Shape::Circle(_)
                | egui::Shape::Ellipse(_)
                | egui::Shape::LineSegment { .. }
                | egui::Shape::Path(_)
                | egui::Shape::Rect(_)
                | egui::Shape::Text(_)
                | egui::Shape::Mesh(_)
                | egui::Shape::QuadraticBezier(_)
                | egui::Shape::CubicBezier(_)
                | egui::Shape::Callback(_) => None,
            })
            .collect();
        output.textures_delta.clear();
        assert_eq!(painted.len(), 2, "one visible hold has a head and a body");
        let head = painted.iter().find(|rect| rect.height() <= 10.0).unwrap();
        let lane = field.columns.span(LaneIndex::new(2), LaneCount::ONE);
        assert!((head.center().x - lane.center()).abs() < 0.01);
        assert!(
            (head.center().y - field.view.y(song.timing().time_at(Tick::new(960)))).abs() < 0.01
        );
    }

    #[test]
    fn a_drop_guide_snaps_markers_but_tracks_an_anchor_at_its_audio_moment() {
        let song = song();
        let field = field(&song);
        let desired = field.view.now_y + 98.0;
        let guide_y = |free| {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let canvas = Canvas::new(
                    ui.painter_at(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                    Flip {
                        area: Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)),
                        direction: Direction::Up,
                    },
                );
                drop_guide(&canvas, &field.columns, (&song, free), field.view, desired);
            });
            let y = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Path(path)
                    if path.stroke.color == egui::epaint::ColorMode::Solid(style::FOCUS) =>
                {
                    path.points.first().map(|point| point.y)
                }
                egui::Shape::Noop
                | egui::Shape::Band(_)
                | egui::Shape::Clear(_)
                | egui::Shape::Vec(_)
                | egui::Shape::Circle(_)
                | egui::Shape::Ellipse(_)
                | egui::Shape::LineSegment { .. }
                | egui::Shape::Path(_)
                | egui::Shape::Rect(_)
                | egui::Shape::Text(_)
                | egui::Shape::Mesh(_)
                | egui::Shape::QuadraticBezier(_)
                | egui::Shape::CubicBezier(_)
                | egui::Shape::Callback(_) => None,
            });
            output.textures_delta.clear();
            y
        };
        assert_eq!(guide_y(true), Some(desired));
        assert_eq!(
            guide_y(false),
            Some(field.view.y(song.timing().time_at(Tick::new(960))))
        );
    }

    #[test]
    fn every_spectrum_level_caches_a_tile_and_refuses_tiles_past_the_track() {
        let track = Track::from_frames(1000, vec![[0.5, 0.5]; 60]);
        let mut tiles = Tiles::new(std::sync::Arc::new(Spectrum::of(&track)));
        let ctx = egui::Context::default();
        for level in 0..=COARSEST {
            let first = tiles.tile(&ctx, level, 0).unwrap();
            assert_eq!(tiles.tile(&ctx, level, 0), Some(first));
            assert_eq!(tiles.tile(&ctx, level, 1), None);
        }
        assert_eq!(tiles.made.len(), usize::try_from(COARSEST).unwrap() + 1);
    }

    #[test]
    fn a_tile_far_past_the_track_makes_no_room_for_itself() {
        let track = Track::from_frames(1000, vec![[0.5, 0.5]; 60]);
        let mut tiles = Tiles::new(std::sync::Arc::new(Spectrum::of(&track)));
        let ctx = egui::Context::default();
        assert_eq!(tiles.tile(&ctx, 0, 1_000_000), None);
        assert!(tiles.made.iter().all(|level| level.len() <= 1));
    }

    #[test]
    fn horizontal_fields_keep_the_timeline_and_lane_hits_in_their_turned_positions() {
        let song = song();
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(700.0, 400.0));
        for direction in [Direction::Left, Direction::Right] {
            let flip = Flip { area, direction };
            let field = Field::new(
                flip.field(),
                4,
                song.timing().time_at(Tick::new(0)),
                Zoom::default(),
                false,
            );
            let lane = field
                .columns
                .span(LaneIndex::new(2), LaneCount::ONE)
                .center();
            let on_screen = flip.pos(pos2(lane, field.view.now_y));
            let back = flip.back(on_screen);
            assert_eq!(
                field.lane_at(back.x),
                Some(LaneIndex::new(2)),
                "{direction:?}"
            );
            assert!((back.y - field.view.now_y).abs() < 0.01, "{direction:?}");
            assert_eq!(
                handle_at(&song, &field, pos2(field.columns.handle_x(), back.y)),
                Some(Gesture::Scrub {
                    seconds: ResolvedTime::from_seconds(0.0).unwrap(),
                    y: back.y
                })
            );
        }
    }

    #[test]
    fn read_only_menu_disables_edits_but_keeps_selection_commands() {
        let mut song = song();
        song.select_all();
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui(|ui| {
            let mut actions = Vec::new();
            menu_items(
                ui,
                &song,
                (Some(LaneIndex::new(1)), Tick::new(480)),
                &mut actions,
            );
            assert!(actions.is_empty());
        });
        harness.run();
        for label in [
            "Paste here",
            "Insert pattern here",
            "Add a timing point here",
            "Bookmark here",
            "Cut",
            "Delete",
        ] {
            assert!(
                harness
                    .get_by_label_contains(label)
                    .accesskit_node()
                    .is_disabled(),
                "{label}"
            );
        }
        assert!(
            !harness
                .get_by_label("Select lane 2")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            !harness
                .get_by_label_contains("Select all")
                .accesskit_node()
                .is_disabled()
        );
        assert!(
            !harness
                .get_by_label_contains("Copy")
                .accesskit_node()
                .is_disabled()
        );
    }

    #[test]
    fn changing_a_selected_ttr_note_uses_the_rulesets_requested_change() {
        let game = &charter_ttr::Plugin;
        let mut document: serde_json::Value = serde_json::from_slice(
            &game
                .new_song(&charter_plugin::NewSong {
                    metadata: demo::song().metadata.clone(),
                    layout: 0,
                    charts: vec![charter_plugin::NewChart::named("Hard")],
                })
                .unwrap()
                .to_json()
                .unwrap(),
        )
        .unwrap();
        document["charts"][0]["objects"] = serde_json::json!([{
            "tick": 0,
            "position": {"lane": {"index": 0}},
            "kind": "tap",
            "shape": "instant"
        }]);
        let document =
            charter_document::ValidDocument::from_json(&serde_json::to_vec(&document).unwrap())
                .unwrap();
        let mut song = Song::new(document, &[game]);
        song.select_all();
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                menu_items(ui, &song, (Some(LaneIndex::new(0)), Tick::new(0)), actions);
            },
            Vec::new(),
        );
        harness.run();
        harness.get_by_label("Change to").click();
        harness.run();
        harness.get_by_label("Arrow").click();
        harness.run();
        assert!(matches!(
            harness.state().as_slice(),
            [Action::ChangeNotes(_)]
        ));
    }

    #[test]
    fn the_pattern_menu_uses_its_clicked_lane_tick_steps_and_spacing() {
        let mut harness = Harness::builder().allow_missing_glyphs().build_ui_state(
            |ui, actions: &mut Vec<Action>| {
                patterns(ui, (LaneIndex::new(2), Tick::new(960)), actions);
            },
            Vec::new(),
        );
        harness.run();
        harness.get_by_label("Insert pattern here").click();
        harness.run();
        harness.get_by_label_contains("1-2-3-1-2-3").click();
        harness.run();
        harness.get_by_label("Every 1/4 beat").click();
        harness.run();
        let [Action::Here(at, pattern)] = harness.state().as_slice() else {
            panic!("the menu should request exactly one pattern at its click");
        };
        assert_eq!(*at, Tick::new(960));
        assert!(matches!(
            pattern.as_ref(),
            Action::Pattern {
                steps,
                per_beat,
                lane,
            } if *steps == [0, 1, 2, 0, 1, 2]
                && *per_beat == 4
                && *lane == LaneIndex::new(2)
        ));
    }

    #[test]
    fn escape_discards_an_active_marquee_before_the_pointer_is_released() {
        struct Drag {
            song: Song,
            notefield: State,
            actions: Vec<Action>,
        }
        let mut harness = Harness::builder()
            .allow_missing_glyphs()
            .with_size(vec2(800.0, 600.0))
            .build_ui_state(
                |ui, state: &mut Drag| {
                    show(
                        ui,
                        &state.song,
                        Shown {
                            zoom: Zoom::default(),
                            direction: Direction::Up,
                            strip: None,
                            colour_notes_by_layer: false,
                            lane_width: None,
                        },
                        &mut state.notefield,
                        &mut state.actions,
                    );
                },
                Drag {
                    song: song(),
                    notefield: State::default(),
                    actions: Vec::new(),
                },
            );
        harness.run();
        let field = Field::new(
            harness.get_by_label("Notefield").rect(),
            4,
            harness.state().song.timing().time_at(Tick::new(0)),
            Zoom::default(),
            false,
        );
        let from = pos2(field.columns.lanes.max - 10.0, field.view.now_y + 20.0);
        let to = pos2(field.columns.lanes.min + 10.0, field.view.now_y + 95.0);
        harness.hover_at(from);
        harness.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        harness.run();
        harness.hover_at(to);
        harness.run();
        assert!(matches!(
            harness.state().notefield.gesture,
            Some(Gesture::Marquee { .. })
        ));
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert_eq!(harness.state().notefield.gesture, None);
        harness.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        harness.run();
        assert!(
            !harness
                .state()
                .actions
                .iter()
                .any(|action| matches!(action, Action::SelectBetween { .. }))
        );
    }
}
