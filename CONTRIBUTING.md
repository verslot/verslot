# Contributing and releasing

This is the sole ongoing maintenance procedure after the frozen M1–M5 records.
Keep changes within version management, small and tied to an Issue. Do not add
speculative features, daily progress documents, M6/M7 plans, templates, boards
or extra automation.

## Issues

[GitHub Issues](https://github.com/verslot/verslot/issues) are the only backlog.
Bugs should include Verslot version, OS/architecture, relevant filesystem,
reproduction commands, expected and actual results, and diagnostics with secrets
removed. Feature requests should state the use case, scope and acceptance
criteria. Search existing Issues before opening a duplicate.

Precompiled binary distribution is tracked by [#12](https://github.com/verslot/verslot/issues/12).
The Windows PowerShell installer is tracked by
[#55](https://github.com/verslot/verslot/issues/55). Run its offline regression
suite with `powershell -NoProfile -File .github/scripts/test_windows_installer.ps1 -Executable target/debug/verslot.exe`
and `pwsh -NoProfile -File .github/scripts/test_windows_installer.ps1 -Executable target/debug/verslot.exe`
after building the debug executable. The suite replaces network and user-registry
operations with fixtures and never changes the account's persistent PATH.
M1's independent historical acceptance is unrecorded; we do not retroactively
accept it or require reconciliation for current releases.

## Development and pull requests

Branch from current `main` for one small issue. Use lowercase
`<type>/<short-description>` with hyphen-separated words, e.g.
`feat/node-support`, `fix/windows-path` or `ci/release-automation`. Issue numbers
are optional in branch names. Reserve `release/*` for automation. Use stable
Rust, one crate, no unsafe Rust, and prefer the standard library. Preserve
unrelated working-tree changes. Test behavior changes and add regression tests
for bugs. Explain dependency additions and why smaller alternatives fall short.

Open a PR targeting `main`, the only long-lived branch. CI checks the PR title
against Conventional Commits on open, update, reopen and edit. It runs the
full matrix even for documentation changes. Resolve conversations, update
the branch and wait for all required checks. Squash merge using the PR title.
Use `!` in the title for breaking changes or preserve the `BREAKING CHANGE:`
footer in the squash commit. Use the same process for urgent fixes. They ship
with other pending changes, so keep main releasable.

Link the Issue in the PR (for example, `Closes #123`), describe resulting behavior,
and record actual validation and any limitations. Update README when usage changes.
Describe user-visible changes in Conventional Commits. The commit format is
`<type>(<scope>): <imperative description>`, with a lowercase type and a concise
subject. Inspect the staged diff before committing.

Pure documentation changes need no Cargo checks. Code changes and every version
release must pass all four checks before completion:

```text
cargo fmt --check
cargo check --all-targets
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
```

PR checks cover Windows, macOS and Linux. The final squash commit gets a
separate release build. See its Actions summary for the commit, PR checks
and build links. Historical M5 evidence does not replace new verification.

### Task shortcuts

Install [Just](https://just.systems/) once with `uv tool install rust-just`
or `cargo install just --locked`. On Windows the task runner uses PowerShell
7.5+ (`pwsh`) to pass CLI arguments safely. Just is optional. The commands
above and below still work directly.

Run `just` to list tasks for your platform. Use `just --show <task>` to see
the definition or `just --dry-run <task>` to preview the commands.

| Task | Purpose |
| --- | --- |
| `just run install --help` | Run the local CLI with arguments |
| `just check` | Run the four required Rust checks in order |
| `just test-scripts` | Run Python maintenance and workflow tests |
| `just test-installer` | Build and test the installer offline on Windows |
| `just test-terminal` | Exercise terminal progress on Linux and macOS |
| `just release-preview` | Calculate the next version and preview release notes |
| `just pre-release` | Write the version and changelog changes locally |

## Versions

Determine the next version from user-visible changes since the latest
version tag. On the current 0.x series, `fix` and `perf` increment the patch
version, and `feat` and breaking changes increment the minor version. Ordinary
commits of other types do not trigger releases or appear in the changelog.
An Issue may close when its fix merges; CHANGELOG and Release separately identify
the first version containing it. Publish when needed, without a fixed schedule.

Use uv and Git to prepare a release locally. The scripts require Python 3.11
or later and use only the standard library; no dependency installation is needed:

```text
uv run scripts/main.py pre-release --dry-run
uv run scripts/main.py pre-release
```

Console output uses standard-library logging with ordinary and dim text.
Changelog previews are printed as literal text without line wrapping.

The script requires complete Git history and local release tags. Fetch tags
before preparing a release. It uses the highest stable `vX.Y.Z` tag reachable
from `HEAD` as the baseline, groups commits into Features, Bug Fixes and
Performance, and retains breaking changes and their descriptions separately.
It updates only the package version in `Cargo.toml`, Verslot's own entry in
`Cargo.lock`, and a new version section in `CHANGELOG.md`. Historical changelog
sections and dependency versions are preserved. Dry run prints the calculated
version and changelog without changing files.

The project version must match either the baseline or the calculated target.
The manifest and lockfile must agree. If the target version is already prepared,
the script verifies its changelog and exits without changing files. Unexpected
versions or stale release notes fail without writes; review or revert the
preparation before retrying. The script does not commit, create tags or publish.
Run its fixture tests with
`uv run python -B -m unittest discover -s scripts/tests`.

For automation, add `--json` to either command. Standard output contains a
single JSON object. `no_release` includes `previous_version`. Other results
(`preview`, `prepared`, `already_prepared`) also include `version`, `bump` and
`release_notes`. Failures report errors on stderr and exit nonzero.

## Release procedure

1. On pushes to protected `main`, including merges from forks, `release-pr.yml`
   checks the latest main checkout against the published baseline. A release
   merge defers preparation until publication catches up. Never check out an
   untrusted PR head with App secrets.
   The App maintains one commit on `release/next` and one PR labeled `release`.
   It verifies ownership, paths and parentage before a lease-protected push.
   Closing the PR defers preparation until the next main change. If a release
   is no longer needed the App closes the PR and deletes its branch.
2. Review the version, changelog, migration instructions and locked dependencies.
   Correct mistakes through a normal PR. Do not edit the generated PR or its
   branch. CI runs the shared `release-build.yml` on the PR merge ref, checking
   package versions, title, changelog, archive, checksums, installation, help,
   version and shim on Windows x64 MSVC, macOS Apple Silicon and Linux x64 GNU.
3. For runtime or compatibility changes, test on clean supported systems
   without Rust. For installer or PATH changes, use a disposable Windows account
   with PowerShell 5.1 and 7. Test repeat installs, PATH preservation in new
   terminals and retaining newer versions. Exercise upgrade and self update
   when those mechanisms change. Set repository variable `KEEP_RELEASE_PREVIEW`
   to `true` before rerunning preview for one-day artifacts, then clear it.
   Record manual results on the PR. Preview builds are never published.
4. **Squash merging the App's release PR authorizes immediate publication.**
   Do not enable auto-merge for that PR. `release.yml` rebuilds its exact squash
   SHA. Only after all platforms pass does the App create the annotated tag,
   stage a draft and verify the three archives, their SHA-256 files and
   `install.ps1` against the source and build evidence. It publishes the
   verified draft as Latest. Build artifacts including `build-info.txt` are
   retained for 30 days. Regular pushes and tag pushes do not trigger CI.
5. Development can continue during publication. The version and public Release
   checks defer preparation while publication is pending. Successful publication
   triggers a fresh reconciliation of main, including any intervening merges.

### Recovery

Use **Re-run failed jobs** on the original run for transient failures. It
checks the annotated tag target, draft notes, build fingerprint and existing
asset bytes before resuming. Never overwrite an asset, move a tag or change a
published Release. Inspect mismatches before proceeding. A successful rerun
of publication verifies an already public Release without editing it.

If a fix changes source before tagging, revert the version preparation via
PR and merge the fix. The next preparation may reuse the untagged version.
After tagging, retain the tag. If the failed version cannot be published,
stop all retries, leave any draft private and explicitly set repository
variable `ABANDONED_RELEASE_TAG` to that exact tag. Merge a releasable fix,
then clear the variable once the replacement has shipped. Never restart the
abandoned run. A public release always requires a new version for fixes.

### Repository configuration

- Install the `verslot-release` GitHub App on this repository only, with
  Contents and Pull requests read/write. Provide its client ID in Actions
  variable `RELEASE_APP_CLIENT_ID` (legacy `RELEASE_APP_ID` is supported) and
  store the PEM in Actions secret `RELEASE_APP_PRIVATE_KEY`. Create the
  `release` label. Restrict creation and updates of `release/next` to the App
  with a dedicated ruleset allowing its lease-protected updates.
- Allow only squash merges with the PR title. Enable automatic head deletion
  and allow auto-merge for ordinary PRs. Protect main without bypasses. Require
  a PR, zero minimum approvals, resolved conversations, an up-to-date branch,
  linear history and successful `commitlint`, `fmt`, `release-draft`, all three
  `test` and both `terminal-acceptance` matrix checks. Block force pushes and
  deletion. The `release-draft` check also requires a successful release preview
  on `release/next`.
- On `v*`, restrict creation to the App via a creation-only ruleset. Use a
  separate ruleset with no bypass to restrict updates and deletion.
- During migration provision the App first. Confirm the new PR checks before
  requiring their names. After merging and verifying automation, confirm
  `dev` is fully merged before retiring it.

M1–M5 roadmap, designs and acceptance records stay frozen. New work belongs in
Issues. Do not rewrite historical versions or conclusions as release evidence.
