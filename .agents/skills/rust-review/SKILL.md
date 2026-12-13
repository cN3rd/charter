---
name: rust-review
description: Read-only review of Rust code or diffs.
---

# Rust review

Review the requested scope and directly affected callers. This is Rust-specific reference
routing, not another orchestrator: reuse the surrounding review's scope, evidence and output.

## Charter boundary

[AGENTS.md](../../../AGENTS.md) and the [contribution policy](../../../docs/src/contributing.md)
own repository requirements:

- Tests stay colocated and sans-io; upstream integration directories and I/O mocks are not
  missing requirements.
- First-party unsafe is forbidden; preserve narrow reasoned lint expectations and the workspace
  lint configuration. A review does not authorize new crates or tooling installations.
- Keep validated public types, unit newtypes, activity identity/phase checks, cancellation and
  rollback. Treat these guarantees as intentional, not boilerplate.
- Generic API advice does not mandate builders, derives, traits, dependencies or API rewrites.
  Use repository verification recipes when checks are warranted, not upstream blanket commands.

## Select evidence

Locate relevant headings within `What to look for, in priority order` in
[UPSTREAM.md](UPSTREAM.md). Read the relevant ranges, not the entire guide. When a finding needs
more support, select sections directly from
[the shared writing reference](../rust-best-practices/UPSTREAM.md) or its
[digests](../rust-best-practices/references/); do not invoke another review.

Prioritize demonstrable bugs and substantive costs. For each finding, give a location,
consequence and smallest credible correction; distinguish verified findings from uncertainty.
There is no finding quota, required praise section or reason to report stylistic noncompliance
without a material consequence.

Complete with a proportionate report of findings and checks actually run, or state that no
material findings were found. Leave source unchanged during review; requested fixes follow the
writing/testing workflow.
