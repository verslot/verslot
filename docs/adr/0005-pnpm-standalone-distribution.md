# Start the globally selected official standalone pnpm

Install stable pnpm versions starting at 10.12.1 from official GitHub Release assets with a verified
SHA-256 digest, keeping the complete standalone payload. This makes pnpm
independent of the selected Node.js and avoids an installer or first-launch
bootstrap; releases without a verifiable asset for the current platform remain
unavailable for installation. Remote discovery follows the separate
[catalog decision](0006-pnpm-catalog-discovery.md).

Early 10.x releases lack GitHub asset digests. 10.11.1 has digests, but
[10.12.0](https://registry.npmjs.org/pnpm/10.12.0) was deprecated as broken
in favor of 10.12.1. A single minimum applies to discovery, installation
and local validation.

Use single executables for 10.x and archives for 11.x and later. A new
major version alone does not require a Verslot update. The same platform,
integrity and payload checks apply even to untested major versions.

The global selection determines the starting pnpm. Preserve pnpm's own project
version and runtime behavior, including downloads and delegation, rather than
adding another project-selection mechanism. Its own installations do not become
Verslot inventory. The shim fails before startup when its global selection is
missing or invalid.

See [Issue #52](https://github.com/verslot/verslot/issues/52) for the distribution,
platform and native-execution contract.
