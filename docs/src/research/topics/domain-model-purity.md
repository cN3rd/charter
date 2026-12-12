---
type: Design Topic
title: Domain model purity
description: Which editing state stays outside the chart document versus what persists inside it.
tags: [topic, data-model, architecture, open]
status: draft
---

# Domain model purity

Should transient editor state (selection, highlight, cursor) live on domain objects or strictly
outside the chart model?

## Observed

- [Editor on Fire](../editors/editor-on-fire.md) mixes highlight and sort flags directly into note
  state.
- [Moonscraper](../editors/moonscraper.md) keeps view state adjacent rather than embedded: its
  `CommandStack` stores camera and selection **snapshots alongside** edit commands rather than
  mutating chart objects.

## Current Charter behavior

Charter separates transient editor state from persisted authoring organisation:

- **Outside `charter-document`:** selection, hover/highlight, cursor position, undo history and UI
  drafts live in `charter-editor`, `charter-session` and `charter-ui`.
- **Persisted on `Chart` (intentional exception):** chart layers (`Layer`: name, colour,
  visibility and lock state) live inside `charter-document` because authors expect layer
  organisation to reopen with the song and participate in undo and unsaved-state tracking.

See [Chart format](../../format.md) and [Layers](../../layers.md).

## Options and open questions

- Domain objects carry no transient editor state; selection references notes by coordinate or
  identity (current direction; see [selection and transforms](selection-and-transforms.md) and
  [undo model](undo-model.md))
- Domain objects carry transient editor state for convenience
- Editor state references domain objects through stable object IDs (not currently used — Charter
  currently addresses notes by `{ tick, lane, kind }`)

**Evidence:** earlier research stated "do not use the domain model to store editor UI state" as a
rule (**inferred** principle; no EOF failure attributable solely to highlight/sort flags is
recorded). The remaining question is whether stable object IDs become necessary as multi-object
and plugin-gesture features grow.
