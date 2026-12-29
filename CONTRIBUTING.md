# Contributing to Verslot

Keep changes focused on version management. Track work in
[GitHub Issues](https://github.com/verslot/verslot/issues) and search for
duplicates before opening an issue.

- For bugs, include the Verslot version, OS, architecture, relevant filesystem,
  reproduction commands, expected and actual results, and redacted diagnostics.
- For features, describe the use case, scope and acceptance criteria.

## Development

Branch from the latest `main` for one issue. Use lowercase
`<type>/<short-description>`, such as `fix/windows-path`. Reserve `release/*`
for automation.

Use stable Rust in one crate, avoid unsafe code entirely and prefer the
standard library. Explain why any new dependency is needed and why smaller
alternatives fall short. Test behavior changes, add regression tests for bugs
and update the README when usage changes.

## Validation

Run all four checks for code changes and releases. Documentation-only changes
can skip them locally. CI tests every PR on Windows and Linux. The release
App's `release/next` PR also runs the full macOS test suite before release.

```text
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
```

For Windows installer changes, run the offline regression suite in both
PowerShell versions after building the debug executable. It uses fixtures
for network and registry operations and leaves the user's PATH unchanged.

```powershell
powershell -NoProfile -File .github/scripts/test_windows_installer.ps1 -Executable target/debug/verslot.exe
pwsh -NoProfile -File .github/scripts/test_windows_installer.ps1 -Executable target/debug/verslot.exe
```

## Pull requests

1. Inspect the staged diff before committing. Use Conventional Commits for
   commits and PR titles, such as `fix(cli): report missing shim paths`.
   Mark breaking changes with `!` or retain the `BREAKING CHANGE:` footer
   in the squash commit.
2. Target `main`, link the issue (for example, `Closes #123`), describe the
   resulting behavior and report verification results and limitations.
3. Resolve review conversations, update the branch and wait for required
   checks. Squash merge with the PR title. Follow the same process for
   urgent fixes.

The release App generates changelog entries from commits. See the
[release guide](docs/releasing.md) for versioning, publication and recovery.
