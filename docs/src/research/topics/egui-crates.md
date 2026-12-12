---
type: Design Topic
title: egui crates
description: Ecosystem crates around egui 0.36, lockstep upgrade lag, built-in capabilities, adopted dependencies and gaps Charter builds itself.
tags: [topic, stack, gui, dependencies, open]
status: draft
sources:
  - id: crates-io
    resource: https://crates.io/api/v1/crates
    title: crates.io API, versions, dependencies and downloads read on 2026-09-25
  - id: egui-changelog
    resource: https://github.com/emilk/egui/blob/main/CHANGELOG.md
    title: egui changelog
  - id: egui-wiki-crates
    resource: https://github.com/emilk/egui/wiki/3rd-party-egui-crates
    title: egui wiki, 3rd party egui crates
  - id: egui-mcp
    resource: https://github.com/rerun-io/kittest_inspector/tree/main/crates/egui_mcp
    title: egui_mcp README
  - id: osu-file-format
    resource: https://osu.ppy.sh/wiki/en/Client/File_formats/osu_(file_format)
    title: osu! wiki, .osu file format
---

# egui crates

Which published crates around `egui 0.36` cover Charter's UI needs, which needs `egui`/`eframe`
cover directly, and what must remain Charter's own code? Survey numbers were read from the
crates.io API on 2026-09-25.[^crates-io][^egui-wiki-crates]

## Observed

### Lockstep with egui

Each `egui` minor release breaks its public API, and a widget compiled against one minor cannot
draw into a `Ui` of another, so every `egui` crate dependency must ship for a minor before Charter
can upgrade.[^egui-changelog] Recent minors released on 2025-10-09 (`0.33`), 2026-03-26 (`0.34`),
2026-06-25 (`0.35`) and 2026-08-05 (`0.36`). Measured lag in days from each release to a crate's
first compatible release:[^crates-io]

| Crate | 0.34 | 0.35 | 0.36 |
|---|---|---|---|
| `egui_plot`, `egui_table`, `egui_commonmark` | 0 | 1 | 0 |
| `egui_tiles` | 1 | 1 | 0 |
| `egui_dnd`, `egui_flex`, `egui_inbox`, `egui_virtual_list`, `egui_material_icons` | 0 | 1 | 1 |
| `egui_dock` | 3 | 2 | 0 |
| `egui-file-dialog` | 1 | 1 | 3 |
| `egui-toast` | 0 | 13 | 3 |
| `egui_json_tree` | 1 | 2 | 10 |
| `egui-system-fonts` | 10 | 22 | 10 |
| `egui-probe` | 5 | 4 | 21 |
| `egui-notify` | 1 | skipped | 30 |
| `egui-phosphor` | 4 | 27 | 36 |
| `egui-palette` | first release | 30 | none after 51 |

Fastest maintainers in the snapshot were emilk (`egui_plot`), Rerun (`egui_tiles`, `egui_table`)
and lucasmerlin's `hello_egui` crates (author of `egui`'s `Modal`, `Popup` and inspection
protocol). At the 2026-09-25 snapshot, `egui-keybind` and `puffin_egui` had no release past
`0.33`, `catppuccin-egui` and `egui-modal` none past `0.30`, and `egui_hotkey` none past `0.19`.

### Built into egui and eframe 0.36

| Need | Built in |
|---|---|
| Dialogs (new song, export, detection, preferences) | `egui::Modal`, blocking input to the rest of the window |
| Rebindable keys shown in menus | `KeyboardShortcut` (serialises with `serde`, formats per platform); `InputState::consume_shortcut`; `Button::shortcut_text` |
| Undo inside a form or text field | `egui::util::undoer::Undoer` (snapshots after 1 s idle) |
| Long uniform lists (problems, timing events) | `ScrollArea::show_rows`, `egui_extras::TableBuilder` |
| Recent songs, window/panel sizes, keymap | `eframe`'s `persistence` feature and `App::save` |
| Song banners and jackets | `egui_extras` image loaders |
| Extra fonts | `FontDefinitions`, `Context::add_font` |
| Raw GPU drawing in a `Ui` (if `Painter` falls short for waveform) | `egui_wgpu::CallbackTrait` |
| Profiling | `egui` calls the `profiling` crate (Tracy or puffin backend chosen by app) |
| Rendering in tests | `egui_kittest` `wgpu` renders in memory (its `snapshot` feature compares crate-local PNGs, which Charter avoids to keep tests sans-io) |
| Driving the running editor from an agent | `eframe`'s `inspection` feature serves `egui_inspection` on `127.0.0.1:5719` when started with `EGUI_INSPECTION=1` (off otherwise) |

`egui`'s default fonts are Ubuntu Light, Hack and two emoji fonts, with no CJK glyphs; `.osu`
files carry both romanised `Title` and `TitleUnicode`,[^osu-file-format] so non-Latin titles are
expected input.

### Candidate crates surveyed

| Need | Crate | Surveyed fit |
|---|---|---|
| Open/save dialogs | `rfd 0.17.2` | Native dialogs (XDG portal on Linux by default); no `egui` lockstep; unreachable from `egui_kittest` |
| | `egui-file-dialog 0.15.0` | Drawn in `egui` with keyboard nav, filters, pinned folders; virtual FS supports diskless testing |
| Icons (transport, snap, metronome, record) | `egui-phosphor 0.14.0` | Phosphor icons as fallback font, with `subset` feature to bundle only used icons |
| | `egui_material_icons 0.8.0` | Material icons (`hello_egui`) |
| CJK song titles | `egui-system-fonts 0.36.0` | Adds locale-selected system fallback fonts; 2,300 downloads in 90 days |
| | `fontdb 0.24.0` | No `egui` dependency; locates installed fonts whose bytes feed `Context::add_font` |
| Command palette | `egui-palette 0.6.0` | Modal palette with `nucleo-matcher` fuzzy filter and keyboard nav (still on `egui 0.35`) |
| Read-only plugin `ext` viewer | `egui_json_tree 0.17.0` | Collapsible JSON with search/highlighting over `serde_json` |
| Detection candidates / onset curves ([suggestion UI](suggestion-ui.md)) | `egui_plot 0.37.0` | Line, bar and point plots with pan and zoom |
| Side-by-side charts | `egui_tiles 0.17.1` | Drag-rearranged rows, columns, grids and tabs |
| | `egui_dock 0.21.1` | Tabs and binary splits with tear-off windows and close buttons |
| Large tables beyond `TableBuilder` | `egui_table 0.10.0` | Sticky headers/columns, millions of rows, variable row heights |
| Background worker to UI channel | `egui_inbox 0.13.0` | Repaints UI on message arrival (README recommends `std::sync::mpsc` above thousands of messages/frame) |
| Short-lived notifications | `egui-notify 0.23.0`, `egui-toast 0.22.0` | Timed toasts |
| Settings editor | `egui-probe 0.13.0` | Derives settings UI from struct |
| Agent checks on running editor | `egui_mcp 0.2.0` | MCP server over `egui_inspection`[^egui-mcp] (AccessKit tree, click/type/keys/screenshots); installed via `cargo install`, not a crate dependency |

<a id="nothing-published"></a>

### Survey gaps

The 2026-09-25 survey did not identify a ready-to-use rhythm-game notefield or a suitable audio
timeline, transport, waveform or spectrogram widget. Searches for `egui` with timeline, waveform,
spectrogram, piano roll, scrubber or ruler turned up
animation timelines, `audio-visualizer` (PNG/SVG or standalone debugging window), and
`egui-scrubber` (stuck on `egui 0.29`, 13 downloads in 90 days). These stay Charter's own code;
[waveform rendering](waveform-rendering.md) leaves open whether they use `Painter` or a `wgpu`
callback.

The same survey did not find scoped rebindable shortcuts with conflict detection
([shortcuts](shortcuts.md)); `egui-keybind` offered a single shortcut-capture widget and targeted
`egui 0.33` in that snapshot.

### Outside egui

- **`undo` 0.52.0:** command pattern with merging, checkpoints, stack (`Record`) and tree
  (`History`). `Record::edit` keeps an edit on the stack regardless of what applying it returned
  (and `undo`/`redo` advance similarly), which fits infallible edits but not Charter's validated
  document/plugin edits (see [undo model](undo-model.md)).
- **`nucleo-matcher` 0.3.1:** Helix editor's fuzzy matcher (backing `egui-palette`). MPL-2.0, the
  same weak file-level copyleft as `symphonia` (see [licensing](../constraints/licensing.md)).
- **`keybinds` 0.2.0:** parses key sequences (`Ctrl+x Ctrl+s`) via `serde` and dispatches actions;
  integrates with `winit` and `iced`, not `egui`, so `egui` key events would need translation.
- **`gilrs` 0.11.2** and **`midir` 0.11.0:** gamepad and MIDI input if
  [live recording](live-recording.md) expands beyond the keyboard.

## Current Charter behavior

Verified in root `Cargo.toml` and `crates/charter-{ui,style,timing,app}`:

- **Adopted:** `egui` / `eframe` / `egui-winit` / `egui_kittest` `0.36`, `eframe` `persistence`
  for settings, `rfd 0.17` for native file dialogs (owned by `charter-app` when `charter-session`
  requests one), `egui-phosphor 0.14` for icons, `image 0.25` (`png`, `jpeg`) for artwork, and
  `system-fonts 0.1` for CJK fallback fonts installed directly into `egui` (instead of
  `egui-system-fonts` or `fontdb`).
- **Built by Charter:** validated undo history, scrolling notefield, waveform, tiled spectrogram,
  overview minimap, timing workstation, and fixed shortcut dispatch with keyboard ownership across
  text fields, modals and the timing window.
- **Not enabled today:** `eframe`'s `inspection` feature is off (`EGUI_INSPECTION=1` alone does
  not start an inspection server), and none of `egui_json_tree`, `egui_plot`, `egui_tiles`,
  `egui-palette`, `nucleo-matcher` or `keybinds` are dependencies.

## Open questions

- **Lockstep risk:** one slow crate blocks `egui` upgrades (`egui-phosphor` lagged 27 and 36 days
  across two minors; `egui-palette` had no `0.36` release after 51 days). Options are sticking to
  fast-tracking crates, holding `egui` back, or vendoring small crates in `third-party/`.
- **Native vs in-egui file dialogs:** keeping `rfd` (native OS dialogs / XDG portal) versus an
  in-egui dialog testable under `egui_kittest`.
- **Future UI crates:** whether `egui_json_tree` (`ext` viewer), `egui_plot` (candidate/onset
  visualisation), `egui_tiles` (multi-view layout), `nucleo-matcher` (command palette), or
  `keybinds` (text-configured key sequences) earn their dependency weight.

## Evidence

Release dates, `egui` requirements and 90-day downloads are **measured** from crates.io on
2026-09-25. Built-ins are **observed** in `egui 0.36.2`. Unadopted crate capabilities come from
their READMEs (**asserted**); fit to Charter is **inferred**.

Related: [GUI framework](gui-framework.md), [performance targets](performance-targets.md),
[UI](../../ui.md).

[^crates-io]: [crates.io API (2026-09-25 snapshot)](https://crates.io/api/v1/crates)
[^egui-changelog]: [egui changelog](https://github.com/emilk/egui/blob/main/CHANGELOG.md)
[^egui-wiki-crates]: [egui wiki, 3rd party egui crates](https://github.com/emilk/egui/wiki/3rd-party-egui-crates)
[^egui-mcp]: [egui_mcp README](https://github.com/rerun-io/kittest_inspector/tree/main/crates/egui_mcp)
[^osu-file-format]: [osu! wiki, .osu file format](https://osu.ppy.sh/wiki/en/Client/File_formats/osu_(file_format))
