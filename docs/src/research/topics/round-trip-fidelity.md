---
type: Design Topic
title: Round-trip fidelity
description: Whether format conversion must preserve every field or may drop unrepresentable data with a structured report.
tags: [topic, scope, formats, interop, open]
status: draft
---

# Round-trip fidelity

When opening, editing and exporting external chart formats, must conversion preserve all
unsupported fields verbatim, or may it drop unrepresentable data if it reports every loss?

## Observed

Two shipped tools drop data silently:

- [ArrowVortex](../editors/arrowvortex.md) ignores keysounds on `.sm` load while its saver can
  emit `#KEYSOUNDS`; opening and saving a keysounded file drops them with only a source-level
  warning, not a user-visible one.
- [Tempora](../editors/tempora.md) rewrites timing on `.osu` export (removing no-op points,
  inserting downbeat points, resetting unsupported signatures and adjusting BPMs for millisecond
  rounding) without notifying the user.

One tool preserves unknown data verbatim:

- [Editor on Fire](../editors/editor-on-fire.md) keeps unknown MIDI tracks in a raw linked list
  and writes them back unchanged on `.mid` export.

## Current Charter behavior

- **Native format:** Charter JSON preserves namespaced extension data by value on read/write (see
  [Chart format](../../format.md)).
- **Game adapters:** plugin import/export adapters (`charter-plugin`) convert between the native
  document and external formats and return structured `left_out` reports for unrepresentable or
  altered data (see [Loss reports](../../rulesets.md#loss-reports) and
  [export loss reporting](export-loss-reporting.md#current-behavior)).

The plugin reference owns the current [Tap Tap Revenge loss inventory](../../rulesets.md#tap-tap-revenge).

## Options

- Guarantee preservation of unsupported fields, refusing conversions that cannot honour it
- Permit lossy conversion with informal warnings
- Structured loss reports, with an empty report required for a same-format round trip

The third option is directly testable: a same-format round trip yielding a non-empty loss report
(or failing a field-equality check with an empty report) can fail CI.

## Evidence and open questions

- **Observed / inferred:** silent drops in ArrowVortex and Tempora are **observed**; structured
  loss reports as the remedy are **inferred**.
- **Unresolved:** whether EOF's raw-passthrough approach generalises beyond `.mid` to text formats
  (`.sm`, `.ssc`, `.osu`, `.qua`, `.chart`, `.mc`), and what exact same-format round-trip
  guarantees future adapters should enforce. See [format interoperability](../formats/interoperability.md).
