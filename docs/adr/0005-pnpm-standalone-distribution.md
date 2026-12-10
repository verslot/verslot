# Start the globally selected official standalone pnpm

Install pnpm 10.x–12.x from official GitHub Release assets with a verified
SHA-256 digest, keeping the complete standalone payload. This makes pnpm
independent of the selected Node.js and avoids an installer or first-launch
bootstrap; releases without a verifiable asset for the current platform remain
unavailable for installation. Remote discovery follows the separate
[catalog decision](0006-pnpm-catalog-discovery.md).

The global selection determines the starting pnpm. Preserve pnpm's own project
version and runtime behavior, including downloads and delegation, rather than
adding another project-selection mechanism. Its own installations do not become
Verslot inventory. The shim fails before startup when its global selection is
missing or invalid.

See [Issue #52](https://github.com/verslot/verslot/issues/52) for the distribution,
platform and native-execution contract.
