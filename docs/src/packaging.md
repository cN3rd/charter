---
type: Design Note
title: Packaging
description: What `just dist` puts in a release package, why the binary needs no files beside it, and what is fetched at run time instead.
tags: [build, packaging, release, licensing]
status: draft
---

# Packaging

`just dist` builds the editor with the `dist` profile, a release build with its symbols stripped,
and packages it for the machine it runs on: `dist/charter-<version>-linux-x86_64.tar.gz` on Linux,
`dist/charter-<version>-windows-x86_64.zip` on Windows. There is no cross-compiling; CI builds each
on its own platform. The Windows build links the C runtime in, so it needs no Visual C++
redistributable.
CI tests every push and pull request, and publishes each push to `main` as a prerelease of both
packages, its notes listing the commits since the one before.
Tests and Clippy run on Linux with stable Rust. Every push and pull request also checks the
whole workspace, including test targets, with Rust 1.95.0 on Linux and stable Rust on Windows.
The format-and-book job also runs `just layers-check` to catch production dependency violations.
Packaging still runs only outside pull requests; the compatibility checks must pass before CI
publishes a prerelease.

## What a package holds

| File | What it is |
|---|---|
| `charter`, `charter.exe` | the editor, with everything it draws and plays built in |
| `LICENSE-MIT`, `LICENSE-APACHE` | charter's own licences |
| `licenses/Inter-OFL.txt` | the Inter font's licence |
| `licenses/metronome-sounds-*` | the click sounds' licence, CC0 text and provenance |
| `licenses/hit-sounds-*` | the note-tick hit sounds' licence, CC0 text and provenance |
| `licenses/THIRD-PARTY.md` | every crate linked into the binary, with its version and licence |
| `BUILD.txt` | the source commit, CI build tag when present, target and toolchain versions |

There is no assets folder, and none is missing. The resources the editor ships with are compiled
into the binary with `include_bytes!`, so it runs from anywhere with only its own file:

- the metronome sounds, two WAVs for each kit, in `charter-audio/src/click.rs` from
  `crates/charter-audio/assets/clicks/`
- the note-tick hit sounds, in the same file from `crates/charter-audio/assets/hitsounds/`
- the Inter fonts, in `charter-style/src/lib.rs` from `crates/charter-style/assets/fonts/`
- the Phosphor icon font, which the `egui-phosphor` crate embeds

The audio decoder needs no library beside it either. `symphonia-wrap` is a `dylib` only to speed
up dev builds (see [Dependency dylib](./research/topics/dependency-dylib.md)); the release build
links it in. The Linux binary depends on system libraries alone, and the Windows one on system
DLLs alone.

A new resource that must ship goes in the same way: `include_bytes!` in the crate that uses it,
and its licence copied into `licenses/` by the `dist` recipe in the `justfile`.

## Reproducible packages

Building the same commit with the same toolchain and build tag gives the same package byte for
byte, wherever the checkout is and whenever it is built. Anyone can check a release by rebuilding
it. For a CI package, set `CHARTER_BUILD` to the `build` value in `BUILD.txt` first (for example,
`export CHARTER_BUILD=ci-42`). Leave it unset for local packages.

```bash
git checkout <commit from BUILD.txt>
rustup toolchain install <version from BUILD.txt> && rustup override set <version>
just dist
sha256sum dist/*.tar.gz
```

What keeps the build from depending on the machine:

- `--remap-path-prefix` replaces the checkout's folder with `.` and cargo's with `/cargo` in what
  rustc writes into the binary, panic locations included. `-ffile-prefix-map` does the same for
  the C that `ring` and `zstd-sys` compile. The toolchain's own paths are remapped by rustc already.
- `--locked` builds the crates `Cargo.lock` names and refuses to resolve others.
- The `dist` profile's `codegen-units = 1` and thin LTO leave the code's order to the compiler
  alone, and `strip` removes the debug information.
- On Windows `/Brepro` keeps the link time out of the executable.
- GNU `tar` (Linux) and `7z` (Windows) are told to sort entries, stamp every file with the
  commit's time (the zip with 1980-01-01, as 7-Zip would otherwise write local time), and fix
  owners and permissions, where by default they would record the machine's.
- Nothing reads the clock or the machine at build time. The commit the About window names comes in
  as `CHARTER_COMMIT`, set by the `justfile` from git.

The `dist` recipe sets these. A plain `cargo build --release` also records the Git
commit for About, but does not apply the other settings; its binary names the folder it was built
in. If Git metadata is unavailable, set `CHARTER_COMMIT` to the source commit, or About shows
`commit unknown`.

CI sets `CHARTER_BUILD` to the prerelease tag (`ci-<run>`). About and the welcome screen show it
beside the commit; `BUILD.txt` records it for rebuilding.

## What is not in a package

A song's audio, artwork and chart files are the user's, beside the song, and never packaged.

ffmpeg is not packaged either. Exporting a Tap Tap Revenge track copies AAC already in MP4,
remuxes other AAC and MP3 without re-encoding, and encodes other codecs as AAC at 320 kbps.
Conversion uses the binary chosen under Settings > Sounds, falling back to `ffmpeg` on the `PATH`.
Without ffmpeg, an export needing conversion fails during preparation, before replacing any
destination files. Preparing and publishing an export runs on a worker; checking the configured
ffmpeg or the one on the `PATH` also runs off the window's thread, with a two-second limit per
candidate executable.
If neither binary runs, charter offers installation help. On Windows it can download Gyan's release
essentials from gyan.dev into `<data>/ffmpeg/ffmpeg.exe`. On macOS it can download Martin Riedl's
release from ffmpeg.martin-riedl.de into `<data>/ffmpeg/ffmpeg`, with its executable bit set.
Each archive is checked against its published SHA-256 checksum before the binary is installed.
These downloads happen only after the user agrees; the archives and binaries are not part of a
charter package. On Linux the helper suggests an available system package manager's command.

The automatic timing executables (`beatthis-cli` from
[cN3rd/beatthis-cli](https://github.com/cN3rd/beatthis-cli) and `timingator-cli` from
[cN3rd/timingator-cli](https://github.com/cN3rd/timingator-cli)) and their model weights
(`final0.ckpt` at 81 MB and `timingator-v32-f16.gguf` at 416 MB) are not packaged with charter
either: they are needed only by [automatic timing](./autotiming.md). Charter probes for
`beatthis-cli` and `timingator-cli` off the window's thread (configured path under Settings >
Sounds first, then beside the `charter` binary, then charter's data folder, then the `PATH`, with
a two-second `--version` check). On Linux x86_64 (`.tar.gz`), macOS arm64 (`.tar.gz`), and Windows
x86_64 (`.zip`), charter can download each tool's latest GitHub release into
`<data>/beatthis-cli/` or `<data>/timingator-cli/`, verifying the archive against the release's
`SHA256SUMS.txt` and validating `--version` before activation — either from Settings > Sounds or
automatically after asking on the first Timing › "Find timing with Beat This!…" or
"Find timing with Mapperatorinator…" run. Weights download on first use after asking as well:
Beat This!'s from the authors' server as `beat_this-final0.ckpt`, Mapperatorinator's from Hugging
Face as `timingator-v32-f16.gguf`. The folder is eframe's storage directory for charter, the same one that
holds the settings and the crash-recovery file; on Linux that is `~/.local/share/charter`
(or under `$XDG_DATA_HOME`), and on Windows `%APPDATA%\charter\data`.
