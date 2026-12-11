//! Current document owner and stable, song-local layer identities.

use super::{LayerId, Refusal};
use crate::edit::{Edit, EditView, Op};
use charter_document::{Document, DocumentView, Layer, ValidDocument};

/// One current document; identities do not duplicate its note data.
#[derive(Debug)]
pub(super) struct Storage {
    /// The sole current song representation.
    document: Option<ValidDocument>,
    /// Stable identities in each chart's displayed layer order.
    layers: Vec<Vec<LayerId>>,
    /// Monotonic allocator; deleted identities are never reused.
    next_layer: usize,
}

impl Storage {
    /// Own a validated document and assign identities to its layers.
    pub(super) fn new(document: ValidDocument) -> Self {
        let mut next_layer = 0;
        let layers = document
            .document()
            .charts
            .iter()
            .map(|chart| {
                chart
                    .layers
                    .iter()
                    .map(|_| allocate(&mut next_layer))
                    .collect()
            })
            .collect();
        Self {
            document: Some(document),
            layers,
            next_layer,
        }
    }

    /// Stable identity at a displayed row of a chart.
    pub(super) fn layer_id(&self, chart: usize, row: usize) -> Option<LayerId> {
        self.layers.get(chart)?.get(row).copied()
    }

    /// Displayed row of a surviving stable identity.
    pub(super) fn layer_index(&self, chart: usize, id: LayerId) -> Option<usize> {
        self.layers
            .get(chart)?
            .iter()
            .position(|&candidate| candidate == id)
    }

    /// Read the sole validated current document.
    #[expect(
        clippy::expect_used,
        reason = "only a uniquely borrowed edit guard can temporarily take the owner"
    )]
    pub(super) const fn validated(&self) -> &ValidDocument {
        self.document.as_ref().expect("document outside an edit")
    }

    /// Move the sole tree through an edit, restoring it on refusal or checker unwind.
    #[expect(
        clippy::expect_used,
        reason = "the owner is present before taking the uniquely borrowed edit guard"
    )]
    pub(super) fn apply(
        &mut self,
        chart: usize,
        edit: EditView<'_>,
        check: impl FnOnce(DocumentView<'_>) -> Result<(), Refusal>,
    ) -> Result<(), Refusal> {
        let owner = self.document.take().expect("document before an edit");
        let mut pending = PendingEdit {
            slot: &mut self.document,
            state: PendingState::Ready(owner.into_document()),
        };
        pending.apply(chart, edit)?;
        ValidDocument::check(pending.document(), check)?;
        pending.commit();
        Ok(())
    }
}

/// Rollback data belongs to the phase that has applied it.
enum PendingState<'a> {
    /// No changes remain applied.
    Ready(Document),
    /// All operations applied; refusal and unwind must reverse them.
    Applied {
        /// Owned prospective data awaiting commit or rollback.
        document: Document,
        /// Default chart for indexed note operations.
        chart: usize,
        /// Borrowed reverse operations, in rollback order.
        inverse: EditView<'a>,
    },
    /// The validated owner is back in its storage slot.
    Complete,
}

/// Own the document until validation commits it or dropping cancels the edit.
struct PendingEdit<'slot, 'edit> {
    /// Uniquely borrowed owner location, unavailable to observers during the edit.
    slot: &'slot mut Option<ValidDocument>,
    /// Phase-specific data and rollback ownership.
    state: PendingState<'edit>,
}

impl<'edit> PendingEdit<'_, 'edit> {
    /// Raw data retained by either unfinished phase.
    #[expect(
        clippy::panic,
        reason = "accessing a completed private guard is a programming error"
    )]
    const fn document(&self) -> &Document {
        match &self.state {
            PendingState::Ready(document) | PendingState::Applied { document, .. } => document,
            PendingState::Complete => panic!("completed edit guard"),
        }
    }

    /// Apply once, retaining inverse ownership only after all operations succeed.
    #[expect(
        clippy::panic,
        clippy::panic_in_result_fn,
        reason = "a private guard is applied exactly once before checking"
    )]
    fn apply(&mut self, chart: usize, edit: EditView<'edit>) -> Result<(), Refusal> {
        let PendingState::Ready(pending) = &mut self.state else {
            panic!("edit guard already applied");
        };
        if !edit.apply(pending, chart) {
            return Err(Refusal::NoChart);
        }
        match std::mem::replace(&mut self.state, PendingState::Complete) {
            PendingState::Ready(document) => {
                self.state = PendingState::Applied {
                    document,
                    chart,
                    inverse: edit.inverse(),
                };
            }
            state @ (PendingState::Applied { .. } | PendingState::Complete) => {
                self.state = state;
                panic!("edit guard changed while applying");
            }
        }
        Ok(())
    }

    /// Return already-validated data to storage.
    #[expect(
        clippy::expect_used,
        clippy::panic,
        reason = "only an applied, already-checked private guard commits"
    )]
    fn commit(mut self) {
        match std::mem::replace(&mut self.state, PendingState::Complete) {
            PendingState::Applied { document, .. } => {
                *self.slot = Some(ValidDocument::new(document).expect("edit passed validation"));
            }
            state @ (PendingState::Ready(_) | PendingState::Complete) => {
                self.state = state;
                panic!("edit guard committed before applying");
            }
        }
    }
}

#[expect(
    clippy::panic,
    reason = "restoration must recover the original already-valid document"
)]
impl Drop for PendingEdit<'_, '_> {
    fn drop(&mut self) {
        let document = match std::mem::replace(&mut self.state, PendingState::Complete) {
            PendingState::Ready(document) => document,
            PendingState::Applied {
                mut document,
                chart,
                inverse,
            } => {
                assert!(inverse.apply(&mut document, chart), "edit rollback failed");
                document
            }
            PendingState::Complete => return,
        };
        match ValidDocument::new(document) {
            Ok(owner) => *self.slot = Some(owner),
            Err(error) => panic!("edit rollback left invalid data: {error}"),
        }
    }
}

impl Storage {
    /// Record validated layer identities in the edit before its history entry is stored.
    #[expect(
        clippy::expect_used,
        reason = "edit validation guarantees the chart referenced by every layer operation"
    )]
    pub(super) fn record_layers(&mut self, edit: &mut Edit) {
        for op in &mut edit.0 {
            if let Op::Layers {
                chart,
                old,
                new,
                identities,
            } = op
            {
                let current = self
                    .layers
                    .get_mut(*chart)
                    .expect("validated layer operation has a chart");
                let after = if let Some((_, after)) = identities {
                    after.clone()
                } else {
                    let after = transitioned_layers(old, new, current, &mut self.next_layer);
                    *identities = Some((current.clone(), after.clone()));
                    after
                };
                *current = after;
            }
        }
    }

    /// Restore identities from retained history without copying or changing the edit.
    #[expect(
        clippy::expect_used,
        reason = "recorded layer edits retain identities and reference validated charts"
    )]
    pub(super) fn restore_layers(&mut self, edit: EditView<'_>) {
        for op in edit.ops() {
            if let Op::Layers {
                chart, identities, ..
            } = op
            {
                let (before, after) = identities.as_ref().expect("recorded layer identities");
                let (_, after) = edit.old_new(before, after);
                self.layers
                    .get_mut(*chart)
                    .expect("validated layer operation has a chart")
                    .clone_from(after);
            }
        }
    }
}

/// Allocate an identity without allowing exhaustion to alias an existing layer.
#[expect(
    clippy::expect_used,
    reason = "exhausting usize layer identities is a programming/resource limit"
)]
const fn allocate(next: &mut usize) -> LayerId {
    let id = LayerId(*next);
    *next = next.checked_add(1).expect("layer identity space exhausted");
    id
}

/// Keep IDs for surviving labels; a one-label rename retains its prior row's identity.
fn transitioned_layers(
    old: &[Layer],
    new: &[Layer],
    ids: &[LayerId],
    next: &mut usize,
) -> Vec<LayerId> {
    let renamed = old.len() == new.len()
        && old
            .iter()
            .zip(new)
            .filter(|(before, after)| before.name != after.name)
            .count()
            == 1;
    new.iter()
        .enumerate()
        .map(|(row, layer)| {
            let previous = old
                .iter()
                .position(|candidate| candidate.name == layer.name)
                .or_else(|| renamed.then_some(row));
            previous
                .and_then(|previous_row| ids.get(previous_row))
                .copied()
                .unwrap_or_else(|| allocate(next))
        })
        .collect()
}

impl std::ops::Deref for Storage {
    type Target = ValidDocument;

    fn deref(&self) -> &Self::Target {
        self.validated()
    }
}

#[cfg(test)]
mod tests {
    use crate::{LayerIndex, LayerNotes, Song};

    #[test]
    fn layer_identity_follows_rename_reorder_and_delete_undo() {
        let mut song = Song::new(
            charter_stepmania::demo::song(),
            &[&charter_stepmania::Plugin],
        );
        let first = song.document.layer_id(0, 0).unwrap();
        song.rename_layer(LayerIndex::new(0), "Renamed").unwrap();
        assert_eq!(song.document.layer_id(0, 0), Some(first));
        song.add_layer().unwrap();
        let created = song.document.layer_id(0, 0).unwrap();
        assert_ne!(created, first);
        assert_eq!(song.document.layer_id(0, 1), Some(first));
        song.move_layer(LayerIndex::new(1), LayerIndex::new(0))
            .unwrap();
        assert_eq!(song.document.layer_id(0, 0), Some(first));
        song.delete_layer(LayerIndex::new(0), LayerNotes::Delete)
            .unwrap();
        assert_eq!(song.document.layer_index(0, first), None);
        song.undo().unwrap();
        assert_eq!(song.document.layer_id(0, 0), Some(first));
        song.redo().unwrap();
        assert_eq!(song.document.layer_index(0, first), None);
        song.add_layer().unwrap();
        assert_ne!(song.document.layer_id(0, 0), Some(first));
        assert_ne!(song.document.layer_id(0, 0), Some(created));
    }

    #[test]
    fn deleting_then_recreating_the_same_name_does_not_reuse_its_identity() {
        let mut song = Song::new(
            charter_stepmania::demo::song(),
            &[&charter_stepmania::Plugin],
        );
        song.add_layer().unwrap();
        let deleted = song.document.layer_id(0, 0).unwrap();
        let name = song.layers()[0].name.clone();
        song.delete_layer(LayerIndex::new(0), LayerNotes::Delete)
            .unwrap();
        song.add_layer().unwrap();
        assert_eq!(song.layers()[0].name, name);
        let replacement = song.document.layer_id(0, 0).unwrap();
        assert_ne!(replacement, deleted);
        song.undo().unwrap();
        song.undo().unwrap();
        assert_eq!(song.document.layer_id(0, 0), Some(deleted));
        song.redo().unwrap();
        song.redo().unwrap();
        assert_eq!(song.document.layer_id(0, 0), Some(replacement));
    }

    #[test]
    fn selected_layer_identity_survives_rename_undo_and_reorder() {
        let mut song = Song::new(
            charter_stepmania::demo::song(),
            &[&charter_stepmania::Plugin],
        );
        song.add_layer().unwrap();
        let selected = song.document.layer_id(0, 0).unwrap();
        song.rename_layer(LayerIndex::new(0), "Renamed").unwrap();
        song.undo().unwrap();
        assert_eq!(
            song.document.layer_id(0, song.active_layer().get()),
            Some(selected)
        );
        song.redo().unwrap();
        song.move_layer(LayerIndex::new(0), LayerIndex::new(1))
            .unwrap();
        assert_eq!(
            song.document.layer_id(0, song.active_layer().get()),
            Some(selected)
        );
        song.undo().unwrap();
        assert_eq!(
            song.document.layer_id(0, song.active_layer().get()),
            Some(selected)
        );
    }
}
