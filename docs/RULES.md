# Development Rules

These rules are mandatory and always in effect. Read this file before any change.

## 1. Read before writing

Before starting any task, read `RULES.md` and analyze the existing code.
Reuse existing logic, components, and utilities. Do not duplicate.

## 2. SOLID and Clean Code

- Functions have a single responsibility and stay short.
- Dependencies are expressed through traits, not concrete types.
- Names are descriptive and in English.
- No magic numbers: use named constants or design tokens.

## 3. Idiomatic Rust

- No `unwrap()` or `expect()` outside of startup/init code.
- Use `thiserror` for library errors, `anyhow` for binary errors.
- Keep `unsafe` minimal, encapsulated, and always accompanied by a
  `// SAFETY:` comment explaining the invariant being upheld.

## 4. Comments

Write a comment only when it explains a non-obvious *why* or an external
constraint (Windows API quirk, workaround for a known bug). Never write:
- Comments that restate the code.
- Decorative separators or section headers.
- `TODO` without a linked issue.
- Commented-out code.

## 5. No emoji

No emoji in code, logs, text UI, commits, branch names, or documentation.

## 6. Performance

- Prefer event-driven over polling wherever possible.
- Zero allocations in the render loop.
- Never block the UI thread.
- Render only when there is an animation in progress or a state change.
- Measure before optimizing; do not speculate about bottlenecks.

## 7. Tests

- Unit tests for all pure logic: state machines, config parsing, math.
- Integration tests where the boundary with the OS or external systems matters.
- Each commit must compile and pass `cargo fmt --check`, `cargo clippy -- -D warnings`,
  and `cargo test`.

## 8. Dependencies

- Add a dependency only when it is clearly justified.
- Pin versions (`=x.y.z` or exact range). Prefer `std` when feasible.

## 9. Gitflow

- One task = one Gitflow branch (`feature/<id>-<desc>` or `bugfix/<id>-<desc>`
  from `develop`).
- On completion: commit, update `CHANGELOG.md` (Unreleased section),
  merge to `develop` with `--no-ff`.
- Never commit directly to `main` or `develop`.
- Never `push --force` to shared branches.
- Commits follow Conventional Commits in English:
  `type(scope): description` (imperative, <= 72 chars).
- No mention of AI, assistants, or generation tools in commits, tags,
  branch names, or pull requests.

## 10. Conflict resolution

If any rule conflicts with the task requirements, stop and ask before proceeding.
