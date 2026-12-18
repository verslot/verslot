# AGENTS.md

## Scope

Verslot is a version manager.

Do not add functionality outside version management unless explicitly requested.

Do not implement hypothetical future requirements.

## Rust

- Use stable Rust.
- Unsafe Rust is forbidden.
- Prefer idiomatic, straightforward, readable Rust.
- Prefer the standard library.
- Avoid unnecessary dependencies.
- Avoid premature abstractions.
- Avoid async unless an actual requirement needs it.
- Follow existing project conventions.
- Test observable behavior and edge cases.

## Architecture

- Start with one crate.
- Do not split into a workspace unless current code requires it.
- Do not create abstractions solely for future extensibility.
- Keep platform-specific behavior isolated.

## Changes

- Make the smallest change necessary.
- Do not refactor unrelated code.
- Every behavior change requires tests.
- Every bug fix requires a regression test.

## README

Keep the root `README.md` concise. Include only information users need to
understand Verslot, install it, get started, and find essential help. Keep
agent notes, implementation details, development or release procedures,
validation records, and project history out of the README.

## Required validation

Pure documentation changes require no Cargo checks. Code changes and version releases must run all four checks before completion. See [CONTRIBUTING.md](CONTRIBUTING.md) for development and [docs/releasing.md](docs/releasing.md) for releases.

cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all

## Safety

Pay special attention to:
- path traversal
- archive extraction
- symlink attacks
- checksum verification
- command injection
- atomic filesystem operations
- Windows file locking
- untrusted remote data

## Dependencies

When adding a dependency, explain:
1. Why it is needed.
2. Why the standard library is insufficient.
3. Why this crate was selected.
4. Whether a smaller alternative exists.

## GitHub Flow

Use `main` as the only long-lived branch. Start work on a lowercase
`<type>/<short-description>` branch, e.g. `fix/windows-path`. Reserve
`release/next` for the release App. Target `main` with a Conventional Commit
PR title and squash merge after required checks pass. Keep breaking-change
footers in the squash message. Never manually push release tags or edit the
generated release PR. Merging that PR authorizes public distribution.

## Git Commit Convention

All Git commit messages must follow Conventional Commits:

```text
<type>(<scope>): <description>
```

The scope is optional.

Use the types allowed by the [commitlint preset](.github/commitlint.config.json).

- feat: new feature
- fix: bug fix
- refactor: code refactoring without behavior change
- perf: performance improvement
- test: tests
- docs: documentation
- style: formatting changes without behavior change
- build: build system or dependency changes
- ci: CI/CD changes
- chore: maintenance
- revert: revert a previous commit

Preferred scopes for this project:

- cli
- install
- uninstall
- inventory
- storage
- switching
- download
- checksum
- windows
- unix
- deps

Rules:

- Use a lowercase type. Scope casing is flexible.
- Use imperative mood for the description.
- Keep the subject concise and do not end it with a period.
- Prefer a project-domain scope instead of a filename.
- Use `!` or a `BREAKING CHANGE:` footer for breaking changes.
- Before committing, inspect the staged diff and choose the type and scope from the actual changes.
- When the user asks to commit without providing a commit message, generate a Conventional Commit message automatically.
- If the user explicitly provides a commit message, follow that message.
- Never use vague messages such as `update`, `changes`, `fix stuff`, or `misc`.

Examples:

- feat(cli): add current command
- feat(switching): implement version switching
- fix(windows): verify junction identity before cleanup
- test(switching): add selection workflow coverage
- docs: record M4 Windows acceptance
- build(deps): add winapi-util dependency

## Changelog

Record user-visible changes in Conventional Commits. Leave `CHANGELOG.md` to
versioned release entries and omit an `Unreleased` section. The release App adds each new
version section when preparing a release as described in
[docs/releasing.md](docs/releasing.md#release-procedure).

## Agent skills

### Issue tracker

Track issues and specs in GitHub Issues for verslot/verslot.
See `docs/agents/issue-tracker.md`.

### Domain docs

Use a single-context layout: root `GLOSSARY.md` and `docs/adr/`.
See `docs/agents/domain.md`.
