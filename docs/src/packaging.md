---
type: Reference
title: Packaging
description: Building and reproducing native packages, their distribution obligations, and optional runtime downloads.
tags: [build, packaging, release, licensing]
status: draft
generated: { by: "copilot/gpt-6.1-sol", at: "2026-12-12T21:42:37Z" }
---

# Packaging

`just dist` builds a package for its host rather than cross-compiling. CI currently produces
Linux x86_64 `.tar.gz` and Windows x86_64 `.zip` packages in `dist/`, named
`charter-<version>-<os>-<arch>`.

The recipe and `.github/workflows/ci.yml` are the executable sources for packaging. This
chapter covers the steps needed to build or reproduce a package and the reasons for its
distribution choices. Compiler flags and archive commands belong in the recipe.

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
[Contributing](contributing.md). Book checks additionally use mdbook, Python 3.9 or later and
the dependencies in `docs/requirements.txt`.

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

Required visual resources and click sounds travel with the editor, so a fresh install has no
separate assets directory to find or download. Moving their storage must not create an
undeclared runtime dependency.

The development `symphonia-wrap` dylib is a link-time optimisation; release builds link the
decoder into the binary. Packages need no adjacent decoder library, but still depend on
operating-system libraries. Windows statically links the C runtime and needs no separate
Visual C++ redistributable. See the [development-linking evaluation](research/topics/dependency-dylib.md).

Adding a resource also adds a distribution obligation: include its licence and provenance where
required. Cargo's generated list does not cover non-code asset licences.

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

Locked dependencies prevent a rebuild from silently choosing a different dependency graph.
Path remapping and archive normalization keep checkout locations, local ownership and build
times from becoming accidental inputs. The exact controls differ by platform; changing their
flags is not a change to the goal of matching package bytes.

Build identity should come from source-controlled or explicitly supplied inputs, not the build
clock or machine. When building without Git metadata, set `CHARTER_COMMIT` explicitly or About
shows `commit unknown`.

These controls belong to `just dist`, not a plain `cargo build --release`. A release build
still records the Git commit for About, but does not apply all package remapping and archive
settings.

CI sets `CHARTER_BUILD=ci-<run>`; About, the welcome screen and `BUILD.txt` expose that build
identity.

## CI and publication

The workflow owns the check matrix and native package jobs; this chapter is not a second list
of those jobs. Packaging runs outside pull requests. A push to `main` publishes the
`ci-<run>` prerelease only after its required checks and package jobs succeed. Its notes list
commits since the previous merged `ci-*` tag. The book deploys from `main` after the
format/book job, independently of the prerelease job. A manual workflow run can build
packages but does not satisfy the push-only prerelease condition.

## What is not in a package

A user's songs, audio and artwork are not release assets. The optional tools below are not
bundled either; a package can edit native songs without downloading their model weights.

### ffmpeg

Some foreign-format audio exports need ffmpeg. Supply it on `PATH` or configure its executable
under Settings > Sounds; the export need not depend on Charter downloading its own copy.

An export requiring unavailable ffmpeg fails during preparation, before replacing destination
files. Installation help requires user consent:

| Platform | Help offered |
|---|---|
| Windows | Download Gyan's release essentials from `gyan.dev` to `<data>/ffmpeg/ffmpeg.exe`. |
| macOS, arm64 or x86_64 | Download Martin Riedl's release from `ffmpeg.martin-riedl.de` to `<data>/ffmpeg/ffmpeg`, setting its executable bit. |
| Linux | Suggest a command for an available system package manager; Charter does not run it. |

The current-release archive and its SHA-256 checksum come from the same download site, not a
source-pinned digest. Matching them detects corruption, not a compromised publisher.

### Timing executables and weights

Supply `beatthis-cli` and `timingator-cli` beside the editor or on `PATH`, or configure their
paths under Settings > Sounds. Charter also discovers copies installed in its data directory.

Prebuilt downloads are supported for Linux x86_64 and macOS arm64 (`.tar.gz`) and Windows
x86_64 (`.zip`). After consent, Charter resolves the latest release from
[cN3rd/beatthis-cli](https://github.com/cN3rd/beatthis-cli) or
[cN3rd/timingator-cli](https://github.com/cN3rd/timingator-cli), checks its archive against that
release's `SHA256SUMS.txt`, and installs it under `<data>/beatthis-cli/` or
`<data>/timingator-cli/`. Settings can start installation; a timing
search can offer it when needed. Other targets require a separately built tool and configured
path. Tracker-download support on macOS does not imply a Charter macOS package is published.

Weights require separate consent when missing. Beat This!'s `final0.ckpt` comes from the
authors' server and is kept as `beat_this-final0.ckpt` (about 81 MB).
`timingator-v32-f16.gguf` comes from Hugging Face (about 416 MB). Unlike the latest-release
archive checksum, each expected weight SHA-256 is pinned in the host source. A changed
remote download is rejected rather than silently trusted. These files are runtime data, not
repository or package contents; [Automatic timing](autotiming.md#downloads-and-consent) explains
the trust distinction and [known gaps](autotiming.md#known-gaps).

`<data>` is eframe's Charter storage directory, also used for settings and crash recovery.
The usual Linux location is `~/.local/share/charter`, subject to `XDG_DATA_HOME`; macOS uses
`~/Library/Application Support/charter`, and Windows uses `%APPDATA%\charter\data`. These follow
[eframe's storage paths](https://docs.rs/eframe/0.36.2/eframe/fn.storage_dir.html).
The guide's [Files and recovery](guide/files.md) and
[Settings](guide/settings.md) chapters explain the user-facing storage controls.
