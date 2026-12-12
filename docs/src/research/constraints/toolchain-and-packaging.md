---
type: Constraint
title: Toolchain and packaging
description: Hard limits on Rust MSRV, shared libraries, FFI/runtime dependencies and platform coverage.
tags: [constraints, build, packaging, platform]
status: draft
sources:
  - id: bevy-dylib
    resource: https://docs.rs/bevy_dylib/latest/bevy_dylib/
    title: bevy_dylib documentation
  - id: rust-34909
    resource: https://github.com/rust-lang/rust/issues/34909
    title: rust-lang/rust#34909, diamond dependency limitation
---

# Toolchain and packaging

## Rust compiler

The workspace pins `rust-version = "1.95"` in root `Cargo.toml` (`[workspace.package]`), and
member crate manifests set `edition = "2024"`. Rust 1.95 is required because `egui` and `eframe`
0.36.2 declare Rust 1.95 as their MSRV (Rust 1.85 introduced edition 2024, but cannot build those
dependencies or the workspace's `let`-chains).

## Rust shared libraries

- Rust `dylib` artifacts have an **unstable ABI and are toolchain-locked**. Wrapper and binary must
  share rustc version and flags; a `rustup` update invalidates the artifact.
- **Unfit for Charter's self-contained release packages.** A binary linked against a Rust `dylib`
  must distribute and locate both the wrapper shared library and a matching `libstd.so`. Direct
  execution, debugger/IDE launches, and standalone release archives fail without loader-path
  configuration, and `RUSTFLAGS="-C rpath"` embeds machine-local `rustup` paths. Bevy documents
  the same development-only caveat for `bevy_dylib`.[^bevy-dylib]
- **Single-wrapper constraint on Charter's overlapping dependency graph.** Under Rust's
  diamond-dependency limitation (`rust-lang/rust#34909`),[^rust-34909] splitting overlapping
  transitive dependencies across multiple Rust `dylib` wrappers fails to link; a two-wrapper
  experiment in this repo produced 22 errors. That does not prove disjoint Rust dylibs can never
  work, but for Charter's tested stack any shared-object dev facade must stay one wrapper.
- A `dylib` wrapper changes application linking, not dependency compilation. `cargo check` and
  `rust-analyzer` do not link the application; the recorded experiment establishes incremental
  link savings, not a cold-build improvement.
- `cargo-add-dynamic`, the cited automation tool, has been unmaintained since 2022 at `0.1.2`.

The unstable-ABI limit bounds two separate concerns: the build-time `symphonia-wrap` facade
already in this repository (see [dependency dylib](../topics/dependency-dylib.md)) and any future
native runtime plugin (see [plugins](../topics/plugins.md)), where plugin authors cannot be assumed
to share the host's compiler toolchain.

## FFI and external runtime boundaries

- Evaluated alternatives carried native build or runtime requirements: `signalsmith-stretch`
  requires FFI plus a C++ build step via `cc`, and `ort` brings ONNX Runtime's cross-platform
  runtime distribution requirements.
- Charter's current Rust workspace keeps audio decoding (`symphonia`), playback (`kira`),
  time-stretching (`timestretch`), resampling (`rubato`) and FFT (`rustfft`) in Rust crates, while
  running neural beat/timing trackers (`beatthis-cli`, `timingator-cli`) and audio transcoding
  (`ffmpeg`) as external subprocesses. `.github/check-layers.py` enforces that `burn` and `cubecl`
  do not enter the workspace; see [Packaging and runtime tools](../../packaging.md) and
  [Automatic timing](../../autotiming.md).

## Platform

- **Required targets:** Windows, macOS and Linux.
- **Wayland drag-and-drop gap:** under Linux Wayland (`WAYLAND_DISPLAY` set), `winit` does not
  currently deliver file-drop events (`rust-windowing/winit#1881`), so `charter-app` disables the
  drop hint on Wayland.
- **Unmeasured linkers:** the build-time measurements recorded in
  [dependency dylib](../topics/dependency-dylib.md) were taken on Linux; Windows MSVC and macOS
  linker behaviour remain unmeasured.
- **Historical framework survey notes:** at evaluation time, GPUI had platform-support and
  documentation gaps and Freya was experimental (see [GUI framework](../topics/gui-framework.md)).
- **External binaries in surveyed editors:** prior-art tools carry their own runtime dependencies:
  ArrowVortex needs `oggenc2.exe` for Ogg conversion, and the wider surveyed set depends on BASS,
  ffmpeg, aubio, SDL/OpenGL, MonoGame and osu-framework.

[^bevy-dylib]: [bevy_dylib documentation](https://docs.rs/bevy_dylib/latest/bevy_dylib/)
[^rust-34909]: [rust-lang/rust#34909, diamond dependency limitation](https://github.com/rust-lang/rust/issues/34909)
