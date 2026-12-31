# Changelog

## v0.15.1 — 2026-12-31

### Bug Fixes

- **windows** silence deferred self-update cleanup (#108)

## v0.15.0 — 2026-12-31

### Features

- **cli** configure PATH during setup and improve shim and version feedback (#106)

### Bug Fixes

- **windows** clean up old shims after the self-update parent exits (#103)

## v0.14.0 — 2026-12-30

### Features

- **install** install missing project tools with no arguments (#100)

## v0.13.0 — 2026-12-29

### Breaking Changes

- **cli** [**breaking**] make use and unuse project-scoped by default (#98)

### Features

- **install** accept bare tool names and @latest (#81)
- **project** safely read and validate verslot.toml (#90)
- **project** resolve effective tool versions from project and global selections (#91)
- **project** edit tool declarations atomically (#93)
- **project** launch managed tools using effective project selections (#94)
- **cli** show effective tool selections in current and list (#96)
- **cli** [**breaking**] make use and unuse project-scoped by default (#98)
- **doctor** diagnose project configuration and effective selections (#99)

## v0.12.0 — 2026-12-25

### Breaking Changes

- **install** [**breaking**] require pnpm 10.12.1 or later and remove the major version cap (#76)

  Verslot no longer accepts pnpm versions below 10.12.1, including existing installations. Select pnpm 10.12.1 or later before upgrading Verslot.

### Features

- **install** [**breaking**] require pnpm 10.12.1 or later and remove the major version cap (#76)

## v0.11.0 — 2026-12-22

### Features

- **inventory** show selection status and align list and current tables (#68)
- **cli** standardize terminal status symbols and message formatting (#69)
- **cli** render command results from explicit outcomes (#70)
- **cli** unify cleanup warnings and error recovery hints (#71)
- **cli** unify install progress, doctor reports and update results (#72)

### Bug Fixes

- **windows** align installer output with the CLI and suppress web progress (#62)

## v0.10.1 — 2026-12-17

### Bug Fixes

- **windows** report user PATH changes during installation (#60)

## v0.10.0 — 2026-12-17

### Features

- **windows** add PowerShell installer

## v0.9.0 — 2026-12-10

### Features

- **cli** automate shim setup and improve command feedback
- **cli** add pnpm version management
- **cli** add self update command

## v0.8.0 — 2026-11-10

### Features

- **release** provide precompiled archives, SHA-256 checksums and installation instructions for Windows x86-64, macOS Apple Silicon and Linux x86-64 GNU (#12)

## v0.7.1 — 2026-11-07

### Bug Fixes

- **cli** report a missing shim directory on PATH in `verslot doctor` even when no tools are selected

## v0.7.0 — 2026-11-06

### Breaking Changes

- **cli** [**breaking**] generate shims only for tools with complete local installations (#42)

  Rerun `verslot setup` after installing a tool's first version or uninstalling its last version.

- **cli** [**breaking**] replace the Node.js PATH entry with a shared shim directory (#29)

  Run `verslot setup` from the new executable. On Windows, replace `%LOCALAPPDATA%\verslot\current\node` with `%LOCALAPPDATA%\verslot\shims` on PATH. On macOS and Linux, replace `$HOME/.verslot/current/node/bin` with `$HOME/.verslot/shims`.

### Features

- **cli** [**breaking**] generate shims only for installed tools (#42)
- **cli** add `verslot doctor` to check selections, shims, PATH conflicts and Yarn's Node.js dependency, with `--verbose` for path details (#38)
- **cli** add `verslot unuse` to clear a global selection, including a damaged selection, without removing installed versions (#37)
- **cli** manage Yarn Classic and modern Yarn independently using Node.js from PATH. Filter redirected `list` and `current` output by tool prefix, such as `node@`, to select one tool (#30)
- **cli** [**breaking**] add `verslot setup` and shared shims for Verslot, Node.js, npm and npx (#29)
- **cli** resolve major and minor Node.js versions to the latest matching installed version for `use` or remote version for `install` and show the resolved version during installation (#27)

### Bug Fixes

- **windows** show standard drive and UNC paths in setup instructions (#29)
- **windows** warn when old shims await cleanup but the requested shims are already active
- **cli** include the relevant subcommand in help suggestions and explain that `unuse` takes a tool name
- **storage** release Unix storage locks when operations finish, including after switch rollback (#33, #44)

### Performance

- **storage** share a single executable across shims using hard links where available. Run `verslot setup` to migrate existing shims (#34)

## v0.6.0 — 2026-11-02

### Breaking Changes

- **cli** [**breaking**] change the prefix and wording of CLI output (#20, #22)

  Allow for a two-column symbol and a space on every line, including three leading spaces on redirected query results. Success messages start with a capital letter and `use` reports `Selected` or `Already selected`. Repeated operations leave the symbol blank. Capture progress on stderr separately from results on stdout.

### Features

- **cli** add `list-remote` and `ls-remote` for Node.js release discovery with version prefixes, LTS filtering and loading feedback. Results use one `v<version>` per line (#21)
- **cli** [**breaking**] standardize output prefixes, capitalize results and include recovery suggestions in errors (#20, #22)
- **cli** add `ls` as an alias for `list` (#19)
- **cli** display installed versions in a table and show empty results interactively while keeping redirected queries plain
- **cli** honor `NO_COLOR` and `TERM=dumb` for errors and progress
- **install** show installation and removal progress on stderr with terminal spinners and plain redirected output (#15)
- **download** show live byte counts and a progress bar with percentages when the total size is known (#16, #17)

## v0.5.0 — 2026-10-04

### Bug Fixes

- **unix** release the storage lock after switching versions or selecting the already active version so subsequent operations can proceed
