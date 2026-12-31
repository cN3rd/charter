# Product

<!-- impeccable:product-schema 1 -->

> Written during `/impeccable init` while the owner was unavailable. Facts marked *(inferred)*
> come from the repository, not from an interview; confirm or correct them.

## Platform

web

Charter itself is a native desktop app (Rust, egui, winit) for 64-bit Windows and Linux. The
`web` value covers the HTML/CSS design canvas used to explore the redesign; every design must
remain drawable with egui's painter and widgets.

## Stack

Product: Rust workspace, egui UI (`crates/charter-ui`, `crates/charter-timing`, shared look in
`crates/charter-style`). Design canvas: delegated, static HTML/CSS under `design/`, no build
step, because the canvas is a reference for an egui port rather than shipping code.

## Users

*(inferred)* Hobbyist rhythm-game chart authors, the Tap Tap Revenge community first, then
StepMania and osu!mania charters. They work for hours at a time, mostly keyboard-driven, with
the song playing, comparing notes against the waveform and the beat grid.

## Product Purpose

A versatile rhythm-game charting program "aimed at making charting as easy and fun as
possible" (README). Success: an author goes from audio to a correctly timed, playable chart for
their game without fighting the tool, and keeps a lossless editable original.

## Positioning

- One editor for many games; game rules live in ruleset plugins, never in the core.
- Modeless entry in the ArrowVortex tradition: move, place and select without switching tools.
- A time-based notefield: ruler, timing, lanes and audio share one axis where equal distances
  mean equal seconds.
- Local automatic timing (Beat This!, Mapperatorinator) that suggests, previews and asks; audio
  is never uploaded.
- The Charter `.json` song is the editable original; game exports report their losses.

## Operating Context

Placing notes with number keys on a moving cursor or live during playback; timing work in a
separate waveform timing window with anchors; layers per instrument or idea; listening at
reduced speed with metronome and note ticks; import/export to `.ttr2_track`, Editor on Fire
MIDI, osu! timing. See `docs/src/guide/`.

## Capabilities and Constraints

- Window anatomy today: menu bar, toolbar/transport, foldable song panel (Song, Charts, Layers,
  Timing, Markers, Chart settings, Samples), notefield (ruler, timing column, audio strip,
  lanes), minimap, status bar; plus timing window, settings, dialogs, welcome screen.
- Game-owned note kinds and colours carry meaning; a layer colour must not replace them.
- Narrow windows surrender secondary controls and audio-strip width before lanes.
- No reliance on drag-and-drop (Wayland file drops do not arrive).
- Read-only songs (missing plugin) stay viewable but not editable, and must look it.
- Undecided: whether the redesign changes layout/information architecture or only the visual
  language; light theme support.

## Brand Commitments

Name "Charter" (lowercase "charter" in some UI copy); logo at `docs/src/guide/images/charter.svg`.
The working surface stays dark to keep bright note shapes legible during long sessions
(`docs/src/ui.md`), unless the owner says otherwise.

## Evidence on Hand

Screenshots in `docs/src/guide/images/`, a demo song bundled with the app. No testimonials,
user counts or benchmarks; do not invent them.

## Product Principles

1. Note placement is the focus on every screen: the lanes take the space, and the song panel
   stays available but collapsible, its width going to the lanes (owner, 2026-12-22).
2. Never make the author switch modes to keep working.
3. Game meaning comes from the plugin; the UI never guesses game rules.
4. Show what will change before it changes (previews, refusals with reasons, loss reports).
5. Keyboard first, mouse welcome.

## Accessibility & Inclusion

State never by colour or hover alone (off controls, locked layers, selected anchors need
shapes). Stateful controls expose their state by name to assistive technology; failure messages
are announced without moving the canvas. Font fallbacks for song titles in any script.
