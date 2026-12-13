---
name: rust-best-practices
description: Use for Rust writing, refactoring, debugging, explanations and Cargo changes; read-only reviews use rust-review.
---

# Rust work

## Charter boundary

[AGENTS.md](../../../AGENTS.md) and the [contribution policy](../../../docs/src/contributing.md)
own repository requirements. In particular:

- Tests are colocated and sans-io, with the crate's fixed proptest configuration, not upstream
  `tests/` directories, I/O mocks or `test-util` APIs.
- First-party unsafe is forbidden. Keep reasoned, narrow `#[expect]` exceptions and the existing
  workspace lint configuration; ask before adding a crate boundary.
- Preserve validated public types, unit newtypes, lifecycle ownership, cancellation and rollback.
  Generic API advice is not a request for speculative builders, derives, traits or dependencies.
- Use the repository's focused verification recipes and full isolated staged `just ci` commit
  gate, not upstream blanket command lists or suggested tooling installations.

## Select context

Trace the requested behavior and its callers. For production changes, use
`/test-driven-development` to choose a passing refactor baseline or a behavior-changing red test.

Search headings in [UPSTREAM.md](UPSTREAM.md), then read only the relevant section ranges:

| Task | Sections |
|---|---|
| Ownership, clones, borrowing | `Ownership and borrowing` |
| Public types, signatures, domain modeling | Relevant subheadings of `Types and API design` |
| Refactor | `Refactoring someone else's code` plus the affected topic |
| Errors and invalid input | `Errors and panics` |
| Iteration, formatting data, imports | `Everyday idioms` |
| Concurrent work | `Concurrency and async` |
| Existing FFI boundary | `Unsafe and FFI`, subject to the first-party unsafe prohibition |
| Module/dependency change | `Crates, modules, dependencies` |
| Tests or rustdoc | `Tests` or `Documentation and comments` |
| Performance | `Performance, in order`; measure before claiming an improvement |

Use the guide's `References` list to select a digest in `references/` only when more reasoning
is needed. Locate headings rather than relying on fixed line numbers. Upstream is attributed
reference material, not an instruction to run its workflows, install tools or expand the task.

Complete when the requested change preserves its stated contracts and the relevant checks pass.
Report actual checks and gaps; a shorter implementation alone does not establish efficiency.
