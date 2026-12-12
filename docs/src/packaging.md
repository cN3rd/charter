---
type: Reference
title: Packaging
description: Native package builds, reproducibility controls, embedded assets and optional runtime downloads.
tags: [build, packaging, release, licensing]
status: draft
---

# Packaging

`just dist` builds a native package using the `dist` Cargo profile: a release build with
stripped symbols, thin LTO and one codegen unit. The recipe builds for its host rather than
cross-compiling. CI currently produces Linux x86_64 `.tar.gz` and Windows x86_64 `.zip`
packages in `dist/`, named `charter-<version>-<os>-<arch>`.

The recipe and `.github/workflows/ci.yml` are the executable sources for packaging. This
chapter explains their inputs, outputs and runtime boundary; [Automatic timing](autotiming.md)
describes the optional tracker protocols.

## Building from source

The workspace requires Rust 1.95 or later and the `just` command runner. Initialize the
checkout's submodules with `git submodule update --init`. Linux CI also installs
`libasound2-dev` and `pkg-config`; the Linux linker configuration uses Clang and mold.
Windows recipes run under Git's Bash, with `7z` available for packaging.

```bash
just check
just test -p charter-document format_chapter
just dist
```

These are a fast workspace check, an example of a focused test selector, and the package
build, respectively. They are not substitutes for the full contribution gate in
[Contributing](contributing.md). Book checks additionally use mdbook and Python.

## What a package holds

| File | What it is |
|---|---|
| `charter`, `charter.exe` | The editor, including its built-in visual resources and click sounds. |
| `LICENSE-MIT`, `LICENSE-APACHE` | Charter's licences. |
| `licenses/Inter-OFL.txt` | the Inter font's licence |
| `licenses/metronome-sounds-*` | the click sounds' licence, CC0 text and provenance |
| `licenses/hit-sounds-*` | the note-tick hit sounds' licence, CC0 text and provenance |
| `licenses/THIRD-PARTY.md` | Linked crates and the versions/licences reported by Cargo. |
| `BUILD.txt` | Source commit, optional CI build tag, target and Rust/Cargo versions. |

There is no required adjacent assets directory. Resources are embedded with `include_bytes!`:

- the metronome sounds, two WAVs for each kit, in `charter-audio/src/click.rs` from
  `crates/charter-audio/assets/clicks/`
- the note-tick hit sounds, in the same file from `crates/charter-audio/assets/hitsounds/`
- the Inter fonts, in `charter-style/src/lib.rs` from `crates/charter-style/assets/fonts/`
- the Phosphor icon font, which the `egui-phosphor` crate embeds

The development `symphonia-wrap` dylib reduces incremental link time; release builds link the
decoder into the binary. Packages need no adjacent decoder library, but still depend on
operating-system libraries. Windows statically links the C runtime and needs no separate
Visual C++ redistributable. See the [dependency-dylib rationale](research/topics/dependency-dylib.md).

Embed a new required resource in its consuming crate and arrange for the `dist` recipe to copy
its licence into `licenses/`. Cargo's generated list does not replace checking non-code asset
licences.

## Reproducible packages

The recipe controls paths, dependency resolution, metadata and archives so the same inputs
can produce the same package bytes. `BUILD.txt` records the commit, target, Rust/Cargo versions
and optional build tag. It does not record the native compiler/linker, archiver versions or
runner image; reproducing a CI build also requires matching those inputs. CI does not rebuild
packages to compare their bytes, so reproducibility across host environments remains unverified.

Set `CHARTER_BUILD` to the recorded `build` value for a CI package, such as `ci-42`. Leave it
unset for an untagged local package:

```bash
git checkout <commit from BUILD.txt>
rustup toolchain install <version from BUILD.txt> && rustup override set <version>
# For a CI package, also set CHARTER_BUILD to the recorded build tag.
just dist
sha256sum dist/*.tar.gz
```

The controls are:

- `--remap-path-prefix` replaces the checkout's folder with `.` and cargo's with `/cargo` in what
  rustc writes into the binary, panic locations included. `-ffile-prefix-map` does the same for
  the C that `ring` and `zstd-sys` compile. The toolchain's own paths are remapped by rustc already.
- `--locked` builds the crates `Cargo.lock` names and refuses to resolve others.
- The `dist` profile uses one codegen unit, thin LTO and stripped debug information.
- On Windows `/Brepro` keeps the link time out of the executable.
- GNU `tar` sorts entries, stamps them with the commit-derived `SOURCE_DATE_EPOCH`, and fixes
  owners and permissions; `gzip -n` omits gzip's timestamp and source filename.
- Windows `7z` writes ZIPs with timestamps disabled and UTF-8 filenames. The recipe does not
  set an explicit entry-sorting policy.
- `CHARTER_COMMIT`, set by the recipe from Git, supplies the commit shown in About.

Keep first-party build metadata derived from source-controlled or explicitly supplied inputs,
not the build clock or machine. The current build script reads the Git revision unless
`CHARTER_COMMIT` is supplied; the recipe takes `SOURCE_DATE_EPOCH` from the commit time.

These controls belong to `just dist`, not a plain `cargo build --release`. A release build
still records the Git commit for About, but does not apply all package remapping and archive
settings. Without Git metadata, set `CHARTER_COMMIT` explicitly or About shows `commit unknown`.

CI sets `CHARTER_BUILD=ci-<run>`; About, the welcome screen and `BUILD.txt` expose that build
identity.

## CI and publication

Pushes to `main` and pull requests run the format/book checks, Linux stable Clippy/tests,
Kani proofs, Linux Rust 1.95.0 compatibility and Windows stable compatibility. Compatibility
checks include all workspace targets; dependency-layer checking runs with the book job.

Packaging runs outside pull requests, on each native platform. A push publishes the
`ci-<run>` prerelease only after its required checks and package jobs succeed. Its notes list
commits since the previous merged `ci-*` tag. The book deploys from `main` after the
format/book job, independently of the prerelease job. A manual workflow run can build
packages but does not satisfy the push-only prerelease condition.

## What is not in a package

A user's songs, audio and artwork are not release assets. The optional tools below are not
bundled either; a package can edit native songs without downloading their model weights.

### ffmpeg

Tap Tap Revenge audio export copies AAC already in MP4, remuxes other AAC and MP3 without
re-encoding, and encodes other supported audio as AAC at 320 kbps. Conversion resolves the
configured executable under Settings > Sounds, then `ffmpeg` on `PATH`. Probes run off the
window thread with a two-second limit per candidate.

An export requiring unavailable ffmpeg fails during preparation, before replacing destination
files. Preparation and publication run on a worker. Installation help requires user consent:

| Platform | Help offered |
|---|---|
| Windows | Download Gyan's release essentials from `gyan.dev` to `<data>/ffmpeg/ffmpeg.exe`. |
| macOS, arm64 or x86_64 | Download Martin Riedl's release from `ffmpeg.martin-riedl.de` to `<data>/ffmpeg/ffmpeg`, setting its executable bit. |
| Linux | Suggest a command for an available system package manager; Charter does not run it. |

The current-release archive and its SHA-256 checksum come from the same download site, not a
source-pinned digest. Matching them detects corruption, not a compromised publisher.
Archives larger than 512 MiB are refused.

### Timing executables and weights

The host resolves `beatthis-cli` and `timingator-cli` in this order: configured path, beside
the Charter executable, the tool's folder under `<data>`, then `PATH`. Each candidate must
pass a two-second `--version` probe off the window thread.

Prebuilt downloads are supported for Linux x86_64 and macOS arm64 (`.tar.gz`) and Windows
x86_64 (`.zip`). After consent, Charter resolves the latest release from
[cN3rd/beatthis-cli](https://github.com/cN3rd/beatthis-cli) or
[cN3rd/timingator-cli](https://github.com/cN3rd/timingator-cli), checks its archive against that
release's `SHA256SUMS.txt`, extracts and validates the executable, then activates it under
`<data>/beatthis-cli/` or `<data>/timingator-cli/`. Settings can start installation; a timing
search can offer it when needed. Other targets require a separately built tool and configured
path. Tracker-download support on macOS does not imply a Charter macOS package is published.

Weights require separate consent when missing. Beat This!'s `final0.ckpt` comes from the
authors' server and is kept as `beat_this-final0.ckpt` (about 81 MB).
`timingator-v32-f16.gguf` comes from Hugging Face (about 416 MB). Unlike the latest-release
archive checksum, each expected weight SHA-256 is pinned in the host source. A changed
remote download is rejected rather than silently trusted. Existing weight paths are accepted
without re-hashing, and weight downloads have no byte cap (tracker archives are capped at
256 MiB). These files are runtime data, not repository or package contents; see also
[automatic timing's known gaps](autotiming.md#known-gaps).

`<data>` is eframe's Charter storage directory, also used for settings and crash recovery.
The usual Linux location is `~/.local/share/charter`, subject to `XDG_DATA_HOME`; macOS uses
`~/Library/Application Support/charter`, and Windows uses `%APPDATA%\charter\data`. These follow
[eframe's storage paths](https://docs.rs/eframe/0.36.2/eframe/fn.storage_dir.html).
The guide's [Files and recovery](guide/files.md) and
[Settings](guide/settings.md) chapters explain the user-facing storage controls.
