---
type: Design Topic
title: Primary format
description: Native internal JSON format with game plugin adapters versus anchoring the editor directly on one game format.
tags: [topic, scope, formats, open]
status: draft
---

# Primary format

Should Charter edit one existing game format natively and convert to the rest, or edit an internal
native format with import/export adapters per game?

## Observed

Every surveyed shipped editor anchors on one game format and converts to others:
[ArrowVortex](../editors/arrowvortex.md) is `.sm`/`.ssc`-native, [Quaver](../editors/quaver.md)
is `.qua`-first, and [Moonscraper](../editors/moonscraper.md) is `.chart`-first. None treats
multiple external formats as equally native. [OpenChart](../editors/openchart.md) states
multi-game support as a goal without established shipped parity in the surveyed sources.

## Current Charter behavior

Charter took the **native internal format + plugin adapters** path:

- Songs save natively as validated Charter JSON (`charter-document`, format version 1; see
  [Chart format](../../format.md)).
- External game formats sit behind the plugin
  [import/export adapters](../../rulesets.md#song-import-and-export). The
  [built-in rulesets](../../rulesets.md#built-in-rulesets) section records which formats each
  reads and writes.

## Options compared

- **Internal native format + exporters (current direction):** keeps game-specific rules in plugins
  and avoids forcing one game's limitations onto every other game, at the cost of maintaining
  explicit import/export conversion code and loss reports
- **`.ssc` native:** richest timing vocabulary among external formats, least lossy pivot for
  step-game workflows, still awkward for non-StepMania games
- **`.sm` native:** simpler and widely supported, lacks per-chart timing and SM5 features
- **`.osu` native:** largest active community, millisecond-based and structurally narrower
- **`.qua` native:** rich scroll-velocity model, Quaver-specific schema

## Unselected native-format proposals

The original format notes compared these encodings. JSON remains current; none of these
alternatives has been selected as a replacement.

| Alternative | For | Against |
|---|---|---|
| TOML | Named tables and sections | Verbose arrays of note objects |
| YAML | Used by `.qua` | `serde_yaml` is unmaintained |
| MessagePack | Compact binary encoding | Not human-readable or diffable |
| Header plus compact object lines | Separates metadata from notes, as `.sm` and `.chart` do | A custom grammar and parser |

Another unselected idea would move the `ruleset` declaration from the file to each chart,
allowing several rulesets in one document. That would change the current one-ruleset-per-file
contract and require a new `format_version`; it is not implemented.

## Evidence and open questions

Earlier research left primary-format priority unresolved (one document named StepMania/ITG
4-panel as an MVP target while surveying a broader multi-game scope). Adopting a native internal
format resolves the storage model while leaving **which external format adapter to ship next**
open — closely tied to [target audience](target-audience.md),
[round-trip fidelity](round-trip-fidelity.md) and
[internal model richness](internal-model-richness.md).
