---
type: Design Topic
title: GUI framework
description: Rust UI framework trade-offs for a 60 fps scrolling notefield and waveform, Charter's current egui/eframe stack, and unmeasured GPU limits.
tags: [topic, stack, gui, open]
status: draft
---

# GUI framework

Which Rust GUI toolkit best serves a keyboard-first, continuously animating 60 fps notefield,
waveform and spectrogram view?

## Candidates evaluated

| Framework | Model | Custom drawing | Noted drawbacks |
|---|---|---|---|
| **egui** | Immediate, rebuilt every frame, `wgpu` or `glow` | `Painter` for lines, shapes, meshes; `PaintCallback` for raw `wgpu` | Higher CPU/GPU work during continuous animation; fewer built-in styling controls |
| **iced** | Elm-style, `wgpu` or `tiny-skia` | Canvas API, caches geometry until state changes | Explicit timer ticks, redraw management, caching and state wiring |
| **Slint** | Declarative `.slint` compiled to Rust; Skia, OpenGL or software | `DrawingArea` with `RenderCallback` or raw buffers | Rust/markup boundary adds overhead for dense custom rendering |
| **GPUI** | Retained, GPU-first (used by Zed) | Direct GPU buffer output | macOS-first historically; Linux/Windows maturity and doc gaps at survey time |
| **Freya** | Dioxus-style over Skia via `rust-skia` | Skia | Experimental at survey time |
| **Dioxus / Tauri** | WebView, HTML5 canvas or WebGL | Canvas or WebGL | WebView and IPC bridge latency |
| **`winit` + `wgpu`** | Custom engine | Full control | Text layout, input routing, file dialogs and widgets become project code |

An immediate-mode UI rebuilding each frame is a plausible fit when the primary viewport animates
every frame anyway — the qualitative case for `egui`, though reasoning rather than a comparative
benchmark.

## Current Charter behavior

Charter's UI (`charter-ui`, `charter-timing`, `charter-style`) is built on **`egui` / `eframe`
`0.36`** with `eframe`'s `wgpu` renderer (see [UI](../../ui.md) and
[egui crates](egui-crates.md)). `charter-ui` draws the scrolling notefield, overview minimap,
waveform mipmaps, lazily uploaded spectrogram texture tiles, timing workstation and dialogs over
`egui::Painter` and egui textures, without a custom `wgpu` `PaintCallback` yet.

## Evidence and open questions

- **Grade: asserted** for the cross-framework comparison. The original evaluation came from reading
  documentation and API surfaces, **not** from cross-framework benchmarking (ranking egui top,
  iced runner-up, GPUI wildcard, and disqualifying WebView and raw `winit`+`wgpu`).
- **Unrun GPU spike:** dense-chart GPU presentation at 60 fps on low-end hardware — testing
  whether `egui::Painter` plus texture strips suffices or whether waveform/notefield rendering
  requires a custom `wgpu` `PaintCallback` — has still not been benchmarked. Current headless CPU
  numbers in [performance targets](performance-targets.md) do not measure GPU presentation.

Related: [waveform rendering](waveform-rendering.md), [spectrogram](spectrogram.md),
[egui crates](egui-crates.md).
