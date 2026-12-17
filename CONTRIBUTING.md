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

Use a `codex/` branch for one small issue. Use stable Rust, one crate, no unsafe
Rust, and prefer the standard library. Preserve unrelated working-tree changes.
Bug fixes require regression tests; behavior changes require corresponding tests.
Explain any dependency addition and why smaller alternatives are insufficient.

Development pull requests target `dev`, which also accepts direct pushes.
`main` accepts changes only through pull requests. When ready to release, open
a pull request from `dev` to `main`. CI runs on pull requests targeting either
branch and on pushes to either branch, including merges. Wait for the CI checks
to pass before merging a pull request.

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

The final release commit must also pass the existing Windows/macOS/Linux CI
matrix. Record the exact SHA and run links in the Release. Label checks not run
honestly; retained M5 acceptance is historical evidence, not new execution.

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

## Release procedure

1. When ready to release, pause unrelated changes to `dev` and start from a
   clean, up-to-date `dev` checkout. Preview the release with the `pre-release`
   dry-run command above, then run it without `--dry-run` to update the version
   and changelog. If no release is needed, stop. Review all three files. Check
   that locked dependency versions are still pinned and add migration
   instructions for any incompatible changes.
   Record the first binary release in CHANGELOG and update README's pending-release
   wording when publishing it.
2. Run all four checks, commit the three files as `chore(release): prepare vX.Y.Z`,
   push to `dev`, and open a PR from `dev` to `main`. If new changes enter `dev`
   while the PR is open, revert the release preparation commit and push the
   revert to `dev`. Repeat step 1 and push the new preparation commit to update
   the PR. Wait for CI on the latest PR head and use a merge commit to preserve
   the `dev` history.
   Confirm the final `main` commit's three-platform CI and formatting job pass.
   Record its SHA and run URL.
3. Install from a clean checkout of that exact commit using
   `cargo install --path <checkout> --locked --root <temporary-install-directory>`.
   Invoke its bin/verslot (bin/verslot.exe on Windows) by full path; verify the
   version and help. Do not overwrite your everyday executable.
4. Check that the intended local and remote `vX.Y.Z` tag do not exist. Create it
   from the verified final commit and push it; never move or overwrite a tag.
   The push starts `Release build`, which checks the tag against Cargo's version
   and builds Windows x86-64 MSVC, macOS Apple Silicon and Linux x86-64 GNU.
   Merge `main` back into `dev` to include the tagged commit in the development
   history.
5. Confirm all three jobs pass on the tagged SHA. Each verifies its archive,
   checksum, extracted executable and shim before uploading. After all pass, the
   workflow verifies the matching main CI run and creates a Release draft with
   the three archives, three `.sha256` files and the tagged `install.ps1`.
   The installer asset must match the checked-out tagged source byte for byte.
   The draft notes include the tagged version's `CHANGELOG.md` section,
   SHA, CI and build links. Each Actions artifact retains `build-info.txt` with
   runner versions and runtime dependencies, including Linux glibc symbol versions.
6. Download the three artifacts from that run. On each target, use an environment
   without Rust or native build tools. Verify the archive's SHA-256 checksum
   against its `.sha256` file, extract it, and run `setup` from the extracted
   executable. Confirm `--version` matches the Cargo version, `--help` succeeds
   and the new shim runs. Record the tested OS versions and runtime requirements
   with the acceptance results; do not claim unverified minimum versions.
   On Windows, also verify the script as a standard user in PowerShell 5.1 and 7:
   install, repeat, upgrade, retain a newer version, and resolve commands in the
   same session and a new terminal. Check PATH preservation and `self update`.
   Use a disposable account for this acceptance, since the real script modifies
   its user's persistent PATH.
7. Review the seven attachments, notes and historical M5 evidence links, then
   publish the draft. Download the public assets and verify their filenames and
   SHA-256 digests. Verify the remote tag SHA against the final commit. Link the
   first binary Release to #12 before closing it.

For a transient failure, re-run the failed jobs on the existing tag. A partial
draft can be completed only if its existing assets and build evidence match the
artifacts from that run; inspect any mismatch before retrying. Do not publish
while the workflow is running or alter a published Release. If a fix changes the
commit, use a new version and tag rather than moving the existing tag.

M1–M5 roadmap, designs and acceptance records stay frozen; new work belongs in
Issues. Do not rewrite historical versions or conclusions as release evidence.
