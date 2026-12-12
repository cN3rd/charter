---
type: Design Note
title: Ruleset plugins
description: Why game semantics stay behind one plugin boundary and what validation, preservation and conversion require of an adapter.
tags: [plugins, rulesets, format, draft]
status: draft
---

# Ruleset plugins

A ruleset plugin teaches Charter what one game means by a chart. The document, editor and UI
must not grow special cases for a game's lanes, notes or timing: if the shared vocabulary
cannot express a game operation safely, the plugin interface needs work. Built-in rulesets
depend on the same public `charter-document` and `charter-plugin` surface available to an
independent author. The [format specification](format.md) defines the document on that
boundary; the [games guide](guide/games.md) covers the games people can use now.

## The contract

Plugins in this repository are compiled into the application. Using a Rust trait does **not**
promise a stable binary interface or runtime loading for separately built plugins. An
independent plugin author can build against the public crates without the core knowing the
game's rules, but must arrange integration with a compatible application build. The same validation and conversion
obligations apply to built-in and third-party plugins.

Plugin authors also remain responsible for third-party material they include. Supporting a
game's format does not supply rights to bundle someone else's code or assets; the
[contribution policy](contributing.md#review-and-licensing) and
[licensing research](research/constraints/licensing.md) describe Charter's constraints.

<a id="read-only-songs"></a>

## Checking songs and edits

A valid Charter document is not necessarily a song its named game can play. The ruleset must
refuse a document it cannot represent, with a reason an author can act on. If its plugin is
missing or refuses the document, Charter can show and play the song read-only rather than
guessing how to edit it. Format validation and the matching plugin both check an attempted
change before it commits; undo, redo and plugin-proposed edits cannot bypass that boundary
([editing transactions](editing.md#transactions)). A refusal leaves the song unchanged.

This makes the plugin a semantic authority, not a way to smuggle an edit past core rules.
Mirroring lane positions, for example, is structural; reversing a direction encoded in a
game-specific gesture is semantic. Today a structural mirror is checked afterward, but there
is no general hook to transform that gesture correctly. Rather than silently inventing one in
the editor, that limitation remains [open](format.md#transforms-that-need-the-plugin).

## Typed song models

A plugin may use a typed model to enforce the game's own constraints. It should reject unknown
data *in its own namespace* that it cannot interpret, while leaving another plugin's namespace
alone. A typed read followed by a typed write can drop foreign data. Charter therefore edits
the shared document and asks the matching plugin to check the result, rather than rewriting the
song through the typed model on every edit. This protects foreign extensions while keeping
game-specific validation in the game crate
([identifiers](format.md#identifiers), [extensibility](format.md#extensibility)).

## Plugin vocabulary

The shared format owns structure; each ruleset owns the meaning of its layouts, note kinds,
settings and timing events. A foreign namespaced value is not evidence that a song is invalid
for this game, but an unfamiliar value in the game's own namespace must not be silently treated
as a known one. That distinction lets another plugin's data survive ordinary editing without
claiming Charter knows how to convert it. See [extension preservation](format.md#extensions).

<a id="starting-songs"></a>

<a id="difficulties"></a>

For starting a song, the game supplies the choices the generic editor cannot infer: layouts,
chart levels and any names it uses for them. A named difficulty need not be the same thing as
the chart's visible name; Tap Tap Revenge variants reuse levels under different labels. This
belongs in the plugin, rather than in a generic “lane count means difficulty” rule.

<a id="text-settings"></a>

Game settings exposed as text are still game data. The editor can present them without knowing
their significance, but the plugin must check a changed value before it enters the song.

<a id="note-changes"></a>

Likewise, a game-aware note change belongs to its plugin. A Tap Tap Revenge gesture's
direction and lane are linked, so a change between a tap, slice or shake cannot be a generic
note-kind substitution. Such changes pass through the same all-or-nothing edit check as a
core operation; the [editing chapter](editing.md#note-edits) covers the transaction.

<a id="note-glyphs"></a>

A short plugin-supplied glyph can identify a custom note in shared lanes. That is a limited
presentation hook, not permission for game-specific egui drawing in core; games requiring a
different spatial view need an explicit plugin interface
([view boundaries](ui.md#boundaries)).

## Timing import

Timing from another game can help start a chart without converting its notes. Importing it
replaces the timing the open chart uses, whether chart-local or shared, while notes keep their
ticks; stops, warps or plugin events absent from the source can therefore disappear. The
current timing-import window parses the chosen text, shows its summary and the importer's
known omissions, then offers *Replace the timing*. That preview is specific to timing import,
not a promise of pre-write consent for song exports. Game-specific timing events are retained
only when importing into a game that understands them. The [timing guide](guide/timing.md)
explains the workflow and
[per-chart timing](format.md#per-chart-timing) defines the scope of replacement.

## Song import and export

Foreign formats are conversions, not alternate native saves. A plugin reads untrusted bytes
and may need companion files beside the chosen song. If several games use the same extension,
the author must choose the interpretation; an extension alone does not establish a game's
semantics. The resulting imported song is a new unsaved Charter song, while an export writes a
game file without changing the open native song
([file guide](guide/files.md), [session export](session.md#export)).

Resource names supplied by a format or plugin are untrusted too. Names for companions, generated
files and copied audio or artwork must be validated as single filename components before the
host joins them to a chosen folder; a plugin must not use a relative path to escape it
([resource paths](format.md#resource-paths)). Conversion of audio or artwork may need the host's
tools, and unavailable source resources must not be reported as successfully copied.

### Loss reports

Converters return known losses, which Charter currently reports **after** song import or
export, without a pre-write consent step. The requirement for a **same-format round trip** is
preservation by value with an empty loss report. This is a
requirement, **not a guarantee that every current adapter achieves it**: tests pin down known
losses, and an unreported loss is a bug. A post-conversion report is not proof that a foreign
export is a backup of the native chart
([format interoperability](research/formats/interoperability.md)).

<a id="shipped-rulesets"></a>

## Built-in rulesets

These games need different interpretations of the same shared document. The
[games guide](guide/games.md) records current availability; their adapters and tests are the
source for exhaustive conversion behavior.

### StepMania

A StepMania style determines its lanes; a routine style assigns full panels to each player.
Scroll and combo events are not generic tempo. Treating every chart as the same lane layout or
flattening those events into core timing would lose game meaning. The plugin does not yet
convert `.sm` or `.ssc` songs; [the format's number rules](format.md#numbers) record constraints
a future converter must respect.

### Tap Tap Revenge

Tap Tap Revenge levels may have different lane counts. A directional shake or slice must be on
the corresponding lane, yet can share it with a tap or hold. Ordinary core overlap and lane
moves would either reject legal notes or admit illegal gestures. Stops and warps have no
meaning for its constant-speed notes.

The [track format](research/formats/ttr2_track.md) and Editor on Fire MIDI locate notes in
audio time, not beats. A track key's meaning varies by game and theme, so its extension cannot
select the interpretation. The importer uses one short-holds interpretation even where a
theme plays holds differently. Depending on the format, conversion can lose levels, gestures,
timing, metadata or layer organisation, or produce holds the game plays as taps. The
[games guide](guide/games.md) and adapter tests cover availability and full reports.

**A track export is not a native backup.** It uses fixed names in the selected path's folder,
does not make a track folder, and can replace existing files under those names. Choose a file
inside a separate, empty track folder; keep the native Charter file. MIDI export is not a
native backup either.

### osu!mania

An osu!mania beatmap can own its timing independently of other charts. Red lines start tempo
sections; green lines describe scroll speed, which resets at a new red line unless set again.
Reading both as shared tempo would change their meaning. Timing import keeps scroll speed
only for an osu!mania song and reports its omission elsewhere, along with source details it
cannot represent, such as volume, hit sounds and kiai time. Charter does not yet import or
export `.osu` notes
([osu! format research](research/formats/osu.md)).

## Compatibility limits

Rulesets do not yet compare and migrate their own recorded versions. Importers do not yet
retain off-grid originals in extensions, as the [format](format.md#off-grid-sources) envisions;
that preservation policy is not a current fidelity guarantee.
