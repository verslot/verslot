# Verslot

Verslot is a tool version manager for Node.js, pnpm and Yarn, written in Rust.

Download Verslot from [GitHub Releases](https://github.com/verslot/verslot/releases).

## Quick start

```text
verslot install node@24
verslot use node@24
```

Installing a tool automatically creates its command shims. Put
`%LOCALAPPDATA%\verslot\shims` (Windows) or `$HOME/.verslot/shims` (macOS/Linux)
first on `PATH`, then run `node --version` to check the selection.
Use `yarn@<version>` in the same commands to manage Yarn, which
requires Node.js on `PATH`. Use `pnpm@<version>` to manage official standalone
pnpm 10.x–12.x releases, which run independently of the selected Node.js.
See [pnpm support](docs/pnpm.md) for availability and project-version behavior.

Run `verslot --help` for commands or `verslot doctor` to diagnose selections and
PATH.

Run `verslot self update` from the installed Verslot executable to update to the
latest official stable release. It preserves installed tools, selections,
configuration and PATH, and never downgrades. External copies and unsupported
installations require a manual or package-manager upgrade. If Windows reports
pending cleanup, close related processes and rerun `verslot setup`.

[Changelog](CHANGELOG.md) · [Report an issue](https://github.com/verslot/verslot/issues) · [MIT License](LICENSE)
