---
type: Format Specification
title: Chart format
description: Charter's song document at format version 1, covering its serialized model, defaults, units, validation, versioning and migration, with a worked example the test suite parses.
tags: [format, data-model, draft]
status: draft
---

<a id="chart-format-draft"></a>

# Chart format

Charter saves a song as one JSON document beside its audio. The `charter-document` crate owns the
format: `ValidDocument::from_json` turns bytes into a validated document, and
`ValidDocument::to_json` writes one back. This page specifies that document at **format version
1**, the only version charter writes.

The format is **not stable**. It is charter's internal representation first; whether it should
also be an exchange format is [open](research/topics/primary-format.md). Any part of it may change
in a later version, and a reader [refuses](#format-version) a version newer than its own.

Each section states the rule as the code enforces it. Where a section gives the reason for a rule,
it says so, and a **policy** that the code does not yet carry out is labelled with what currently
happens instead. The [worked example](#worked-example) at the end is a test fixture: the
`charter-document` and `charter-ui` test suites parse the page's last `json` block.

## Design rule

**The core interprets as little as possible.** Something is a core concept only if charter itself
must compute with it. Everything else is opaque to the core and belongs to a plugin.

The corollary matters as much as the rule: **the format types only what the core computes with,
and the plugin boundary is where everything else gets its type safety**. The core stores an
extension value as opaque data; the plugin that owns it deserializes it into its own types and is
free to be as strict as it likes. Pushing the strictness outward is what lets the core stay small
without the whole system becoming loose.

<a id="what-this-commits-to"></a>

## Design decisions

The positions this format takes, with the confidence recorded when each was made:

| Decision | Position | Confidence |
|---|---|---|
| [Row resolution](research/topics/row-resolution.md) | 960 ticks/beat, configurable | High, derived arithmetically |
| [Musical position](research/topics/musical-position.md) | Integer ticks in time, six-place decimals in space | High |
| [Numbers](#numbers) | No stored floats: integers and six-place decimals | Medium |
| [Note type model](research/topics/note-type-model.md) | Structure in core, semantics in plugin | Medium |
| Ruleset scope | Exactly one per file, structurally; other plugins unrestricted | Medium |
| Keysounds | Core: a file-level bank objects reference | Medium |
| [Markers](#markers) | Core: song-wide sections and bookmarks on ticks | Medium |
| Multi-player | Modelled as extra lanes; exporters fold them back | Medium |
| Grouping | Value-keyed, so objects need no identity | Medium |
| [Internal model richness](research/topics/internal-model-richness.md) | Anchors and four interpreted timing event kinds, rest carried | Medium |
| [Gimmick coverage](research/topics/gimmick-coverage.md) | Everything representable, little interpreted | Medium |
| [Round-trip fidelity](research/topics/round-trip-fidelity.md) | Plugin data preserved by value | High |
| [Domain model purity](research/topics/domain-model-purity.md) | Transient editor state separate; layer visibility and locks saved | High |
| [Meter changes](research/topics/meter-changes.md) | Meter is timing data, policy left to the editor | Medium |
| Schema evolution | Closed core schema, open plugin data | Medium |
| [Serialization](research/topics/primary-format.md#unselected-native-format-proposals) | JSON | **Low** |

Deferred: [target audience](research/topics/target-audience.md),
[primary format](research/topics/primary-format.md) and
[guitar format support](research/topics/guitar-format-support.md). Plugin *identity* is defined
here. Every plugin charter runs today is compiled into it; how a separately built
[plugin](research/topics/plugins.md) would load is undecided. See [Ruleset plugins](rulesets.md).

## The document

A file is one JSON object with these keys:

| Key | Holds | When absent | Section |
|---|---|---|---|
| `format_version` | Integer, 1 when written | Required | [Format version](#format-version) |
| `ruleset` | `{ "id", "version" }` | Required | [Ownership](#ownership) |
| `ticks_per_beat` | Integer from 1 to 65535 | 960 | [Time base](#time-base) |
| `settings` | Object, opaque to the core | Empty | [Ruleset settings](#ruleset-settings) |
| `plugins` | Object of `{ "version" }` by namespace | Empty | [Ownership](#ownership) |
| `metadata` | Object | Required | [Metadata](#metadata) |
| `samples` | Object of resource paths by sample ID | Empty | [Samples](#samples) |
| `timing` | Object | Required | [Timing](#timing) |
| `markers` | Array | Empty | [Markers](#markers) |
| `charts` | Array | Empty | [One ruleset per file](#one-ruleset-per-file) |

Every object the core defines refuses a key it does not know, at any depth. Opaque values, such as
`settings` entries, extension values and `other` timing values, take any JSON.

The rest of this page writes types in a Rust-like notation. `Option<T>` is a key that may be
absent, `Vec<T>` an array, `Map<K, V>` an object, and `Value` any JSON. JSON spells each enum
variant in `snake_case`, as the [worked example](#worked-example) shows.

---

## Versioning

### Format version

```
format_version: u32
```

One integer, incremented on **every** change to the core schema. A reader seeing a higher version
than it knows must refuse rather than guess.

`ValidDocument::from_json` reads a file in this order:

1. It refuses input over 64 MiB (`MAX_DOCUMENT_BYTES`) with `TooLarge`.
2. It reads `format_version` alone and refuses a version above 1 with `UnsupportedVersion`, so a
   newer file fails on its version, not on the first key this reader does not know. A file
   without `format_version` fails as malformed JSON.
3. It checks the whole input against the [I-JSON rules](#serialization).
4. It deserializes the document: a version 1 file directly into typed data, a version 0 file
   through [migration](#format-0-migration), the only path that builds a generic JSON tree
   first.
5. It runs [validation](#well-formedness).

In memory, a `Document` holds only the current version and writes it back as the number 1.
Opening a version 0 file and saving it therefore writes version 1.

The plugin boundary separates closed from open. Everything charter defines is closed: a reader
rejects any key it does not recognise, because such a key is either from a newer format, which the
version already reports, or a mistake. Everything a plugin writes sits in an opaque slot,
`settings`, `ext` or an `other` timing value, which the core carries without inspecting. A plugin
changes its own data without touching `format_version` and records the change in its
[own version](#plugin-versions).

The cost is that an older charter refuses a file from a newer one even after a purely additive
change. Carrying unknown core keys instead would need a catch-all field on every struct, and it
would turn a misspelled key into silently kept data rather than an error.

### Format 0 migration

Format 0 stored tempo as `bpm` timing events and a song-wide `offset_seconds`, the audio time of
tick 0. A format 0 `timing` is `{ "offset_seconds", "events" }`, its events including
`{ "bpm": 174.0 }` beside the kinds format 1 keeps. The reader converts each such timing, the
song's and every chart's own, before building the document:

- Every `bpm` event becomes an [anchor](#anchors) on its tick, at the time the format 0 tempo map
  gave that tick, rounded to the microsecond (halves away from zero).
- The last `bpm` event's value becomes `tempo`.
- Every other event is kept with its `ext`.

Migration refuses rather than drop an anchor. The error is `Error::Migration`, whose
`MigrationFailure` is one of:

- `NoBpm`: the timing has no `bpm` event.
- `NoTime(tick)`: a `bpm` event's time does not resolve, such as one after a warp that runs past
  the last tick.
- `OutOfRange { tick, why }`: a `bpm` event's time does not fit a time value.

The tests pin the conversion down: a `bpm` event before tick 0 becomes an anchor on a negative
tick, stops and delays keep their boundaries, and pauses on a tempo change keep the times format 0
gave them.

### Ownership

```
ruleset: { id: Namespace, version: String }     // exactly one
plugins: Map<Namespace, { version: String }>    // every other contributor
```

```json
{
  "ruleset": { "id": "arcaea", "version": "1.2.0" },
  "plugins": {
    "swing": { "version": "0.2.0" },
    "osu":   { "version": "0.1.0" }
  }
}
```

The ruleset sits in its own field rather than in the map, so the shape alone stops a file naming
two rulesets. Every other contributor, such as a timing plugin or an import adapter that left data
behind, goes in `plugins`, where any number may appear.

A namespace identifies its owner everywhere a plugin can leave data, always as
`<namespace>.<name>`: extension keys, note kinds, easings, marker kinds, and timing `other` names.
Unprefixed names belong to the shared vocabulary and to no plugin. The grammar is under
[identifiers](#identifiers).

The declarations and the data must agree. Validation reports each failure at `plugins`:

- Every namespace used anywhere in the file is either `ruleset.id` or a key in `plugins`
  (`UndeclaredNamespace`).
- Every key in `plugins` is **actually used** somewhere in the file (`UnusedPlugin`).
- `plugins` does not contain `ruleset.id` (`RulesetInPlugins`).

The namespace check covers metadata `ext`, marker kinds, timing event names and `ext`, chart
`ext`, object and child kinds and `ext`, and path point easings and `ext`. Sample IDs and
`settings` keys are not namespaced.

Declarations track contributors, so a plugin that left nothing behind has no business being
listed, and a stale entry is a lie about what the file depends on. `ruleset` needs no such use: it
defines the chart's meaning whether or not it wrote a single extension key. Listing it in
`plugins` as well would give it a second version that could disagree with the first.

Together this is what makes data mappable back to its owner. Without it, `ext` is a bag of strings
whose meaning depends on where the file came from, which is unrecoverable once the file moves.

### Plugin versions

A bare namespace is not enough, because a plugin that changed the meaning or shape of its own data
between `1.2` and `2.0` needs to know which one it is reading before deserializing. Recording the
version lets the plugin migrate or refuse, and lets it do so **per namespace** rather than
failing the whole file.

The core never compares versions. The string is opaque to it and belongs to the owning plugin,
which may use semver or anything else. Charter's built-in rulesets write their own crate version
when they build a document and do not yet compare a version when reading one.

A reader missing a plugin entirely, or holding an incompatible version, can still parse and
round-trip the file. It cannot render that ruleset or meaningfully edit that plugin's data. In
charter, a corrupt file fails `from_json`, while a valid file whose ruleset has no registered
plugin opens read-only ("charter has no … plugin"), as does one the plugin refuses. See
[Ruleset plugins](rulesets.md#read-only-songs).

---

## One ruleset per file

Every chart in a file is a difficulty of the file's one [ruleset](#ownership). Other plugins are
unrestricted: a file may pull in a timing plugin, an analysis plugin and an import adapter at
once, because those extend a chart rather than define what it is.

**A ruleset is a game, and layout belongs to the chart.** `sm` is a ruleset; dance-single and
dance-double are layouts. A real `.sm` file routinely holds both a single and a double chart, so
making layout the ruleset would make ordinary files unrepresentable under this rule.

Layout therefore stays per chart:

```
Chart {
    name:     String,               // "Challenge", "Future", "Expert+"
    lanes:    Option<LaneCount>,
    settings: Map<String, Value>,   // opaque, owned by the ruleset
    timing:   Option<Timing>,       // replaces the song's when present
    layers:   Vec<Layer>,           // optional, chart-local
    objects:  Vec<Object>,
    ext:      Extensions,
}
```

`name` is core only because the editor must list charts and tell them apart; ArrowVortex's chart
list is the reference. Names are unique within a file (`DuplicateChartName`). The numeric
**rating is not core** and lives in `settings`, because rating scales are ruleset-specific:
Arcaea, StepMania and osu! do not agree on range or meaning, and a shared `meter: u8` would be a
number the core cannot interpret, compare or validate.

`lanes` is structural rather than semantic, so it is a field. The plugin knows dance-single has
four lanes, but **an editor missing that plugin does not**, and lane count is exactly what it needs
to draw a generic notefield and to check that every `Lane` position fits. It is optional because a
purely `Plane`-based ruleset has no lanes. The style *name* is the plugin's business and lives in
`settings`.

`charts` may be empty. Timing, metadata and samples alone make a sync-only document, which is what
Tempora produces and what charter would export to hand timing to another tool.

### Ruleset settings

`settings` is configuration the ruleset owns, opaque to the core and deserialized by the plugin
into its own types.

It appears on the file, for configuration that applies to the whole ruleset, and on each chart,
for configuration that differs per difficulty. The per-chart case is common: osu!'s difficulty
settings and Quaver's per-map scroll behaviour both live there. The two do not merge, for the same
reason per-chart timing [replaces](#per-chart-timing) the song's. The plugin reads two independent
maps and decides what they mean.

**`settings` needs no namespace prefix**, and that is a direct payoff of one ruleset per file.
Ownership is unambiguous, so the keys inside it are the plugin's own flat vocabulary. The moment a
file can carry several rulesets, this either needs prefixes or needs to move.

`settings` and `ext` are both opaque maps, split by scope and owner:

| | Holds | Keys | Written by |
|---|---|---|---|
| `settings` | Configuration for the file or one chart | Unprefixed | The ruleset |
| `ext` | Data attached to one item | `<namespace>.<name>` | Any plugin, the ruleset included |

Changes to this scope remain
[unselected research proposals](research/topics/primary-format.md#unselected-native-format-proposals).

---

## Time base

Musical position is an `i32` **tick** (`Tick`). Resolution is `ticks_per_beat`, a `NonZeroU16`
(`TicksPerBeat`) defaulting to **960**. A beat is a quarter note whatever the meter. StepMania,
`.chart` and MIDI all treat it that way, so `bpm` counts quarter notes too.

An "Nth note" spans `4/N` beats, so resolution `T` represents it exactly when `4T mod N == 0`:

| `ticks_per_beat` | StepMania 48 rows | `.chart` 192 ticks | ArrowVortex menu snaps | Custom snaps 4-192 exact |
|---|---|---|---|---|
| 48 | yes | **no** | yes | 11 / 189 |
| 192 | yes | yes | yes | 12 / 189 |
| 480 | yes | **no** | yes | 22 / 189 |
| **960** | **yes** | **yes** | **yes** | **22 / 189** |
| 2880 | yes | yes | yes | 30 / 189 |
| 3840 | yes | yes | yes | 22 / 189 |

960 is the smallest multiple of 192 that also represents quintuplets exactly, while covering
StepMania's 48 rows. Conversions are exact integer scaling: StepMania row × 20, and `.chart` tick
× 5 at its usual resolution of 192. Other resolutions cover more custom snaps: 2880 holds 30 of
the 189 values from 4 to 192; 3840 holds the same 22 as 960.

It stays configurable because **no finite resolution covers every snap**: 960 handles quintuplets
(a 20th note is 192 ticks) but not septuplets.

At 960, an `i32` tick reaches about 2.2 million beats either side of zero, over 600 hours at 60
BPM, and even the finest `u16` resolution leaves over 32,000 beats. Spans (`Ticks`) are positive
`u32`s (`NonZeroU32`) and [end on a tick](#well-formedness), so a tick plus a span is always a tick.

Negative ticks are legal, since charts have lead-ins and objects can precede beat 0.

Time is integers because two musically identical positions must compare equal, and computed floats
do not. Every other number is an exact [decimal](#numbers).

<a id="off-grid-sources"></a>

**Policy for off-grid sources.** An importer rounds a source position that does not land on the
grid to the nearest tick and keeps the original in `ext`, so the loss is visible and reversible.
This applies to any source, not only millisecond-based ones. The importers charter ships round but
do not yet keep the original: osu! timing import rounds a red line's tick half away from zero, and
Tap Tap Revenge import puts a note on the nearer tick, the earlier one on a tie. An earlier draft
of this page specified ties to even; no importer does that.

---

## Timing

```
Timing {
    anchors: Vec<Anchor>,     // at least one, rising in tick and seconds
    tempo:   Bpm,             // tempo after the last anchor
    events:  Vec<TimingEvent>,
}

Anchor { tick: Tick, seconds: Origin }
TimingEvent { tick: Tick, kind: TimingKind, ext: Extensions }

TimingKind =
    Stop(Seconds)
  | Delay(Seconds)
  | Warp(Ticks)
  | TimeSignature(TimeSignature)            // written [numerator, denominator]
  | Other { name: Key, value: Value }

TimeSignature { numerator: NonZeroU16, denominator: NonZeroU16 }
```

All three `Timing` keys are required: a timing without events writes `"events": []`.

### Anchors

Tempo is stored as authored beat-to-audio anchors. An anchor says that one tick falls at one exact
audio time in seconds. The tempo of a segment between two anchors is derived from the distance
between them after subtracting stops, delays and warped ticks. The `tempo` field is the explicit
tail tempo after the last anchor.

An anchor sits on a whole tick, so a typed tempo lands the next anchor up to half a tick from where
it would put it, and the derived rate differs from the typed one past the sixth place or so. Charter
shows a segment's tempo as the shortest decimal that lands its next anchor on the same tick, which
is the tempo typed, and keeps the exact rate for resolving time, so every anchor falls on its own
`seconds`.

Objects, events and markers sit on ticks and take their times from the tempo map, so changing the
tempo moves them in the audio. Keeping them where they sound is the editor's job. When a BPM is
set, charter stretches the timed ticks up to the next anchor by the change of tempo, then moves
everything after it by the ticks that anchor moved. Asked to keep notes on their beats, it does
only the second. [Editing](editing.md#tempo-edits) describes both.

The editor still shows an "offset": it is the resolved time of tick 0. Changing it shifts every
anchor's `seconds` by the same amount.

`seconds` is an `Origin` rather than the `AudioTime` a preview uses, because chart time may fall
before the start of the file.

### Kinds

A kind is **interpreted** only if charter must compute with it:

| Kind | Effect |
|---|---|
| `stop` | Pauses time after the objects on its tick |
| `delay` | Pauses time before the objects on its tick |
| `warp` | Skips ticks without advancing time |
| `time_signature` | Sets the [measure grid](#measures) |

`stop` and `delay` differ only in where the objects on their own tick fall. That is a difference
in time, so charter needs both even though it never judges anything.

Everything else, such as scroll, speed, tick count, combo multipliers and fake regions, is
`other { name, value }`, carried faithfully and never interpreted. Its name is always prefixed by
the plugin that owns it. This is [gimmick coverage](research/topics/gimmick-coverage.md) resolved
by preserving everything and interpreting almost nothing.

### The starting state

- Every `Timing` has at least one anchor (`NoAnchor`). With one anchor, ticks before it
  extrapolate at the tail `tempo`; with several anchors, ticks before the first extrapolate at the
  first segment's derived tempo.
- The meter is 4/4 until the first `time_signature`. A meter default is safe in a way a tempo
  default is not: it affects only the measure grid, and every surveyed format assumes the same
  value.

### Resolving time

The timing map is a non-decreasing function from tick to audio time. Anchors fix it at exact
beats:

- Between two anchors, time advances at the derived tempo for the timed ticks in that segment,
  kept exact rather than rounded to a stored BPM, so every tick before the next anchor falls before
  it and the anchor lands on its own time.
- After the last anchor, time advances at `tempo`.
- A `stop` pauses **after** the objects on its tick and a `delay` **before** them, so an object on
  a `stop` tick is hit as the pause begins and one on a `delay` tick as it ends. The time of a tick
  includes its own `delay` and excludes its own `stop`.
- A `warp` at tick `t` of length `w` covers ticks `[t, t + w)`. They take no time, and an object on
  one is skipped in play. A warped tick carrying a `stop` or `delay` is the exception: it still
  pauses and its objects are playable, which lets gimmick charts alternate stops and warps.
- Warps do not overlap (`OverlappingWarps`). **Policy:** an importer merges overlapping warps the
  way StepMania does, keeping the furthest end. None of the shipped importers reads warps yet.

This is StepMania's model, including the order of events on one tick, as implemented in
[TimingData.cpp](https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/src/TimingData.cpp).

Tick to time is a function; time to tick is not. A `stop` or `delay` maps one tick to a range of
times, and a warp maps a range of ticks to one time. Converting time back returns a resolved
position rather than a tick, and the caller handles the paused and warped cases.

A `Sustain` records its span in ticks, so its length in seconds is whatever the map makes it: a
hold containing a two-second stop lasts two seconds longer, and one containing a warp lasts
shorter. An object on a warped tick is unreachable in play, and so is a sustain that ends on one.
Real files contain both, so they stay legal. **Policy:** report them as warnings. Charter has no
warning channel yet, so nothing reports them today.

### Per-chart timing

`.sm` has one timing stream per song, shared by every difficulty. **`.ssc` lets an individual chart
carry its own**, overriding the song's.

It exists because difficulties disagree. A Challenge chart may add warps and stops as gimmicks its
Easy chart does not have, and a single difficulty is sometimes re-synced without touching the
others.

`timing` is therefore required on the song and optional on a chart, where it **replaces** the
song's entirely, offset included. The offset travels with the timing it belongs to, so a difficulty
re-synced on its own carries its own origin rather than inheriting one that no longer fits.

It replaces rather than merges because `.ssc` semantics are replacement, and merge rules would be
one more thing to specify and get wrong.

### Measures

A measure lasts `numerator * 4 / denominator` beats and must be a whole number of ticks, so
`numerator * 4 * ticks_per_beat` must divide evenly by `denominator` (`FractionalMeasure`).
Before the first `time_signature`, a measure starts at every multiple of `4 * ticks_per_beat`,
negative ones included. Each `time_signature` restarts the grid at its own tick, cutting short any
measure in progress.

The format takes no position on what editing a meter change preserves, whether measure labels,
beat count or audio offsets. Each is expressible, so the choice belongs to the editor.

---

## Metadata

```
Metadata {
    title:   String,
    artist:  String,
    audio:   ResourcePath,
    preview: Option<Preview>,
    artwork: Option<ResourcePath>,
    genre:   Option<String>,
    ext:     Extensions,
}

Preview { start_seconds: AudioTime, length_seconds: Option<Seconds> }
```

`title`, `artist` and `audio` are required; the rest may be absent.

Each field is one the core uses: `audio` to load the file, `title` and `artist` to identify it in a
browser, and `preview` to play an excerpt of it.

`preview` earns a field on the same evidence as `title`: it appears in `.sm` as `#SAMPLESTART` and
`#SAMPLELENGTH`, in `.osu` as `PreviewTime`, and in `.qua` as a preview time. Something present in
nearly every surveyed format is not format-specific. `length_seconds` is optional because some
formats give only a start point. Both fields are audio time, like anchor `seconds`, so a chart's
own timing does not move the preview.

`artwork` and `genre` earn theirs the same way: a song's picture is StepMania's `#JACKET`,
osu!'s background, Arcaea's jacket and Tap Tap Revenge's artwork, and a genre is StepMania's
`#GENRE` and Tap Tap Revenge's `kTTRGenre`. The artwork is a resource path, so it is held to the
same rules as the audio. Banners, backgrounds beyond the one picture, and credits stay in `ext`.
An open-ended metadata block is where formats accumulate twenty optional strings nobody reads.

---

## Samples

```
samples: Map<SampleId, ResourcePath>     // file-level bank
```

A `SampleId` is any non-empty text, and `Object.sample` names one (`UnknownSample` otherwise,
children included). Keysounds could live in `ext`, preserved on disk but unplayable, because the
editor cannot audition a sound it has no generic way to find.

So this is core by the same test as everything else: **charter must compute with it.** Loading and
scheduling audio is editor work. The ruleset decides what a keysound *means*; the editor still has
to play it. Charter currently lists the bank in its song panel and does not play keysounds yet.

A bank plus a reference matches the formats: `.sm` `#KEYSOUNDS` is a file-level list that notes
index into, and `.qua` carries per-object keysounds alongside custom audio samples. The bank also
deduplicates the common case of one sample used a thousand times.

Named sample *sets*, such as osu!'s normal, soft and drum banks, are not file paths and stay
ruleset semantics in `ext`.

Unlike `plugins`, the bank is **not** declared-if-and-only-if-used. An unreferenced sample is a
sound the author loaded but has not placed yet, which is an ordinary authoring state rather than a
stale dependency claim.

Multiple stems are **not** covered. Editor on Fire supports them, but no surveyed chart *format*
carries them, so they are project state rather than chart data.

---

## Markers

```
markers: Vec<Marker>     // song-wide, sorted by tick

Marker { tick: Tick, kind: MarkerKind, text: String }

MarkerKind = Section | Bookmark | Other(Key)   // "section", "bookmark", "psk.fever"
```

A marker names a point in the song. A `section` starts a part such as a verse or a drop, and a
`bookmark` is a place the author wants to find again. `text` is what the editor shows; it is
required and may be empty. Any other kind is a [key](#identifiers) owned by the plugin of its
namespace, as a note kind is.

Markers are core because the editor must find them without the ruleset: it draws them on the
timeline, jumps between sections, and toggles bookmarks at the cursor. The surveyed formats carry
them. `.chart` puts sections in its `[Events]` track, StepMania writes `#LABELS`, and osu! keeps
bookmarks in the beatmap's `[Editor]` section.

A marker sits on a tick, like everything musical, so it keeps its place in the music when the tempo
changes. Markers are song-wide. `.ssc` and osu! can keep a different set per difficulty, and an
importer merges them into the song's list.

---

## Layers

A chart may list `layers` after its timing, ordered top to bottom:

```
Layer {
    name:   LayerName,     // 1-64 characters, unique in the chart
    colour: LayerColour,   // red, orange, yellow, green, teal, blue, purple or pink
    view:   LayerView,     // shown (default), ghosted or hidden
    locked: bool,          // default false
}
```

A `LayerName` has no leading or trailing whitespace and no control characters. Shown, unlocked
layers are editable; ghosted layers are reference notes, and hidden layers are not drawn. A
default `view` or `locked` is omitted when writing.

An object may name its layer with `layer`. A note without `layer` is on the first layer.
Files without layers remain valid for other tools. When charter opens one, it gives each such
chart a shown, unlocked blue *Layer 0* and names that layer on every note. Opening is not an
edit; saving writes the new layer and note names.

A named layer not listed in the chart raises `UnknownLayer` at that object. Repeating a layer
name raises `DuplicateLayer` at the second layer. Children belong to their parent's layer and do
not name their own.

Layers change only the editor's view and editing permissions. The format and ruleset validate all
notes together, whatever their layer. Exporters merge the layers into the game's one chart.
See [Layers](layers.md) for the editor behaviour.

---

## Objects

One type covers taps, holds, slides and arcs.

```
Object {
    tick:     Tick,
    position: Position,
    kind:     Kind,
    shape:    Shape,
    layer:    Option<LayerName>,   // first layer when absent
    sample:   Option<SampleId>,    // keysound, from the bank
    children: Vec<Child>,
    ext:      Extensions,
}
```

`tick`, `position`, `kind` and `shape` are required.

### Positions

```
Position =
    Lane  { index: LaneIndex, width: LaneCount }   // discrete columns, width defaults to 1
  | Plane { x: Decimal, y: Decimal }               // continuous playfield
```

`Lane` covers every VSRG. Lanes are numbered from 0, and a `Lane` position covers `width` of them
starting at `index`. `width` exists because lane-based games such as Project Sekai give notes a
span across several columns; games without widths leave it at 1, which is omitted when writing.

`Plane` covers continuous playfields, where position is a point rather than a column. Its
coordinates are [decimals](#numbers) in units the ruleset defines. A continuous playfield has **no
snapping convention**, so nothing needs to prove two x values are the same position, but an exact
decimal still keeps an edited point from drifting.

`index` is an index, nothing more. There is no ten-lane ceiling; StepMania's is an artifact of
having ten digit keys, not of its data model.

**Multi-player charts are multi-lane charts.** StepMania's couple and routine modes put two players
on shared panels, with each note assigned to a player. Charter gives each player its own lanes and
lets the exporter fold them back onto shared panels, because player assignment is a ruleset
concern. It also keeps [lane uniqueness](#well-formedness) intact, which a shared-panel model would
break the moment both players hit the same panel together.

### Shapes

```
Shape =
    Instant
  | Sustain { duration: Ticks }
  | Path    { points: Vec<PathPoint> }   // non-empty

PathPoint { tick: Tick, position: Position, ease: Ease, ext: Extensions }
```

A path starts at the object's own `tick` and `position`, and `points`, which cannot be empty, are
the ones after it. Each point's `ease` shapes the segment arriving at it and is required.

An enum rather than a duration field plus an optional point list, because that pairing lets an
object carry both and disagree with itself about where it ends. The enum makes that a compile
error instead of a validation rule.

`duration` is unsigned and non-zero, so `Sustain { 0 }` cannot restate `Instant` and a sustain
cannot end before it starts. Two spellings of one state is the same defect as a duration
contradicting a path, and the fix is the same: remove the spelling rather than validate against
it.

`Instant` and `Sustain` allocate nothing; only real paths pay for a vector.

A hold is `Sustain`, following ArrowVortex, which treats a `NOTE_STEP_OR_HOLD` with
`endrow == row` as a tap and `endrow > row` as a hold. Unterminated heads, orphan tails and
inverted spans stop being representable.

### Identifiers

```
Kind = Tap | Hold | Roll | Mine | Lift | Fake | Other(Key)   // "tap", "psk.flick"
Ease = Linear | Step | In | Out | InOut | Other(Key)         // "in_out", "arcaea.si"
Key  = "<namespace>.<name>"                                 // "psk.flick"
```

Note kinds, easings and [marker kinds](#markers) each have a closed shared vocabulary, and every
other value is a `Key` owned by the plugin of its namespace:

- kinds: `tap`, `hold`, `roll`, `mine`, `lift`, `fake`
- easings: `linear`, `step`, `in`, `out`, `in_out`
- marker kinds: `section`, `bookmark`

The vocabulary grows only with `format_version`. Rulesets should reuse it rather than reinvent it.

A `Key` is written `<namespace>.<name>` and split at the first `.` when read: the namespace
contains 1 to 255 ASCII bytes matching `[a-z][a-z0-9_]*` and the name is the non-empty rest, so a
name may contain dots and a namespace never does. Extension keys and `other` names are always
keys. A key is one compact string, split at its first dot when its namespace or name is read. It
keeps up to 15 bytes inline and shares the storage of a longer one when cloned.

Code matches `Kind::Hold` instead of comparing shared-word strings, so a misspelled `Kind::Hodl`
fails to compile where `kind == "hodl"` compiled and never matched. Every vocabulary field holds a
parsed `Key`. A plugin declares the words in its namespace once, with
`charter_plugin::vocabulary!`, as a closed enum it matches exhaustively; reading a key yields one
of its words, an unknown word of its namespace, which it rejects, or a foreign word, which it
leaves for the plugin that owns it. Where a plugin defines no words at all, such as among
properties, `charter_plugin::first_owned` finds the key of its namespace it rejects.

The document model stores those keys directly, the same in memory as in a file. Keys no plugin
reads, such as those of plugins not yet written, are kept the same way and written back
unchanged.

The enums fix spelling, not meaning, which stays with the ruleset. The core never evaluates a
curve, for instance: drawing a path and hit-testing it both require knowing how the playfield
projects, which is the plugin's job.

Kind and shape are independent. A roll and a hold share a shape and differ in kind.

### Children

An object may contain children. A `Child` has every field of an `Object` except `children` and
`layer`, so containment is one level deep by type and children inherit their parent's layer.
Children have no independent existence: deleting the parent deletes them.

Arcaea's `.aff` does the same, nesting arctaps inside the arc they sit on rather than giving them
IDs that point at it. Containment cannot dangle and needs no identity.

No surveyed game needs more than one level, the deepest being Arcaea's arctaps on an arc, and most
need none.

---

## Well-formedness

Deserialization checks each value on its own: the types, the [identifier grammar](#identifiers),
[resource paths](#resource-paths) and [numeric bounds](#numbers). One validation pass then checks
every rule relating values to each other. No other code sees a document that failed either.

Types remove most illegal states: a `Shape` cannot hold a duration and a path at once, a nonzero
`Ticks` stops `Sustain` restating `Instant`, and containment cannot dangle. What is left is stated
here rather than left to each implementation to guess, because an unstated rule is two
implementations disagreeing.

### Validation errors

Validation stops at the first rule broken and reports it as a `Violation`: a `Rule` and a
`Location`, displayed as a path such as `charts[1].objects[4]: two objects cover one lane on tick
960`. It checks in this order:

1. The song's timing.
2. The markers: sorted, then at most one per tick and kind.
3. Each chart in turn: its name, its layers, each object, then its own timing if it has one.
4. The namespaces, reported at `plugins`.

The rule names, grouped as below, are the `charter_document::Rule` variants an error carries.

**Ordering and uniqueness**

- `objects`, timing `events` and `markers` are sorted by `tick` (`Unsorted`). Order among items on
  one tick carries no meaning, and writers preserve it. Sorted order makes diffs stable and lets
  range queries be a binary search, which is how Moonscraper queries the visible window.
- No two top-level objects of shared kinds on one tick cover a common lane (`LaneTaken`). Two taps
  in one lane at one instant is universally invalid, and it is cheap to check. The rule stops
  there: two `Plane` points may legitimately coincide, and where children and objects of a
  ruleset's own kinds may sit is the ruleset's judgement. A Tap Tap Revenge shake, for one, is a
  gesture drawn in the column of its direction, which a tap in that column may share an instant
  with.
- At most one timing event per `tick` and kind; `other` events are keyed by `tick` and name
  (`DuplicateEvent`). Import adapters resolve duplicates rather than passing them on.
- At most one marker per `tick` and kind (`DuplicateMarker`), since two sections starting on one
  tick name one part twice.
- Chart names are unique (`DuplicateChartName`), since the editor tells charts apart by name.
- Layer names are unique within a chart (`DuplicateLayer`).
- Timing anchors exist (`NoAnchor`) and strictly increase in both tick and audio time
  (`AnchorsNotIncreasing`).

**References**

- Every `sample` is a key in `samples` (`UnknownSample`).
- Every named `layer` is listed in its chart (`UnknownLayer`).
- Every lane a position covers exists: `index + width <= lanes` (`LaneOutOfRange`). A chart with
  any `Lane` position therefore sets `lanes` (`MissingLanes`).
- Every namespace is declared, and every declared plugin is used (see [Ownership](#ownership)).

**Spans**

- Every span ends on a tick: a sustain or warp at tick `t` with length `w` has
  `t + w <= i32::MAX`, so adding a span to a tick never leaves the type (`SpanPastLastTick`).
- Anchors do not sit inside warps (`AnchorInWarp`), and the pauses and warps between two anchors
  leave positive time for the unwarped ticks between them (`BadAnchorSegment`).
- Warps do not overlap (`OverlappingWarps`).
- Every meter is a whole number of ticks (`FractionalMeasure`).
- `Path` points are strictly increasing in `tick`, and the first is later than the object's own
  tick (`PathNotIncreasing`).
- All points of a `Path`, including the object's own position, are the **same** `Position` variant
  (`MixedPath`). An object cannot begin in a lane and end in the plane.
- A child's span lies within its parent's, both ends included (`ChildOutsideParent`). An arctap
  belongs to the arc it sits on, so one outside it is meaningless, and a Project Sekai slide can
  end in a flick on its final tick.
- **Overlapping sustains are not a core rule.** A sustain and another object overlapping in one lane
  is invalid in every VSRG surveyed, but that is a ruleset judgement, and a ruleset that wants it is
  not wrong. Core rules cover what is universally impossible, not what is usually wrong.

`ValidDocument` is the only way to hold a document the rest of charter accepts. The editor checks
a prospective edit with `ValidDocument::check`, which runs this validation and the ruleset
plugin's check on the candidate without committing it; see [Editing](editing.md#transactions).

---

## Untrusted input

Chart files arrive from strangers, usually inside downloaded archives. Parsing must not panic on
any input; a property test feeds arbitrary bytes to `from_json` to hold it to that.

### Resource paths

`ResourcePath` values, `metadata.audio`, `metadata.artwork` and every entry in `samples`, are
relative to the directory containing the chart. An unconstrained path in a downloaded chart is an
arbitrary-file-read primitive, so the grammar is strict: `/` is the only separator, and every
component is non-empty, is neither `.` nor `..`, and contains no `\`, `:` or NUL. That rules out
absolute paths, drive letters, UNC prefixes and traversal by grammar alone, and gives each path one
spelling on every platform.

Opening a resource must not follow a link out of the chart's directory. The host must check this
each time a resource is opened, since links are filesystem state that can change after the
document is parsed.

**Implementation gap:** the current host does not enforce this filesystem containment. The path
grammar rejects textual traversal, but a symlink can still lead outside the song folder.
Validation of a chart file does not make its resource opens sandboxed.

### Limits

Readers cap document size and nesting depth, and reject a document over either rather than
allocate for it or recurse into it. Every count is bounded by the size. Core structure has a fixed
depth, since a `Child` has no children, so only opaque values can reach the depth cap.

Charter's caps are 64 MiB of input (`TooLarge`) and serde_json's default recursion limit of 128.
The writer refuses to produce more than 64 MiB too, since the reader would not read it back.

### Numbers

The core schema stores no floats. A number is an integer or a **decimal of at most six places**,
held as a whole number of millionths, so `120.5` is `120_500_000`. StepMania 5.1 writes timing
segments with three decimals and offsets with six; `.chart` stores tempo in thousandths of a BPM
and anchors in microseconds, and MIDI encodes beat lengths in whole microseconds.
[osu! timing points](research/formats/osu.md) allow fractional milliseconds. Converting finer
source values or deriving tempos can therefore require rounding under the policy below.

A decimal is an ordinary JSON number within ±999,999,999.999999. That is at most fifteen significant
digits, which survive conversion to a double and back, so any [I-JSON](#serialization) reader keeps
the value. A reader rejects a seventh decimal place, since rounding on read would change a value on
a round trip.

Code that computes a decimal, such as a sum, a product or a migrated time, rounds to the nearest
millionth, **halves away from zero** (`Decimal::rounded` and the units' `nearest` constructors).
**Policy:** an importer that rounds a source value keeps the original in `ext`, as for
[off-grid ticks](#off-grid-sources). No shipped importer keeps originals yet. An earlier draft of
this page specified ties to even for importers; the code has never done that.

Decimals keep edits exact: `0.1 + 0.2` is `0.3`, where a float gives `0.30000000000000004` and a
writer would store it.

osu! and MIDI store tempo as the length of a beat, in milliseconds and microseconds, and a BPM
derived from that rarely ends as a decimal. A fraction would hold it exactly, but a fraction is not
a JSON number, and the beat lengths are rounded already: osu!'s `342.857142857143` is 175 BPM,
which six places hold as `175.000000` and write back as the same beat length. One that does not
come back, such as `300.5`, should keep its original in `ext` under the same policy.

Audio calculations use finite floats, but chart files store integer millionths. `ResolvedTime` is
a moment in the audio, `TimeShift` is the signed span between moments, and `BeatLength` is the
positive duration of one beat. None is stored in a chart file. Raw audio positions are checked
before entering editing commands or playback requests.

`tempo` must be positive. Negative BPM is a StepMania time-skipping gimmick predating explicit warps,
and charter has `warp` for that. Zero BPM would stop position advancing while time ran on, an
unbounded `stop`, and `stop` already expresses a pause. `stop` and `delay` must be positive too,
since a zero-length one is a second spelling of no event at all.

**Policy:** importers handle all of these the way the source game does, which is what makes a
converted chart play the same. StepMania's
[loader](https://raw.githubusercontent.com/stepmania/stepmania/5_1-new/src/NotesLoaderSM.cpp)
turns negative BPMs and negative stops into warps and discards zero BPMs, zero stops and
non-positive delays, so a `.sm` adapter is to do the same and keep the original values in `ext`.
Charter does not import `.sm` files yet.

### Units

Numbers that mean different things get different types, so a tempo cannot be passed where a pause
is expected. Each type keeps its number private and carries the operations the model needs, so
raw numbers appear only at the edges: where a document is read or written, and where a value is
shown. `crates/charter-document/src/unit.rs` holds each rejected mix-up as a `compile_fail`
doctest beside a passing twin.

| Type | Holds | Meaning | Operations |
|---|---|---|---|
| `Tick` | `i32` | A musical position | Adds `Ticks` or a checked `TickOffset`; finds the offset to another tick; steps to a grid line |
| `Ticks` | `NonZeroU32` | A length in ticks | |
| `TickOffset` | `i64` | A signed shift in ticks, never stored | Moves a `Tick` if the result fits |
| `TicksPerBeat` | `NonZeroU16` | The resolution of the time base | Gives the length of a `NoteValue` when it is whole |
| `NoteValue` | `NonZeroU16` | Divisions of a whole note (4 quarter, 16 sixteenth) | Converts to and from whole subdivisions of a quarter-note beat |
| `TimeSignature` | Two `NonZeroU16` | A meter | Tells whether its measure is a whole number of ticks |
| `Bpm` | `i64` millionths above 0 | Quarter notes per minute | Resolves `Ticks` at a `TicksPerBeat` to seconds |
| `BeatLength` | Finite `f64` above 0 | Duration of one quarter-note beat, never stored | Converts from BPM or milliseconds; gives seconds or BPM |
| `Seconds` | `i64` millionths above 0 | A length of time | Moves a `ResolvedTime` later |
| `AudioTime` | `i64` millionths, 0 or more | A point in the audio file, from its start | Converts to a `ResolvedTime` |
| `Origin` | `i64` millionths | An authored audio time, possibly before the file starts | Converts to a `ResolvedTime` |
| `ResolvedTime` | `f64` | An audio time resolved from a timing map, never stored | Compares; gives seconds for an audio API or a display |
| `TimeShift` | `f64` | A signed span between audio moments, never stored | Moves a `ResolvedTime` earlier or later |
| `LaneIndex` | `u16` | A lane, counting from 0 | Moves by a checked `LaneOffset`; gives its number to a view |
| `LaneOffset` | `i32` | A signed shift across lanes, never stored | Moves a `LaneIndex` if the result fits |
| `LaneCount` | `NonZeroU16` | A number of lanes | Names its last and middle lanes; gives its number to a view |
| `LaneSpan` | Two `u32` | The lanes a lane position covers | Tells whether it fits a chart or overlaps another span |
| `Decimal` | `i64` millionths | A quantity the ruleset defines, such as a plane coordinate | |

---

## Extensibility

The test is whether games structurally unlike StepMania fit without a core change.

### The dividing line

**The core models structure. The plugin models semantics.**

Structure is what generic editing operates on: when an object happens, where it is, its geometry,
what it contains. Semantics is what a plugin renders and judges.

This matters because select, move, copy, paste, resnap, stretch and delete need only structure.
They work on a Project Sekai slide without knowing what a slide is.

### Transforms that need the plugin

A horizontal mirror must turn a left-flick into a right-flick, and nothing in the core knows that.

**Semantically meaningful transforms need plugin participation**, wherever the attribute is
stored. Promoting flick direction to a core field would not help, because the core still would not
know that mirroring inverts it. The format's job is to make structure addressable so a plugin hook
has something to operate on.

Today the editor's mirror is structural: it flips lane positions across the chart, leaves plane
positions alone, and relies on the ruleset's check to refuse a result the game cannot play. The
plugin's [note changes](rulesets.md#note-changes) rewrite a note's kind on request, but no hook
yet lets a plugin invert a direction during a mirror.

### Project Sekai

| Feature | Representation |
|---|---|
| Tap | `Lane`, `Instant`, kind `tap` |
| Note spanning lanes | `Lane { width }` |
| Hold | `Lane`, `Sustain` |
| Flick | `Instant`, kind `psk.flick`, direction in `ext` |
| Trace / slide | `Path`, one point per waypoint |
| Slide changing lane | each `PathPoint` carries its own `Lane` |
| Visible or invisible relay point | `PathPoint.ext` |
| Slide ending in a flick | child `Instant`, kind `psk.flick`, on the end tick |
| Curved segment | `PathPoint.ease` |
| Critical (gold) | `ext` |

Critical is the instructive one. Any note type can be critical, so modelling it as a kind would
multiply the vocabulary.

### Arcaea

| Feature | Representation |
|---|---|
| Floor note | `Lane`, index 0 to 3 for `.aff` lanes 1 to 4, `Instant` |
| Floor hold | `Lane`, `Sustain` |
| Arc | `Plane`, `Path`, kind `arcaea.arc` |
| Arc easing (`s`, `b`, `si`, `so`, ...) | `PathPoint.ease`: `linear` for `s`, `arcaea.<name>` otherwise |
| Arctap on an arc | child object, `Instant` |
| Colour, trace-only, timing group | `ext` |

Both playfield geometries appear **in the same chart**, which Arcaea requires: floor notes are
lanes and arcs are not.

Timing groups, which give a set of notes their own scroll timing in both Arcaea and Quaver, stay in
`ext`. Quaver's editor layers are a different thing, grouping notes only while editing, and would
fit the core [layers](#layers); charter has no Quaver plugin, so nothing maps them yet. Two games
wanting timing groups would normally argue for core structure, but grouping here needs none,
because it is **keyed by value**: objects sharing
`arcaea.timing_group: 1` are in a group because they carry the same value, and nothing points at
anything.

That is why no object carries an identity. Identity would only become necessary if something had
to reference **one specific object** rather than share a value with it, and nothing in the surveyed
games does. The editor's selection follows the same principle and names a note by its tick, lane
and kind; see [Editing](editing.md#selection-identity).

Neither game has a ruleset plugin in charter yet. These tables test the format's shape, not
shipped support.

---

## Extensions

Metadata, charts, timing events, objects, children and path points each carry:

```
Extensions = Map<Key, Value>
```

Keys are `<namespace>.<name>`, where the namespace is `ruleset.id` or a key in
[`plugins`](#ownership). The core preserves every entry [by value](#serialization). In memory a
map is one sorted vector of entries rather than a tree, so a small map costs one allocation; it
still reads and writes as a JSON object, and each value is an owned JSON value.

`Value` is opaque to the core. The owning plugin deserializes it into its own types, which is
where validation belongs: the core cannot know that `arcaea.color` must be blue or red, and the
arcaea plugin cannot avoid knowing it.

The failure this prevents is real and shipped: **ArrowVortex** ignores keysounds on SM load while
its saver writes `#KEYSOUNDS`, so opening and saving a keysounded file silently loses them.
**Editor on Fire** does the opposite, retaining unknown MIDI tracks in a raw list and writing them
back.

For import/export adapters, the intended loss-reporting contract is testable:

> A same-format round trip should preserve the format's data by value and produce an empty loss report.

Core JSON read/write preserves extensions by value. Every plugin import and export returns a
`left_out` list that charter shows when the conversion finishes; the Tap Tap Revenge exporter, for
one, lists layer presentation, markers and the preview among what its files cannot hold. Whether
each adapter lists *everything* it drops is checked adapter by adapter, not guaranteed by the
format. See [Ruleset plugins](rulesets.md#loss-reports) and
[export loss reporting](research/topics/export-loss-reporting.md).

Extensions do not make `.osu` able to hold a warp;
[structural incompatibility](research/formats/interoperability.md) is unaffected by anything
charter does.

`ext` holds data from outside charter or semantics owned by a plugin. Charter's own structural
concepts get fields.

---

## Serialization

Versions 0 and 1 use JSON. It works with serde and standard tooling, but cannot carry comments.
[Research](research/topics/primary-format.md#unselected-native-format-proposals) compares
alternative encodings; no replacement has been selected.

The file is [I-JSON](https://www.rfc-editor.org/rfc/rfc7493): UTF-8, no duplicate keys, and no
number beyond the range or precision of an IEEE 754 double, so an integer lies within
±(2^53 - 1). A reader rejects a duplicate key, at any depth, instead of picking a winner, because
parsers disagree on which one wins. The number rule reaches into opaque values too, including an
integer spelled as a float such as `9007199254740993.0`, so a plugin needing an exact 64-bit
integer stores it as a string.

Readers parse each number to the nearest double. Charter enables serde_json's `float_roundtrip`
feature so full-precision values survive a round trip; without it, some values can change.
The `full_precision_numbers_survive_a_round_trip` test in
`crates/charter-document/src/json.rs` pins this behavior.

A round trip preserves the document by value: key order, whitespace and number spelling may
change, and values may not. The writer pretty-prints and omits optional fields holding their
default, so re-saving an unedited file adds nothing to it. That covers an absent `Option`, an
empty `settings`, `plugins`, `samples`, `markers`, `charts`, `layers`, `objects`, `children` or
`ext`, `width: 1`, `ticks_per_beat: 960`, `view: "shown"` and `locked: false`. Required keys are
written even when empty: a timing's `"events": []` and a marker's `"text": ""`.

`ValidDocument::to_json` serializes the typed document directly, with no intermediate JSON tree.
It refuses output over 64 MiB with `TooLarge`, since the reader would not read it back.

## Worked example

This document exercises the things easiest to get wrong. It is also the fixture: tests read the
last `json` block on this page, check that it reads, validates and writes back unchanged by value,
and that tick 61440 is grid position `16:0:0`, measure 16, in 7/8.

```json
{
  "format_version": 1,
  "ruleset": { "id": "arcaea", "version": "1.2.0" },
  "settings": { "sky_input": true },
  "plugins": {
    "swing": { "version": "0.2.0" },
    "osu":   { "version": "0.1.0" }
  },
  "metadata": {
    "title": "...", "artist": "...", "audio": "song.ogg",
    "preview": { "start_seconds": 42.5, "length_seconds": 15.0 }
  },
  "samples": {
    "clap": "keysounds/clap.wav",
    "kick": "keysounds/kick.wav"
  },
  "timing": {
    "anchors": [ { "tick": 0, "seconds": -0.014 } ],
    "tempo": 174.0,
    "events": [
      { "tick": 30720, "kind": { "stop": 0.5 } },
      { "tick": 61440, "kind": { "time_signature": [7, 8] } },
      { "tick": 61440, "kind": { "other": { "name": "swing.groove", "value": 0.62 } } }
    ]
  },
  "markers": [
    { "tick": 0,     "kind": "section", "text": "Intro" },
    { "tick": 61440, "kind": "section", "text": "Drop" }
  ],
  "charts": [
    {
      "name": "Future",
      "lanes": 4,
      "settings": { "rating": 10, "style": "touch" },
      "ext": { "osu.approach_rate": 9.2 },
      "objects": [
        { "tick": 0, "position": { "lane": { "index": 0 } },
          "kind": "tap", "shape": "instant", "sample": "kick" },
        { "tick": 240, "position": { "lane": { "index": 3 } },
          "kind": "hold", "shape": { "sustain": { "duration": 480 } } },
        { "tick": 960, "position": { "plane": { "x": 0.5, "y": 0.0 } },
          "kind": "arcaea.arc",
          "shape": { "path": { "points": [
            { "tick": 1920, "position": { "plane": { "x": 0.75, "y": 1.0 } },
              "ease": "arcaea.si" }
          ] } },
          "children": [
            { "tick": 1440, "position": { "plane": { "x": 0.62, "y": 0.5 } },
              "kind": "arcaea.arctap", "shape": "instant" }
          ],
          "ext": { "arcaea.color": "blue", "arcaea.timing_group": 1 }
        }
      ]
    },
    {
      "name": "Beyond",
      "lanes": 4,
      "settings": { "rating": 12 },
      "timing": {
        "anchors": [ { "tick": 0, "seconds": -0.014 } ],
        "tempo": 174.0,
        "events": [ { "tick": 15360, "kind": { "warp": 1920 } } ]
      }
    }
  ]
}
```

`ticks_per_beat` is absent, so it is 960: the `stop` sits on beat 32 and the 7/8 signature begins
on beat 64.

The first anchor's `seconds` of `-0.014` means tick 0 falls 14 milliseconds **before** the audio begins.

The file shows both playfield geometries in one chart; a second difficulty overriding the song
timing, anchor included, with a warp the first does not have; a keysound referencing the
file-level bank; and a non-ruleset `swing` plugin contributing a timing event. An `osu.` key also
survives an import, declared because its data is present and for no other reason.

---

## Known gaps

- osu! places objects in milliseconds, which do not land on ticks under variable tempo. Charter
  reads only `.osu` timing points today, through the shipped `osu_mania` ruleset, and
  [rounds](#off-grid-sources) each red line onto a tick; it neither imports nor exports `.osu`
  notes, and importing them would round them the same way. The format's first draft accepted that
  loss because osu! was to be an export target, not a primary format. Whether osu! becomes primary
  is [still open](research/topics/primary-format.md).
- Anchors are the tempo model rather than editor-only project data. They keep authored times exact
  and avoid drift from cumulative BPM rounding.
- Importers do not yet keep rounded originals in `ext`, and nothing reports unreachable objects on
  warped ticks.
- The host does not yet confine resource opens to the song's folder.
