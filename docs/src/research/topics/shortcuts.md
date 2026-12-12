---
type: Design Topic
title: Shortcuts
description: Cross-editor default-binding consensus, Charter's current fixed shortcuts, and open questions on rebinding and scoping.
tags: [topic, ux, input, open]
status: draft
---

# Shortcuts

Which default bindings align with existing charting muscle memory, and how should custom
rebinding, context scoping and discoverability work?

## Observed

- **All four major tools ship customisable shortcuts:** [ArrowVortex](../editors/arrowvortex.md),
  [StepMania](../editors/stepmania.md) (`EditMode_Keymaps.ini`), [Quaver](../editors/quaver.md)
  and [osu!](../editors/osu.md).
- StepMania's documentation warns that its own mapping is complex, with `Alt` and `Shift` heavily
  overloaded and digits breaking down above ten columns.
- [Tempora](../editors/tempora.md) packs dense meaning into pointer/wheel modifiers (plain,
  `Ctrl`, `Shift`, `Alt` drag; `Ctrl`, `Shift+Ctrl`, `Alt` wheel) — fast once learned, invisible
  until discovered.

## Default bindings across six editors

Read from each tool's shipped default table in source: ArrowVortex
`bin/settings/shortcuts.txt` (uvcat7 fork), StepMania 5 `src/ScreenEdit.cpp`, Moonscraper
`Assets/Database/DefaultControls.json`, Editor on Fire `bin/keys.txt`, osu!lazer
`GlobalActionContainer.cs` and osu-framework `GameHost.cs`, and Quaver `EditorInputConfig.cs`.
All entries are **observed** unless noted.

| Action | Consensus | Outliers |
|---|---|---|
| Play and pause | `Space`, in all six | StepMania also `Ctrl+P`; osu! `C` |
| Undo | `Ctrl+Z`, five of six | StepMania `Ctrl+U` |
| Redo | `Ctrl+Y` and `Ctrl+Shift+Z`, both bound in osu!lazer | EOF `Ctrl+R`; StepMania none |
| Select all, delete | `Ctrl+A`; `Delete` | StepMania has no select all; Quaver adds `Backspace` |
| Cut, copy, paste | `Ctrl+X`, `C`, `V`, five of six | ArrowVortex `Ctrl+Shift+V` pastes without replacing |
| Lane keys | `1` to `9` and `0`: ArrowVortex, StepMania, Quaver | osu!lazer places with the mouse only |
| Mine | `Shift`+digit in ArrowVortex | Quaver `Alt`+digit swaps type |
| Cursor by snap, by measure | `Up` and `Down`; `Page Up` and `Page Down` | osu! seeks with `Left` and `Right` |
| Snap | `Left` and `Right` in ArrowVortex | osu! `Ctrl`+wheel; EOF comma and period |
| Zoom | `Ctrl`+wheel and numpad `+`/`-` in ArrowVortex | Quaver `Page Up` and `Page Down` |
| Start and end | `Home` and `End`: ArrowVortex, StepMania, Quaver | EOF `Ctrl+Home`; osu! `Z` and `V` |
| Next and previous section | `Alt+Up` and `Alt+Down` in Moonscraper | Quaver `Ctrl+Left`/`Right`; osu! `Alt+Left`/`Right` for bookmarks |
| Bookmark | `Ctrl+B` in osu! and Quaver | EOF `Ctrl`+numpad |
| BPM at cursor | `F7` and `F8` lower/raise in StepMania | ArrowVortex `Ctrl+Alt+Q` opens dialog |
| Playback rate | `Shift+Left` and `Right` in ArrowVortex | osu!stable `Ctrl+Up`/`Down`; Quaver `+` and `-` |
| Metronome, note ticks | `F3` and `F4` in ArrowVortex | Moonscraper `M` and `N`; Quaver `Ctrl+9` and `Ctrl+8` |
| New, open, save, save as | `Ctrl+N`, `O`, `S`, `Shift+S` (all four only in Moonscraper) | `Ctrl+S` in all six |
| Shortcut list | `F1`: ArrowVortex, StepMania, EOF | |

No surveyed tool binds `Ctrl+,` to settings; Charter borrows it from desktop convention
(**inferred**). `Ctrl+Up`/`Down` differs across every tool that binds it; Charter uses it to
move the selection by one snap.

## Current Charter behavior

Charter binds the cross-editor consensus where one exists (such as `Space`, `Ctrl+Z`,
`Ctrl+X/C/V`, `1`–`0`) and follows ArrowVortex's conventions where VSRG editors split (`Left`/`Right`
for snap, `Shift`+digit for mines, `Shift+Left`/`Right` for playback rate, `F3`/`F4` for metronome
and note ticks). The complete current keybinding tables live in
[Shortcuts](../../guide/shortcuts.md) (see also [UI](../../ui.md)).

**Bindings are currently fixed in code** — user rebinding, presets and conflict checking are not
implemented.

## Open questions

- **Scoping:** global bindings versus per-context scopes (notefield, timing window, live record,
  dialog). Context scoping reuses scarce keys at the cost of context-dependent behaviour.
- **Lane bindings:** generated per ruleset or configured per layout (see
  [wide layouts](wide-layouts.md)).
- **Conflict handling:** detecting and rejecting modifier-shadow collisions.
- **Discoverability:** whether a command palette or action search is needed alongside `F1` help
  and menus.
- **Presets, import and export.**

## Evidence

Customisability across the four major tools is **observed**. Earlier research proposed a complete
named-action keymap engine with scoped resolution, conflict detection, generated lane bindings,
presets and >10-lane validation (**asserted**). Inferring user expectations directly from those
four tools is **inferred** (evidence about tools, not user research).
