# pnpm

Use the existing commands to manage pnpm independently of Node.js and Yarn:

```text
verslot list-remote pnpm
verslot ls-remote pnpm@latest
verslot install pnpm@12
verslot use pnpm@12
pnpm --version
verslot unuse pnpm
verslot uninstall pnpm@12.26.0
```

`use` and `unuse` edit the nearest [project file](project-versions.md).
Add `-g` to manage the global selection instead.
Replace the uninstall example with the complete version you installed.
Installation resolves partial versions to the newest official catalog match;
selection resolves them to the newest installed match. Globally selected versions cannot
be uninstalled. Installation automatically adds the pnpm shim to the shared
PATH directory. Rerun `setup` after final removal to remove its entry.

Verslot supports stable pnpm releases starting at 10.12.1 with no upper
version limit. Verslot has been tested with pnpm 10, 11 and 12. Later
releases must use a compatible standalone archive. Installation
requires an official standalone artifact and SHA-256 digest in the
`pnpm/pnpm` GitHub Release metadata.
Availability is specific to the current OS and architecture: Windows and macOS
x64/arm64, and Linux GNU x64/arm64. For example, recent pnpm 11 releases have no
Intel macOS standalone build. Missing artifacts or digests make a release
unavailable for installation; installation never uses an unverified alternative.

`list-remote pnpm` queries the official npm version catalog on every invocation,
without a local cache. It lists published versions without checking each
platform asset, so a listed version can still fail installation when its official
GitHub standalone artifact or SHA-256 is unavailable. Installation checks the resolved
version's exact GitHub Release; it does not silently choose an older version.
Exact installation requests bypass the catalog. Requests below the minimum,
such as `pnpm@10.11` and `pnpm@10.12.0`, fail before any network request.
Partial requests such as `pnpm@10` and `pnpm@10.12` query the catalog each time.

`verslot install pnpm` and `verslot install pnpm@latest` use the same source as
`ls-remote pnpm@latest` (also `list-remote pnpm@latest`), which prints one version:
the pnpm release marked Latest on official GitHub Releases, queried directly
without a local cache. It reports an error if the release is unavailable,
a draft, a prerelease, or older than 10.12.1.
Installation availability is still checked separately.

The standalone pnpm runs without an installed or selected Verslot Node.js.
Project scripts still need the runtimes required by the project and pnpm's
native rules. Verslot passes arguments, environment, working directory,
standard streams, exit status and interrupts through to the selected pnpm.

pnpm keeps its native project configuration, including downloading and running
a version declared by `packageManager` or `devEngines.packageManager`.
`verslot current` reports the effective Verslot selection, including a project
request from `verslot.toml`. Use `verslot current -g` to see the global selection.
Neither command follows pnpm's own delegation.
pnpm's own versions and caches remain outside Verslot's inventory.
The shim uses the nearest `tools.pnpm` declaration in `verslot.toml`, falling
back to the global selection only when no declaration exists. If the selected
version is unavailable, Verslot stops before starting pnpm or downloading anything.

See [pnpm installation](https://pnpm.io/installation) and
[project package-manager declarations](https://pnpm.io/package_json#packagemanager)
for native behavior.
