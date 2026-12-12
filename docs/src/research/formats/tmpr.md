---
type: Format
title: .tmpr
description: Tempora's sync-only project file, storing anchors as paired audio time and musical position.
tags: [format, sync, timing]
status: draft
---

# .tmpr

[Tempora](https://github.com/teamkongehund/Tempora)'s sync project file.

## Structure

Stores an audio path, time-signature points, and timing-point lines:

```text
Time;MeasurePosition;TimeSignatureUpper;TimeSignatureLower
```

The final timing-point line additionally stores `MeasuresPerSecond`.

Its design interest for Charter is that it is a pure sync artifact carrying an anchor-based
audio-to-music mapping with no note data at all; see
[Charter's anchor rationale](../../format.md#timing).
