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

## Shipping constraint

Charter has enabled AAC decoding by default, but that is not a legal determination or a reason
to treat the question as settled. `symphonia` makes decoder selection a build-time feature
choice. This record supplies no legal clearance for shipped decoder defaults; legal guidance
would be needed before treating them as cleared. See [Audio and playback](../../audio.md).
