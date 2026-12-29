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

## Project versions

Create `verslot.toml` in your project to override global versions:

```toml
[tools]
node = "24"
pnpm = "12.26.0"
yarn = "latest"
```

On each launch, Verslot searches from the working directory upward for the
nearest declaration of that tool. It uses the newest installed match, or the
global selection if no declaration exists. Invalid or unavailable requests
stop the launch. Verslot never downloads tools during launch. `npm` and `npx` use the selected Node.js
installation. No shell hook is required.

## Help

Use `verslot --help` for commands, `verslot doctor` for diagnostics,
and `verslot self update` to update Verslot.

[Windows installation](docs/windows-installation.md) · [pnpm support](docs/pnpm.md)

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/verslot/verslot/issues) · [MIT License](LICENSE)
