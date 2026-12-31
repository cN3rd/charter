---
type: Constraint
title: Licensing
description: Charter's licence policy, bundled asset terms and non-reviewed third-party copyleft boundaries.
tags: [constraints, licensing, legal]
status: draft
sources:
  - id: cc-by-nc-nd
    resource: https://creativecommons.org/licenses/by-nc-nd/4.0/deed.en
    title: Creative Commons Attribution-NonCommercial-NoDerivatives 4.0 deed
  - id: cc-by-nc-nd-legal
    resource: https://creativecommons.org/licenses/by-nc-nd/4.0/legalcode.en
    title: Creative Commons Attribution-NonCommercial-NoDerivatives 4.0 legal code
  - id: beat-this-license
    resource: https://github.com/CPJKU/beat_this#license
    title: CPJKU/beat_this README, License section
---

# Licensing

> The third-party characterisations below are recorded research notes, **not legal review or legal
> advice**.

## Charter's licence and bundled assets

Charter's first-party work is dual-licensed under `MIT OR Apache-2.0`; contributors must
preserve the recipient's choice of either licence (see [Contributing](../../contributing.md)).
Project policy keeps copyleft dependencies whose terms would bind the distributed application
beyond that choice out of the shipped link path.

Bundled assets (Figtree and JetBrains Mono fonts under SIL OFL 1.1, Phosphor icons under MIT, and independently
synthesised metronome and hit sounds under CC0-1.0) keep their own terms and ship with their
licence notices in release packages; see [Packaging](../../packaging.md).

Optional external tools (`ffmpeg`, `beatthis-cli` and `timingator-cli`) are downloaded only on
user consent and invoked as separate executables rather than linked into Charter (see
[Packaging](../../packaging.md)). For model weights, Beat This! publishes its code and checkpoints
under MIT while noting that some training files are copyrighted or under limited Creative Commons
licences and leaving downstream assessment to the user.[^beat-this-license] Mapperatorinator and
its `timingator-cli` port are MIT-licensed upstream (see
[Mapperatorinator](../../mapperatorinator.md)); neither model's training-data provenance has been
legally reviewed here. Running an external tool in a separate process avoids in-process linking,
but **process isolation alone is not an automatic legal exemption** under copyleft licences —
combination and aggregate boundaries depend on coupling, distribution and jurisdiction.

## Recorded third-party boundaries

| Component | Recorded licence | Practical effect as recorded |
|---|---|---|
| aubio | GPL-3.0 | Would force a distributed binary to GPL. The `aubio-rs` bindings are MIT, which does not change the underlying library's terms |
| `symphonia` | MPL-2.0 | Weak copyleft applied per file; described as compatible with linking into a proprietary or permissive application |
| Tempora source | CC BY-NC-ND 4.0[^cc-by-nc-nd][^cc-by-nc-nd-legal] | Permits noncommercial verbatim sharing and private noncommercial adaptation (§2(a)(1)(B)), but prohibits **sharing** Adapted Material |

Two practical consequences follow directly:

- **ArrowVortex's detection quality cannot be matched by linking the same library on the same
  terms.** ArrowVortex depends on GPL-3.0 aubio; a permissively licensed binary cannot link it.
  See [ArrowVortex's source](https://github.com/uvcat7/ArrowVortex) for that dependency and
  [Automatic timing](../../autotiming.md) for Charter's independent pipeline.
- **Tempora's behaviour can inform independently written code, but adapted source cannot be
  redistributed as Charter code.** Under CC BY-NC-ND 4.0 §2(a)(1)(B),[^cc-by-nc-nd-legal]
  licensees may produce and reproduce Adapted Material for NonCommercial purposes only, and may
  not Share it. Charter therefore maintains a clean-room boundary: observations of Tempora's
  behaviour inform independent implementation, and Tempora source is not adapted into Charter's
  MIT/Apache-2.0 codebase.

[^cc-by-nc-nd]: [Creative Commons Attribution-NonCommercial-NoDerivatives 4.0 deed](https://creativecommons.org/licenses/by-nc-nd/4.0/deed.en)
[^cc-by-nc-nd-legal]: [Creative Commons Attribution-NonCommercial-NoDerivatives 4.0 legal code](https://creativecommons.org/licenses/by-nc-nd/4.0/legalcode.en)
[^beat-this-license]: [CPJKU/beat_this README, License section](https://github.com/CPJKU/beat_this#license)
