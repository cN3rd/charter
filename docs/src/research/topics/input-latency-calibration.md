---
type: Decision
title: Input latency calibration
description: User-adjustable audio and input offsets compensating for output delay and keypress lag.
tags: [topic, ux, audio, timing]
status: draft
---

# Input latency calibration

How should Charter represent, sign and calibrate the physical offset between playback audio,
display output and keyboard input?

## Observed

[Quaver](../editors/quaver.md) exposes an editor input offset ranging from **-200 to +200 ms**,
subtracted from `Track.Time` before snapping live-mapped notes.

The gap is physical: audio output buffering, display latency, keyboard scan rate and human
anticipation all contribute, and vary per machine, audio device and user.

## Current Charter behavior

Charter separates global **audio latency** (subtracted from playhead when positioning the cursor)
from **input latency** (subtracted when placing notes during playback), both using a
"positive = late" sign convention over `-500.0` to `+500.0 ms` (wider than Quaver's `+/-200 ms`),
paired with a guided flash/tap calibration dialog. See
[Listening](../../guide/listening.md#latency), [UI](../../ui.md) and [Session](../../session.md).

## Previously open questions and remaining scope

- **Settled for v1:** sign convention ("positive = late"), wider `+/-500 ms` range, guided
  flash/tap calibration alongside direct numeric adjustment, and global storage in settings.
- **Still open:** per-audio-device or per-output profiles (e.g. switching between wired headphones
  and Bluetooth speakers).

## Evidence

Quaver's `+/-200 ms` range is **observed**; Charter's split audio/input model and `+/-500 ms`
range are implemented choices rather than empirically validated defaults across user setups.

This calibration is a prerequisite for [live recording](live-recording.md): uncalibrated capture
introduces constant bias that quantisation cannot repair.
