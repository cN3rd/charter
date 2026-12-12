---
type: Constraint
title: Codec patents
description: Recorded non-reviewed patent posture affecting audio codec feature defaults.
tags: [constraints, legal, audio]
status: draft
---

# Codec patents

> Recorded research notes only — **not legally reviewed or determined**.

## Recorded posture

- **AAC** is recorded as patent-encumbered in some jurisdictions.
- **MP3** patents are recorded as largely expired.

A spike to obtain an actual legal determination on codec defaults and patent posture was
identified and has never been run.

## Current Charter implementation vs open question

`symphonia` selects decoders per Cargo feature rather than via separate crates, so enabling or
disabling a codec is a feature-flag choice in root `Cargo.toml` (inherited by
`third-party/symphonia-wrap`).

Charter's current `symphonia` feature set **enables AAC decoding by default** alongside MP3 and
royalty-free formats, leaving the patent question above unresolved. See
[codec support](../topics/codec-support.md) and [Audio and playback](../../audio.md).
