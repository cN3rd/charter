---
type: Design Topic
title: Dependency dylib
description: Build-time shared-object facade for development link speed, current symphonia-wrap setup, and synthetic-stack link measurements.
tags: [topic, stack, build, compile-times, open, acted-on]
status: draft
sources:
  - id: bevy-dylib
    resource: https://docs.rs/bevy_dylib/latest/bevy_dylib/
    title: bevy_dylib
  - id: rust-34909
    resource: https://github.com/rust-lang/rust/issues/34909
    title: rust-lang/rust#34909
---

# Dependency dylib

Should Charter compile heavy third-party dependencies into a single development-time Rust `dylib`
facade (`bevy_dylib` pattern[^bevy-dylib]) to speed up incremental linking?

This is a **build-time development optimisation**, not a runtime plugin system. The facade is a
Rust `dylib` (not `cdylib`); call sites keep normal Rust imports, and the shared object is
toolchain-locked and incompatible with Charter's self-contained release packaging. For runtime
extensibility, see [plugins](plugins.md).

## Current repository state

Verified in root `Cargo.toml` and `third-party/symphonia-wrap/Cargo.toml` (see
[Packaging](../../packaging.md)):

- `third-party/symphonia-wrap` declares `crate-type = ["dylib", "rlib"]` and re-exports
  `symphonia` for `charter-audio`.
- `[profile.dev]` sets `debug = "line-tables-only"` for third-party dependencies to shrink link
  work, plus `opt-level = 3` overrides on audio/DSP crates so debug playback and decoding stay
  fast.
- No `dylink` feature gate exists; release builds link the `rlib` statically rather than shipping
  a shared decoder library or `libstd.so`.

## Research recommendation vs current trade-offs

Earlier research advised adopting a dylib facade only once real editor rebuilds felt slow, behind
an off-by-default `dylink` feature, with **one shared wrapper for all heavy dependencies** and
**static release/CI builds**. The static-release rule is already satisfied; the single-wrapper
ceiling still governs Charter's tested stack:

- **One wrapper on Charter's stack:** under Rust's diamond-dependency limitation
  (`rust-lang/rust#34909`),[^rust-34909] a two-wrapper experiment over Charter's overlapping
  transitive dependencies produced 22 compiler errors. While disjoint Rust dylibs are not
  categorically impossible in general, expanding Charter's facade to GUI or other overlapping
  dependencies would have to stay in one wrapper (making the `symphonia-wrap` name misleading).
- **Optional `dylink` gate:** verifying final binary linkage directly matters more than assuming
  `crate-type` dictates release linkage, though an explicit feature gate would make dev linkage
  selectable.

## Synthetic-stack measurements

Measured on Linux only (`eframe` with default `glow` renderer) against a synthetic stack, **not**
the current Charter workspace:

| Scenario | Static | Dylib |
|---|---|---|
| One-line rebuild, `rust-lld` | 636–661 ms | 313–331 ms |
| One-line rebuild, GNU `bfd` | 3.566–3.853 s | 515–535 ms |
| 7,080-line first-party addition | 1,082 ms | 808 ms |
| `cargo check` | 172 ms | 175 ms |
| Artifact size | 205 MiB binary | 0.95 MiB binary + 264 MiB `.so` |

The recorded gain is in **incremental linking**: compiling Symphonia still costs `3.0 s` once
either way. `cargo check` and `rust-analyzer` do not link the application; the experiment did
not establish a cold-build improvement.

## Open questions

- Whether measured incremental link savings on the actual Charter workspace across Linux, macOS
  and Windows justify keeping the `dylib` facade (especially now that `debug = "line-tables-only"`
  already cuts debug link time)
- Whether to rename `symphonia-wrap` if other dependencies ever join it
- Whether to gate `dylib` behind an explicit dev feature
- Keeping the `[profile.dev]` `opt-level = 3` block regardless, since it solves debug-mode audio
  crackling and decode speed independently of linking

## Evidence

Grade: **measured**, narrowly — one OS (Linux), one linker pair (`rust-lld` / GNU `bfd`), `glow`
rather than `wgpu`, and a synthetic crate rather than Charter itself (~300 ms with `rust-lld`,
characterised by the author as a second-order optimisation). Windows MSVC, macOS linkers,
`cargo test` and Cranelift were not measured.

Full caveat list: [toolchain and packaging](../constraints/toolchain-and-packaging.md).

[^bevy-dylib]: [bevy_dylib documentation](https://docs.rs/bevy_dylib/latest/bevy_dylib/)
[^rust-34909]: [rust-lang/rust#34909](https://github.com/rust-lang/rust/issues/34909)
