//! Changes to a song, each holding what it takes to undo it.

use crate::song::{LayerId, NoteAt};
use charter_document::{
    Document, Kind, Layer, LayerName, Marker, Metadata, Object, Position, Settings, Shape, Ticks,
    Timing,
};

/// One note's layer-field change; no unrelated note payload is retained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObjectLayerChange {
    /// Position in the chart's unchanged object order.
    pub(crate) index: usize,
    /// Original explicit or implicit assignment.
    pub(crate) old: Option<LayerName>,
    /// Replacement assignment.
    pub(crate) new: Option<LayerName>,
}

/// One lane note's exact kind and shape change, without copying other fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObjectShapeChange {
    /// Index in the unchanged object order.
    pub(crate) index: usize,
    /// Original tick, first lane and kind, also used to follow the selection.
    pub(crate) note: NoteAt,
    /// Original shape, including any path that resizing discards.
    pub(crate) old_shape: Shape,
    /// Replacement span: absent for a tap, present for a hold.
    pub(crate) duration: Option<Ticks>,
}

impl ObjectShapeChange {
    /// Whether the indexed object still has the source identity and resized fields.
    fn matches(&self, object: &Object, direction: Direction) -> bool {
        let (new_kind, new_shape) = self.replacement();
        let (kind, _) = direction.old_new(&self.note.kind, &new_kind);
        let (shape, _) = direction.old_new(&self.old_shape, &new_shape);
        object.tick == self.note.tick
            && matches!(object.position, Position::Lane { index, .. } if index == self.note.lane)
            && &object.kind == kind
            && &object.shape == shape
    }

    /// Materialize the only two possible resize destinations without stored enum headers.
    pub(crate) const fn replacement(&self) -> (Kind, Shape) {
        match self.duration {
            Some(duration) => (Kind::Hold, Shape::Sustain { duration }),
            None => (Kind::Tap, Shape::Instant),
        }
    }
}

/// One change: to one object of the chart an edit is made to, or to the song as a whole.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Op {
    /// Adds a note at its sorted position in the open chart.
    Insert {
        /// Position in the chart's object list.
        index: usize,
        /// Note to insert.
        object: Object,
    },
    /// Removes a note from the open chart.
    Remove {
        /// Position in the chart's object list.
        index: usize,
        /// Note to remove, retained for undo.
        object: Object,
    },
    /// Insert sorted notes in one pass without shifting intervening notes repeatedly.
    InsertMany {
        /// Destination chart, independent of the active history chart.
        chart: usize,
        /// Strictly increasing indices in the final order and retained inserted notes.
        changes: Vec<(usize, Object)>,
    },
    /// Remove sorted notes in one pass, retaining only their payloads for undo.
    RemoveMany {
        /// Chart whose notes are removed.
        chart: usize,
        /// Strictly increasing original indices and exact removed notes.
        changes: Vec<(usize, Object)>,
    },
    /// Change kinds and shapes without touching other note payloads or object order.
    Reshape {
        /// Strictly increasing object indices and exact source/destination fields.
        changes: Vec<ObjectShapeChange>,
    },
    /// Changes the song's metadata.
    Metadata {
        /// Metadata before the edit.
        old: Box<Metadata>,
        /// Metadata after the edit.
        new: Box<Metadata>,
    },
    /// Changes the song's markers.
    Markers {
        /// Markers before the edit.
        old: Vec<Marker>,
        /// Markers after the edit.
        new: Vec<Marker>,
    },
    /// The song's settings, or chart `chart`'s when there is one.
    Settings {
        /// Chart index when these are chart settings, or `None` for song settings.
        chart: Option<usize>,
        /// Settings before the edit.
        old: Settings,
        /// Settings after the edit.
        new: Settings,
    },
    /// Every object of chart `chart`, whichever chart the edit is made to.
    Objects {
        /// Index of the chart whose objects change.
        chart: usize,
        /// Objects before the edit.
        old: Vec<Object>,
        /// Objects after the edit.
        new: Vec<Object>,
    },
    /// Only layer assignments change; object identity and payloads remain untouched.
    ObjectLayers {
        /// Chart containing these assignments.
        chart: usize,
        /// Strictly increasing object indices and their exact old/new values.
        changes: Vec<ObjectLayerChange>,
    },
    /// Rename every explicit use of one chart-local layer label.
    RelabelObjects {
        /// Chart whose label is renamed.
        chart: usize,
        /// Existing label; valid layer names are unique within the chart.
        old: LayerName,
        /// New label, absent from the chart before the rename.
        new: LayerName,
    },
    /// Ordered layers of chart `chart`.
    Layers {
        /// Chart index.
        chart: usize,
        /// Previous layers.
        old: Vec<Layer>,
        /// New layers.
        new: Vec<Layer>,
        /// Before and after live identities, filled only after the edit validates.
        identities: Option<(Vec<LayerId>, Vec<LayerId>)>,
    },
    /// A change to the timing of the chart the edit is made to when `own`, or else the song's.
    Timing {
        /// Whether the change belongs to the chart instead of the song.
        own: bool,
        /// Timing before the edit.
        old: Box<Timing>,
        /// Timing after the edit.
        new: Box<Timing>,
    },
}

/// Whether recorded operations are being applied or undone.
#[derive(Clone, Copy, Debug)]
enum Direction {
    /// Make changes oldest first.
    Forward,
    /// Undo changes newest first.
    Reverse,
}

impl Direction {
    /// Switch between applying and undoing a change.
    const fn inverse(self) -> Self {
        match self {
            Self::Forward => Self::Reverse,
            Self::Reverse => Self::Forward,
        }
    }

    /// Source and destination of a recorded field change.
    const fn old_new<'a, T>(self, old: &'a T, new: &'a T) -> (&'a T, &'a T) {
        match self {
            Self::Forward => (old, new),
            Self::Reverse => (new, old),
        }
    }
}

/// Changes that make one step of the history, made in order, each against the objects the
/// ones before it left.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Edit(pub(crate) Vec<Op>);

/// Borrowed history payloads interpreted in the requested direction.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EditView<'a> {
    /// The retained operations, never copied for reversal.
    edit: &'a Edit,
    /// Which order and field values to use.
    direction: Direction,
}

impl Edit {
    /// Keep a replacement of a just-inserted note in its original undo step.
    pub(crate) fn absorb(&mut self, next: &Self) -> bool {
        if let ([Op::Insert { index, object }], [Op::Reshape { changes }]) =
            (self.0.as_mut_slice(), next.0.as_slice())
            && let [change] = changes.as_slice()
            && *index == change.index
            && change.matches(object, Direction::Forward)
        {
            (object.kind, object.shape) = change.replacement();
            true
        } else {
            false
        }
    }

    /// Read operations without copying their saved payloads.
    pub(crate) const fn view(&self) -> EditView<'_> {
        EditView {
            edit: self,
            direction: Direction::Forward,
        }
    }

    /// The edit that takes this one back, borrowing changes newest first.
    pub(crate) const fn inverse(&self) -> EditView<'_> {
        self.view().inverse()
    }
}

impl<'a> EditView<'a> {
    /// Interpret the same payloads in the opposite order and direction.
    pub(crate) const fn inverse(self) -> Self {
        Self {
            edit: self.edit,
            direction: self.direction.inverse(),
        }
    }

    /// Recorded operations in application order.
    pub(crate) fn ops(self) -> impl Iterator<Item = &'a Op> {
        let mut ops = self.edit.0.iter();
        std::iter::from_fn(move || match self.direction {
            Direction::Forward => ops.next(),
            Direction::Reverse => ops.next_back(),
        })
    }

    /// Source and destination fields in application order.
    pub(crate) const fn old_new<'b, T>(self, old: &'b T, new: &'b T) -> (&'b T, &'b T) {
        self.direction.old_new(old, new)
    }

    /// Makes the edit to `document`, whose chart `chart` its object changes go to. It must be
    /// the document the edit was made against. Says whether the chart was there.
    pub(crate) fn apply(self, document: &mut Document, chart: usize) -> bool {
        for (applied, op) in self.ops().enumerate() {
            if !apply_op(document, chart, op, self.direction) {
                let rollback = self.inverse();
                for prior in rollback
                    .ops()
                    .skip(self.edit.0.len().saturating_sub(applied))
                {
                    apply_op(document, chart, prior, rollback.direction);
                }
                return false;
            }
        }
        true
    }
}

/// Applies one operation, leaving rollback to [`EditView::apply`].
fn apply_op(document: &mut Document, chart: usize, op: &Op, direction: Direction) -> bool {
    match op {
        Op::Metadata { old, new } => {
            let (_, new) = direction.old_new(old, new);
            document.metadata = (**new).clone();
        }
        Op::Markers { old, new } => {
            let (_, new) = direction.old_new(old, new);
            document.markers.clone_from(new);
        }
        Op::Settings {
            chart: target,
            old,
            new,
        } => {
            let (_, new) = direction.old_new(old, new);
            let settings = if let Some(chart_index) = target {
                let Some(edited) = document.charts.get_mut(*chart_index) else {
                    return false;
                };
                &mut edited.settings
            } else {
                &mut document.settings
            };
            settings.clone_from(new);
        }
        Op::Objects {
            chart: chart_index,
            old,
            new,
        } => {
            let (_, new) = direction.old_new(old, new);
            let Some(edited) = document.charts.get_mut(*chart_index) else {
                return false;
            };
            edited.objects.clone_from(new);
        }
        Op::ObjectLayers {
            chart: chart_index,
            changes,
        } => {
            let Some(edited) = document.charts.get_mut(*chart_index) else {
                return false;
            };
            return apply_layer_assignments(&mut edited.objects, changes, direction);
        }
        Op::Reshape { changes } => {
            let Some(edited) = document.charts.get_mut(chart) else {
                return false;
            };
            return apply_shape_changes(&mut edited.objects, changes, direction);
        }
        Op::RelabelObjects {
            chart: chart_index,
            old,
            new,
        } => {
            let (old, new) = direction.old_new(old, new);
            let Some(edited) = document.charts.get_mut(*chart_index) else {
                return false;
            };
            relabel_objects(&mut edited.objects, old, new);
        }
        Op::Layers {
            chart: chart_index,
            old,
            new,
            ..
        } => {
            let (_, new) = direction.old_new(old, new);
            let Some(edited) = document.charts.get_mut(*chart_index) else {
                return false;
            };
            edited.layers.clone_from(new);
        }
        Op::Timing { own, old, new } => {
            let (_, new) = direction.old_new(old, new);
            if *own {
                let Some(edited) = document.charts.get_mut(chart) else {
                    return false;
                };
                edited.timing = Some((**new).clone());
            } else {
                document.timing = (**new).clone();
            }
        }
        Op::InsertMany { chart: target, .. } | Op::RemoveMany { chart: target, .. } => {
            let Some(edited) = document.charts.get_mut(*target) else {
                return false;
            };
            return apply_object_op(&mut edited.objects, op, direction);
        }
        Op::Insert { .. } | Op::Remove { .. } => {
            let Some(edited) = document.charts.get_mut(chart) else {
                return false;
            };
            return apply_object_op(&mut edited.objects, op, direction);
        }
    }
    true
}

/// Apply one indexed note edit, checking its original position and payload.
fn apply_object_op(objects: &mut Vec<Object>, op: &Op, direction: Direction) -> bool {
    match op {
        Op::InsertMany { changes, .. } => {
            return apply_insertions(objects, changes, direction);
        }
        Op::RemoveMany { changes, .. } => {
            return apply_insertions(objects, changes, direction.inverse());
        }
        Op::Insert { index, object } | Op::Remove { index, object } => {
            let inserting = matches!(
                (op, direction),
                (Op::Insert { .. }, Direction::Forward) | (Op::Remove { .. }, Direction::Reverse)
            );
            if inserting {
                if *index > objects.len() {
                    return false;
                }
                objects.insert(*index, object.clone());
            } else {
                if objects.get(*index) != Some(object) {
                    return false;
                }
                objects.remove(*index);
            }
        }
        Op::Metadata { .. }
        | Op::Reshape { .. }
        | Op::Markers { .. }
        | Op::Objects { .. }
        | Op::ObjectLayers { .. }
        | Op::RelabelObjects { .. }
        | Op::Layers { .. }
        | Op::Settings { .. }
        | Op::Timing { .. } => return false,
    }
    true
}

/// Check a complete insertion batch before moving any live notes.
fn apply_insertions(
    objects: &mut Vec<Object>,
    changes: &[(usize, Object)],
    direction: Direction,
) -> bool {
    let (original_len, final_len) = match direction {
        Direction::Forward => {
            let Some(length) = objects.len().checked_add(changes.len()) else {
                return false;
            };
            (objects.len(), length)
        }
        Direction::Reverse => {
            let Some(length) = objects.len().checked_sub(changes.len()) else {
                return false;
            };
            (length, objects.len())
        }
    };
    if changes
        .windows(2)
        .any(|pair| matches!(pair, [(a, _), (b, _)] if a >= b))
        || changes.iter().enumerate().any(|(offset, (index, object))| {
            index
                .checked_sub(offset)
                .is_none_or(|before| before > original_len)
                || matches!(direction, Direction::Reverse) && objects.get(*index) != Some(object)
        })
    {
        return false;
    }
    match direction {
        Direction::Forward => {
            let mut existing = std::mem::take(objects).into_iter();
            let mut result = Vec::with_capacity(final_len);
            let mut consumed = 0;
            for (offset, (index, object)) in changes.iter().enumerate() {
                let before = index.saturating_sub(offset);
                result.extend(existing.by_ref().take(before.saturating_sub(consumed)));
                result.push(object.clone());
                consumed = before;
            }
            result.extend(existing);
            *objects = result;
        }
        Direction::Reverse => {
            let mut indices = changes.iter().map(|(index, _)| *index).peekable();
            let mut at = 0_usize;
            objects.retain(|_| {
                let keep = indices.peek() != Some(&at);
                if !keep {
                    indices.next();
                }
                at = at.saturating_add(1);
                keep
            });
        }
    }
    true
}

/// Check an entire resize batch before changing any kind or shape.
fn apply_shape_changes(
    objects: &mut [Object],
    changes: &[ObjectShapeChange],
    direction: Direction,
) -> bool {
    if changes
        .windows(2)
        .any(|pair| matches!(pair, [a, b] if a.index >= b.index))
        || changes.iter().any(|change| {
            objects
                .get(change.index)
                .is_none_or(|object| !change.matches(object, direction))
        })
    {
        return false;
    }
    for change in changes {
        #[expect(
            clippy::expect_used,
            reason = "every resized index and source field was checked before mutation"
        )]
        let object = objects.get_mut(change.index).expect("checked resized note");
        let (new_kind, new_shape) = change.replacement();
        let (_, kind) = direction.old_new(&change.note.kind, &new_kind);
        let (_, shape) = direction.old_new(&change.old_shape, &new_shape);
        object.kind.clone_from(kind);
        object.shape.clone_from(shape);
    }
    true
}

/// Rename matching labels without cloning or changing other note payloads.
fn relabel_objects(objects: &mut [Object], old: &LayerName, new: &LayerName) {
    for object in objects {
        if object.layer.as_ref() == Some(old) {
            object.layer = Some(new.clone());
        }
    }
}

/// Check a complete field delta before changing any assignment.
fn apply_layer_assignments(
    objects: &mut [Object],
    changes: &[ObjectLayerChange],
    direction: Direction,
) -> bool {
    if changes
        .windows(2)
        .any(|pair| matches!(pair, [a, b] if a.index >= b.index))
        || changes.iter().any(|change| {
            let (old, _) = direction.old_new(&change.old, &change.new);
            objects
                .get(change.index)
                .is_none_or(|object| &object.layer != old)
        })
    {
        return false;
    }
    for change in changes {
        let (_, new) = direction.old_new(&change.old, &change.new);
        #[expect(
            clippy::expect_used,
            reason = "every assignment index was checked before mutation"
        )]
        let object = objects
            .get_mut(change.index)
            .expect("checked layer assignment");
        object.layer.clone_from(new);
    }
    true
}

#[cfg(test)]
mod tests {
    use charter_document::{Extensions, LaneCount, LaneIndex, Tick};

    use super::*;

    #[test]
    fn sparse_bulk_removal_restores_exact_original_indices() {
        let original = song(vec![tap(0), tap(240), tap(480), tap(720)]);
        let edit = Edit(vec![Op::RemoveMany {
            chart: 0,
            changes: vec![(0, tap(0)), (2, tap(480))],
        }]);
        let mut data = original.clone();
        assert!(edit.view().apply(&mut data, 9));
        assert_eq!(data.charts[0].objects, [tap(240), tap(720)]);
        assert!(edit.inverse().apply(&mut data, 9));
        assert_eq!(data, original);
    }

    #[test]
    fn bulk_insertions_preserve_interleaved_order_and_reverse_on_the_explicit_chart() {
        let original = song(vec![tap(0), tap(480)]);
        let edit = Edit(vec![Op::InsertMany {
            chart: 0,
            changes: vec![(0, tap(-240)), (2, tap(240)), (4, tap(720))],
        }]);
        let mut data = original.clone();
        assert!(edit.view().apply(&mut data, 9));
        assert_eq!(
            data.charts[0].objects,
            [tap(-240), tap(0), tap(240), tap(480), tap(720)]
        );
        assert!(edit.inverse().apply(&mut data, 9));
        assert_eq!(data, original);

        let failing = Edit(vec![
            edit.0[0].clone(),
            Op::Remove {
                index: 99,
                object: tap(960),
            },
        ]);
        assert!(!failing.view().apply(&mut data, 0));
        assert_eq!(data, original);
    }

    #[test]
    fn invalid_bulk_insertions_and_stale_inverses_leave_every_note_unchanged() {
        let original = song(vec![tap(0), tap(480)]);
        for changes in [
            vec![(0, tap(-240)), (0, tap(240))],
            vec![(2, tap(720)), (1, tap(240))],
            vec![(0, tap(-240)), (9, tap(960))],
            vec![(usize::MAX, tap(960))],
        ] {
            let mut data = original.clone();
            let edit = Edit(vec![Op::InsertMany { chart: 0, changes }]);
            assert!(!edit.view().apply(&mut data, 0));
            assert_eq!(data, original);
        }
        let edit = Edit(vec![Op::InsertMany {
            chart: 0,
            changes: vec![(0, tap(-240)), (2, tap(240))],
        }]);
        let mut stale = song(vec![tap(-240), tap(0), hold(240, 240), tap(480)]);
        let before = stale.clone();
        assert!(!edit.inverse().apply(&mut stale, 0));
        assert_eq!(stale, before);
        assert!(!edit.inverse().apply(&mut stale, 9));
        assert_eq!(stale, before);
    }

    #[test]
    fn bulk_removals_delete_and_restore_exactly_and_reject_stale_notes() {
        let original = song(vec![tap(0), tap(240), tap(480)]);
        let edit = Edit(vec![Op::RemoveMany {
            chart: 0,
            changes: vec![(0, tap(0)), (1, tap(240))],
        }]);
        let mut data = original.clone();
        assert!(edit.view().apply(&mut data, 0));
        assert_eq!(data.charts[0].objects, [tap(480)]);
        assert!(edit.inverse().apply(&mut data, 0));
        assert_eq!(data, original);
        for invalid in [
            Edit(vec![Op::RemoveMany {
                chart: 0,
                changes: vec![(0, tap(0)), (1, tap(480))],
            }]),
            Edit(vec![Op::RemoveMany {
                chart: 0,
                changes: vec![(usize::MAX, tap(0))],
            }]),
        ] {
            let mut unchanged = original.clone();
            assert!(!invalid.view().apply(&mut unchanged, 0));
            assert_eq!(unchanged, original);
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn resize_deltas_fit_the_compact_span_budget() {
        // A kind holds its key's spelling inline, so a delta is a few bytes over a cache line.
        assert!(
            size_of::<ObjectShapeChange>() <= 72,
            "resize deltas retain {} bytes despite producing only taps or holds",
            size_of::<ObjectShapeChange>()
        );
    }

    #[test]
    fn shape_field_changes_apply_and_reverse_without_touching_other_fields() {
        let mut data = song(vec![tap(0), tap(240)]);
        let before = data.clone();
        let edit = Edit(vec![Op::Reshape {
            changes: vec![ObjectShapeChange {
                index: 1,
                note: NoteAt {
                    tick: Tick::new(240),
                    lane: LaneIndex::new(0),
                    kind: Kind::Tap,
                },
                old_shape: Shape::Instant,
                duration: Ticks::new(480),
            }],
        }]);
        assert!(edit.view().apply(&mut data, 0));
        assert_eq!(data.charts[0].objects, [tap(0), hold(240, 480)]);
        assert!(edit.inverse().apply(&mut data, 0));
        assert_eq!(data, before);
    }

    #[test]
    fn shape_field_batches_reject_stale_or_invalid_indices_atomically_in_both_directions() {
        let resize = |index, tick| ObjectShapeChange {
            index,
            note: NoteAt {
                tick: Tick::new(tick),
                lane: LaneIndex::new(0),
                kind: Kind::Tap,
            },
            old_shape: Shape::Instant,
            duration: Ticks::new(240),
        };
        for reverse in [false, true] {
            let before = if reverse {
                song(vec![hold(0, 240), hold(240, 240)])
            } else {
                song(vec![tap(0), tap(240)])
            };
            let mut stale_shape = vec![resize(0, 0), resize(1, 240)];
            let mut stale_tick = stale_shape.clone();
            let mut stale_lane = stale_shape.clone();
            if reverse {
                stale_shape[1].duration = Ticks::new(480);
            } else {
                stale_shape[1].old_shape = Shape::Sustain {
                    duration: Ticks::new(480).unwrap(),
                };
            }
            stale_tick[1].note.tick = Tick::new(480);
            stale_lane[1].note.lane = LaneIndex::new(1);
            for changes in [
                vec![resize(0, 0), resize(9, 240)],
                vec![resize(0, 0), resize(0, 0)],
                vec![resize(1, 240), resize(0, 0)],
                stale_shape,
                stale_tick,
                stale_lane,
            ] {
                let edit = Edit(vec![Op::Reshape { changes }]);
                let view = if reverse { edit.inverse() } else { edit.view() };
                let mut data = before.clone();
                assert!(!view.apply(&mut data, 0));
                assert_eq!(data, before);
            }
            let edit = Edit(vec![Op::Reshape {
                changes: vec![resize(0, 0), resize(1, 240)],
            }]);
            let view = if reverse { edit.inverse() } else { edit.view() };
            let mut data = before;
            data.charts[0].objects[1].kind = Kind::Mine;
            let stale = data.clone();
            assert!(!view.apply(&mut data, 0));
            assert_eq!(data, stale);
        }
    }

    #[test]
    fn failed_edits_roll_back_completed_shape_field_changes() {
        let before = song(vec![tap(0)]);
        let edit = Edit(vec![
            Op::Reshape {
                changes: vec![ObjectShapeChange {
                    index: 0,
                    note: NoteAt {
                        tick: Tick::new(0),
                        lane: LaneIndex::new(0),
                        kind: Kind::Tap,
                    },
                    old_shape: Shape::Instant,
                    duration: Ticks::new(240),
                }],
            },
            Op::Remove {
                index: 9,
                object: tap(240),
            },
        ]);
        let mut data = before.clone();
        assert!(!edit.view().apply(&mut data, 0));
        assert_eq!(data, before);
    }

    #[test]
    fn layer_assignment_deltas_reject_stale_duplicate_or_missing_indices_atomically() {
        let before = song(vec![tap(0), tap(240)]);
        let assigned = Some(LayerName::new("Assigned").unwrap());
        for changes in [
            vec![
                ObjectLayerChange {
                    index: 0,
                    old: None,
                    new: assigned.clone(),
                },
                ObjectLayerChange {
                    index: 9,
                    old: None,
                    new: assigned.clone(),
                },
            ],
            vec![
                ObjectLayerChange {
                    index: 0,
                    old: None,
                    new: assigned.clone(),
                },
                ObjectLayerChange {
                    index: 1,
                    old: assigned.clone(),
                    new: None,
                },
            ],
            vec![
                ObjectLayerChange {
                    index: 0,
                    old: None,
                    new: assigned.clone(),
                },
                ObjectLayerChange {
                    index: 0,
                    old: None,
                    new: assigned,
                },
            ],
        ] {
            let mut data = before.clone();
            let edit = Edit(vec![Op::ObjectLayers { chart: 0, changes }]);
            assert!(!edit.view().apply(&mut data, 0));
            assert_eq!(data, before);
        }
    }

    #[test]
    fn layer_assignment_deltas_and_inverse_preserve_unrelated_fields() {
        let mut data = song(vec![tap(0), hold(240, 480)]);
        let before = data.clone();
        let edit = Edit(vec![Op::ObjectLayers {
            chart: 0,
            changes: vec![ObjectLayerChange {
                index: 1,
                old: None,
                new: Some(LayerName::new("Assigned").unwrap()),
            }],
        }]);
        assert!(edit.view().apply(&mut data, 0));
        assert_eq!(data.charts[0].objects[1].kind, Kind::Hold);
        assert_eq!(
            data.charts[0].objects[1].shape,
            before.charts[0].objects[1].shape
        );
        assert!(edit.inverse().apply(&mut data, 0));
        assert_eq!(data, before);
    }

    fn object(tick: i32, kind: Kind, shape: Shape) -> Object {
        Object {
            tick: Tick::new(tick),
            position: Position::Lane {
                index: LaneIndex::new(0),
                width: LaneCount::ONE,
            },
            kind,
            shape,
            layer: None,
            sample: None,
            children: Vec::new(),
            ext: Extensions::new(),
        }
    }

    fn tap(tick: i32) -> Object {
        object(tick, Kind::Tap, Shape::Instant)
    }

    fn hold(tick: i32, duration: u32) -> Object {
        let duration = Ticks::new(duration).unwrap();
        object(tick, Kind::Hold, Shape::Sustain { duration })
    }

    fn reshape(index: usize, old: Object, new: &Object) -> Op {
        let Position::Lane { index: lane, .. } = old.position else {
            panic!("shape fixtures use lane notes");
        };
        let duration = match new.shape {
            Shape::Instant => None,
            Shape::Sustain { duration } => Some(duration),
            Shape::Path { .. } => panic!("resize fixtures produce taps or holds"),
        };
        Op::Reshape {
            changes: vec![ObjectShapeChange {
                index,
                note: NoteAt {
                    tick: old.tick,
                    lane,
                    kind: old.kind,
                },
                old_shape: old.shape,
                duration,
            }],
        }
    }

    #[test]
    fn an_edit_then_its_inverse_leave_the_objects_as_they_were() {
        let before = vec![tap(0), tap(240), tap(480)];
        let edit = Edit(vec![
            Op::Remove {
                index: 2,
                object: tap(480),
            },
            Op::Remove {
                index: 0,
                object: tap(0),
            },
            reshape(0, tap(240), &hold(240, 240)),
            Op::Insert {
                index: 1,
                object: tap(720),
            },
        ]);
        let mut document = song(before.clone());
        assert!(edit.view().apply(&mut document, 0));
        assert_eq!(document.charts[0].objects, [hold(240, 240), tap(720)]);
        assert!(edit.inverse().apply(&mut document, 0));
        assert_eq!(document.charts[0].objects, before);
    }

    #[test]
    fn a_later_failed_operation_rolls_back_earlier_operations() {
        let before = vec![tap(0), tap(240)];
        let edit = Edit(vec![
            Op::Remove {
                index: 0,
                object: tap(0),
            },
            Op::Remove {
                index: 4,
                object: tap(240),
            },
        ]);
        let mut document = song(before.clone());
        assert!(!edit.view().apply(&mut document, 0));
        assert_eq!(document.charts[0].objects, before);
    }

    #[test]
    fn a_failed_reverse_operation_restores_already_undone_shapes() {
        let edit = Edit(vec![
            reshape(0, tap(0), &hold(0, 240)),
            reshape(1, tap(240), &hold(240, 480)),
        ]);
        let mut document = song(vec![tap(0), tap(240)]);
        assert!(edit.view().apply(&mut document, 0));
        document.charts[0].objects[0] = tap(480);
        let before = document.clone();
        assert!(!edit.inverse().apply(&mut document, 0));
        assert_eq!(document, before);
    }

    /// A song of one chart holding `objects`.
    fn song(objects: Vec<Object>) -> Document {
        let value = serde_json::json!({
            "format_version": 1,
            "ruleset": { "id": "test", "version": "1" },
            "metadata": { "title": "t", "artist": "a", "audio": "song.ogg" },
            "timing": { "anchors": [ { "tick": 0, "seconds": 0.0 } ], "tempo": 120.0, "events": [] },
            "charts": [ { "name": "Easy", "lanes": 4 } ]
        });
        let mut document =
            charter_document::ValidDocument::new(serde_json::from_value(value).unwrap())
                .unwrap()
                .document()
                .clone();
        document.charts[0].objects = objects;
        document
    }

    #[test]
    fn a_metadata_change_and_its_inverse_swap_the_metadata() {
        let mut document = song(Vec::new());
        let old = document.metadata.clone();
        let new = Metadata {
            title: "u".to_owned(),
            ..old.clone()
        };
        let edit = Edit(vec![Op::Metadata {
            old: Box::new(old.clone()),
            new: Box::new(new.clone()),
        }]);
        assert!(edit.view().apply(&mut document, 0));
        assert_eq!(document.metadata, new);
        assert!(edit.inverse().apply(&mut document, 0));
        assert_eq!(document.metadata, old);
    }

    #[test]
    fn a_timing_change_goes_to_the_chart_when_its_own_and_else_to_the_song() {
        let mut document = song(Vec::new());
        let old = document.timing.clone();
        let mut new = old.clone();
        new.events.clear();
        let timing = |own| {
            Edit(vec![Op::Timing {
                own,
                old: Box::new(old.clone()),
                new: Box::new(new.clone()),
            }])
        };
        assert!(timing(true).view().apply(&mut document, 0));
        assert_eq!(document.charts[0].timing.as_ref(), Some(&new));
        assert_eq!(document.timing, old);
        assert!(timing(false).view().apply(&mut document, 0));
        assert_eq!(document.timing, new);
        assert!(!timing(true).view().apply(&mut document, 1));
    }

    #[test]
    fn an_object_change_to_a_chart_that_is_not_there_does_not_apply() {
        let mut document = song(Vec::new());
        let edit = Edit(vec![Op::Insert {
            index: 0,
            object: tap(0),
        }]);
        assert!(!edit.view().apply(&mut document, 1));
    }

    #[test]
    fn stale_object_indices_do_not_apply_or_change_the_chart() {
        let before = vec![tap(0)];
        for edit in [
            Edit(vec![Op::Insert {
                index: 2,
                object: tap(240),
            }]),
            Edit(vec![Op::Remove {
                index: 0,
                object: tap(240),
            }]),
            Edit(vec![reshape(0, tap(240), &hold(240, 480))]),
        ] {
            let mut document = song(before.clone());
            assert!(!edit.view().apply(&mut document, 0));
            assert_eq!(document.charts[0].objects, before);
        }
    }

    #[test]
    fn changing_what_an_insert_placed_folds_into_the_insert() {
        let placed = Edit(vec![Op::Insert {
            index: 1,
            object: tap(240),
        }]);
        let stretched = Edit(vec![reshape(1, tap(240), &hold(240, 480))]);
        let mut stored = placed;
        assert!(stored.absorb(&stretched));
        assert_eq!(
            stored,
            Edit(vec![Op::Insert {
                index: 1,
                object: hold(240, 480)
            }])
        );
    }

    #[test]
    fn changing_anything_else_is_not_folded_in() {
        let placed = Edit(vec![Op::Insert {
            index: 1,
            object: tap(240),
        }]);
        let elsewhere = Edit(vec![reshape(0, tap(0), &hold(0, 480))]);
        let mut unchanged = placed.clone();
        assert!(!unchanged.absorb(&elsewhere));
        assert_eq!(unchanged, placed);
    }
}
