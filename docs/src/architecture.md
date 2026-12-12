---
type: Concept
title: Architecture and ownership
description: Dependency direction, validation boundaries and the division between model, view and host.
status: stable
---

# Architecture and ownership

<a id="project-overview"></a>

Charter keeps the chart document, reversible editing, application decisions, drawing and host
services separate. The point of the separation is that a ruleset can be implemented without
depending on the editor, and an edit can be checked without a window or an output device.

## Dependency direction

The main route through the workspace is:

```text
primitives -> document -> plugin -> editor -> session -> UI -> app
```

For each arrow, the crate on the right may depend on the one on the left, not the reverse.
Audio, automatic timing, the timing window and style have supporting roles rather than
positions in a single chain. The enforced production edges, including optional and
target-specific dependencies, live in
`.github/check-layers.py` (`just layers-check`); dev-dependencies are excluded so tests can
reuse real plugin fixtures. A new workspace member needs an explicit classification there.

Game-specific validation, note rules and file quirks belong in `plugins/`, which depend on the
document and public plugin contract, not the editor or view. If one game needs a core special
case, extend the plugin surface instead. See the [format](format.md) and
[ruleset contract](rulesets.md). Egui belongs to drawing and host code; automatic-timing
inference runs in external tools rather than adding an inference runtime to the editor. See
[Automatic timing](autotiming.md) and [Packaging](packaging.md).

## The validation boundary

Chart files are untrusted. Parsing and format checks establish a usable document before
editing; plugin checks determine what the particular ruleset accepts. Distinct unit types
prevent a tick, second or sample rate from being silently exchanged for another.

Files, live edits, clipboard contents and history share the document representation; there is
no second note model to keep synchronized. An edit, including undo or redo, is accepted only
after the resulting document passes format and plugin checks. A refused edit restores the
previous document rather than exposing a partly changed song. [Editing and history](editing.md)
explains why some original data must also survive for exact undo.

## Model, view and host

The headless session owns the song, settings and concurrent activities. The window borrows
that model for drawing, keeps textures and other view-local state, and sends user actions
back to the session. The app supplies filesystem, audio-device and external-process work
requested by the session. Results come back to the activity that requested them, if it is
still current; a worker or widget does not get to install a result into a different song.
Neither the editor nor session depends on egui.

An activity owns its identity, phase-specific data, completion and cancellation. Concurrent
work cannot be represented faithfully by one application-wide mode. The session owns and orders
its questions; the view combines them with its local windows and focus state to decide modal
visibility and keyboard ownership. See [Sessions and activities](session.md) and
[UI and input](ui.md).

## Where effects happen

Host work has independent failure boundaries. Playable audio need not wait for optional
analysis; failed analysis does not discard decoded samples. A cancelled timing search must
not apply a late result. Recovery plans can advance deadlines without exposing mutable song
access to a timer. The relevant constraints are in [Audio and playback](audio.md) and
[Sessions and activities](session.md); [References and evaluations](research/index.md) holds
external format references, constraints and recorded measurements.
