# pnpm

Use the existing commands to manage pnpm independently of Node.js and Yarn:

```text
verslot list-remote pnpm
verslot ls-remote pnpm@latest
verslot install pnpm@12
verslot setup
verslot use pnpm@12
pnpm --version
verslot unuse pnpm
verslot uninstall pnpm@12.26.0
```

Replace the uninstall example with the complete version you installed.
Installation resolves partial versions to the newest official catalog match;
selection resolves them to the newest installed match. Selected versions cannot
be uninstalled. Rerun `setup` after the first installation or final removal to
synchronize the pnpm entry in the existing shared PATH directory.

Verslot supports stable pnpm 10.x, 11.x and 12.x releases with an official
standalone artifact and SHA-256 digest in the `pnpm/pnpm` GitHub Release metadata.
Availability is specific to the current OS and architecture: Windows and macOS
x64/arm64, and Linux GNU x64/arm64. For example, recent pnpm 11 releases have no
Intel macOS standalone build. Missing artifacts or digests make a release
unavailable for installation; installation never uses an unverified alternative.

`list-remote pnpm` queries the official npm version catalog on every invocation,
without a local cache. It lists published versions without checking each
platform asset, so a listed version can still fail installation when its official
GitHub standalone artifact or SHA-256 is unavailable. Installation checks the resolved
version's exact GitHub Release; it does not silently choose an older version.
Exact installation requests bypass the catalog. Partial requests query the
catalog each time.

`ls-remote pnpm@latest` (also `list-remote pnpm@latest`) prints one version:
the pnpm release marked Latest on official GitHub Releases, queried directly
without a local cache. It reports an error if the release is unavailable,
a draft, a prerelease, or outside the supported stable 10.x–12.x lines.
Installation availability is still checked separately.

The standalone pnpm runs without an installed or selected Verslot Node.js.
Project scripts still need the runtimes required by the project and pnpm's
native rules. Verslot passes arguments, environment, working directory,
standard streams, exit status and interrupts through to the selected pnpm.

pnpm keeps its native project configuration, including downloading and running
a version declared by `packageManager` or `devEngines.packageManager`.
`verslot current` reports the global starting version even after delegation.
pnpm's own versions and caches remain outside Verslot's inventory.
A present Verslot shim with a missing or invalid global selection reports an
error before pnpm starts, without downloading or falling back to another pnpm.

See [pnpm installation](https://pnpm.io/installation) and
[project package-manager declarations](https://pnpm.io/package_json#packagemanager)
for native behavior.
