---
type: Design Note
title: Sessions and activities
description: The headless model between view and host; actions, requests, answers and tickets, saving, file flows, questions, clipboard, import and export, and recovery.
---

# Sessions and activities

`charter-session` is the model in charter's Model–View–Update loop. A `Session` holds the
plugins, settings, the open song, playback and analysis state, the timing search, artwork, the
clipboard, the message shown to the user, the questions waiting for an answer and the work waiting
for the host. It does not depend on egui, so every flow on this page is tested without a window.
[Architecture](architecture.md) places it between the view and the host;
[Editing and history](editing.md) describes the song it edits, and
[Audio and playback](audio.md) the audio it asks for.

## The loop

The session has three entry points.

- `update(Action) -> Option<Outcome>` applies something the user did: a key, a click, a
  dialog's choice. The view sends it.
- `answer(Answer) -> Option<Outcome>` applies something the host did or noticed: an opened
  file, decoded audio, a written export, a found tempo. The host sends it through the view's
  `Window::answer`, which passes it to the session and then updates its own drawing state.
- `take_requests() -> Vec<Request>` hands the host the work waiting for it, in the order it was
  asked for.

An `Outcome` is the little the view must do in reply that the session cannot. Most actions and
answers return none.

| `Outcome` | What the view does |
|---|---|
| `SpectrumReady { file, spectrum }` | Upload the spectrum texture; the session does not keep it |
| `TimingFileRead(text)` | Read another program's timing into the timing window's import |
| `FfmpegFound { binary, offer }`, `TrackerFound { tracker, binary }` | Show which tool was found, closing its install help when one was |
| `FfmpegProgress`, `FfmpegInstalled`, `FfmpegFailed` | Show the FFmpeg install's progress or end |
| `TrackerInstallProgress`, `TrackerInstalled`, `TrackerInstallFailed` | The same for a tracker install |
| `LayerRenamed` | Leave the layer row's name field |
| `ChartOpened` | Reset per-chart view state |
| `TimingEdited(Option<Refusal>)` | Keep or reject the timing window's edit |

`Action` has 131 variants. They cover layers; cursor, snap and zoom; lane-key entry; selection
and note transforms; the clipboard; undo and redo; timing edits; playback, metronome and rate;
markers and sections; file flows; settings; answers to questions; and the timing search. A few
exist for the view's frame rather than for a user gesture: `CheckAudio`, `EndFrame`,
`CloseRequested` and `CloseSent`. `Here(tick, action)` runs one action with the
cursor moved to `tick` and puts the cursor back afterwards, which is how a context menu acts where
it was opened.

### Requests

A `Request` is something only the program hosting the window can do.

| Kind | Requests |
|---|---|
| Dialogs | `Open`, `SaveAs`, `ChooseAudio`, `ChooseArtwork`, `ChooseSnapshotFolder`, `ChooseFfmpeg`, `ChooseTracker`, `ChooseTimingFile`, `ChooseImport`, `ChooseExport` |
| Files | `Write`, `OpenPath`, `CopyAudio`, `DropAutosave`, `ReadTags`, `ReadArtwork`, `DecodeArtwork`, `WriteExport` |
| Playback | `Play`, `Pause`, `Seek`, `Rate`, `Volume`, `Preview` |
| Background jobs | `LoadAudio`, `FindTiming`, `DownloadWeights`, `FindTimingOnCpu`, `InstallFfmpeg`, `InstallTracker`, `ReadClipboard` |

Every background job and `WriteExport` carries a `Ticket`. Playback requests and answers carry
none: they address the one player.

### Tickets and generations

A `Ticket` names one asynchronous job. The session mints it, keeps it in the activity that asked,
and the host keeps it with the job's receiver. Each answer from a job pairs the ticket with a
result type for that kind of job (`TimingJob`, `AudioJob`, `InstallJob`), so an untagged worker
result cannot reach the session. The session drops an answer whose ticket its activity no longer
holds; that is how a cancelled, superseded or replaced job's late reply is ignored without
special cases.

The host checks the same identity from its side. Each frame, before and after the view runs, it
cancels any clipboard read, audio preparation, timing search, FFmpeg install or tracker install
whose ticket the session no longer holds.

A host frame runs in this order: `CheckAudio`; that reconciliation; requests served until
`take_requests` returns none, each request's answers dispatched before the next request; audio,
player, timing, FFmpeg and export workers polled and their answers dispatched; FFmpeg and tracker
probes refreshed; the view; reconciliation again; a finished clipboard read; the probes again;
requests served again; then the [recovery plan](#planning). Requests are therefore taken both
before workers are polled and after the view has run, so a frame's actions reach the host in that
same frame.

The `generation` counts songs installed in the session and changes each time one is. The view
uses it to drop per-song drawing state, and recovery uses it to refuse an acknowledgement meant
for an earlier song. Tickets and generations are `u64` counters that wrap rather than overflow.

## Activities

An activity owns one piece of concurrent work: its identity, the data each of its phases needs,
how it completes and how it is cancelled. Several run at once; the session has no single mode
for the whole application.

| Activity | Phases and payload | Completes | Cancelled by |
|---|---|---|---|
| Save | the staged destination; how many save answers are due | `Saved` answer | song replaced before the drain; an answer for the old song is then not due |
| Song replacement and close | `FileFlow<Discard>`: idle, asking, or saving with the held operation | carrying the operation out | answering Cancel |
| Restore offer | the kept song, path, audio and artwork | `AnswerRestore` | declining |
| Tag offer | where accepted tags go; the title and artist that would change | accepting or dismissing | the same |
| Format choice | the file waiting and its matching formats, under a ticket | `ChooseFormat` | `CancelFormat` |
| Export | ticket, main path, companions, the message to show | `ExportWritten` | song replaced |
| New-song draft | the draft's audio and its one tag decision | `CreateSong` | `CancelNewSong` |
| Audio preparation | the wanted file and its ticket | the audio's answers | the audio changing; song replaced |
| Timing search | `Finding` phase with the audio, resolution and tracker it began with | review decided | `CancelTiming`; song replaced |
| FFmpeg install, each tracker install | ticket | `Installed` or `Failed` | the path setting changing |
| Menu paste | target tick and ticket, in the open song | the matching clipboard answer | a manual paste; song replaced |

Presence-only state, such as whether a paste is waiting, stays an `Option`; exclusive phases are
enums whose variants carry their own data. Typing a lane key and holding a note belong to the open
song, so they go with it. Each held note keeps its lane, its tick and, while playing, the audio
moment of the key press in one record rather than parallel lists. A playing transport likewise
keeps its mode, the mix it started with and whether it kept the pitch together.

### Installing a song

Every way a song arrives (open, demo, restore, import, new song) ends by installing it. Install:

1. forgets any export in flight;
2. forgets the timing search's pending review and its worker;
3. resets the audio activity, so the next `CheckAudio` asks for the audio afresh with a new
   ticket, even when the new song names the same file;
4. gives the song a new save activity, clean typing state and no waiting paste;
5. advances the generation;
6. resets the artwork, keeping only a cover found in the audio's tags.

Because the audio activity resets, a timing search never borrows the previous song's decoded
track, even for the same path; see [Audio](audio.md).

## Saving

Saving is staged and drained, not performed in `update`.

- `Action::Save` stages a save to the song's file; `SaveAs` stages a save to a place the user
  chooses. A later stage replaces an earlier one, so several saves before one drain coalesce to
  the last destination.
- `take_requests` first synchronizes artwork, then flushes the staged save, then hands over the
  requests in order. The flush serializes the song as it stands at the drain, after every edit
  that came before it, so the bytes are never older than the request.
- The flush sends `Write { path, bytes }` for an in-place save of a song with a file, and
  `SaveAs { name, bytes }` otherwise. `name` is the song's file name, or for a song without one
  its title made portable: `/ \ : * ? " < > |` and control characters become `_`, and a title
  of only dots and spaces becomes `untitled`, followed by `.json`. Names Windows reserves, such
  as `CON`, pass unchanged (a marked `ponytail:`). If the song cannot be serialized, the message
  reads "Could not save: …" and nothing is sent.
- A drain without new work sends nothing, so a save is never duplicated.

A headless caller can therefore send `Save` and call `take_requests` without a frame. `EndFrame`
only moves the transport and artwork previews; it does not save.

Each save sent increments a count of answers due. The host answers `Saved`:

- `To(path)`: the song remembers `path` among recent files (ten at most), marks itself saved,
  stops carrying a dropped audio file, takes `path` as its file, and marks its artwork saved.
  The message is cleared, and an operation held for the save carries on.
- `Cancelled` or `Failed(why)`: the held operation is dropped; failure shows "Could not save:
  …".

An answer with no save due is ignored, so a stray `Saved` cannot mark the song saved.

Saving does not check whether the song is [read-only](rulesets.md#read-only-songs): a read-only
song can be saved as it stands.

> ponytail: the host completes saves synchronously, so save answers are matched by order.
> Tickets on `Write`, `SaveAs` and `Saved` are the upgrade if answers can arrive out of order
> after another song starts writing.

### What the host writes

For `SaveAs`, the host makes a project folder: a song saved as `Name.json` goes to
`Name/Name.json` beside the chosen path, unless the chosen folder already is `Name`. If that file
already exists and was not the one chosen, the save fails with "… already holds a song. Choose
that file to replace it, or another name". An empty name fails with "… cannot name a song".

Then, for either request:

1. If the song plays an audio file from elsewhere, the host copies it beside the song under the
   relative name the song gives it, so audio in a subfolder keeps that subfolder. An existing
   file there is reused only if it holds the same bytes; otherwise the save fails with "…
   already holds different audio". A failed copy also fails the save, before the song's file or
   the open song changes, and leaves no partial copy behind.
2. If the artwork is unsaved or not yet beside the song, the host writes it beside the song.
   It refuses to overwrite a different picture it did not write itself ("… already holds another
   picture named …; give the artwork another name"), and keeps the old picture's bytes.
3. The song is written whole: to `<file>.partial`, synced, renamed over the file, then the folder
   synced on Unix. A failure before the rename leaves the old file untouched. A failed folder sync
   happens after the new file is in place; the error says so, and the new file's survival across
   power loss is uncertain. On Windows only the file is synced, since the standard library
   offers no safe way to sync a folder there; a `ponytail:` comment in `disk.rs` names the
   upgrade, an OS-backed folder flush that needs no new `unsafe`. The recovery file and
   snapshots follow the same policy; the [analysis caches](audio.md#identity-and-caches) are
   written through a partial file and a rename but never synced, since a lost cache is
   recomputed.
4. If the song's write fails before it replaced the file, the host puts the old artwork back, as
   a best effort.

## Unsaved changes, closing and replacing

A song is modified when its history differs from the saved step or its artwork is unsaved.

Opening another song, the demo, a restored autosave, an import or a new song all go through the
same `Discard` flow. If the current song is modified, the replacement is held and the
`SaveChanges` question asked; otherwise it goes ahead.

| Answer | Result |
|---|---|
| Save | Stage a save to the song's file and hold the replacement until the save is answered |
| Don't save | Carry the replacement out |
| Cancel | Drop the replacement and keep the song |

Carrying out an open:

1. drops the autosave, unless the song being opened is that autosave or no song was open;
2. applies the remembered snap, dismisses any tag offer, cancels the new-song draft and remembers
   the path among recent files;
3. builds the open song, counting the opened revision as already snapshotted;
4. for a restored song, counts its revision as already autosaved, so it is not written straight
   back;
5. installs it, shows any note (an import's loss report), pauses playback, restores the
   artwork an autosave kept, and shows a cover found in the audio's tags when that audio is the
   new song's.

Closing the window uses the same flow. The view sends `CloseRequested` when the window is asked
to close; `Leaving` then moves through:

- `Staying`: no close under way. A modified song holds the close and asks; the view cancels the
  window's close meanwhile.
- `Now`: the session has decided to close. The view tells the window to close and sends
  `CloseSent`.
- `Going`: the close goes through, whatever is left.

Closing drops the autosave. A file that fails to open shows "… did not open: …", and a recent
file that was not found is forgotten.

## Questions

`Session::questions()` lists every model question waiting, highest priority first;
`question()` is the first. File questions come before the timing search's:

1. `Restore`: unsaved changes from last time can be restored.
2. `SaveChanges`: the open song has changes a replacement or close would lose.
3. `OfferTags`: the audio's tags would change the title or artist.
4. `ChooseFormat { id, importing }`: several formats share the file's extension.
5. `NewSong`: the new-song form.
6. One timing question, from the search's phase: `DownloadWeights` while asking to download,
   `RunOnCpu` when there is no usable GPU, `ReviewFoundTiming` when a result waits for review.
   Downloading and running ask nothing.

The view merges these with its own activities in one ordered inventory, which decides both the
modal to draw and whether lane keys reach the song:

1. FFmpeg install help;
2. install help for each tracker;
3. the session's questions, in order;
4. resetting the timing;
5. settings, shortcuts and about, which are modeless and may be open together;
6. calibration, the timing import and the timing window.

The first install help, session question or reset is the modal. Questions, calibration, the
install helps and the reset take the keyboard. The format question's selection belongs to its
`id`: a new question with the same options starts on the first option, not on the choice made in
the earlier question.

## Timing search

`FindTiming(tracker)` starts a search only when none is running. It needs the song's audio
("Finding the timing needs the song's audio"), and sends `FindTiming { ticket, file,
ticks_per_beat, tracker }`. The search keeps the audio file, resolution and tracker it began with.

| `TimingJob` from the host | Effect |
|---|---|
| `FindingProgress(share)` | Show progress |
| `DownloadNeeded(assets)` | Ask `DownloadWeights` |
| `DownloadProgress(share)` | Show download progress |
| `GpuMissing` | Ask `RunOnCpu` |
| `Found(Ok(timing))` | Offer it for review, if it still fits the open song |
| `Found(Err(why))` | "No timing found: …" |
| `Refused { why }` | "Finding the timing was refused: …" |

Agreeing to download sends `DownloadWeights { ticket }`; agreeing to the CPU sends
`FindTimingOnCpu { ticket }`; the same ticket carries on. Declining either ends the search. Either
answer counts only while the search is asking that question.

A found result is checked twice against the song's audio file and resolution: when it arrives,
and again when the user accepts it. If either changed, the result is not used: "The timing found
no longer fits the open song, so it was not used". An accepted result replaces, whole, the timing
the open chart edits (its own timing when it has one, the song's shared timing otherwise)
as one undoable edit: "Timing found: … BPM from …, … sections. Ctrl+Z undoes it." A refusal
reads "The timing found was refused: …". `CancelTiming` and installing a song cancel the search,
and the host kills the running tracker. [Automatic timing](autotiming.md) covers the trackers.

## Audio preparation

The view sends `CheckAudio` every frame. When the audio the song wants differs from the one being
prepared, the session mints a ticket and sends `LoadAudio { ticket, file }`. If the player is
playing a file the song no longer wants, playback pauses.

`AudioJob` answers count only for the current ticket. `Ready` records the file as playable and
its length; `Failed` shows "… cannot play: …". `WaveformReady` and `OnsetsReady` are stored with
the analysis. `SpectrumReady` passes straight to the view as an `Outcome`. A playback failure
shows the same message. A dropped audio file that could not be copied beside the song shows
"Audio not copied: …".

At the end of each frame the view sends `EndFrame`. While playing, a cursor the frame moved seeks
the player. Changed playback sounds restart playback; changed volumes restart it when clicks
were mixed into the audio, and otherwise just set the music volume. Neither restarts while the
pointer is still down, so dragging a slider does not restart playback each frame.
[Audio and playback](audio.md) covers what the host does with these requests.

## Tool installs

`InstallFfmpeg` and `InstallTracker(tracker)` mint a ticket only when that install is not already
running. Progress is shown; `Installed` sets the matching path setting; `Failed` shows "ffmpeg
did not install: …" or "beatthis-cli did not install: …" / "timingator-cli did not install: …".
Replacing settings with a different path for a tool cancels its install.

## Clipboard

**Copy** puts the selected notes on the session's clipboard, ticks counted from the earliest,
and serializes them for the system clipboard as JSON under one key, `charter_notes`, so ordinary
clipboard text is not mistaken for notes. The view takes that text each frame and hands it to the
platform. **Cut** copies, then deletes the selection.

**Paste** has two routes.

- `Action::Paste(text)` pastes at the cursor. The keyboard sends it with the text of egui's
  paste event; `Paste(None)` pastes the notes copied last in this session. Either drops any menu
  paste still waiting.
- A menu paste at a tick, `PasteHere(tick)`, keeps the tick with a new ticket and sends
  `ReadClipboard { ticket }`. The host reads the system clipboard on a worker, through
  egui-winit's clipboard adapter with the window's display handle (Wayland included), and
  answers `ClipboardRead { ticket, text }`. Only the waiting ticket pastes, at its own tick;
  empty or missing text there falls back to the notes copied last.

Text that is not notes shows "The clipboard holds no notes: copy some first (Ctrl+C)." With no
notes to paste, "Nothing to paste: copy some notes first (Ctrl+C)." A paste that finds every
place taken reads "Nothing pasted: every place is taken." A late reply cannot paste into a
replaced song, nor paste a second time after a keyboard paste; arbitrary clipboard text never
panics. How notes land is in
[Editing](editing.md#copy-paste-and-duplicate).

<a id="export"></a>

## Import and export

Formats are a plugin's; the contract and loss reports are in
[Ruleset plugins](rulesets.md#song-import-and-export). The session runs the flows.

**Import.**

1. `ImportSong` sends `ChooseImport { formats, companions }`: every plugin's formats and every
   companion file any of them names.
2. The host reads the chosen file and each companion found beside it, and answers `ImportedSong`.
   A file that cannot be read is refused like an open.
3. The session matches formats by extension. None: "… did not import: no game reads that kind
   of file". More than one: the `ChooseFormat` question.
4. The plugin converts. On failure: "… did not import: …". On success the song opens as an
   unsaved new song through the unsaved-changes flow, with its audio looked up beside the
   imported file, and the message "Imported … as a … song" plus anything left out.

**Export.**

1. `ExportSong` sends `ChooseExport { name, formats }`, suggesting the song's title, with the
   formats of the open song's own plugin. A song whose plugin is missing, or exports nothing,
   asks nothing.
2. The chosen path's extension picks the format, asking when several match; when none does, the
   first format is used and the path takes its first extension.
3. One export runs at a time: "An export is already in progress".
4. The plugin converts, given how long the audio lasts if it has loaded. A failure reads "The
   song did not export: …".
5. The session plans the files, mints a ticket, shows "Exporting …" and sends
   `WriteExport { ticket, path, bytes, beside, resources }`.
6. `ExportWritten` for the ticket and main path shows "Exported … to …", with anything left out.
   `ExportFailed` for the ticket and either the main path or one of the companions shows
   "… was not written: …". Answers for another ticket or path are ignored, so a stale failure
   cannot consume a newer success.

The host writes an export on a worker thread with its own disk handle:

- It refuses outputs that overlap each other or a staging file, and refuses to start when a
  staging file is already there ("an unfinished export already holds this staging file").
- It writes every output to `<file>.partial` first: the main file and generated files from
  bytes, `Audio` and `Artwork` copied, `M4aAudio` through FFmpeg, `SquareArtwork` fitted.
- It renames companions into place first and the main file last. Several renames cannot be
  atomic, so a failed rename reports "…; some export files may have been replaced". This is a
  marked `ponytail:`; a journal is the upgrade.
- On failure it removes the stages it made. A stage it cannot remove is reported as "leftover
  stage may block retry".
- Unlike a save, an export syncs neither the files nor the folder.

A second export requested while the host's worker is still writing, as after the song was
replaced, fails with "another export is still running". The worker is not stopped when the song
is replaced: the session forgets its answer, and the files are still written.

## Autosave and snapshots

Two independent recovery mechanisms keep work that was not saved.

| | Autosave | Snapshots |
|---|---|---|
| What | One recovery file: the song, its file and audio paths, and artwork not yet beside it | Dated copies of the song document, without artwork |
| Where | `recovery.json` in charter's data folder | `<folder>/<name>/` when kept in a folder (the chosen folder, or `snapshots` in the data folder); `autosaves/` beside a saved song |
| When | The song or its artwork is modified | The song's revision changed since the last snapshot, saved or not |
| Setting | On by default; 5–600 s after a change, default 30 | Off by default; 1–120 min apart, default 5; 1–500 kept per folder, default 20 |

### Planning

The host asks for a `RecoveryPlan` each frame. The plan borrows the open song and settings
immutably; planning advances the deadlines but gives the host no way to change the song. There
is no plan while the window is closing or a restore offer is waiting.

Each mechanism has a deadline keyed on the song's [revision](editing.md#revision-and-history-mark):

- When the mechanism is off, or the revision is the one last written, it is idle.
- Otherwise the first time it sees the new revision it sets a due time, the configured delay
  later, and waits.
- At or after the due time it writes, and clears the due time, so a failed write waits a full
  delay before retrying.

The plan also carries the song's generation and revision. The host acknowledges a written file
with `Autosaved` or `Snapshotted` carrying both, and only an acknowledgement for the current
generation and revision marks it written. A write for an older song or an older revision
leaves the new revision due.

When the song is no longer modified, as after saving or undoing back to the saved step, the
autosave deadline is forgotten and the host removes the recovery file. Saving or declining a
restore removes it too.

### Writing the autosave

The autosave file is JSON: `path` and `audio`, each left out when not valid text so a restored
song never saves to a differently named file; `song`, the document; and `artwork`, the bytes not
yet beside the song. Unknown keys are refused. Older autosaves without `audio` or `artwork` still
read. Writing borrows the checked document and the artwork bytes and serializes them directly,
with no intermediate JSON tree. Reading parses the whole file first, `song` as generic JSON and the
artwork as an array of byte values, then puts `song` back through the same open and checks as any
song, limits included. The document size limit therefore bounds the song, not the autosave:
nothing caps the file, embedded artwork included, before that first parse.

The host writes it whole, as a save is written. It tracks what the file holds:

| Status | Meaning | Effect |
|---|---|---|
| `Absent` | No recovery file of this run | Write freely |
| `Recoverable` | A readable file this run wrote or found | Replace or remove it |
| `ProtectedUnreadable` | A file that could not be read and may hold changes | Refuse to write or remove |
| `DurabilityUncertain` | A write or removal whose folder sync failed | Refuse to write or remove until recovery is checked |

Failures read "Autosave failed: …" or "Removing autosave failed: …".

At start, the host reads the recovery file. A readable one becomes the `Restore` question. An
unreadable one is moved aside to `recovery-unreadable.json` in the data folder; when that name
is taken, or the move fails, it stays where it is, protected. A move whose folder sync fails
is reported as uncertain.

### Writing snapshots

A snapshot is the song's document as saved JSON, named `"<name> <date> <time> UTC.json"`, such as
`Song 1970-01-01 00.00.00 UTC.json`, where `<name>` is the song's file name without `.json`, or
the name it would be saved under. Each folder is written whole, then listed; files of that exact
pattern beyond the number kept are removed oldest first, and the folder synced. Other files are
never touched. A snapshot beside the song needs the song to have a file; with no folder
available the snapshot is skipped, and the revision stays due.

Every failure is reported, one line per folder: "Snapshot failed: …", including "snapshot listing
failed" and "snapshot pruning durability is uncertain". An autosave failure and a snapshot
failure in the same frame are both shown.

## File drops

Under Wayland, winit does not deliver dropped files, so the app builds the session
`without_file_drops`. Messages that would suggest dropping a file suggest choosing one instead.

## Limits

- **Saves are matched by order, not ticket.** See the `ponytail:` under [Saving](#saving).
- **Export publication is not atomic** and exports are not synced; see [export](#export).
- **The export worker cannot be cancelled.** Replacing the song stops the session listening, not
  the host writing.
- **Recovery file sharing assumes one host.** Moving an unreadable file aside checks then
  renames, which is not atomic against another process using the same data folder; a
  no-replace rename is the marked upgrade.
- **Read-only songs can be saved**, since saving is not gated on the plugin accepting the song.
