# Topics

One design question per page. Each separates prior-art observations, Charter's verified current
implementation (linking to the owning contract chapter), evidence grades, and choices that remain
provisional or unresolved.

## Data model

- [Row resolution](row-resolution.md) — configurable `960` ticks/beat vs 48-row and 192-tick formats
- [Musical position representation](musical-position.md) — integer ticks + decimal anchors vs float measures
- [Note type model](note-type-model.md) — shared `Kind` + namespaced plugin kinds vs per-domain models
- [Domain model purity](domain-model-purity.md) — transient editor state outside the chart vs persisted layers
- [Internal model richness](internal-model-richness.md) — minimal interpreted timing core + opaque plugin extensions
- [Sync anchors](sync-anchors.md) — native persisted anchors deriving segment tempo (decided for format v1)
- [Undo model](undo-model.md) — validated edit history restoring chart and cursor, coalescing compatible steps
- [Plugins](plugins.md) — compiled-in `RulesetPlugin` trait + subprocess external tools under Rust's ABI limits

## Scope

- [Primary format](primary-format.md) — native Charter JSON with plugin import/export adapters
- [Round-trip fidelity](round-trip-fidelity.md) — extension preservation and structured `left_out` loss reports
- [Gimmick coverage](gimmick-coverage.md) — preserving `.ssc` segments in data vs UI editing scope
- [Guitar format support](guitar-format-support.md) — open decision on Clone Hero / Rock Band `.chart` and `.mid`
- [Target audience](target-audience.md) — open decision on community prioritisation beyond current built-in plugins
- [Wide layouts](wide-layouts.md) — keyboard bindings and viewport layout above 10 lanes

## Interaction

- [Note entry](note-entry.md) — digit keys, hold-to-extend, release auto-jump, Ctrl-drag and conversions
- [Selection and transforms](selection-and-transforms.md) — marquee/predicate selection, `NoteAt`, clipboard and transforms
- [Live recording](live-recording.md) — shipped playback-time snapped lane entry vs open armed/raw-take recording workflows
- [Scroll and zoom](scroll-and-zoom.md) — time-based C-mod scrolling, minimap and open X-mod/momentum questions
- [Input latency calibration](input-latency-calibration.md) — +/-500 ms audio/input offsets and guided flash/tap dialog (decided for v1)
- [Timing nudges](timing-nudges.md) — `0.1` / `1` / `10 ms` anchor nudges and MP3 start-delay floor
- [Meter changes](meter-changes.md) — time-signature edits and downstream measure/beat/offset policies
- [Sync workstation](sync-workstation.md) — dedicated stacked-row timing window (`Time` and `Bars` layouts)
- [Shortcuts](shortcuts.md) — six-editor default-binding survey, current fixed bindings and rebinding scope
- [Suggestion UI](suggestion-ui.md) — confirmation modal before applying auto-timing vs candidate/preview UI
- [Export loss reporting](export-loss-reporting.md) — `left_out` conversion reporting vs pre-write preview
- [Performance targets](performance-targets.md) — unvalidated UX budgets vs `just performance` headless CPU runs

## Stack

- [GUI framework](gui-framework.md) — `egui`/`eframe 0.36` (`wgpu`) vs alternatives, with unrun GPU spike
- [egui crates](egui-crates.md) — 2026-09-25 ecosystem survey, lockstep upgrade lag and adopted crates
- [Audio playback](audio-playback.md) — `kira 0.12` + `symphonia-wrap` + `timestretch` and unmeasured scrubbing
- [Waveform rendering](waveform-rendering.md) — multi-resolution peak pyramid, disk cache and `Painter` vs `wgpu`
- [Spectrogram](spectrogram.md) — `rustfft` STFT and tiled GPU textures with custom LODs (decided for v1)
- [Beat detection](beat-detection.md) — GPL licensing wall on aubio vs Beat This! + Rust tempo fitter and Mapperatorinator timing points
- [Time stretch](time-stretch.md) — streaming `timestretch 0.15` `WideKeylock` (`0.1×`–`2×`) with lead calibration (decided)
- [Codec support](codec-support.md) — `symphonia 0.6` default features (AAC currently enabled) and FFmpeg export
- [ML features](ml-features.md) — external subprocess trackers, banned in-process ML crates, and stem/difficulty questions
- [Dependency dylib](dependency-dylib.md) — `symphonia-wrap` `dylib`+`rlib` dev link optimisation and caveats
