---
type: Policy
title: Contributing
description: Human responsibility, licensing, AI disclosure and verification requirements for contributions.
tags: [contributing, ai, licensing]
status: stable
sources:
  - resource: https://docs.kernel.org/process/coding-assistants.html
    title: Linux kernel AI Coding Assistants
  - resource: https://docs.kernel.org/process/generated-content.html
    title: Linux kernel guidelines for tool-generated content
---

# Contributing

AI assistance is welcome; responsibility stays with the human submitting the change. That
includes generated code, tests, documentation and commit messages. Submit only work you
understand and can explain and defend in review.

This policy adapts Linux's
[AI coding assistant guidance](https://docs.kernel.org/process/coding-assistants.html) and
[tool-generated content guidelines](https://docs.kernel.org/process/generated-content.html).
Charter's licensing, disclosure and verification requirements below govern contributions here.

## Review and licensing

Review every generated part for correctness, safety and fit with the project. Passing tests
or another model's approval does not replace that review.

First-party work must preserve `MIT OR Apache-2.0`, including the recipient's choice of either
licence. Third-party material retains its own terms; those terms must be compatible with its
use in Charter. Keep notices and SPDX identifiers accurate for the material they cover. The
[licensing research](research/constraints/licensing.md) records the project's constraints; it
does not certify a contribution's legal status.

Using an AI tool does not establish a right to submit its output. Resolve apparent copying or
unclear licensing before including that material; otherwise leave it out.

## AI disclosure

Every AI-assisted commit requires an `Assisted-by` trailer for each tool used. Assistance
includes generating or revising code, tests, documentation or commit messages, and still
counts after human editing. Include the model when known:

```text
Assisted-by: <tool> (<model, if known>)
```

Explain the tool's role and the checks actually performed in the commit body or pull request.
Include AI-assisted bug discovery. Summarize the work without publishing private prompts or
secrets, and do not guess an unknown model.

Keep required `Co-authored-by` credits as well; they do not replace `Assisted-by`. The human
remains responsible when an agent runs the commit command. DCO `Signed-off-by` trailers and
cryptographic signatures are optional and replace none of these requirements. An agent must
not invent a human certification.

## Local iteration

Use `just` to list the repository's check, test and build recipes. For continuous checks,
`bacon` watches the workspace; `bacon crates/charter-document` narrows it to a crate and its
dependencies. Press `c` for strict all-target Clippy or `t` for tests.
`bacon crates/charter-editor test -- resizing` watches the matching tests. These incremental
checks do not replace the full `just ci` commit gate.

## Agent commit workflow

When asked to prepare or create commits:

1. Read this policy, `AGENTS.md` and the
   [atomic commit instructions](https://github.com/cN3rd/charter/blob/main/.agents/skills/commit/SKILL.md).
   Agents read those files from the local checkout (`.agents/skills/commit/SKILL.md`), not
   remote `blob/main` content. Historical PITFALLS logs do not override the active procedure.
   Record the baseline commit and inspect both the working tree and index, including untracked
   files. Preserve work outside the request.
2. Plan single-concern commits in dependency order. Stage named paths or hunks, not the whole
   working tree; each staged tree must be independently usable.
3. Isolate that staged state and run `just ci`. Preserve the other work until the commit is
   finalized. On failure, restore the full tree before editing, then restage and check again.
4. Prepare the message outside the checkout. Explain the change, AI roles and checks run.
   Credit every tool, including reviewers and message-only assistance, with `Assisted-by`;
   retain required `Co-authored-by` trailers. Name only known models, and claim neither
   certifications nor human review that did not occur.
5. Create commits only when requested. A commit request needs no separate DCO handoff or
   repeated approval per commit. Use the user's configured Git identity and signing setup;
   report signing failure instead of disabling it.
6. Verify the committed tree and AI trailers, and the signature when signing is configured.
   Restore remaining work and repeat. Report the commit IDs and unfinished work. Pushing and
   publishing require a separate request.

## Finding and fixing bugs with AI

1. Read the checked-out [AGENTS.md](https://github.com/cN3rd/charter/blob/main/AGENTS.md) in full,
   the applicable scoped instructions and every document named in the request. Keyword matches do not
   replace reading the relevant process.
2. Record the baseline commit and trace the behavior through the affected callers.
3. Attempt a reproducer or failing regression test for a non-trivial suspected bug before
   calling it confirmed. Discard disproved findings; label unreproduced findings unverified.
4. Unless the request is explicitly report-only, fix the shared cause rather than delivering only a
   diagnosis or patching one caller's symptom.
5. Rerun the reproducer and applicable checks from `AGENTS.md`, with no new build warnings.
   Revise failed fixes and verify again before calling them working. Run the pre-commit gate
   before any commit.
6. For requested commits, explain problem, cause, fix and verification in the message, with
   AI disclosure. Add `Fixes: <commit> ("subject")` only when the introducing commit is known.
7. Report successful checks and gaps, including missing reproduction, build or test results.
   Potential security implications need human review; an automated finding is not a
   confirmed vulnerability.
8. Prepare external reports for the human unless they explicitly request a tracker change or
   directly invoke a publishing/triage workflow. Automatic skill matching and analysis alone
   do not authorize writes. A human must review the disclosure route before suspected
   vulnerabilities become public.
