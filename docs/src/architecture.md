---
type: Concept
title: Architecture and ownership
description: Dependency direction, validation boundaries and the path from an editor action to host I/O.
status: stable
---

# Architecture and ownership

<a id="project-overview"></a>

Charter separates a game-neutral document, reversible edits, a headless application model,
drawing and host services. This chapter is the map; the linked references describe each
contract.

## Dependency direction

The main dependency chain is:

```text
primitives -> document -> plugin -> editor -> session -> UI -> app
```

An arrow means the crate on the right may depend on the one on the left. This is not a complete
dependency graph: audio, automatic timing, the timing window and style have supporting edges.
`.github/check-layers.py`, run by `just layers-check` and `just ci`, defines and checks the
allowed production dependencies, including optional, build and target-specific dependencies.
It excludes dev-dependencies so tests can reuse real plugin fixtures.

New workspace members need an explicit classification in that check. Members under `plugins/`
may depend only on `charter-document` and `charter-plugin`; `charter-app` may compose every
member. Other new members need an entry in the allowed-dependency table.

| Layer | Responsibility |
|---|---|
| `charter-primitives` | Exact six-place decimals, decimal errors and validated-string representation; no chart or editor vocabulary. |
| `charter-document` | The [document model and format](format.md), domain predicates, validation, identifiers, grid, sections and tick/time conversion. |
| `charter-plugin` and `plugins/` | The [public ruleset contract](rulesets.md) and game-specific implementations. Plugins depend on document/plugin types, not the editor or view. |
| `charter-editor` | [Editing and history](editing.md), cursor/selection, file-flow decisions and other device-independent editor behavior. |
| `charter-session` | The [headless application model](session.md): the open song, settings, activities, playback state and pending host work. |
| `charter-audio` | [Decoding and DSP results](audio.md), with `symphonia-wrap` as its decoder facade; no output device. |
| `charter-autotiming` | Fits a tempo map to beats and onsets; the [automatic-timing](autotiming.md) back end, not a model-inference runtime. |
| `charter-style`, `charter-timing`, `charter-ui` | Shared visual resources, the timing window, and the [view and input translation](ui.md). |
| `charter-app` | Composes plugins, session and window; serves filesystem, dialogs, playback, subprocesses, downloads and recovery requests. |

Game-specific notes, validation and file quirks belong in plugins. A core special case for one
game indicates a missing plugin capability, not a reason to invert the dependency direction.
Direct egui dependencies belong in drawing crates and the app. Inference dependencies such as
Burn and CubeCL are rejected: `beatthis-cli` and `timingator-cli` are external executables.

## The validation boundary

Chart files are untrusted. Parsing and plugin checks establish the applicable invariants
before the editor accepts a song. Units such as ticks, seconds and sample rates have distinct
types, and domain constructors reject invalid values rather than handing unchecked numbers
to downstream consumers.

`ValidDocument` owns one tree of plain document values. `DocumentView` borrows a checked whole
document and `TimingView` supplies validated timing queries; charts, objects and metadata are
otherwise ordinary references. Plugins declare their closed vocabulary with
`charter_plugin::vocabulary!`, while qualified document keys retain their spellings.

Live data, files, clipboard contents and history use the same document representation. An edit
does not maintain a second synchronized note model. The editor applies prospective changes
through a rollback guard, validates the resulting format and plugin rules, and restores the
previous document on refusal or checker panic. [Editing and history](editing.md) explains the
inverse operations and the data that must be retained for exact undo.

## Model, view and host

The application follows Model-View-Update:

1. `charter-ui::Window` borrows a session to draw and translates input into an `Action`.
2. `Session::update` applies the action. `Session::answer` accepts a host result. Each returns a
   typed `Outcome` for view-only work, such as uploading a texture.
3. The host drains `Session::take_requests()` and serves that work with real I/O.
4. Results return as typed `Answer`s. The session, rather than a worker or widget, decides
   whether a result still belongs to the current activity.

The session owns application facts: the song, settings, clipboard, analysis, playback state
and in-flight activities. The window owns drawing state: textures, editable drafts, held keys,
notefield state and open windows. The app owns the session beside the window and provides the
host services. Neither the editor nor session depends on egui.

An activity owns its identity, phase payloads, completion and cancellation. Several activities
can coexist; one exclusive mode for the whole application would lose that distinction.
Presence-only state can remain an `Option`; exclusive phases carry their own data. See
[Sessions and activities](session.md) for stale replies, question ordering and request draining,
and [UI and input](ui.md) for view-local activity and keyboard ownership.

## Where effects happen

The host implements file I/O behind a `Disk` trait so the same services can be tested with
in-memory inputs. Audio preparation publishes playable samples before optional analysis has
finished; the `Player` owns playback, not the decode job. External timing searches keep their
request identity through installation, inference and cancellation.

These are separate failure boundaries. An analysis failure need not discard playable audio.
A cancelled or superseded worker result must not alter a different song. Recovery bookkeeping
advances through an immutable plan and matching acknowledgments, not mutable access to the
song from a timer.

For changes in these areas, start with [Audio and playback](audio.md),
[Automatic timing](autotiming.md), [Sessions and activities](session.md), or
[Packaging](packaging.md). The [research library](research/index.md) records evidence and
alternatives; it is not a second specification of current behavior.
