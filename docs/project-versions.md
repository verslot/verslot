# Project versions

Run these commands in a project directory. Only `install` downloads a release.

## Set up an existing project

After cloning a project, run `verslot install` to install missing tools.
Each tool uses its nearest declaration, including declarations inherited
from parent directories. Global selections alone do not trigger installs.
The command leaves project files and global selections unchanged.

Matching local versions satisfy even partial requests and `latest` without
a network check. To fetch the newest matching release, specify the request
explicitly, for example `verslot install node@24`.

If no configuration or no supported tools are found, the command prints
a message and exits successfully. Invalid effective declarations and damaged
matches stop the command before downloads. If an installation fails, fix
the error and rerun the command. Completed installations are reused.

## Start a project

```text
verslot install node@24
verslot use node@24
verslot current
```

The first selection creates this file if no `verslot.toml` exists in the
working directory or any parent up to the filesystem root.

```toml
[tools]
node = "24"
```

## Choose what to save

| Command | Result |
| --- | --- |
| `verslot use node@24` | Follow the newest installed 24.x release. |
| `verslot use pnpm@12.2` | Follow 12.2.x, excluding 12.20.x. |
| `verslot use yarn` | Store `"latest"`, just like `verslot use yarn@latest`. |
| `verslot use --pin node@24` | Save the complete matching version, such as `"24.3.0"`. |
| `verslot use --pin node` | Save the newest installed Node.js version as an exact version. |
| `verslot use yarn@4.9.2` | Require exactly 4.9.2. |

All three tools support the same forms. Values must be quoted strings.
`use` checks local installations before writing. A missing or damaged match
leaves the file unchanged. Install a missing version with the same request,
for example `verslot install pnpm@12.2`.

## Edit and inherit

`use` writes to the nearest file, even when the tool is inherited from a
parent. Run `verslot ls` in a terminal to check the path before committing. To start a separate
project under a configured parent, create an empty `verslot.toml` first.
Home and Git directories do not stop lookup.

Each tool uses its nearest declaration. For example, if a parent declares
Node.js and a child declares only Yarn, both apply in the child.
`verslot unuse node` in that child leaves the parent alone. Removing a
child declaration reveals the parent declaration or, if absent, the global
selection. A warning about an unusable inherited version leaves the removal
in place. An invalid or missing project version blocks fallback.

## Global defaults and uninstall

**Breaking change** — `use` and `unuse` now edit project files by default.
Existing installations and global links remain intact. For the previous
behavior, add `-g` or `--global`. These commands ignore project files.

```text
verslot use -g node@24
verslot current -g
verslot unuse -g node
```

Global selections always store an exact version, even for a partial request
or `latest`. Omit `--pin` with `-g`.

`verslot uninstall node@24.3.0` requires an exact version. It protects the
global selection and leaves all project files untouched. An exact project
request can become unavailable. A partial request or `latest` can select a
different installation on the next launch. Check `verslot current` for
effective versions and `verslot ls` in a terminal for their sources.

## Diagnose a project

Run `verslot doctor --verbose` in the directory where you run the tool.
Follow the lookup from that directory to the root to see which declaration
wins for each tool. Compare the effective starting versions with the global
selections and the first command matches on PATH. Yarn and pnpm can delegate
to another version using their own project settings.

A broken global selection still needs repair even when a project overrides
it. Unknown entries and hidden invalid declarations produce warnings.
`verslot doctor` shows findings without the lookup details. Both modes are
read-only and write the report to stdout.
