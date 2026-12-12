---
type: Decision
title: Spectrogram
description: Frequency-domain display in the notefield strip — STFT parameters, tiled GPU textures with custom LODs, and open questions.
tags: [topic, stack, rendering, audio]
status: draft
---

# Spectrogram

Should Charter ship a frequency-domain spectrogram alongside or instead of filtered waveforms, and
how should it be computed and rendered?

## Observed

- Two surveyed tools ship spectrograms: **[Quaver](../editors/quaver.md)** and
  **[Tempora](../editors/tempora.md)** (added in `v1.5.0-beta`, rendered per timing segment like
  its waveform).
- **[ArrowVortex](../editors/arrowvortex.md)** has no spectrogram, offering high- and low-pass
  filtered waveform views with an overlay for a similar goal (isolating onset frequency bands).
- Available MIT/Apache-2.0 crates: `rustfft` (FFT primitives), `realfft` (real-to-complex wrapper,
  roughly 2× faster on real audio), and `sonogram 0.7.3` (ready-made STFT spectrograms to PNG,
  greyscale or buffers).

## Current Charter behavior (decided for v1)

Charter ships a frequency-domain spectrogram as an alternative display mode to the waveform strip
in Display settings (filtered waveform views were not added; see
[Audio and playback](../../audio.md) and [UI](../../ui.md) for exact STFT parameters and tiling
details):

- **Direct `rustfft` implementation:** `charter-audio` builds log-spaced spectrogram frames
  directly on `rustfft` (already a workspace dependency) instead of pulling in `sonogram`.
- **Tiled GPU textures with custom LODs:** `charter-ui` uploads spectrogram rows lazily as GPU
  texture tiles rather than drawing per-run rectangles, maintaining max-pooled coarser LODs
  because `egui` generates mipmaps only on its OpenGL backend.

## Previously open and remaining questions

- **Settled for v1:** shipped as a core display mode built directly on `rustfft` rather than
  `sonogram`.
- **Still open:** whether side-by-side waveform + spectrogram display, filtered waveform overlays,
  or spectrogram rows inside the [sync workstation](sync-workstation.md) are worth adding, and how
  tiled texture upload behaves on low-end GPUs (see
  [performance targets](performance-targets.md)).

## Evidence and recorded measurements

Presence in Quaver and Tempora is **observed**. In a **recorded measurement from the earlier
implementation pass** on one release build, switching from per-run rectangle strips to tiled GPU
textures reduced whole-editor frame time from roughly **`1.6`–`1.9 ms`** to **`~0.6 ms`**; this
is an inherited single-machine observation, not a fresh measurement of this rewrite or a
low-end GPU guarantee (low-end GPU presentation throughput remains **unmeasured**).
