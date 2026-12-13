---
name: test-driven-development
description: Before production features, bugfixes or refactors.
---

# Test the contract

Classify the change before editing production logic. Follow
[Charter's test rules](../../../AGENTS.md#tests); when designing assertions or test doubles, read
[writing-good-tests.md](writing-good-tests.md).

## Pure refactor: green before and after

1. Trace the behavior and callers that must remain unchanged, including errors and side effects.
2. Run the relevant baseline. Add characterizations only for missing coverage of behavior the
   refactor could break, and see them pass on the original implementation.
3. Refactor while preserving those contracts. If a desired assertion fails on the original,
   that is a behavior change: separate it and use the red branch.
4. Rerun the affected tests. Complete when the old and new implementations satisfy the same
   covered behavior; do not manufacture a red test for unchanged behavior.

## New behavior or bugfix: red, green, refactor

1. Write a focused test with an independently derived expectation.
2. Run it before implementation and verify the intended behavioral failure. A compile error,
   missing dependency or broken fixture is not red. For an absent Rust API, a minimal compiling
   signature/stub can expose the assertion without implementing the behavior.
3. Make the smallest production change that satisfies the test, then watch it pass.
4. Refactor if needed, keeping the regression green. Complete when the regression would fail
   without the change and relevant existing behavior remains covered.

## Verification

Run the complete relevant tests and applicable formatting/lint checks. Broaden for failures or
unresolved risk, not merely because the previous run passed. Report actual red/baseline and
final commands, results and gaps. A later commit still requires the full isolated staged
`just ci` gate in the [contribution policy](../../../docs/src/contributing.md).

Tests earn their place by catching a behavioral break, not by counting new functions or
checking constants, private structure or source text. Documentation/configuration changes use
their real validators or consuming tools rather than artificial unit tests.

This is Charter's modified local procedure, adapted from obra/superpowers; source revision and
MIT notice are recorded in [skill maintenance](../README.md). Historical lessons live in
[PITFALLS.md](PITFALLS.md), not a second set of overriding instructions.
