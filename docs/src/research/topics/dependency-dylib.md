---
type: Evaluation
title: Development-linking evaluation
description: Development link-speed trade-offs, static-release constraints and the limits of synthetic-stack measurements.
tags: [evaluation, build, compile-times]
status: draft
sources:
  - id: bevy-dylib
    resource: https://docs.rs/bevy_dylib/latest/bevy_dylib/
    title: bevy_dylib
  - id: rust-34909
    resource: https://github.com/rust-lang/rust/issues/34909
    title: rust-lang/rust#34909
---

# Development-linking evaluation

The experiment evaluated a development-time Rust `dylib` facade, following the
`bevy_dylib` pattern.[^bevy-dylib] It concerns incremental linking, not runtime plugins or a
portable release ABI. [Packaging](../../packaging.md#what-a-package-holds)
owns the development/release boundary; manifests own the selected profiles.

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

Later, [reducing development debug information](https://github.com/cN3rd/charter/commit/319d288c59224c99afe1635b271bbee0fe6e8554)
was measured on the actual workspace: the dev binary went from 1.6 GB to 470 MB and a rebuild
after touching `charter-app` from about 8 s to 2 s. That result supports the debug-information
change; it does not isolate the facade's contribution or replace the synthetic comparison above.

## Overlapping-wrapper experiment

Splitting Charter's overlapping transitive dependencies across two Rust `dylib` wrappers
produced 22 compiler errors, consistent with Rust's diamond-dependency limitation
(`rust-lang/rust#34909`).[^rust-34909] That result constrains the tested dependency graph; it
does not prove disjoint Rust dylibs impossible.

## Limits

The facade's isolated benefit on the actual workspace with reduced debug information has
not been measured. The synthetic comparison covers Linux, `rust-lld` and GNU `bfd`, with
`glow` rather than `wgpu`; it does not establish Windows MSVC, macOS, `cargo test` or
Cranelift results. Hardware and a reproducible synthetic fixture were not recorded here.

[^bevy-dylib]: [bevy_dylib documentation](https://docs.rs/bevy_dylib/latest/bevy_dylib/)
[^rust-34909]: [rust-lang/rust#34909](https://github.com/rust-lang/rust/issues/34909)
