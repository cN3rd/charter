---
type: Design Topic
title: Suggestion UI
description: Confirmation, preview and undo ergonomics when automatic analysis proposes timing or chart changes.
tags: [topic, ux, automation, open]
status: draft
---

# Suggestion UI

How should automatic analysis results (beat/BPM detection and future assistive tools) reach the
open chart — silently, with post-hoc undo, or through explicit confirmation and candidate preview?

## Observed

- **[ArrowVortex](../editors/arrowvortex.md)** analyses a selected region or the first 600
  seconds, lists BPM candidates with normalised fitness scores, and changes nothing until the user
  applies one. Its source comments note the correct BPM lands in the **top three across 300 test
  cases** — direct evidence that the #1 candidate is not always right.
- **[Quaver](../editors/quaver.md)** also ships automatic BPM and offset detection.
- **[Tempora](../editors/tempora.md)** sits at the other extreme on export: its `.osu` export
  silently rewrites timing without reporting changes.

## Current Charter behavior

Automatic timing (Beat This! and Mapperatorinator via `charter-session` and `charter-ui`) requires
explicit user confirmation before mutating the chart:

1. Missing tracker binaries/weights ask download consent first (and CPU fallback asks consent when
   GPU acceleration is unavailable).
2. When a timing map finishes (`Session::review_found_timing`, `ask_to_use_timing` in
   `crates/charter-ui/src/panels/dialogs.rs`), Charter displays a confirmation modal summarising
   the found tempo points and ending BPM (*"Use the timing found? Found {summary}. Using it
   replaces the open chart's timing; Undo brings the current timing back."*) with **Use it** and
   **Keep the current timing**.
3. Choosing **Use it** replaces the open chart's timing as one atomic undo step.
4. **Still absent:** there is no ranked multi-candidate picker (ArrowVortex-style top-N BPM list),
   no visual overlay previewing candidate anchors on the waveform/timing window before accepting,
   and no partial-region analysis.

See [Auto-timing](../../autotiming.md) and
[finding timing automatically](../../guide/timing.md#finding-timing-automatically).

## Remaining options and open questions

- Ranked candidate list (e.g. half-time / double-time / alternative tempo-map candidates) rather
  than a single accept/reject result
- Visual overlay preview on the timing window before committing
- Partial-region re-analysis instead of whole-track replacement
- Whether the same confirmation pattern applies to future assistive features (stream generation,
  difficulty estimation, snap-to-transient), and whether applied results keep machine-generated
  provenance metadata

## Evidence

ArrowVortex's candidate UI and 300-case top-three figure are **observed**, providing unusually
direct evidence for the **inferred** rule "do not silently apply suggestions".

Related: [beat detection](beat-detection.md) produces timing candidates;
[export loss reporting](export-loss-reporting.md) addresses the analogous consent/visibility
question on export.
