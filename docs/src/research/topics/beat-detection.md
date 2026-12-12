---
type: Design Topic
title: Beat detection
description: Automatic BPM and offset detection, the GPL licensing wall on traditional DSP trackers, and Charter's subprocess tracker plus Rust tempo-map solver.
tags: [topic, stack, dsp, audio, open]
status: draft
---

# Beat detection

How should Charter detect song beats, BPM and initial offset without violating its permissive
licence?

## Prior art and the licensing wall

Automatic BPM and offset detection appears in [ArrowVortex](../editors/arrowvortex.md) and
[Quaver](../editors/quaver.md). ArrowVortex's implementation is measurable prior art: it uses
**aubio's `complex` onset detector (256 window, 1024 buffer)**, searches candidates from 89 to
205 BPM, and its source comments report the **correct BPM within the top three across 300 test
cases**.

The survey recorded these licensing and integration constraints:

- **aubio** is GPL-3.0 (`aubio-rs` MIT bindings do not change the underlying library licence and
  carry a reported 3+ year maintenance gap).
- **`bliss-audio`** is GPL-3.0 and targets playlist similarity rather than beat grids.
- **`essentia`** is AGPL or commercial.
- **`madmom`** is Python.

No maintained, permissively licensed, pure-Rust beat tracker existed in the surveyed set (see
[licensing](../constraints/licensing.md)).

## Current Charter behavior

Rather than linking a GPL library or embedding an in-process ML runtime, Charter separates
in-process Rust onset/tempo fitting from optional external tracker executables (see
[Automatic timing](../../autotiming.md), [Mapperatorinator](../../mapperatorinator.md),
[Audio and playback](../../audio.md) and [Packaging](../../packaging.md)):

1. **Beat This! (`beatthis-cli`) + Rust tempo-map fitter:** `beatthis-cli` outputs beat
   timestamps; Charter refines them against its pure-Rust onset detector (`charter-audio`) and
   fits constant-tempo segments via `charter-autotiming`.
2. **Mapperatorinator (`timingator-cli`):** runs its own super-timing generator and emits timing
   points directly, which Charter imports without running `charter-autotiming`'s tempo fitter.

Both executables and their model weights are optional, user-consented runtime downloads rather
than linked workspace dependencies (for weight licensing caveats and process-boundary notes, see
[licensing](../constraints/licensing.md); for download and checksum verification rules, see
[Packaging](../../packaging.md)).

## Remaining alternatives and open questions

- **Zero-download built-in fallback:** a pure-Rust autocorrelation / spectral-flux tempo estimator
  that needs no external binary or model download has not been built or benchmarked. The original
  proposed spike (measure against a labelled corpus targeting correct BPM modulo octave and offset
  within roughly +/-10 ms) remains unrun.
- **Ambiguous candidates:** ArrowVortex's top-three figure shows that even mature detectors do not
  always yield one undisputed answer (octave/half-time/offset ambiguity); see
  [suggestion UI](suggestion-ui.md).

Grade: library licence elimination is **observed**; built-in pure-Rust tempo-estimation accuracy
remains **untested**.
