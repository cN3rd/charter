---
type: Format
title: .mid
description: MIDI chart conventions in guitar-family editors and Editor on Fire's Tap Tap Revenge export path.
tags: [format, midi, guitar-hero, ttr]
status: draft
---

# .mid

Standard MIDI files serve two distinct roles in Charter's research and current plugins:

1. **Guitar-family passthrough precedent:** [Editor on Fire](../editors/editor-on-fire.md) parses
   and writes `.mid` alongside `.chart` and `.sm`, retaining **unknown MIDI tracks in a raw linked
   list and writing them back on export** so unrecognised tracks survive a round trip untouched.
   Whether that pattern generalises to Charter's other target formats remains open (see
   [round-trip fidelity](../topics/round-trip-fidelity.md) and
   [guitar format support](../topics/guitar-format-support.md)).
2. **Tap Tap Revenge authoring workflow (currently supported):** Editor on Fire's `PART GUITAR`
   track layout is also used to author Tap Tap Revenge and Tap Tap Reloaded charts. Charter's
   `charter-ttr` plugin imports and exports both Editor on Fire MIDI and Tap Tap Reloaded MIDI
   conventions; see [`.ttr2_track`](ttr2_track.md#eof-midi) for the note-number mappings and
   [Ruleset plugins](../../rulesets.md) for the plugin contract.
