# Releasing Verslot

The release App maintains the release PR. **Squash merging it authorizes
immediate publication.** Never edit the generated branch or push release tags
manually. For a failed run, see [Recovery](#recovery).

Before each release, run all four [development checks](../CONTRIBUTING.md#validation).
Follow the [release procedure](#release-procedure) to review and publish the PR.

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

## Recovery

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

## Repository configuration

- Install the `verslot-release` GitHub App on this repository only, with
  Contents and Pull requests read/write. Provide its client ID in Actions
  variable `RELEASE_APP_CLIENT_ID` (legacy `RELEASE_APP_ID` is supported) and
  store the PEM in Actions secret `RELEASE_APP_PRIVATE_KEY`. Create the
  `release` label. Restrict creation and updates of `release/next` to the App
  with a dedicated ruleset allowing its lease-protected updates.
- Allow only squash merges with the PR title. Enable automatic head deletion
  and allow auto-merge for ordinary PRs. Protect main without bypasses. Require
  a PR, zero minimum approvals, resolved conversations, an up-to-date branch,
  linear history and the following required checks: `commitlint`, `fmt`,
  `release-draft`, `test (ubuntu-latest)`, `test (windows-latest)` and
  `test (macos-latest)`. Ordinary PRs report the macOS job as skipped.
  On `release/next`, macOS tests must pass independently of the three-platform
  preview enforced by `release-draft`. Linux and macOS tests include terminal
  acceptance. Block force pushes and deletion.
- On `v*`, restrict creation to the App via a creation-only ruleset. Use a
  separate ruleset with no bypass to restrict updates and deletion.
