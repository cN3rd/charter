# charter

A multi-game rhythm-game charting editor (cf. ArrowVortex, Moonscraper, Editor on Fire, the
StepMania and osu! editors). **Nothing game-specific belongs outside `plugins/`**. A game quirk
needing a special case in a core crate means the plugin surface is wrong; fix the surface.

Rust Cargo workspace, edition 2024, MSRV 1.95.

## Zeroth Law

Never do these unless the user asks for that exact action. A higher rule wins over a lower one.

1. Rewrite history `origin/main` already has: force-push, or rebase or amend a pushed commit.
   The repository is public, and CI publishes every prerelease and the book from `main`.
2. Publish or delete outside the repository: `cargo publish`, uploads to
   `huggingface.co/cnf3rd`, or deleting a `ci-*` release or tag. Shipped builds pin the Hugging
   Face model's SHA-256, and CI's release notes start from the previous `ci-*` tag.
3. Commit model weights (`*.ckpt`, `*.gguf`, ignored for this reason). They download at runtime,
   a committed copy stays in every clone, and removing it breaks rule 1.

Ask before any action that can't be undone and isn't covered above.

## Contributions

Before changing files or investigating bugs, read the
[contribution policy](docs/src/contributing.md) in full. For commit requests, follow its
[agent commit workflow](docs/src/contributing.md#agent-commit-workflow) and read the checked-out
`.agents/skills/commit/SKILL.md` directly; `/commit` is also available for user invocation.

Read the matching `.github/instructions/*.instructions.md` before editing the files covered by
their `applyTo` patterns, including in harnesses that do not load scoped instructions automatically.

## Commands

`just` lists the recipes. **`just ci`** is the pre-commit gate, run against each isolated staged
tree: formatting, dependency layers, strict Clippy, tests, book build and metadata checks.

- `just check` is the fast loop; `just test -p charter-document format_chapter` runs a subset.
- `just run [song]` starts the editor; `just dist` writes reproducible packages into `dist/`.
- `just kani` runs the Kani proofs, minus `charter-app` (whose `backtrace` dependency Kani can't
  build). It needs `cargo install --locked kani-verifier && cargo kani setup` once.

For an uncommitted deliverable, run the complete relevant tests and applicable formatting/lint
checks. Broaden for failures or unresolved risk; repeat passed checks when new changes warrant it.
Report the commands actually run and any gaps.

## Correctness

Lints enforce, not review. Root `Cargo.toml` holds `[workspace.lints]` (clippy `pedantic`,
`restriction`, `nursery` all on; each allowed exception carries a written reason); first-party
crates opt in with `[lints] workspace = true`.

- `unsafe_code = "forbid"`. A genuine need goes in a `third-party/` wrapper crate with a reason.
- Narrow a lint at the call site with **`#[expect(.., reason = "..")]`**, never `#[allow]`, and
  never by weakening the workspace table.
- Root `clippy.toml` lets test code unwrap, index, panic and `dbg!`.

### Tests

Every file with logic tests itself in a trailing `#[cfg(test)] mod tests`. **No `tests/`
directories**: unit tests reach private items, so a rule is tested where it lives.

Before production changes, use `/test-driven-development`: a pure refactor starts from passing
baseline/characterization tests; new or changed behavior requires a verified red test.

Tests are sans-io: inputs built in memory, never files, network or clock. Format tests
`include_str!` the book's format chapter example. Property tests use proptest with the crate's
`proptest_config()` (fixed seed, no regression files).

Kani proofs sit in `#[cfg(kani)] mod proofs` beside the tests. Keep each small. CBMC bit-blasts
floats, and one proof mixing division, multiplication and rounding never finished.

### Domain rules

- **Newtype anything with a unit**: ticks, beats, measures, seconds, samples, pixels, scroll
  offsets. Swapping two silently is the classic charting-tool bug. See
  `crates/charter-document/src/unit.rs`, where each rejected mix-up is a `compile_fail` doctest
  beside a passing twin one line apart (stable rustdoc doesn't check *which* error fires).
- **Chart files are untrusted.** Format crates parse bytes into already-valid domain types; no
  downstream code handles a possibly-malformed `Chart`, and no parser panics on hostile input.
- Make illegal states unrepresentable (enums over bool pairs, `NonZero*`) before adding runtime
  checks.
- **An activity owns its lifecycle**: identity, phase-specific data, completion and cancellation.
  Use payload-bearing enums for exclusive phases and explicit activity owners for concurrent
  work. The parent coordinates those owners through their interfaces, including prompt priority
  and keyboard ownership; lifecycle tests cover cancellation, late answers and coexistence.
  Check reply identity and phase before taking owned payloads; unrelated or late answers must
  not consume active work.
- Keep presence-only state in `Option<T>`. Add state-machine tooling only when it removes
  demonstrated orchestration; uniform wrappers, nullable payload initialization and parallel
  phase/payload fields are not simplifications.
- Undo/redo and multi-select are where borrow-checker pressure shows. Redesign ownership before
  reaching for `Rc<RefCell<_>>`.
- Mark deliberate simplifications with a `ponytail:` comment naming the ceiling and the upgrade
  path. The convention runs through `Cargo.toml`, `clippy.toml`, CI and the source.

## Layout

Keep dependency direction one-way: **primitives -> document -> plugin -> editor -> session ->
UI -> app**. The executable boundary map is
[check-layers.py](.github/check-layers.py); the [architecture chapter](docs/src/architecture.md)
records rationale. Ask before inventing a crate boundary.

- `charter-primitives` owns generic representation; consuming crates own domain predicates and
  errors. `charter-document` owns the validated chart model; `charter-plugin` owns the public
  plugin vocabulary; `charter-editor` owns headless edits.
- `charter-audio` and `charter-autotiming` own DSP, not devices. Inference runs in external
  `beatthis-cli` and `timingator-cli` processes, not in-process model crates.
- `charter-session` owns the headless model and activity coordination, with no egui.
  `charter-ui` keeps drawing state; it and `charter-timing` emit commands rather than owning
  model behavior. `charter-style` supplies the shared look.
- `charter-app` owns host I/O, including devices and external tools. File I/O goes behind
  `Disk`, tested in memory. Plugins use the same public surface as third-party plugins.

## Documentation

The [book contents](docs/src/SUMMARY.md) route to contracts, rationale and qualified evidence;
code and tests own derivable implementation details. Read the chapter relevant to the task,
not the whole book. Research is evidence, not an instruction to implement an old proposal.

Design, formats and workflows go in the book; READMEs stay short and point into it. Keep
`docs/src/guide/` in step with user-visible changes and `docs/src/packaging.md` with packaging
changes. New chapters, frontmatter and OKF errors use `/okf-generate`; answers from the book
use `/okf-consume`.

## Tooling

Use `/rust-best-practices` for Rust writing, refactoring, debugging and explanations, and
`/rust-review` for read-only Rust review. They select relevant pinned references, not a full
generic guide. [Skill maintenance](.agents/skills/README.md) owns provenance and refresh rules.
If a skill misleads, correct its active rule and append a Trigger/Wrong/Right lesson to its
historical `PITFALLS.md`; the log does not override live policy.

`.github/lsp.json` registers rust-analyzer for code intelligence.

CI (`.github/workflows/ci.yml`) runs the `just ci` pieces, Kani, and packages both platforms on
push, publishing a `ci-<run>` prerelease and the book to GitHub Pages.

## Agent skills

### Issue tracker

GitHub Issues on `cN3rd/charter`, driven by the `gh` CLI. See [`.agents/issue-tracker.md`](./.agents/issue-tracker.md).

### Triage labels

The five canonical names, unchanged. See [`.agents/triage-labels.md`](./.agents/triage-labels.md).

### Domain docs

Single-context, with the glossary and ADRs living in the book under `docs/src/`. See
[`.agents/domain.md`](./.agents/domain.md).
