# Documentation

## Current development

- [README](../README.md): installation, commands, supported platforms and limitations.
- [Project versions](project-versions.md) covers local requests, pinning and global defaults.
- [AGENTS.md](../AGENTS.md): rules for AI coding agents.
- [Glossary](../GLOSSARY.md): managed-tool, selection, release and remote discovery terms.
- [Remote version prefix matching](adr/0001-remote-version-prefix-matching.md):
  the query matching decision.
- [Unified command shims](adr/0002-unified-command-shims.md):
  one PATH entry for Verslot and managed commands.
- [Yarn global selection](adr/0003-yarn-global-selection.md):
  official package sources, Node lookup on PATH and Yarn's project delegation.
- [pnpm support](pnpm.md):
  standalone release availability, commands and native project delegation.
- [pnpm standalone distribution](adr/0005-pnpm-standalone-distribution.md):
  official verified assets and independence from the selected Node.js.
- [pnpm catalog discovery](adr/0006-pnpm-catalog-discovery.md):
  official version queries and installation verification.
- [pnpm specification](https://github.com/verslot/verslot/issues/52):
  scope and acceptance criteria for pnpm version management.
- [Doctor diagnostic report](adr/0004-doctor-diagnostic-report.md):
  stdout reports, exit status and the boundary of PATH observations.
- [Doctor specification](https://github.com/verslot/verslot/issues/38):
  read-only diagnostics, selected-tool PATH checks and acceptance criteria.
- [Yarn specification](https://github.com/verslot/verslot/issues/30):
  scope and acceptance criteria for the second managed tool.
- [Unified shim specification](https://github.com/verslot/verslot/issues/29):
  scope and acceptance criteria for the shared entry point and Node.js integration.
- [Remote version discovery spec](https://github.com/verslot/verslot/issues/21):
  accepted scope and acceptance criteria for `list-remote` / `ls-remote`.
- [Partial version requests](https://github.com/verslot/verslot/issues/27):
  local selection and remote installation by major or minor series.
- [Contributing](../CONTRIBUTING.md) covers development, validation and pull requests.
- [macOS release validation](adr/0007-macos-release-validation.md) explains why
  ordinary PRs skip macOS tests and release PRs require them.
- [Releasing](releasing.md) covers versioning, publication, recovery and repository settings.
- [GitHub Issues](https://github.com/verslot/verslot/issues): the only backlog for new work.
- [CHANGELOG](../CHANGELOG.md): user-visible changes by release.
- [Installation progress design](design/install-progress.md): accepted behavior,
  implementation outline and acceptance approach for Issue #13.

Read the current guidance first, then the design sections relevant to the task.
Historical task lists are not the current backlog, and historical validation
does not establish that the current source has passed checks.

## Frozen milestone records

The [M1–M5 roadmap](archive/milestones/roadmap.md), designs and acceptance records
are frozen history. Archiving changes their location, not their conclusions.
Design contracts remain reference material until explicitly superseded; consult
the relevant sections alongside current code and tests.

| Milestone | Design | Validation and evidence |
| --- | --- | --- |
| M1: CLI foundation | [v0.1](archive/milestones/m1/v0.1.md) | Independent historical acceptance is unrecorded |
| M2: target parsing and local state | [v0.2](archive/milestones/m2/v0.2.md) | [Windows validation](archive/milestones/m2/m2-validation-windows.md) |
| M3: installation, listing and uninstallation | [v0.3](archive/milestones/m3/v0.3.md) | [Validation](archive/milestones/m3/m3-validation.md), [evidence](archive/milestones/m3/evidence/) |
| M4: switching and current-version queries | [v0.4](archive/milestones/m4/v0.4.md) | [Validation](archive/milestones/m4/m4-validation.md), [T1–T3 validation](archive/milestones/m4/m4-t1-t3-validation.md), [evidence](archive/milestones/m4/evidence/) |
| M5: cross-platform delivery | [v0.5](archive/milestones/m5/v0.5.md) | [Validation](archive/milestones/m5/m5-validation.md), [macOS evidence](archive/milestones/m5/evidence/m5-macos-37205835491/) |

For storage and target rules, start with [M2 local state](archive/milestones/m2/v0.2.md#local-state)
and [target format](archive/milestones/m2/v0.2.md#target-format). For installation
integrity, see [M3 completeness](archive/milestones/m3/v0.3.md#storage-and-complete-installations).
For switching, locking and recovery, see [M4](archive/milestones/m4/v0.4.md).

Raw logs, checksums, environment records, screenshots and smoke scripts are
retained unchanged beside their milestones. Scripts preserve historical paths
and execution assumptions; they are evidence, not the current validation procedure.
Use CONTRIBUTING for new work and release validation.
