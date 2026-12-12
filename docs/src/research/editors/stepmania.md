---
type: Editor Profile
title: StepMania built-in editor
description: The in-game editor (ScreenEdit.cpp) that established the 48 rows/beat model and digit-key lane mapping.
resource: https://github.com/stepmania/stepmania
tags: [editor, stepmania, prior-art]
status: draft
sources:
  - id: screenedit
    resource: https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/src/ScreenEdit.cpp
    title: ScreenEdit.cpp
  - id: keymap
    resource: https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/Docs/Mapping_keys_for_edit_mode.txt
    title: Mapping keys for edit mode
  - id: notetypes
    resource: https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/src/NoteTypes.h
    title: NoteTypes.h
---

# StepMania built-in editor

Profiled from the `stepmania/stepmania` `5_1-new` branch (`ScreenEdit.cpp`, `NoteTypes.h` and
`Docs/Mapping_keys_for_edit_mode.txt`).[^screenedit][^keymap][^notetypes] Ships inside the game on
Windows, Linux and macOS rather than as a standalone editor.

## Behaviour

Provides edit, play, record and record-paused modes, autosaving every five minutes. Places notes
by column; edits BPM, stops, delays, offset and sample timing; switches charts; supports undo;
plays or records from cursor or selection; supports custom key maps via `EditMode_Keymaps.ini`.

## Data model

Per-track rows with `ROWS_PER_BEAT = 48`. Canonical note symbols in `NoteTypes.h`: `0` empty, `1`
tap, `2` hold head, `4` roll head, `M` mine, `L` lift, `A` attack, `K` auto-keysound, `F` fake.

## Documented limitations

StepMania's own key-mapping documentation notes that edit-mode key mapping is complicated, that
the default digit mapping exposes ten columns and becomes awkward beyond ten, that rolls require
Shift, and that Alt and Shift are heavily overloaded.

Related topics: [row resolution](../topics/row-resolution.md),
[wide layouts](../topics/wide-layouts.md),
[shortcuts](../topics/shortcuts.md).

[^screenedit]: [ScreenEdit.cpp](https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/src/ScreenEdit.cpp)
[^keymap]: [Mapping keys for edit mode](https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/Docs/Mapping_keys_for_edit_mode.txt)
[^notetypes]: [NoteTypes.h](https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/src/NoteTypes.h)
