---
type: Format
title: .qua
description: Quaver's YAML map format with scroll velocity, timing groups, layers and per-object keysounds.
resource: https://raw.githubusercontent.com/Quaver/Quaver.API/master/Quaver.API/Maps/Qua.cs
tags: [format, quaver]
status: draft
---

# .qua

Profiled from `Quaver.API/Maps/Qua.cs`. For current adapter availability see
[Ruleset plugins](../../rulesets.md).

## Structure

YAML-serialised map carrying metadata and assets, preview time, map IDs, mode, legacy long-note
rendering, normalised scroll velocity, initial scroll velocity, scratch key, layers, bookmarks,
custom audio samples, sound effects, timing points, slider velocities, scroll-speed factors, hit
objects, timing groups, mines and per-object keysounds.

Quaver's data model is `.qua`-first; its converters to and from other formats do not establish
full round-trip fidelity (see [format interoperability](interoperability.md)).
