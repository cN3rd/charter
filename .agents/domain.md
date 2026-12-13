# Domain docs

Charter is one bounded context: shared vocabulary and decisions cover the workspace, not a
glossary/ADR tree per crate. The book is the documentation home.

For terminology or design work:

- Use `docs/src/glossary.md` if present, and read relevant existing ADRs under `docs/src/adr/`.
  Use the established terms and surface a conflicting decision instead of silently overriding it.
- Read the relevant design/specification chapter, reached through `docs/src/architecture.md`
  or `docs/src/SUMMARY.md`, for existing rationale. Extend its owner rather than creating an
  ADR that duplicates it.
- Consult `docs/src/research/index.md` for external format references, constraints or recorded
  evaluations. Historical evidence and proposals are not automatic implementation requirements.

Missing glossary/ADR files are not a task: proceed without scaffolding or unsolicited warnings.
When the user requests terminology/decision documentation, `/domain-modeling` can create it
when there is an actual term or decision to record. `/grill-with-docs` and
`/improve-codebase-architecture` also reach this integration; their manual-only status does
not make those routes obsolete or authorize an extra documentation hierarchy.

New glossary/ADR pages belong under the paths above and must be listed in
`docs/src/SUMMARY.md` (glossary at top level; ADRs under an ADRs section). Follow the scoped
book instructions and OKF chapter route. Ordinary book navigation belongs in AGENTS, not in
this domain integration.
