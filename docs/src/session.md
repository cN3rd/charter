---
type: Design Note
title: Sessions and activities
description: Ownership of concurrent work, file decisions and recovery between the view and host.
---

# Sessions and activities

The headless session owns the open song and application decisions; the view translates input
and keeps drawing state, while the host performs I/O. This boundary lets file flows, timing
searches and recovery be checked without a window. See [Architecture](architecture.md) for
the larger dependency direction, [Editing and history](editing.md) for checked song changes,
and [Audio and playback](audio.md) for the device boundary.

## The loop

User actions and host results enter the session as different kinds of input. The session
decides what changes, then hands the host work it cannot do itself. A few results go straight
to the view for drawing, such as a spectrum texture; they are not application facts to retain
in the model.

<a id="requests"></a>

The host handles dialogs, files, playback devices and background jobs. Keeping those effects
outside the session means a song edit or a file decision need not depend on egui, a filesystem
or a player. Work staged by the session is drained by the host rather than started by a
widget or a worker.

<a id="tickets-and-generations"></a>

An asynchronous answer belongs to the activity that requested it, not just to a filename or
an operation kind. A cancelled or superseded activity rejects its late answer; the host also
stops cancellable work whose identity the session no longer holds. Reopening the same song
path creates a new generation, so even an answer for the same path cannot be applied to it.
Recovery acknowledgements use both song identity and document revision to distinguish a
current write from an older one.

## Activities

Save, song replacement, audio preparation, timing search, installs, export and clipboard
reading can overlap. Each activity keeps the identity and data needed for its own phases,
completion and cancellation; one global mode would conflate unrelated work. A simple
presence-or-absence question needs no larger state machine. The session coordinates these
owners, including which question takes priority, rather than having widgets choose when to
mutate the song.

<a id="installing-a-song"></a>

Opening, importing, restoring or creating a song installs a new generation. Pending timing
review, audio preparation, export results and song-specific clipboard work cannot be carried
over merely because the new song names the same files. In particular, a timing search cannot
borrow the previous song's decoded audio. See [Audio](audio.md#identity-and-caches).

## Saving

Saving writes a consistent song that includes edits already accepted when the save is
handled, not stale bytes from an earlier request. Only a confirmed successful write marks
the song and its artwork saved. Read-only songs can still be saved as they stand, though
edits and history replay remain read-only.

<a id="what-the-host-writes"></a>

Saving does not overwrite unrelated project assets: an existing audio destination is reused
only when its bytes match, and an unrelated picture with the artwork's name is preserved.
A failed audio copy leaves no partial copy. A failure before the song file is replaced
leaves the old file untouched; restoring any earlier artwork change is best effort.

On Unix the containing folder is synced. If that sync fails, the new song file may already
be present but its survival after power loss is uncertain. On Windows only the file is
synced, because a safe folder sync is unavailable through the standard library. Recovery
files and snapshots follow the same durability policy; disposable
[analysis caches](audio.md#identity-and-caches) do not.

Save completions are matched by order while the host writes synchronously. Out-of-order
writes would need their own identities to avoid marking the wrong song saved.

## Unsaved changes, closing and replacing

A song is modified when its history differs from the saved step or its artwork is unsaved.
Replacing it or closing first offers to save, discard or cancel those changes. Choosing save
holds the original operation until that save succeeds; failure or cancellation keeps the
operation from proceeding. Closing and a replacement both use this protection rather than
discarding the current song while a dialog or write is pending.

## Questions

Concurrent activities may ask different questions. File-safety questions, including recovery
and unsaved changes, take precedence over timing-search questions. The view combines session
questions with its own install help and windows to decide both the visible modal and keyboard
ownership; a hidden modal must not let lane keys edit the song. An ambiguous import or export
format choice belongs to the particular question, so a later choice starts afresh even when
its options look the same.

## Timing search

An external search retains the audio file, resolution and tracker with which it began.
Download or CPU-fallback questions remain part of that search; declining or cancelling stops
it, and the host stops the running tracker. A found result must still fit the open song when
it arrives **and** when the user accepts it. Otherwise it is not applied. Accepted timing
replaces the applicable timing as one undoable edit; [Automatic timing](autotiming.md)
describes the trackers.

<a id="tool-installs"></a>

Tool installs have their own activity identities. Changing a tool's configured path cancels
its pending install instead of letting a late completion replace the new setting.

## Audio preparation

A new audio choice starts new preparation with its own identity and pauses playback of an
audio file the song no longer wants. Decoded samples become playable independently of waveform,
spectrum and onset analysis. A later analysis failure cannot revoke playback; results for a
superseded load are ignored. See [Audio and playback](audio.md#decode-once-publish-progressively)
for the source and cache boundaries.

## Clipboard

Copy uses ticks relative to the earliest selected note and writes JSON under `charter_notes`
to the system clipboard, so arbitrary clipboard text is not mistaken for notes. A menu paste
reads the clipboard asynchronously for its target tick. Its answer cannot paste into a
replacement song or paste twice after a manual paste has taken over; absent or empty clipboard
text falls back to the last notes copied in this session. Invalid text does not crash the
editor. [Editing](editing.md#copy-paste-and-duplicate) covers how notes land.

## Import and export

Formats and their loss reports belong to [ruleset plugins](rulesets.md#song-import-and-export).
Import reads any companion files beside the chosen input, resolves an ambiguous extension
through a fresh format choice, and opens the converted song as unsaved through the usual
unsaved-changes flow. Information the plugin could not import is reported, not silently
represented as a lossless conversion.

<a id="export"></a>

Export similarly reports what its plugin leaves out. It writes the main file and any
companions through staging files, refusing overlapping destinations or an already occupied
stage. Companions are published before the main file, but several renames cannot be atomic:
a failure may leave some outputs replaced, and a stage that could not be removed can block
retry. Unlike a save, exports are not synced. Replacing the song stops listening for an
export result but does **not** cancel a host worker already writing those files.

## Autosave and snapshots

These are different recovery promises. Autosave keeps one recovery file for a modified song,
including unsaved artwork and paths needed to restore it. Snapshots are dated copies of the
document without artwork, taken when its revision changes whether or not the song is marked
modified. Snapshot retention removes only files matching its own naming pattern, not other
files in that folder. Autosave is on by default; snapshots are opt-in.

### Planning

The host receives an immutable recovery plan: deciding when to write cannot directly edit
the song. There is no plan while closing or while a restore offer is waiting. Writes carry
the song generation and revision; only a matching acknowledgement counts as current.
A failed write waits for a later deadline rather than pretending the old revision was saved.
Undoing to the saved step or saving clears an unneeded autosave and removes its recovery file.
This freshness check is not the [history mark](editing.md#revision-and-history-mark) used for
undo and artwork identity.

### Writing the autosave

The recovery file is `recovery.json` in Charter's data folder. Restore reads it through the
normal song checks and treats the restored song as unsaved. Invalid text paths are not reused
as save destinations; older recovery files without audio or artwork still read, while unknown
keys are refused. Artwork is embedded, and the file has no whole-file size cap before the
initial parse; the document size limit alone does not bound it.

An unreadable recovery file may contain the only copy of unsaved work. The host moves it aside
as `recovery-unreadable.json` where possible; if that name is taken or the move fails, it
protects the original instead of overwriting or deleting it. A write or removal with uncertain
folder-sync durability is likewise protected until recovery is checked.

### Writing snapshots

When no usable destination is available, a snapshot is skipped and its revision remains due.
Snapshot writes follow the song file's sync policy; pruning only the dated snapshot files
still requires the folder's changes to be durable. See the [files guide](guide/files.md) for
locations and settings.

## Limits

<a id="file-drops"></a>

Charter currently cannot receive dropped files under Wayland, so it asks users there to
choose files instead. Recovery-file sharing assumes one host: moving an unreadable file aside
is not an atomic claim against another process using the same data folder. Export publication
is neither atomic nor durable in the way a save attempts to be; its running worker cannot be
cancelled by replacing the song.
