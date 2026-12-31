# Verslot

Verslot manages Node.js, pnpm and Yarn versions on Windows, macOS and Linux.

## Installation

Windows x64, in your current PowerShell session:

```powershell
irm https://github.com/verslot/verslot/releases/latest/download/install.ps1 | iex
```

On macOS or Linux, download the matching archive and `.sha256` file from
[GitHub Releases](https://github.com/verslot/verslot/releases), verify the checksum,
extract the archive and run `./verslot setup`. Restart your terminal after
setup configures Bash or Zsh. For other shells, prepend `$HOME/.verslot/shims`
to `PATH`. Use `--no-path` to leave your shell configuration unchanged.

## Quick start

```text
verslot install node@24
verslot use node@24
node --version
```

Use the same commands with `pnpm@<version>` or `yarn@<version>`.
Yarn requires Node.js on `PATH`.

## Project versions

After cloning a project, run `verslot install` to install missing tools
declared in `verslot.toml`.

`verslot use` edits the nearest `verslot.toml` or creates one in the current
directory. Run `verslot use --pin node@24` to save an exact installed version.
Use `verslot unuse node` to remove the nearest file’s Node.js entry.

```toml
[tools]
node = "24"
pnpm = "12.26.0"
yarn = "latest"
```

Run `verslot current` to see effective versions. Add `-g` to `use`, `unuse` or
`current` for global selections. See [Project versions](docs/project-versions.md).

## Help

Use `verslot --help` for commands, `verslot doctor` for diagnostics,
and `verslot self update` to update Verslot.

[Windows installation](docs/windows-installation.md) · [pnpm support](docs/pnpm.md)

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/verslot/verslot/issues) · [MIT License](LICENSE)
