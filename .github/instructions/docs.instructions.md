---
applyTo: "docs/**"
---

`docs/src/` is an [OKF v0.3](https://github.com/open-knowledge-format/open-knowledge-format) bundle.
For new chapters, frontmatter changes or OKF validation errors, use
`/okf-generate`; for answers from the book, use `/okf-consume`. Charter requires ordinary
chapters to be concepts with a nonempty `type`, even though OKF permits non-concept Markdown.
Only the bundle-root `index.md` carries bundle metadata, including `okf_version: "0.3"`;
nested `index.md` files and all `log.md` files have no frontmatter.

`docs/src/SUMMARY.md` must **not** have frontmatter, since mdbook parses it as a sidebar separator
and the navigation breaks. `just docs-check` runs the official validator in strict JSON mode,
reports its expected `W120` non-concept warning for `SUMMARY.md`, and rejects all other warnings
and errors. Info findings remain visible. `docs/okf-frontmatter.py` strips chapter metadata on
render. Install book-check dependencies from `docs/requirements.txt`.

Add new chapters to `docs/src/SUMMARY.md`. Run `just docs-check` and `just docs`; preserve the
last JSON example in `format.md`, which Rust tests embed.
