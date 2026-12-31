# Windows installation

The PowerShell installer supports Windows x64 with Windows PowerShell 5.1 or
PowerShell 7. It needs no administrator privileges, Rust toolchain, or external
archive utility.

Run in the PowerShell session where you want to use Verslot:

```powershell
irm https://github.com/verslot/verslot/releases/latest/download/install.ps1 | iex
```

The script resolves the latest stable release, downloads its ZIP and matching
SHA-256 file, verifies the archive, and runs the downloaded executable's
`setup`. The installed command is
`%LOCALAPPDATA%\verslot\shims\verslot.exe`. Temporary download files are
removed; you do not need to keep another copy of the executable.

`setup` adds `%LOCALAPPDATA%\verslot\shims` to your user PATH. The installer
also updates the current PowerShell session and handles user PATH for older
releases. Both preserve other entries. You can then run:

```powershell
verslot --version
verslot install node@24
verslot use -g node@24
node --version
```

## Inspect before running

Download the script, read it, then execute the inspected contents in the same
session:

```powershell
Invoke-WebRequest -UseBasicParsing https://github.com/verslot/verslot/releases/latest/download/install.ps1 -OutFile install.ps1
Get-Content -LiteralPath .\install.ps1
Get-Content -LiteralPath .\install.ps1 -Raw -Encoding UTF8 | Invoke-Expression
```

For a script associated with a particular release, use that release's
`install.ps1` asset URL. The installer still checks the latest stable
binary release.

## Updates and PATH

Re-running the installer upgrades an older owned installation, retains equal or
newer versions, and checks PATH again. Installed tool versions, selections and
configuration are preserved. Subsequent updates also work through:

```powershell
verslot self update
```

An installer launched in a separate PowerShell process cannot change its parent
terminal's environment. Use the current-session commands above for immediate
availability. Existing applications may need restarting before their new terminal
windows inherit the updated user PATH.

User PATH entries do not override earlier machine PATH entries. Shell aliases
and functions can also take priority. If a command resolves to another
installation, inspect it with `Get-Command verslot -All`,
`Get-Command node -All`, or `verslot doctor --verbose`. The installer
does not change system PATH or remove other installations.

If download, verification, setup, or PATH configuration fails, follow the error
message and rerun the script after resolving it. An incomplete installation is
not reported as successful; a PATH-write failure can leave the executable
installed but not yet available by name. Close related processes when Windows
reports file-access or cleanup problems.

## Manual ZIP installation

Download the Windows ZIP and its `.sha256` file from
[GitHub Releases](https://github.com/verslot/verslot/releases). Compare
`Get-FileHash <archive> -Algorithm SHA256` with the matching checksum,
extract the ZIP, and run `.\verslot.exe setup` from the extracted directory.
On Windows, `setup` uses Windows PowerShell to put
`%LOCALAPPDATA%\verslot\shims` first in your user PATH. Restart your terminal
if PATH changed. Use `setup --no-path` to manage PATH yourself.
Once the installed command works, the extracted copy can be removed.

## Manual removal

There is no automated uninstaller in this iteration.

1. Close Verslot and related tool processes.
2. Open Windows' **Environment Variables** settings. Remove only the Verslot
   shims entry from your **user** PATH, preserving other entries.
3. Remove the Verslot-owned `%LOCALAPPDATA%\verslot\shims` directory.
   Inspect any unexpected files before removing them.
4. Restart terminals and applications that still have the old PATH.

Keep the rest of `%LOCALAPPDATA%\verslot`: this preserves downloaded
tool versions, selections and configuration for reinstallation. Do not delete the
whole storage directory as part of removing the command entry points.
