# Research

Evidence and rationale library covering existing rhythm-game chart editors, external chart
formats, technical/legal constraints, and Charter's open and provisional design questions.

These pages record **why** choices were considered, what competing tools and formats actually do,
and what remains unmeasured or open. Current implementation contracts live in the top-level
chapters ([Architecture](../architecture.md), [Chart format](../format.md),
[Ruleset plugins](../rulesets.md), [Editing](../editing.md), [Session](../session.md),
[UI](../ui.md), [Layers](../layers.md), [Audio and playback](../audio.md),
[Auto-timing](../autotiming.md), [Mapperatorinator](../mapperatorinator.md),
[Packaging](../packaging.md)).

Each topic page separates four things:

- **Observed / prior art** — what surveyed tools, specs or measurements show
- **Current Charter behavior** — what the workspace implements today, linked to its owning chapter
- **Evidence grade** — how strongly a claim is supported (table below)
- **Open questions** — alternatives, unrun spikes and provisional choices not yet settled

| Grade | Meaning |
|---|---|
| `measured` | Backed by a recorded benchmark or API query |
| `observed` | Verified directly in a cited tool, specification or repository |
| `inferred` | Reasoned from an observation rather than directly measured |
| `asserted` | Claimed in earlier design notes without empirical support |

## Sections

- [Editors](editors/index.md) — snapshot profiles of nine rhythm-game editors and sync tools
- [Formats](formats/index.md) — nine external chart/sync formats, Charter's current support, and structural interoperability limits
- [Topics](topics/index.md) — 36 design questions spanning data model, scope, interaction and Rust stack
- [Constraints](constraints/index.md) — audio timing physics, non-reviewed licensing/patent notes, and Rust toolchain limits
