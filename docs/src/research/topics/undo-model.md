---
type: Design Topic
title: Undo model
description: Edit granularity, validation on undo/redo, and whether undo restores view state alongside chart data.
tags: [topic, architecture, ux, open]
status: draft
---

# Undo model

What constitutes a single undo step, how is validity preserved across undo/redo, and should undo
restore view state as well as document data?

## Observed

- [ArrowVortex](../editors/arrowvortex.md) uses a `History` system with chained multi-object
  operations and no cited depth limit; Delete removes selected notes and tempo boxes atomically
  in one step.
- [Moonscraper](../editors/moonscraper.md)'s `CommandStack` stores edit commands **plus camera
  and selection snapshots**, returning the viewport to where the edit happened rather than only
  restoring data.
- [StepMania](../editors/stepmania.md) exposes undo as a single binding inside edit mode.

## Current Charter behavior

`charter-editor` (`crates/charter-editor/src/song/history.rs`) implements a custom validated
command history rather than using the [`undo`](egui-crates.md#outside-egui) crate:

- Each `StoredChange` stores the active `chart`, `cursor` tick, save-tracking `HistoryMark` and
  compact `Edit`. Undo and redo restore both chart and cursor (Moonscraper's view restoration,
  without a separate camera state).
- Compatible entry and timing edits coalesce: extending a newly placed tap joins its placement,
  and repeated timing nudges merge under their own rules. Selection deletes and atomic timing
  replacements (such as accepting auto-timing) are single undo steps. The
  [history chapter](../../editing.md#steps-that-merge) owns the exact merge rules.
- Every applied, undone and redone edit is checked against both `charter-document` invariants and
  the active `RulesetPlugin` before committing. Unlike Charter's history, `undo::Record` retains
  an edit on its stack even when applying it returns an error.

See [Editing](../../editing.md) for the full contract.

## Remaining open questions

- Whether scroll/viewport restoration (beyond active chart and cursor) should be added, and
  whether view restoration should be suppressible
- Undo granularity for multi-note [live recording](live-recording.md) passes if live recording is
  implemented (transactional pass vs per-note steps)

**Evidence:** Moonscraper's view-restoring undo and ArrowVortex's atomic multi-object delete are
**observed**; transactional recording-pass undo remains **asserted**.
