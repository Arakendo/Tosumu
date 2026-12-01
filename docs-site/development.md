# Development

This page is for contributors and for future-you when the obvious commands stop being obvious.

## Core commands

Build:

```sh
cargo build
```

Format:

```sh
cargo fmt --all -- --check
```

Lint:

```sh
cargo clippy --workspace --all-targets -- -D warnings
```

Tests:

```sh
cargo test --workspace --all-targets
```

Docs site locally:

```sh
python -m pip install -r requirements-docs.txt
mkdocs serve
```

Strict site build:

```sh
mkdocs build --strict
```

## Documentation layout

Use the engineering specifications for source-of-truth detail:

- `docs-site/Specifications/Tosumu Software Design Document.md`
- `docs-site/Specifications/Tosumu Error Design Document.md`
- `docs-site/Specifications/Tosumu Inspect API Specification.md`
- `SECURITY.md`
- `docs-site/Specifications/Tosumu Reference Implementations.md`

Use `docs-site/` for curated public-facing explanations.

The intent is to summarize and link, not to create a second divergent spec.

Project-support documents have narrower roles:

- `docs-site/ADR/` records accepted architectural decisions.
- `docs-git/Architectural Reviews/` records unresolved questions and evidence.
- `docs-git/Plans/` sequences implementation work.
- `docs-git/CRs/` records incoming consumer and cross-project requests.
- `docs-git/Notes/` and `docs-git/Conversations/` retain non-binding material.
- `docs-git/Archive/` retains superseded support material.
- `.workbench/` is ignored local scratch space and is never authoritative.

See the [documentation map](project-governance.md) for the authority and
promotion flow.

## Website deployment

The repository includes a dedicated GitHub Pages workflow that builds the MkDocs site and deploys the generated `site/` output.

That workflow is separate from the Rust CI workflow on purpose:

- Rust CI checks build, lint, tests, and docs for the codebase when explicitly
  dispatched from the GitHub Actions page. It does not run for every commit;
  dispatch it when a change set is ready for hosted cross-platform evidence.
- Pages deployment builds the public site

## Domain note

The docs source includes `docs-site/CNAME` with `tosumu.org`. If the DNS and GitHub Pages configuration are not ready yet, keep the file but expect the public domain to need separate repository settings.
