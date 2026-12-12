---
type: Constraint
title: Toolchain and packaging
description: Rust shared-library ABI limits, native build costs and cross-platform distribution constraints.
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

## Rust shared libraries

Rust `dylib` artifacts have an **unstable ABI and are toolchain-locked**. Wrapper and binary
need compatible compiler versions and build settings. A release linked this way must also
distribute and locate the wrapper and matching Rust runtime libraries; a development rpath
can point into the build machine's toolchain. Bevy documents the same development-only caveat
for `bevy_dylib`.[^bevy-dylib] See [Packaging](../../packaging.md#what-a-package-holds)
for Charter's self-contained release requirement.

Overlapping dependencies also constrain wrapper composition under Rust's diamond-dependency
limitation.[^rust-34909] The [linking evaluation](../topics/dependency-dylib.md) records the
two-wrapper failure and the limits of the measured link savings.

## FFI and external runtime boundaries

- A native DSP or inference dependency can add a foreign toolchain, FFI or a separately
  distributed runtime. Those are distribution costs, not just another Cargo dependency.
- External neural timing trackers and audio transcoders avoid adding an in-process ML runtime or
  FFI build requirement to the editor. This is a packaging boundary, not a blanket legal
  exemption; see [Packaging and runtime tools](../../packaging.md),
  [Automatic timing](../../autotiming.md) and [licensing](licensing.md).

## Platform

- **Required targets:** Windows, macOS and Linux.
- A successful build does not establish identical native-window behavior. The
  [UI chapter](../../ui.md#dialogs-and-the-welcome-screen) records the Wayland file-drop limit
  and why a non-drag file workflow must remain available.

[^bevy-dylib]: [bevy_dylib documentation](https://docs.rs/bevy_dylib/latest/bevy_dylib/)
[^rust-34909]: [rust-lang/rust#34909, diamond dependency limitation](https://github.com/rust-lang/rust/issues/34909)
