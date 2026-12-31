# Run in the current PowerShell session: irm <official release>/install.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    Set-StrictMode -Version 2

    function Format-VerslotStatus([string]$Message, [bool]$Terminal, [switch]$Failure) {
        # Match the CLI prefix while keeping this script ASCII for Windows PowerShell.
        $symbol = if ($Failure) { [char]0x2718 } else { [char]0x2714 }
        if ($Terminal -and !$env:NO_COLOR -and $env:TERM -cne 'dumb') {
            $code = if ($Failure) { 31 } else { 32 }
            $esc = [char]27
            return "$esc[${code}m$symbol $esc[0m $Message"
        }
        return "$symbol  $Message"
    }

    function Get-VerslotRelease {
        $release = Invoke-RestMethod -Uri 'https://api.github.com/repos/verslot/verslot/releases/latest' -Headers @{ 'User-Agent' = 'Verslot installer' } -TimeoutSec 60
        if ($release.draft -isnot [bool] -or $release.draft -or
            $release.prerelease -isnot [bool] -or $release.prerelease -or
            $release.tag_name -cnotmatch '\Av(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\z') {
            throw 'Expected an official published stable release.'
        }
        $name = "verslot-$($release.tag_name)-x86_64-pc-windows-msvc.zip"
        $base = "https://github.com/verslot/verslot/releases/download/$($release.tag_name)"
        foreach ($assetName in @($name, "$name.sha256")) {
            $assets = @($release.assets | Where-Object { $_.name -ceq $assetName })
            if ($assets.Count -ne 1 -or $assets[0].state -cne 'uploaded' -or
                $assets[0].browser_download_url -cne "$base/$assetName") {
                throw "Missing, invalid or duplicate official release asset: $assetName"
            }
        }
        return @{ Version = $release.tag_name.Substring(1); Name = $name; Url = "$base/$name" }
    }

    function Expand-VerslotArchive([string]$Archive, [string]$Directory) {
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
        try {
            $names = @($zip.Entries | ForEach-Object { $_.FullName })
            if ($names.Count -ne 2 -or $names -cnotcontains 'verslot.exe' -or $names -cnotcontains 'LICENSE') {
                throw 'Unexpected ZIP contents; expected only verslot.exe and LICENSE.'
            }
            foreach ($entry in $zip.Entries) {
                $mode = ($entry.ExternalAttributes -shr 16) -band 0xF000
                if (($mode -ne 0 -and $mode -ne 0x8000) -or
                    ($entry.ExternalAttributes -band 0x400) -ne 0 -or
                    $entry.Length -gt 128MB) {
                    throw "Unsupported ZIP entry: $($entry.FullName)"
                }
            }
            foreach ($entry in $zip.Entries) {
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $Directory $entry.FullName))
            }
        } finally {
            $zip.Dispose()
        }
    }

    function Invoke-VerslotExecutable([string]$Executable, [string]$Arguments) {
        $start = New-Object Diagnostics.ProcessStartInfo
        $start.FileName = $Executable
        $start.Arguments = $Arguments
        $start.UseShellExecute = $false
        $start.CreateNoWindow = $true
        $start.RedirectStandardOutput = $true
        $start.RedirectStandardError = $true
        $start.StandardOutputEncoding = [Text.Encoding]::UTF8
        $start.StandardErrorEncoding = [Text.Encoding]::UTF8
        $start.EnvironmentVariables['NO_COLOR'] = '1'
        $process = [Diagnostics.Process]::Start($start)
        try {
            $stdout = $process.StandardOutput.ReadToEndAsync()
            $stderr = $process.StandardError.ReadToEndAsync()
            if (!$process.WaitForExit(120000)) {
                $process.Kill()
                $process.WaitForExit()
                throw "Timed out running Verslot $Arguments."
            }
            $text = $stdout.GetAwaiter().GetResult().Trim()
            $diagnostic = $stderr.GetAwaiter().GetResult().Trim()
            if ($process.ExitCode -ne 0) {
                throw "Verslot $Arguments failed (exit $($process.ExitCode)): $diagnostic"
            }
            if ($diagnostic) { Write-Warning $diagnostic }
            return $text
        } finally {
            $process.Dispose()
        }
    }

    # BEGIN shared PATH functions for verslot setup
    function Add-VerslotPath([string]$Path, [string]$Directory) {
        if (!$Path) { return $Directory }
        $expected = $Directory.Replace('/', '\').TrimEnd('\')
        $remaining = @(foreach ($entry in $Path.Split(';')) {
            $expanded = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"'))
            if ($expanded.Replace('/', '\').TrimEnd('\') -ine $expected) { $entry }
        })
        return (@($Directory) + @($remaining)) -join ';'
    }

    function Open-VerslotUserEnvironment {
        return [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    }

    function Send-VerslotEnvironmentChange {
        if (!('VerslotInstaller.EnvironmentChange' -as [type])) {
            Add-Type @'
using System;
using System.Runtime.InteropServices;
namespace VerslotInstaller {
    public static class EnvironmentChange {
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern IntPtr SendMessageTimeout(
            IntPtr window, uint message, UIntPtr parameter, string text,
            uint flags, uint timeout, out UIntPtr result);
    }
}
'@
        }
        $result = [UIntPtr]::Zero
        $sent = [VerslotInstaller.EnvironmentChange]::SendMessageTimeout(
            [IntPtr]0xffff, 0x1a, [UIntPtr]::Zero, 'Environment', 2, 5000, [ref]$result)
        if ($sent -eq [IntPtr]::Zero) {
            Write-Warning 'Some running applications did not refresh PATH. Restart them before opening a new terminal.'
        }
    }

    function Set-VerslotUserPath([string]$Directory) {
        if ($Directory.Contains(';')) { throw 'The installation path cannot contain a semicolon because it must be added to PATH.' }
        $key = Open-VerslotUserEnvironment
        $changed = $false
        try {
            $previous = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            if ($previous -isnot [string]) { throw 'The current user PATH is not a string; preserved its value.' }
            $updated = Add-VerslotPath $previous $Directory
            if ($updated -cne $previous) {
                $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
                if ($key.GetValueNames() -icontains 'Path') { $kind = $key.GetValueKind('Path') }
                $key.SetValue('Path', $updated, $kind)
                $changed = $true
            }
        } finally {
            $key.Dispose()
        }
        if ($changed) { Send-VerslotEnvironmentChange }
        return $changed
    }
    # END shared PATH functions for verslot setup

    function Show-VerslotConflicts([string]$Directory) {
        $command = Get-Command verslot -ErrorAction SilentlyContinue
        if ($command -and ($command.CommandType -ne 'Application' -or
            $command.Source -ine (Join-Path $Directory 'verslot.exe'))) {
            Write-Warning 'An alias, function or earlier command shadows verslot. Run Get-Command verslot -All to inspect it.'
        }
        [string]$machinePath = [Environment]::GetEnvironmentVariable('Path', 'Machine')
        foreach ($name in @('verslot', 'node', 'pnpm', 'yarn')) {
            foreach ($entry in $machinePath.Split(';')) {
                $expanded = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"'))
                if ($expanded -and [IO.File]::Exists([IO.Path]::Combine($expanded, "$name.exe"))) {
                    Write-Warning "System PATH contains $name at $expanded and may take priority in new terminals. Inspect with Get-Command $name -All; no existing installation was removed."
                    break
                }
            }
        }
    }

    function Get-VerslotInstallDirectory {
        $architecture = $env:PROCESSOR_ARCHITEW6432
        if (!$architecture) { $architecture = $env:PROCESSOR_ARCHITECTURE }
        if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or $architecture -ine 'AMD64') {
            throw 'This installer supports Windows x64 only.'
        }
        if (!$env:LOCALAPPDATA -or ![IO.Path]::IsPathRooted($env:LOCALAPPDATA)) {
            throw 'LOCALAPPDATA must be a non-empty absolute path.'
        }
        $directory = Join-Path $env:LOCALAPPDATA 'verslot\shims'
        if ($directory.Contains(';')) { throw 'The installation path cannot contain a semicolon because it must be added to PATH.' }
        return $directory
    }

    function Install-Verslot {
        $ansi = $Host.UI.PSObject.Properties['SupportsVirtualTerminal'] -and $Host.UI.SupportsVirtualTerminal
        $work = $null
        $tls = [Net.ServicePointManager]::SecurityProtocol
        try {
            $directory = Get-VerslotInstallDirectory
            [Net.ServicePointManager]::SecurityProtocol = $tls -bor [Net.SecurityProtocolType]::Tls12
            $release = Get-VerslotRelease
            Write-Host '   Installing Verslot...'
            $work = Join-Path ([IO.Path]::GetTempPath()) ("verslot-install-" + [Guid]::NewGuid().ToString('N'))
            $null = [IO.Directory]::CreateDirectory($work)
            $archive = Join-Path $work 'release.zip'
            $null = Invoke-WebRequest -UseBasicParsing -Uri $release.Url -OutFile $archive -TimeoutSec 120
            if ((Get-Item -LiteralPath $archive).Length -gt 128MB) { throw 'Release ZIP exceeds the download size limit.' }
            $checksum = Invoke-RestMethod -Uri "$($release.Url).sha256" -TimeoutSec 60
            $pattern = '\A([a-fA-F0-9]{64})  ' + [Regex]::Escape($release.Name) + '(?:\r?\n)?\z'
            if ($checksum -isnot [string] -or $checksum -cnotmatch $pattern) {
                throw "Invalid checksum file for $($release.Name)."
            }
            $expected = $Matches[1]
            if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ine $expected) {
                throw 'Release SHA-256 checksum mismatch; no downloaded executable was run.'
            }
            Expand-VerslotArchive $archive $work
            $executable = Join-Path $work 'verslot.exe'
            $version = Invoke-VerslotExecutable $executable '--version'
            if ($version -cne "verslot $($release.Version)") { throw 'Downloaded executable version does not match the release.' }
            $setup = Invoke-VerslotExecutable $executable 'setup --no-downgrade'
            $installed = Join-Path $directory 'verslot.exe'
            $version = Invoke-VerslotExecutable $installed '--version'
            if ($version -cnotmatch '\Averslot (?<Version>((0|[1-9][0-9]*)\.){2}(0|[1-9][0-9]*))\z') {
                throw 'Cannot verify the installed Verslot version.'
            }
            $installedVersion = $Matches.Version
            $null = Invoke-VerslotExecutable $installed '--help'
            # Older releases only configured shims and returned a human-readable summary.
            $changed = switch -CaseSensitive ($setup) {
                'path=updated' { $true }
                'path=unchanged' { $false }
                default { Set-VerslotUserPath $directory }
            }
            $env:Path = Add-VerslotPath $env:Path $directory
            if ($changed) { Write-Host '   Added Verslot to PATH.' }
            Show-VerslotConflicts $directory
            Write-Host (Format-VerslotStatus "Verslot $installedVersion is ready" ($ansi -and ![Console]::IsOutputRedirected))
        } catch {
            throw (Format-VerslotStatus "Installation failed: $($_.Exception.Message)" ($ansi -and ![Console]::IsErrorRedirected) -Failure)
        } finally {
            [Net.ServicePointManager]::SecurityProtocol = $tls
            if ($work) {
                try {
                    # Only these flat files can be created here; never recursively delete a computed path.
                    foreach ($name in @('release.zip', 'verslot.exe', 'LICENSE')) {
                        [IO.File]::Delete((Join-Path $work $name))
                    }
                    [IO.Directory]::Delete($work)
                } catch {
                    Write-Warning ('Temporary cleanup is pending at {0}: {1}' -f $work, $_.Exception.Message)
                }
            }
        }
    }

    Install-Verslot
}
