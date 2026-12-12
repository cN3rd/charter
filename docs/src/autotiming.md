---
type: Design Note
title: Automatic timing
description: Why inference and tempo fitting are separate, the consent and trust constraints, and recorded timing measurements.
tags: [timing, audio, dsp, machine-learning, draft]
status: draft
---

# Automatic timing

Charter can draft a song's tempo map from its audio: where the beats fall, where the tempo
changes, and how long its bars are. It offers two trackers, each a separate executable that the
host runs as a child process:

- **Beat This!** finds beats and downbeats; charter fits the tempo map to them itself.
- **Mapperatorinator**, through the `timingator-cli` port, writes osu! timing points; charter
  uses them as they are.

Inference remains outside the editor's link graph. Optional executables and model weights can be
distributed independently without making them prerequisites for ordinary chart editing.
[Packaging](packaging.md#timing-executables-and-weights) covers installation and distribution;
the [licensing research](research/constraints/licensing.md) explains why a process boundary is
not, by itself, a legal exemption.

The guide's [Timing](guide/timing.md) chapter covers the menu items and the review of a result.
[Sessions](session.md#timing-search) explains why asynchronous results need identity and review.
This chapter records the reasons for the tracker split, the trust assumptions and the evidence
behind the timing choices. Commands and process handling belong in
[`charter-app`](https://github.com/cN3rd/charter/tree/main/crates/charter-app); fitting parameters
belong in [`charter-autotiming`](https://github.com/cN3rd/charter/tree/main/crates/charter-autotiming).

## The two pipelines

The trackers supply different kinds of evidence:

- [`beatthis-cli`](https://github.com/cN3rd/beatthis-cli) supplies beat and downbeat timestamps.
  Charter still has to turn those observations into an editable tempo map.
- [`timingator-cli`](https://github.com/cN3rd/timingator-cli) supplies a tempo map. Applying the
  Beat This! fitter again would substitute a second interpretation for the model's own result.

Both use local audio. A failed process or malformed result is a failed search, not evidence that
the song contains no beats. A result belongs to the source used for that search; reopening the
same path is not proof that the audio is unchanged.

<a id="stages"></a>

## Beat This! and the fitter

[Beat This!](https://github.com/CPJKU/beat_this) (Foscarin, Schlüter and Widmer, ISMIR 2024, MIT
code and weights) estimates musical beats; signal processing helps align them with attacks.
Charter's fitter keeps the resulting map independent of that particular tracker.

A tracker can follow the right pulse while consistently marking it after the attack a mapper
would choose. The [recorded measurements](#how-well-it-does) motivated learning that lag before
aligning individual beats. A nearby transient is not automatically a beat, and an isolated
tracker mistake should not force a new tempo section.

The output uses constant-tempo sections because those are editable chart timing, not a dense
list of uncertain beat predictions. The fitter must refuse unrepresentable times or tempos
rather than silently clamp them. Which outlier, segmentation and snapping thresholds achieve
that aim is an implementation question; their presence does not establish accuracy on unseen
music.

<a id="mapperatorinators-super-timing"></a>

## Mapperatorinator's timing points

`timingator-cli` ports the super timing generator in
[Mapperatorinator](https://github.com/OliBomby/Mapperatorinator). Its result already expresses
timing sections, so Charter imports them without a second fit, while still checking that they
are valid and representable.

CPU fallback needs a separate decision because its cost can be much greater than a GPU run.
Failure to find a usable GPU is not permission to start an unexpectedly long CPU job.

The port's [evaluation record](mapperatorinator.md) distinguishes matching upstream from matching
a human map. Small decoding or resampling differences can change super-timing results, so
agreement with upstream on fixed inputs does not guarantee identical results through Charter.

<a id="in-the-editor"></a>

## Finding the tools

Separately distributed tools need an explicit configured path as well as discoverable local
installs. This permits user-managed builds on targets without a prebuilt download. Discovery
must not block the editing window while an unresponsive candidate is probed.

[Packaging](packaging.md#timing-executables-and-weights) describes deployment locations and
supported downloads; the tool repositories own their command-line interfaces.

## Downloads and consent

Downloads are optional and require consent describing the source and size. Local inference does
not upload the song. Permission to download a missing tool or its weights is not permission to
replace the song's timing; the result still needs review.

### Executables

Executable installation is not pinned. It follows each repository's newest release, so machines
that install on different days can get different builds. The checksum comes from the same
release as the archive, which catches corruption but does not independently authenticate the
publisher.
Archive contents are untrusted too: a valid checksum is not permission to extract arbitrary
paths. A failed or cancelled installation must not activate a partial executable.

### Weights

Model downloads are different: the expected SHA-256 is fixed in the host source. The sources are
the authors' [Beat This! checkpoint](https://cloud.cp.jku.at/public.php/dav/files/7ik4RrBKTS273gp/final0.ckpt)
and the published
[Timingator GGUF](https://huggingface.co/cnf3rd/timingator-v32-f16-gguf/resolve/main/timingator-v32-f16.gguf).
A changed remote file must be refused rather than silently substituted, even when its URL names
a moving branch. Exact digests belong beside the download code, where changing the accepted
artifact is reviewed.

The weights' licences, and the caveats about their training data, are in
[Licensing](research/constraints/licensing.md).

## Cancelling and one search at a time

Cancelling a search revokes its right to change the song; it does not prove its worker has
terminated. A download can stop only at a cancellation check, and asking the operating system
to kill a child is not acknowledgement that the child has exited.

The host therefore keeps the worker's slot until it finishes instead of starting another
tracker on top of it. Late answers must be ignored, and changing songs must invalidate the old
search. Review and application remain separate: even a result accepted for review may no longer
fit the song when the user chooses to use it. See [Sessions](session.md#timing-search).

## How well it does

Against two ranked osu! maps, scored as redline's benchmark does, the distance from each of the
map's beats to the estimate's nearest grid line, allowing half and double tempo:

| Song | Map | Estimate | Within 5 / 10 / 20 ms |
|---|---|---|---|
| Camellia, *Fly to night, tonight* | one red line, 132 BPM | 132 BPM snapped over the whole body | 87% / 87% / 89% |
| School Food Punishment, *You May Crawl* | 98 red lines around 148 BPM, a live band | nine sections from 144.5 to 149.5 BPM | 34% / 57% / 89% |

Both estimates sit about 4 ms after the maps. Onsets used to sit about 20 ms after the maps'
lines, at the steepest rise of each hit's envelope; they now sit at a hit's start, a median of
2 ms from the lines. Beat This!'s own beats run about 35 ms later than the onsets on both songs,
which is why the refinement learns the lag before it looks for each beat's onset.

These are recorded measurements of the Beat This! pipeline, not a current-release accuracy
guarantee or a representative corpus evaluation. They are not rerun by the test suite. No
comparable table exists here for Mapperatorinator in Charter; its port's checks are in
[Timingator integration and evaluation](mapperatorinator.md).

## Known gaps

- A beatless or sparse intro can still come out as a stretch or two at a wrong tempo.
- Stops, count-ins and the ×2, ÷2 and off-beat alternatives are not estimated yet.
- Executable installs follow the latest release and check it only against that release's own
  checksum list.
- Existing weights are trusted by name; they are hashed only when downloaded.
- Weight downloads have no byte cap; rejecting the eventual hash is not an early size limit.
