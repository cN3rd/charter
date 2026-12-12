---
type: Overview
title: Introduction
description: Charter's scope and entry points for users, contributors and plugin authors.
tags: [guide, overview]
status: draft
---

# Introduction

Charter edits rhythm-game charts: the notes a player hits in time with a song. It serves
several games through ruleset plugins, in the same family of tools as ArrowVortex,
Moonscraper, Editor on Fire and the editors built into StepMania and osu!.

The built-in plugins cover StepMania, Tap Tap Revenge and osu!mania. Each supplies its note
types, layouts and editing rules. A native song stores its charts and shared metadata in
Charter's [JSON format](format.md); its audio and artwork are referenced files. Native editing
support and import/export support are different capabilities: see
[Games, import and export](guide/games.md) for the formats users can exchange today.

Edits are checked against the document and game's rules, and a refused edit reports why.
Tempo edits keep timing anchors fixed to the audio; a setting chooses whether notes keep
their audio time or their beat. Waveforms, spectrograms and detected onsets help align the
grid, and the timing window edits its anchors. Two external model tools can suggest timing.
Layers control note visibility and locking. Playback supports slower practice speeds with
pitch preservation, metronome clicks and note ticks. Recovery and optional snapshots protect
unsaved work. The guide explains the controls and their limits.

## Choose a starting point

| Task | Start with |
|---|---|
| Use the editor | The [user guide](guide/index.md), beginning with [Getting started](guide/getting-started.md). |
| Change the application | [Architecture and ownership](architecture.md), then the reference for the affected behavior and the [contribution policy](contributing.md). |
| Read or write a native song | The [chart format](format.md), including validation and the complete example. |
| Implement a game or an interchange format | [Ruleset plugins](rulesets.md) and [export-loss research](research/topics/export-loss-reporting.md). |
| Build or distribute Charter | [Packaging](packaging.md) and the recipes listed by `just`. |
| Understand a design choice | The owning reference chapter, then the linked [research and rationale](research/index.md). |

The reference chapters describe current contracts and identify remaining limits. Research
preserves prior art, provisional choices and recorded observations. An implemented choice is
not necessarily a settled design decision; a research proposal is not a promise that the
feature ships.
