# Provide a single PATH through command shims

Use `<storage>/shims` for both `verslot` and installed tool commands,
replacing tool-specific PATH entries so adding a tool never requires another
PATH change. Each managed command uses its supplying tool's effective selection and fails
when the selection cannot be resolved, without falling back to system commands
or installing on demand. This adds launch-time dispatch in exchange for a stable
entry point across tools; legacy PATH compatibility is not a requirement during
early development.

Under [Issue #53](https://github.com/verslot/verslot/issues/53), look up only
the required tool on each launch, starting in the working directory and
checking `verslot.toml` up to and including the filesystem root. Neither home
nor Git boundaries stop lookup. The nearest declaration wins. Only an
undeclared tool uses its exact global link. Never consult a shadowed link
during resolution. Diagnostics can inspect the entire chain separately.

Resolve partial requests by numeric component and `latest` against local
installations each time, without caching or initializing storage. An invalid
or unavailable declaration, or any corrupt match, fails that tool. A file
error blocks only tools still searching. Node.js, npm and npx share one
selection. Preserve Yarn's Node.js lookup on PATH and native Yarn and pnpm
project delegation. [Issue #83](https://github.com/verslot/verslot/issues/83)
defines the resolver. [Issue #85](https://github.com/verslot/verslot/issues/85)
integrates it with launch.

Installation automatically adds the installed tool's command shims and the
Verslot entry point under the existing mutation lock, with or without a global
selection. Preserve other published commands without inspecting unrelated tool
installations, and leave a complete shim generation unchanged when the tool's
entries already exist. This removes the manual setup step after first installing
a tool. If shim publication fails, retain the complete installation and allow
repeating `install` to retry without downloading it again.

Keep repeatable `verslot setup` for explicit executable refresh and recovery.
It includes `verslot` and the commands for every tool with at least one complete
local installation, using the same inventory validation as `verslot list` and
preserving published shims when inventory validation fails. Rerun setup after a
tool's last-version uninstall to remove its entries. Once a shim is removed, the
shell follows ordinary PATH lookup.
See [Issue #42](https://github.com/verslot/verslot/issues/42).

Resolve selections under a short-lived storage lock and release it before
executing the tool, allowing long-running programs and version management to
coexist. Switching affects subsequent launches; explicitly uninstalling a
version after switching away does not protect processes still using that
installation.

Stage one Verslot executable in the candidate shim directory and hard-link the
tool command names to it. Keeping the file and its links on the target volume
lets setup run from another volume while retaining native entry points and
refreshing them together. Use copies where hard links are unavailable.
See [Issue #34](https://github.com/verslot/verslot/issues/34).

The feature contract and acceptance criteria are tracked in
[Issue #29](https://github.com/verslot/verslot/issues/29); Yarn follows separately
in [Issue #30](https://github.com/verslot/verslot/issues/30).
