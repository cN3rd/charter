---
type: Concept
title: Project overview
description: Current shape of Charter, its crate boundaries, and where each part of the editor lives.
status: stable
---

# Project overview

Charter is a rhythm-game chart editor with a game-neutral document model in `charter-document`.
The plugin contract lives in `charter-plugin`, which depends on the document, not the editor.
Each game's notes and rules live in a ruleset plugin under `plugins/`, for
StepMania, Tap Tap Revenge and osu!mania. A plugin also reads and writes its game's files, as Tap
Tap Revenge does `.ttr2_track` and Editor on Fire MIDI.

`charter-primitives` supplies exact six-place decimals, decimal errors and the validated-string
macro. It depends on no chart or editor types. `charter-document` defines the domain predicates
and typed errors for tempo, audio times, paths, namespaces and identifiers using that machinery,
and exports `Decimal` and `DecimalError`.

`just layers-check`, also part of `just ci`, checks the declared workspace dependency direction.
It includes optional, target-specific and build dependencies, but excludes dev-dependencies so
tests can reuse real plugin fixtures. Ruleset plugins depend on the document and plugin crates,
not the editor or view;
only the app composes them into the editor. Direct egui dependencies stay in drawing crates and
the app, and direct burn dependencies stay in the model crates. A new workspace crate needs an
explicit place in the check's dependency table.

The editor state is split from drawing. `charter-editor` owns songs, cursor movement, selection,
undo and redo, markers, layer edits, timing changes and automatic timing search state, playback
note placement, modes and rates, unsaved-change file flow, recent-file decisions,
import/export format choices and plans, the autosave format and each song's
file and artwork history and bytes bookkeeping.

`ValidDocument` owns one tree of plain document values. Qualified vocabulary and property keys
are `Key`s, each holding its own spelling, so the same types serve live data, undo, files, the
clipboard and plugin changes; nothing is translated between representations. Plugins declare
their own words as closed enums with `charter_plugin::vocabulary!`.

Plugins and UI borrow `DocumentView` for checked whole documents and `TimingView` for
validated timing queries, while charts, objects, metadata, markers and events are read directly as
plain references. `ValidDocument::check` validates prospective data before a commit; rejection
leaves current data unchanged.

Committed edits move the `Document` out of `ValidDocument` into the editor's rollback guard, which
applies borrowed history operations, checks the format and plugin, and restores a `ValidDocument`.
Refusal or a checker panic restores the original document before observers can access it. Undo and
redo interpret the same stored operations in opposite directions; neither clones a history
candidate. Read-only previews still copy prospective data.

A `Key` stores a spelling of up to 15 bytes inline and a longer one shared behind a reference
count, so copying one into an undo step or onto the clipboard never allocates.

Extension properties use sorted contiguous entries rather than one tree allocation per small
map. Their JSON representation remains an ordered map; nested JSON values remain owned.
Saving serializes the document tree directly. Autosave borrows the same tree and pending artwork
bytes, without an intermediate JSON tree. Current-format loading deserializes typed data after version and I-JSON checks;
only legacy migration builds a generic JSON tree.

Layers have stable editor-owned identities distinct from displayed row indices. Renaming or
reordering preserves identity; undo restores deleted identities and newly created layers never
reuse them. Active-layer and solo state follow those identities. The portable chart format still
uses layer names, so live notes need no second synchronized representation.

Layer renames keep a reversible label operation in history instead of before/after copies of
every note. Materializing an implicit assignment records only its index and old/new layer field,
so undo restores the original optional label exactly. Layer-only metadata edits use those same
field deltas and leave note payloads untouched. Structural edits that remove or otherwise change
notes still retain the data their inverse needs.

Selected-layer assignment and merging also retain label deltas. Deleting a layer retains only
removed notes. Sparse deletion, copying, paste and selected-note transformations use indexed
bulk insertions and removals, moving surviving notes in one pass rather than repeatedly shifting
the vector. Single-note entry keeps its existing undo coalescing. Resize and stretch history
retain old shapes and destination durations, preserving discarded paths without copying unrelated
properties or children.
Whole-chart timing transformations still retain exact original note data: rounding prevents
undo from safely recomputing the old ticks.

The editor follows Model–View–Update. `charter-session` is the model: its `Session` owns the
plugins, settings, the open song and pending save, file-flow continuations, playback, analysis,
timing search, artwork and clipboard contents, the message shown to the user, and the requests
waiting for the host. `Session::update(Action)` applies what the user did, and
`Session::answer(Answer)` applies what the host finished, such as an opened file,
decoded audio or a found tempo. Both return a typed `Outcome` for the little the view must do in
reply, such as uploading a spectrum texture. Nothing here depends on egui, so the session is
tested headless.

`take_requests()` is the save flush point: it synchronizes artwork, serializes the last staged
save against the latest edits, and drains host work in order. A headless caller can send `Save`
or `SaveAs` and drain requests without sending a UI frame action. Several save actions before
one drain coalesce to the last destination; another drain without new work emits no duplicate
save. `EndFrame` remains for view-input transport and artwork-preview updates, not saving.

`charter-ui` is the view. Each frame, its `Window` borrows the session to draw and turns input
into actions. It keeps only drawing state: per-song notefield state rebuilt when the session
changes songs, editable drafts, textures, held keys and which windows are open. Facts it alone
knows, like the timing window's grid, reach the session as actions too.

Concurrent work is represented by activity owners, not by an exclusive mode for the entire
session. File replacement, restoration, metadata offers, format selection, saving, export and
paste each keep their own transition data. A timing search carries its audio source and result
in the phase that uses them. Note-entry records keep a held lane's tick and audio position
together; a playing transport keeps its mode and mix snapshot together.

`Session::questions()` supplies the ordered model questions. The view combines these with its
local activities in one inventory, used both to select the modal to draw and to decide whether
lane keys are blocked. Modeless settings and help windows can remain open together. Format
selection drafts belong to a particular question identity, not to the displayed list of names.
Timing fit previews retain the timing, onsets and selection they were calculated from, and are
discarded when those inputs or the song change. Momentary mute owns its release even if the
timing window closes while the key is held.

`charter-app` is the host and owns the session beside the window. It takes the session's requests
before polling workers and after each frame, serving them with real I/O: files through a `Disk`
trait, dialogs with rfd,
audio with kira, export conversion with ffmpeg, timing searches through external
`beatthis-cli` and `timingator-cli` subprocesses (with multiplatform GitHub release installs), and
recovery writes. Every result
comes back as an `Answer` dispatched through the session, so host services are also tested
without a window. The host also drives autosave and snapshot deadlines and reports crashes.
Timing searches, audio preparation and ffmpeg installs keep the session-issued ticket with their
receivers. Their answers pair that ticket with a result specific to the job kind; an untagged
worker result cannot reach the session. Superseded answers are ignored. Timing cancellation kills
the running tracker subprocess immediately and retains the worker until the child exits.
Exports also carry tickets and run one at a time on an owned worker. The recovery host asks for
an immutable `RecoveryPlan`; planning advances deadline bookkeeping without exposing a mutable
song. Only an answer acknowledging the same song generation and revision marks a recovery write
complete.

The host's `AudioPreparation` owns decoding and analysis workers, using `charter-audio` and
`symphonia-wrap`. It gives the `Player` decoded audio as soon as it can be played, then continues
calculating spectrum and onsets. A failed analysis is distinct from complete preparation and
does not throw away playable audio. `Player` owns playback, not a decoder function or its job.
Playback rate changes speed and keeps or follows pitch without changing the chart; alternate
speed retains the normal rate it must restore.

Timing searches share the original-rate decoded `Arc<Track>` only when the preparation and
playback identities match the current file and audio-load ticket. Reopening the same path does
not reuse an earlier generation's track. If decoding has not finished, the finder can still
decode the file itself; its chosen source stays with the search through model downloading and
CPU fallback.

Menu paste requests a native clipboard read with its own ticket and captured destination. The
host reuses egui-winit's clipboard adapter, including its Wayland backend, and returns a tagged
answer. Missing text uses the last locally copied notes. A superseded reply cannot paste into
another song or cause a second paste after a manual Ctrl+V. Ordinary egui paste events remain
manual input, rather than being guessed to belong to a pending request.

Automatic timing has two external CLI trackers (published at `cN3rd/beatthis-cli` and
`cN3rd/timingator-cli`, so charter has no burn dependency). `beatthis-cli` runs the Beat This!
model on the CPU and emits beats as JSON, which `charter-autotiming` turns into a tempo map.
`timingator-cli` runs Mapperatorinator's super timing on the graphics card (or CPU) and streams
progress and osu! timing points as NDJSON. Charter can download verified multiplatform releases
for both into its data folder on demand.

The timing window lives in `charter-timing`: rows and anchors map beats to the audio, and edits are
returned as editor commands instead of bypassing the song model.
