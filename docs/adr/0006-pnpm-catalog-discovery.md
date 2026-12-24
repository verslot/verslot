# Separate pnpm discovery from installation verification

Discover stable pnpm versions from 10.12.1 onward through the official npm abbreviated
catalog on each query, without a local cache. This avoids reading GitHub
release history on each query, which made even small version listings depend
on several large API responses.

Resolve `pnpm@latest` from the official GitHub Latest Release, aligning that
query with the release source used for installation. Apply the same minimum
to both discovery paths and exact installs, with no upper major version limit.

A listed version is a catalog candidate. Installation resolves the request,
then checks that exact official GitHub Release for a compatible standalone
asset and SHA-256 before downloading. A missing or unverifiable asset fails
explicitly rather than selecting an older version. This keeps installation
verification while accepting that some listed historical versions cannot be
installed on the current platform.

See the user-confirmed discovery revision in
[Issue #52](https://github.com/verslot/verslot/issues/52).
