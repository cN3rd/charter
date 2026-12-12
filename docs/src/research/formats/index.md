# Formats

What external rhythm-game chart formats express, where they structurally disagree, and how much
each is currently supported by Charter's built-in plugins (see
[Ruleset plugins](../../rulesets.md)).

- [`.sm`](sm.md) — StepMania MSD tag format (modeled by `charter-stepmania`; no file I/O yet)
- [`.ssc`](ssc.md) — MSD5 successor with per-chart timing and SM5 segments (modeled by
  `charter-stepmania`; no file I/O yet)
- [`.osu`](osu.md) — osu! sectioned millisecond format (`charter-osu-mania` imports
  `[TimingPoints]`; no full chart I/O yet)
- [`.ttr2_track`](ttr2_track.md) — Tap Tap Revenge keyed archive of notes timed in seconds
  (full import and export in `charter-ttr`)
- [`.mid`](mid.md) — MIDI as used by guitar-family editors and EOF-to-TTR workflows (EOF/TTR
  MIDI import and export in `charter-ttr`; guitar MIDI passthrough unimplemented)
- [`.qua`](qua.md) — Quaver YAML format with scroll velocity, timing groups and editor layers
  (reference only)
- [`.chart`](chart.md) — Clone Hero / Guitar Hero tick format (reference only)
- [`.mc`](mc.md) — Malody JSON format (reference only)
- [`.tmpr`](tmpr.md) — Tempora sync-only project file (reference only)
- [Format interoperability](interoperability.md) — structural incompatibilities and time-base
  mismatches across formats
