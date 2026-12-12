---
type: Design Note
title: Automatic timing
description: How charter drafts a song's tempo map from its audio with two external trackers, what each stage does and where it runs, how the tools and weights are found, downloaded and checked, and how well the estimate matched human maps.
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

No inference runtime is linked into charter. `.github/check-layers.py` rejects `burn` and
`cubecl` dependencies in the workspace ("inference dependencies belong in external tracker
binaries"). The executables and their weights are optional downloads, kept in charter's data
folder and never in the repository or a package; [Packaging](packaging.md#timing-executables-and-weights)
lists what a package leaves out.

The guide's [Timing](guide/timing.md) chapter covers the menu items and the review of a result.
[Sessions](session.md#timing-search) covers the search's ticket, questions and the check that a
result still fits the open song. This chapter covers what happens to the audio, how the tools
are found and trusted, and how well the estimates have done.

## The two pipelines

| | Beat This! | Mapperatorinator |
|---|---|---|
| Menu item | Timing › Find timing with Beat This!… | Timing › Find timing with Mapperatorinator… |
| Executable | `beatthis-cli` from [cN3rd/beatthis-cli](https://github.com/cN3rd/beatthis-cli), about 3 MB | `timingator-cli` from [cN3rd/timingator-cli](https://github.com/cN3rd/timingator-cli), about 22 MB |
| Weights | the authors' `final0.ckpt`, kept as `beat_this-final0.ckpt`, 81 MB | `timingator-v32-f16.gguf`, 416 MB |
| Audio it reads | mono 22,050 Hz 32-bit float WAV on stdin | mono 16,000 Hz 32-bit float WAV on stdin |
| Command | `beatthis-cli --weights <path> --audio -` | `timingator-cli --weights <path> --audio - --device gpu --progress`, or `--device cpu` |
| What it prints | one JSON line, `{"beats":[...],"downbeats":[...]}`, in seconds | NDJSON progress lines, then one line of timing points |
| Charter's own work | refinement, counting, segmentation and fitting in `charter-autotiming` | each point becomes a section |
| Device | the CPU, through burn's flex backend (per the tool's repository) | the graphics card; the CPU only after the user agrees |

Both pipelines start from the same audio. The worker shares the player's decoded track, at the
audio's own sample rate, only when it belongs to the song's current audio file and the session's
current audio-load ticket; reopening the same path never lends a track decoded for an earlier
load. Otherwise, as when decoding has not finished, the worker decodes the file itself. The
search keeps that source through a download question and a CPU retry. `charter-audio` mixes the
track to mono and resamples it with its band-limited resampler (rubato) to the tracker's rate. A
separate thread writes it to the child's stdin as a RIFF/WAVE stream of 32-bit IEEE floats, so a
full pipe cannot stall the reads of stdout and stderr. Charter keeps at most 64 KiB of the
child's stderr and quotes it when the child exits unsuccessfully. On Windows the child starts
without a console window.

A failure to start the child, a non-zero exit, empty output or a line that does not parse fails
the search with a reason, rather than appearing as a song with no beats.

<a id="stages"></a>

## Beat This! and the fitter

The pipeline follows what the [beat-detection survey](research/topics/beat-detection.md)
recommends: a neural beat tracker for robustness, then classical signal processing for the
precision a chart needs. Charter supplies its own segmentation and tempo fitting in
`charter-autotiming`.

| Stage | What it does | Where |
|---|---|---|
| Beats | [Beat This!](https://github.com/CPJKU/beat_this) (Foscarin, Schlüter and Widmer, ISMIR 2024, MIT code and weights) turns a 50 fps log-mel spectrogram into a beat and a downbeat logit a frame; peaks above one half are the beats. This row describes the published model, not code in this repository | external `beatthis-cli` |
| Onsets | Spectral-flux peaks, each moved back to where its hit starts: where a 5 ms trailing mean of the rectified audio first climbs a tenth of the way from the quiet before the peak to the peak, as a mapper marks a hit | `charter-audio` |
| Refinement | The tracker's beats sit a steady few tens of milliseconds from the onsets. The lag is learned first, as the song's median distance from each beat to its nearest onset within 80 ms; after that shift each beat moves onto the nearest onset within 30 ms, and a beat without one counts a quarter as much in the fit | `charter-autotiming` |
| Counting | Beats are counted against the song's median gap: a gap of about two counts as a missed beat, so a stretch the tracker followed at half tempo stays on the song's grid, and a beat less than half a gap after the one before is an extra one, dropped | `charter-autotiming` |
| Segmentation | The partition of beat number against time into straight lines with the least squared error plus a cost for each line, half as much again for a line that does not start on a downbeat, at least eight beats a line. It runs twice; the second time leaves out beats farther from their line than 20 ms or three times the line's spread, whichever is wider, so a tracker mistake neither bends a tempo nor splits a stretch | `charter-autotiming` |
| Fitting | Weighted least squares a line. The tempo snaps to a whole, half or third BPM when the snapped grid stays within 5 ms of the fitted one across the line, and is rounded to three decimal places otherwise. Lines whose beats scatter wider than 20 ms are dropped, unless every line does, and their neighbours' grid carries through | `charter-autotiming` |
| Meter and timing | Bars as long as the downbeats are most often apart, four beats when the downbeats do not say; each line becomes a [section](format.md#anchors) starting on its first downbeat | `charter-autotiming`, `charter-document` |

Charter marks a beat as a downbeat when one of the tracker's downbeats is within a millisecond of
it. It reuses the onsets the song's analysis already found, and finds them itself only when
there are none yet; [Audio and playback](audio.md#analysis-used-by-the-view) covers that
analysis. Fewer than eight counted beats fail with "the audio has too few beats to fit a tempo
to". A fitted tempo or start beyond what the format holds fails too, instead of being clamped.

<a id="mapperatorinators-super-timing"></a>

## Mapperatorinator's timing points

`timingator-cli` is a Rust port of the super timing generator in
[Mapperatorinator](https://github.com/OliBomby/Mapperatorinator). Its V32 model hears
16.4 seconds of audio at a time and writes beat, measure and timing-point events; twenty passes
at shifted offsets are fused into one beat grid and then into osu! timing points.
[Timingator integration and evaluation](mapperatorinator.md) records how the port was made and
checked.

The model writes the timing points itself, so charter fits nothing to them. The tool prints one
JSON object a line:

| Line | Charter's response |
|---|---|
| `{"progress":{"done":…,"total":…}}` | Shows the share of windows decoded |
| `{"no_gpu":true}` | Asks whether to run on the CPU instead |
| `{"points":[{"offset_us":…,"ms_per_beat":…,"meter":…},…]}` | Takes these as the result |

Each point becomes a section, as an imported osu! red line does: its start is `offset_us`
microseconds, its beat `ms_per_beat` milliseconds, and its bar `meter` beats. A meter outside
1 to 65,535, or a time or beat length the format cannot hold, fails the search and names the
value ("the model found a bar of … beats"). No points fail it with "the model found no timing in
the audio", and output that ends without a points line fails it too.

When wgpu finds no graphics card, or only a software renderer, `timingator-cli` prints
`{"no_gpu":true}` and exits before reading audio or loading weights. Charter then keeps the job
and asks whether to run it on the processor, which the guide warns can take more than fifteen
minutes a song. Agreeing runs the same job again with `--device cpu`; declining ends the search.

Super timing turns small differences in its input into different results. The same song decoded
by symphonia and resampled by rubato, as charter does, or by ffmpeg, as upstream's command line
does, can come out with different timing points.

<a id="in-the-editor"></a>

## Finding the tools

The host looks for each tracker's executable in this order:

1. The path configured under Settings > Sounds.
2. Beside the `charter` executable.
3. In the tool's folder in charter's data folder, such as `<data>/beatthis-cli/`.
4. On the `PATH`.

A candidate must be a file and answer `--version` within two seconds. ffmpeg's search is
narrower: only its configured path and the `PATH`, asked `-version`. Probes run off the
window's thread. On Windows the executables are named `beatthis-cli.exe` and
`timingator-cli.exe`.

## Downloads and consent

If a search finds the executable, the weights or both missing, it stops and asks before
downloading. The question says what is fetched, from where, and how large it is, and ends
"Nothing about the song is sent." Settings > Sounds can also install an executable alone.
Downloads run on a worker, with progress in the status bar.

### Executables

Prebuilt executables exist for Linux x86_64 and macOS arm64 (`.tar.gz`) and for Windows
x86_64 (`.zip`). On any other system, a missing executable fails the search with advice to build
it from its repository and set its path in Settings > Sounds; there is nothing to download.

An install takes these steps, checking for cancellation between them:

1. Ask `github.com/<repo>/releases/latest` for its redirect and read the release tag from it.
2. Fetch that release's `SHA256SUMS.txt`, at most 64 KiB, and take the line for this platform's
   archive.
3. Download the archive, refusing more than 256 MiB or a body shorter than its stated length,
   and hash it while writing. A wrong SHA-256 fails the install.
4. Sync the archive, extract only the executable's entry without trusting the paths stored in
   the archive, sync it and make it executable.
5. Run the new executable with `--version`, then put it in place, keeping the one it replaces as
   `<cli>.previous`.

Partial files are removed after a failure or cancellation.

This install is not pinned. It follows each repository's newest release, so two machines that
install on different days can get different builds. The checksum comes from the same release as
the archive, which catches a corrupt or truncated download but does not show who published it.

### Weights

The weights' addresses and SHA-256 are fixed in the host's source:

| Tracker | Fetched from | Kept as | SHA-256 |
|---|---|---|---|
| Beat This! | `https://cloud.cp.jku.at/public.php/dav/files/7ik4RrBKTS273gp/final0.ckpt`, the authors' server | `beat_this-final0.ckpt` | `8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331` |
| Mapperatorinator | `https://huggingface.co/cnf3rd/timingator-v32-f16-gguf/resolve/main/timingator-v32-f16.gguf` | `timingator-v32-f16.gguf` | `8554fca86c384d633442205a20f48b1072a1c842d82e2346bfc80e0811fd2792` |

A download goes to a partial file beside its destination, is hashed as it is written, is synced,
and is renamed into place only when the hash matches. A body shorter than its stated length or a
different hash fails the download and removes the partial file. The Hugging Face address names
the repository's `main` revision rather than a commit, so a changed file there is refused by the
hash check instead of being used.

Once the file exists, later searches use it without hashing it again. There is no size limit on
a weights download beyond the stated length; a larger file is written in full before its hash
fails.

The weights' licences, and the caveats about their training data, are in
[Licensing](research/constraints/licensing.md).

## Cancelling and one search at a time

`CancelTiming` can stop a search in any phase. Shift+Esc invokes it even while a text field has
focus, but does not bypass a modal question or latency calibration that
[owns the keyboard](ui.md#keyboard-ownership). Declining the search's download or CPU question
also ends the search.

- **While asking** to download or to use the CPU, declining drops the waiting job.
- **While downloading**, the worker stops at its next check and removes its partial files.
- **While running**, the host immediately requests termination of the child. If cancellation
  races with startup, registering the child sends the kill request.

The host keeps a stopped worker until it has finished. Until then, a new search is refused with
"a timing search is already running", so two trackers never run at once and a cancelled search's
late result is never delivered. Installing another song cancels the search the same way. A
result that does arrive is still checked against the open song's audio and resolution before it
can be used; [Sessions](session.md#timing-search) covers that check and the undo step.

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

These are recorded measurements of the Beat This! pipeline. They are not rerun by the test
suite, and no comparable table exists here for Mapperatorinator in charter; its port's checks
are in [Timingator integration and evaluation](mapperatorinator.md).

## Known gaps

- A beatless or sparse intro can still come out as a stretch or two at a wrong tempo.
- Stops, count-ins and the ×2, ÷2 and off-beat alternatives are not estimated yet.
- Executable installs follow the latest release and check it only against that release's own
  checksum list.
- Existing weights are trusted by name; they are hashed only when downloaded.
