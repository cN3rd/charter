---
type: Design Topic
title: Plugins
description: How ruleset plugins and optional external tools integrate, given Rust's lack of a stable ABI.
tags: [topic, architecture, plugins, multi-game, open]
status: draft
sources:
  - id: rust-abi
    resource: https://doc.rust-lang.org/reference/abi.html
    title: Rust reference, ABI
---

# Plugins

How should game-specific rulesets and optional third-party extensions load, given Charter's rule
that nothing game-specific belongs outside `plugins/` and Rust's lack of a stable ABI?

**Evidence warning.** The prior research corpus processed here does not contain the original
plugin decision record; an earlier build-times note refers in passing to a "separately rejected
compiled-plugin decision". The analysis below is reconstructed from adjacent findings and current
workspace code, not from that missing record.

## Why dynamic loading is hard in Rust

**Rust has no stable ABI.**[^rust-abi] A native library compiled by a different `rustc` version or
different flags cannot be loaded safely across an unchecked Rust ABI boundary — the same limit
that restricts [dependency dylibs](dependency-dylib.md) to development builds, compounded by
third-party authors not sharing the host build environment.

| Mechanism | Interface boundary | Cost |
|---|---|---|
| Native `cdylib` with C ABI | C-compatible calling convention and layout; FFI still needs explicit safety contracts | Hand-written FFI surface; rich Rust types must be flattened |
| Native `dylib` with Rust ABI | No cross-toolchain ABI guarantee | Plugins must rebuild in lockstep with host |
| WASM component | Sandboxed runtime with a portable interface | Runtime dependency; host-call overhead; awkward for tight loops |
| Embedded scripting (Lua, Rhai) | Interpreter-defined host interface | Slower; second language in the stack |
| Separate subprocess | Process-isolated; avoids in-process linking (not an automatic copyleft exemption) | IPC/serialisation overhead; packaging external binaries |
| Compiled-in trait implementations | Rust type checking within the host build | External plugins require rebuilding Charter |

Note also that StepMania's ecosystem uses scripting rather than native plugins, and
[ArrowVortex](../editors/arrowvortex.md) ships customisable game styles and noteskins as **data**
rather than code.

## Current Charter behavior

Charter currently splits extensibility across two compile-time / process boundaries:

- **Ruleset plugins (compiled in):** `charter-plugin` defines `RulesetPlugin` over
  `charter-document`; built-in crates (`charter-stepmania`, `charter-ttr`, `charter-osu-mania`)
  implement that trait and are registered statically in `charter-app` (see
  [Ruleset plugins](../../rulesets.md) and [Architecture](../../architecture.md)). Nothing loads
  a `RulesetPlugin` dynamically at runtime.
- **External analysis and media tools (subprocesses):** `charter-app` invokes optional heavy or
  independently distributed tools (`beatthis-cli`, `timingator-cli`, `ffmpeg`) as separate
  user-consented executables rather than linking them in-process (see
  [Packaging](../../packaging.md) and [licensing](../constraints/licensing.md)).

## Licensing driver

Linking GPL-3.0 libraries such as **aubio** directly is incompatible with Charter's permissive
shipped binary. Running external tools as separate user-consented executables keeps heavy ML
toolchains (`beatthis-cli`, `timingator-cli`) and `ffmpeg` out of Charter's link graph, though
process separation is not by itself an automatic legal exemption from copyleft terms (see
[licensing](../constraints/licensing.md)).

## Open questions

- Whether runtime-loaded third-party ruleset plugins (C ABI, WASM, data-driven styles or
  scripting) will ever be needed, or whether compiled-in crates plus data definitions suffice
- How far `RulesetPlugin` should extend into custom UI panels, analysis passes or rendering beyond
  validation, note edits, glyphs and format adapters
- How plugin-defined extensions interact with [note type model](note-type-model.md) and
  [internal model richness](internal-model-richness.md)

Grade: the Rust ABI constraint is **observed**; the earlier compiled-plugin rejection remains
**unverified** without the missing record.

[^rust-abi]: [Rust reference, ABI](https://doc.rust-lang.org/reference/abi.html)
