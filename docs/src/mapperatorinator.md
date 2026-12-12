---
type: Design Note
title: Timingator integration and evaluation
description: Scope and numerical trade-offs of the Timingator port, with its recorded upstream-parity evidence and limits.
tags: [timing, machine-learning, osu, burn, draft]
status: draft
---

<a id="mapperatorinator-port"></a>

# Timingator integration and evaluation

[`timingator-cli`](https://github.com/cN3rd/timingator-cli) finds a song's osu! timing points from
its audio with the timing part of
[Mapperatorinator](https://github.com/OliBomby/Mapperatorinator), OliBomby's osu! beatmap
generator, ported from Python to Rust. It runs Mapperatorinator's V32 model in
[burn](https://burn.dev), on the graphics card through wgpu or on the CPU through flex, and
reproduces its super timing generator around it.

The port is a separate project. Charter runs its executable as a child process rather than
linking its inference runtime. Charter's own UI uses wgpu independently of that process.
This page preserves the port's scope, numerical trade-offs and evaluation record, written when
the port was made. It is not a walkthrough of its current implementation. This book's tests do
not build or run `timingator-cli`; Charter installs its newest release, which may differ from
the version evaluated here.

[Automatic timing](autotiming.md) explains why the trackers are separate processes and what
consent and trust mean for them. The tool's own repository owns its commands, model structure
and implementation details.

## Charter's side

The tracker returns a timing map, not observations awaiting Charter's tempo fitter. Charter
checks that the result is representable rather than fitting a different map over it. GPU
unavailability asks for a CPU decision instead of silently committing the user to a much
longer run.

Charter has no evaluation of its own for this tracker against human maps, as it has for
Beat This!. The checks below compare the port with upstream Mapperatorinator, not either of them
with a mapper.

<a id="timing-a-song"></a>

<a id="how-the-port-times-a-song"></a>

## Why numerical parity matters

Super timing combines predictions from shifted audio windows into histogram peaks and then a
beat grid. Small numerical changes can move a winning peak or cross a section threshold, so
similar model output is not enough to establish identical timing.

The original port record said Charter scaled samples by their peak. The host instead sends its
resampled mix unscaled; this repository does not establish whether the external tool performs
that scaling. That uncertainty limits any end-to-end parity claim.

## Changes from Mapperatorinator

### Timing only

The port takes only the timing task from Mapperatorinator, not note placement, hitsounds,
training or its web application. That makes its result useful to games other than osu! without
claiming to port the whole generator. The evaluated model was V32, using audio alone rather than
an existing beatmap's timing; older model families were outside that scope.

### Weights

The evaluated weights came from `OliBomby/Mapperatorinator-v32` at revision
`74f22583400d259bf424819e11027c17933efe54`, checked by SHA-256. Training-only and unused vocabulary
data were removed because the port performs timing alone. The resulting vocabulary is specific
to the port, not a drop-in replacement for the full upstream checkpoint.

The weights, tokenizer and provenance occupy one 415,618,240-byte GGUF file, compared with about
870 MB upstream. Float16 is a storage compromise: the evaluated model widened weights and
computed in float32. Smaller storage therefore does not imply float16 inference arithmetic.

Smaller files were tried with ggml's quantized formats and GPTQ rounding. Teacher-forced against the
float32 model's own decoding, Q8_0 weights moved 4 of 12,708 tokens by more than one 10 ms step,
and super timing turns differences that small into different results: it places beats at 1 ms
histogram peaks and splits sections where the evidence tips over a threshold. End to end, on seven
pieces with fixed pass offsets:

| Weights | Size | Pieces with every timing point identical |
|---|---|---|
| float16, rounded to nearest | 416 MB | 7 of 7, and 2 more pieces |
| Q8_0, the output projection float16 | 224 MB | 4 of 7 |
| Q4_K, 6 groups Q8_0 | 125 MB | 0 of 2 tried |

Float16 needs no calibration, since rounding a weight depends on nothing but the weight. The
recorded loss of timing-point parity explains retaining the larger file rather than treating
smaller quantized weights as an interchangeable packaging improvement.

### Running the model

The record includes optimizations with different consequences for parity. Stopping causal,
greedy decoding after the timing context did not change earlier timing tokens. Other choices were
backend-specific: the record reports burn 0.22's encoder flash-attention path as three times
slower on wgpu, and direct convolution as the encoder bottleneck. Those observations explain
the choices made then; they are not instructions to keep the same kernels after the runtime
changes.

Reproducible pass offsets helped comparisons, but differed from upstream's generator. Charter's
audio preprocessing also differs from upstream's ffmpeg path. Either difference limits what
matching the port in isolation says about an end-to-end Charter run.

## Matching upstream

The evaluation required agreement in the fused beat grid and timing points, not just close
logits or similar tokens. Floating-point details can decide which sample of a flat-topped
histogram peak wins; that motivated comparisons against scipy as well as against the model.

When the port was written, seven pieces of music from 1 to 6 minutes long (hardcore, J-core, rock,
house and EDM) were timed by both with the same 20 offsets. Every window decoded to the same tokens
as upstream's, 2,086 of 2,086, and every fused beat grid and timing point was identical, both in
float32 on a laptop RTX 3070 Ti with upstream's TF32 off. This is a fixed-input, fixed-environment
record, not evidence that every later release or preprocessing path matches.

## Weights and licence

The GGUF file is published at
[cnf3rd/timingator-v32-f16-gguf](https://huggingface.co/cnf3rd/timingator-v32-f16-gguf); the
`timingator-cli` repository's README gives its URL and checksum. Charter downloads it on first
use, after asking, into its data folder, and checks it against the SHA-256 in its own source
([Automatic timing](autotiming.md#weights)). Mapperatorinator is MIT-licensed, and so is the
port: `LICENSE` and `NOTICE` ship with `timingator-cli`'s own release packages. The question
charter asks before downloading names the model, its author and the MIT licence.
[Licensing](research/constraints/licensing.md) notes that the training data's provenance has
not been reviewed.
