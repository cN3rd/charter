---
type: Format
title: .mid
description: MIDI chart conventions in guitar-family editors and Editor on Fire's Tap Tap Revenge export path.
tags: [format, midi, guitar-hero, ttr]
status: draft
---

# .mid

Standard MIDI files provide both a preservation precedent and an authoring path for a
supported game:

1. **Guitar-family passthrough precedent:**
   [Editor on Fire](https://github.com/raynebc/editor-on-fire) retains unknown MIDI tracks and
   writes them back on export so unrecognised tracks survive. This is a preservation technique,
   not evidence that every format admits lossless conversion; see
   [interoperability](interoperability.md) and the [loss-report contract](../../rulesets.md#loss-reports).
2. **Tap Tap Revenge authoring workflow:** Editor on Fire's `PART GUITAR` track layout is also
   used to author Tap Tap Revenge and Tap Tap Reloaded charts. See
   [`.ttr2_track`](ttr2_track.md#eof-midi) for the note-number mappings and
   [Ruleset plugins](../../rulesets.md) for Charter's current adapter support.
