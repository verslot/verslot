# Defer macOS CI validation to release PRs

Ordinary PRs can wait for a macOS runner long after all other checks pass.
Each revision can put the PR back in the queue and delay merging into
`main`. Run Linux and Windows tests on every PR and reserve macOS tests
for the release App's `release/next` PR.

The App updates the release PR as changes reach `main`. Keep the required
check named `test (macos-latest)` so ordinary PRs report it as skipped
and release PRs must pass it before merging. The macOS job runs Cargo
check, Clippy, the Rust test suite and native terminal acceptance. The
three-platform release preview verifies the packaged binaries separately.
Both checks must pass because merging the release PR authorizes publication.

A macOS regression can reach `main` and delay a release. Revisit this
decision if runner queues improve or macOS regressions repeatedly disrupt
releases.

See [Issue #95](https://github.com/verslot/verslot/issues/95) and the
[release procedure](../releasing.md#release-procedure).
