# Verslot

Verslot manages tool versions. This glossary defines managed-tool, selection,
release and version-request terms used in discovery, installation and selection.

## Language

**Managed tool**:
Named software whose installed versions and global selection Verslot manages
independently of other tools.

**Installed tool**:
A managed tool with at least one locally installed version, independently of
whether it has a global selection.

**Global selection**:
An exact, machine-local default stored as a directory link for one managed
tool. It stays fixed until changed or cleared and may be absent even when
versions are installed.
A tool may apply its own project configuration after startup; this does not
change the global selection.

**Bundled command**:
A command supplied with a managed tool version, such as npm or npx in a Node.js
distribution. It follows the supplying tool's selection rather than having an
independent Verslot selection.

**Command shim**:
A Verslot-managed executable entry point in the shared PATH directory for the
Verslot CLI or a supported tool command.

**Version request**:
A tool name with one to three numeric version components, identifying an exact
release or a major/minor release series whose supplied components must match.
For installation, a bare tool name and `@latest` both request the latest official
remote release.

**Project declaration**:
A managed tool's entry in the `[tools]` table of `verslot.toml`. Its value is
a string containing one to three numeric version components or `latest`.
Validity is independent of whether a matching version is installed. An invalid
value affects only its tool. Malformed TOML or a non-table `tools` entry
invalidates the document.

**Effective request**:
The nearest project declaration for a tool, or its exact global selection
if no project file declares it. A nearer declaration shadows farther ones
and the global selection, even when invalid or unavailable.

**Effective selection**:
The complete local installation selected for a tool in a working directory.
An exact request selects only that version. A partial request selects the
numerically newest match by whole components. `latest` considers all installed
versions of that tool. A missing match differs from having no request, and
any corrupt match fails resolution for that tool.

**Project edit destination**:
The first `verslot.toml` found from the working directory up to and including
the filesystem root. Home has no special status. The nearest file can differ
from the file supplying an inherited declaration. Removal stops at the nearest
file and keeps an empty tools table. Only a write with no file in the chain
creates one in the working directory.

**Resolved target**:
A tool and complete major, minor and patch version identifying one release.

**Official release**:
A managed tool's published version identified by major, minor, and patch numbers,
without a prerelease suffix or build metadata. Official releases include versions
that are no longer maintained.

**Remotely available version**:
An official release with a distribution available through the tool's supported
official source for the current platform. Remote availability is independent of
whether the version is installed locally.

**Remote catalog version**:
An **Official release** advertised by a managed tool's supported version catalog.
Listing it does not guarantee a compatible, verifiable distribution for the
current platform.

**Prefix filter**:
A restriction on remote version discovery that keeps releases whose version
number begins with the specified text. For example, `18.1` matches both `18.1.0`
and `18.10.0`.
_Avoid_: Major version filter

**LTS release**:
A Node.js official release marked as Long Term Support in its release catalog.
The marker applies to that particular release and does not imply that its release
series is currently maintained.
_Avoid_: Currently supported release
