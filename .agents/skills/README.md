# Project skills

Rust `SKILL.md` files route to attributed references by task/heading rather than loading a
generic guide wholesale. OKF uses the official task-specific skills. AGENTS and the contribution
policy own Charter's requirements; imported examples do not override them.

| Skill | Reach it for |
|---|---|
| `/rust-best-practices` | Rust writing, refactoring, debugging and explanations |
| `/rust-review` | Read-only Rust-specific checks within the requested review |
| `/test-driven-development` | Passing refactor baselines or red tests for changed production behavior |
| `/okf-generate` | Book chapters/metadata and OKF creation, updates, migration, repair, validation or verification |
| `/okf-consume` | Answers from an OKF bundle, including provenance, trust, freshness and attestation |
| `/commit` | Atomic commit preparation/creation; manual-only |

For natural-language commit requests, agents read `commit/SKILL.md` directly rather than trying
to invoke a manual-only skill. The Rust review adds domain checks to an installed review
workflow; it does not launch a second workflow. The project testing procedure remains
`test-driven-development`, distinct from a user's installed `tdd` plugin.

## Sources and refresh

| Material | Source and pin | Licence | Local changes |
|---|---|---|---|
| Rust guides | [morganlinton/BeautifulRust](https://github.com/morganlinton/BeautifulRust/tree/355776404b0a115df476401f86e3cbe2bc9cd15d), `355776404b0a115df476401f86e3cbe2bc9cd15d` | MIT, retained in both directories | New local routers; upstream skill bodies are byte-identical `UPSTREAM.md` snapshots. All six best-practices digests are retained. |
| OKF | [open-knowledge-format/open-knowledge-format](https://github.com/open-knowledge-format/open-knowledge-format/tree/dfef2d1572aba0f9a1b7d305f6cf02836b62cce1/skills), `dfef2d1572aba0f9a1b7d305f6cf02836b62cce1` | Apache-2.0, retained in both directories; final blank line normalized | Official `okf-generate` and `okf-consume`; only discovery descriptions are shortened, with change notices. Procedures, references and Python scripts are unchanged. Replaces the third-party v0.2 skill. |
| Testing | [obra/superpowers](https://github.com/obra/superpowers/tree/5bf4e78/skills/test-driven-development), `5bf4e78` (v6.4.1) | MIT, retained | Modified local procedure separates pure refactors from changed behavior and uses Charter's verification scope. Existing test-design reference retained with matching clarification. |
| Commit | [Lusinhas/pi-config](https://github.com/Lusinhas/pi-config/tree/449dfe6/skills/git/commit), `449dfe6` | MIT, retained | Modified local procedure follows the canonical full-CI/signing policy, prefers worktree isolation and preserves shared stash identity. |

Refresh is explicit maintenance, never part of skill invocation:

1. Select and record an upstream commit. Compare changes with the pinned source and Charter's
   active rules before copying anything.
2. For Beautiful Rust, copy only the two skill bodies into their respective `UPSTREAM.md`
   files, best-practices `references/`, and MIT notices. Keep local routers. Do not import
   `rust-port`, evals, MCP/plugin setup or lint configuration.
3. For OKF, copy the two official skill directories and the upstream Apache licence. Review
   specification, reference and script changes together with `docs/okf-frontmatter.py` and
   `docs/requirements.txt`. Keep discovery descriptions trigger-only and record modifications;
   preserve the upstream procedures. Charter's scoped book instructions own its stricter chapter
   policy and the sole `SUMMARY.md` warning exception. For testing and commit, adapt useful
   upstream changes into the local procedures rather than archiving generic exposition.
4. Update pins/change descriptions and preserve notices. Check skill discovery, routed paths
   and consuming workflows; for book tooling, run `just docs-check` and `just docs`.

## Upgrading an initialized old checkout

New checkouts require no submodule initialization. Git can leave the retired
`.agents/skills/rust-skills/` directory behind when an initialized old checkout upgrades.
That directory can still expose the old skill and its AGENTS/CLAUDE aliases.

Before starting a new agent session, inspect that directory and its Git status, including
untracked files. Preserve any local work by moving the entire old checkout to an unused backup
location outside the repository and all skill-discovery directories. Check that the backup
contains the work before continuing. This is per-checkout maintenance: leave other worktrees
and shared `.git/modules` storage intact. Automatic deinitialization or recursive deletion is
not part of this migration.

## Lessons

Active rules live in the relevant `SKILL.md` or its linked policy owner. `PITFALLS.md` files are
append-only historical Trigger/Wrong/Right logs, not additional overrides or required reading
on every invocation. When a skill misleads, fix the active owner and append a lesson explaining
the old failure and corrected route.
