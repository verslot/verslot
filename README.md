# Verslot

Verslot manages Node.js, pnpm and Yarn versions on Windows, macOS and Linux.

## Installation

Windows x64, in your current PowerShell session:

```powershell
irm https://github.com/verslot/verslot/releases/latest/download/install.ps1 | iex
```

On macOS or Linux, download the matching archive and `.sha256` file from
[GitHub Releases](https://github.com/verslot/verslot/releases), verify the checksum,
extract the archive and run `./verslot setup`. Prepend `$HOME/.verslot/shims` to `PATH`.

## Quick start

```text
verslot install node@24
verslot use node@24
node --version
```

Use the same commands with `pnpm@<version>` or `yarn@<version>`.
Yarn requires Node.js on `PATH`.

To install the latest official release, run `verslot install node`, `verslot install pnpm`
or `verslot install yarn`. Omitting the version is equivalent to `@latest`.
Installation leaves your active versions unchanged.

## Help

Use `verslot --help` for commands, `verslot doctor` for diagnostics,
and `verslot self update` to update Verslot.

[Windows installation](docs/windows-installation.md) · [pnpm support](docs/pnpm.md)

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/verslot/verslot/issues) · [MIT License](LICENSE)
