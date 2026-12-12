---
type: Design Topic
title: Export loss reporting
description: How Charter reports fields dropped or transformed during format import and export.
tags: [topic, ux, interop, open]
status: draft
---

# Export loss reporting

How should the editor communicate what a format conversion changed or dropped?

## Observed

- [Tempora](../editors/tempora.md)'s `.osu` export performs at least four silent transformations:
  removing no-op points, adding downbeat or quarter-note points, resetting unsupported signatures,
  and adjusting BPMs for millisecond rounding and barline behaviour. Its Beat Saber export inserts
  a point at beat 0 because Beat Saber has no equivalent offset.
- [ArrowVortex](../editors/arrowvortex.md) drops keysounds on `.sm` load with a source-level
  warning only.

Neither surfaces those losses to the user when conversion runs.

## Current behavior

- Built-in adapters return structured `left_out` strings for known losses. The plugin reference
  owns the current [Tap Tap Revenge loss inventory](../../rulesets.md#tap-tap-revenge) and
  [timing-import contract](../../rulesets.md#timing-import).
- The UI surfaces `left_out` after conversion (in the status message after song import/export, and
  as a `"Left out: ..."` summary in the timing-import dialog).
- Export does **not** currently show a pre-write preview or confirmation dialog before writing.
- Keeping every adapter's `left_out` list complete remains an ongoing invariant: an empty report
  guarantees lossless conversion only if the adapter checks every dropped field.

See [Loss reports](../../rulesets.md#loss-reports) and
[the Tap Tap Revenge guide](../../guide/games.md#tap-tap-revenge).

## Remaining options

- Post-conversion status/banner summaries (current behaviour)
- Automated same-format round-trip tests checking adapter field-preservation completeness
- A pre-export preview or confirmation panel listing transformations before writing the file

All three are mechanically testable — including UI warning visibility and pre-export confirmation
through Charter's headless `egui_kittest` tests — but they enforce distinct invariants: UI tests
verify that reported warnings reach the user, whereas round-trip tests enforce **field-preservation
completeness** by catching silent drops that an adapter failed to report.

## Evidence

The silent transformations in Tempora and ArrowVortex are **observed**. Requiring explicit adapter
loss reports is **inferred** from those failure modes.

Related: [round-trip fidelity](round-trip-fidelity.md) covers the underlying policy;
[format interoperability](../formats/interoperability.md) explains why cross-format loss is
structurally unavoidable.
