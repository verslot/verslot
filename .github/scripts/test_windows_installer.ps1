param([string]$Executable)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

# Load the installer's private functions without executing its entry point.
$installer = Join-Path $PSScriptRoot '../../scripts/install.ps1'
$tokens = $null
$parseErrors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile($installer, [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count) { throw ($parseErrors | Out-String) }
foreach ($definition in $ast.FindAll({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] }, $true)) {
    . ([ScriptBlock]::Create($definition.Extent.Text))
}
$script:NativeInvoke = (Get-Command Invoke-VerslotExecutable).ScriptBlock

Add-Type @'
using System;
using Microsoft.Win32;
public class InstallerEnvironmentFixture {
    public object Value = "";
    public bool FailWrites;
    public int Writes;
    public RegistryValueKind Kind = RegistryValueKind.ExpandString;
    public RegistryValueOptions ReadOptions;
    public object GetValue(string name, string fallback, RegistryValueOptions options) {
        ReadOptions = options; return Value ?? fallback;
    }
    public string[] GetValueNames() { return Value == null ? new string[0] : new[] { "Path" }; }
    public RegistryValueKind GetValueKind(string name) { return Kind; }
    public void SetValue(string name, string value, RegistryValueKind kind) {
        if (FailWrites) throw new UnauthorizedAccessException("fixture PATH write denied");
        Value = value; Kind = kind; Writes++;
    }
    public void Dispose() {}
}
'@

function Assert-Equal($Actual, $Expected) {
    if ($Actual -cne $Expected) { throw "Expected [$Expected], got [$Actual]." }
}
function Assert-Throws([ScriptBlock]$Action, [string]$Pattern) {
    $caught = $false
    try { & $Action } catch {
        $caught = $true
        if ($_.Exception.Message -notmatch $Pattern) { throw }
    }
    if (!$caught) { throw "Expected failure matching: $Pattern" }
}
function Open-VerslotUserEnvironment { return $script:Environment }
function Send-VerslotEnvironmentChange { $script:Notifications++ }
function Invoke-RestMethod($Uri, $Headers, $TimeoutSec) {
    if ($Uri -ceq 'https://api.github.com/repos/verslot/verslot/releases/latest') {
        $script:MetadataReads++
        return $script:Metadata
    }
    if ($Uri -ceq "$script:ReleaseUrl.sha256") { return $script:Checksum }
    throw "Unexpected request: $Uri"
}
function Invoke-WebRequest($Uri, $OutFile, $TimeoutSec, [switch]$UseBasicParsing) {
    Assert-Equal $Uri $script:ReleaseUrl
    if ($script:DownloadFailure) { throw 'fixture download failure' }
    [IO.File]::Copy($script:Archive, $OutFile)
}
function Invoke-VerslotExecutable($Executable, $Arguments) {
    $script:Invocations.Add($Arguments)
    if ($script:Native) {
        # Keep the real user's registry out of the subprocess. The fallback
        # writes to the in-memory registry fixture in this PowerShell process.
        if ($Arguments -eq 'setup --no-downgrade') { $Arguments += ' --no-path' }
        return & $script:NativeInvoke $Executable $Arguments
    }
    if ($Arguments -eq 'setup --no-downgrade' -and $script:SetupFailure) { throw 'fixture setup failure' }
    if ($Arguments -eq 'setup --no-downgrade') { return $script:SetupResult }
    if ($Arguments -eq '--version') { return "verslot $script:Version" }
    return 'fixture success'
}
function New-Archive([string[]]$Names = @('verslot.exe', 'LICENSE'), [int]$Attributes = 0) {
    [IO.File]::Delete($script:Archive)
    $zip = [IO.Compression.ZipFile]::Open($script:Archive, 'Create')
    try {
        foreach ($name in $Names) {
            $entry = $zip.CreateEntry($name)
            $entry.ExternalAttributes = $Attributes
            $stream = $entry.Open()
            try {
                if ($name -ceq 'verslot.exe' -and $script:Native) {
                    $bytes = [IO.File]::ReadAllBytes($Executable)
                } else { $bytes = [Text.Encoding]::UTF8.GetBytes('fixture') }
                $stream.Write($bytes, 0, $bytes.Length)
            } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    $script:Checksum = (Get-FileHash $script:Archive -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $script:ReleaseName + [Environment]::NewLine
}
function Reset-Fixture {
    $script:Environment = New-Object InstallerEnvironmentFixture
    $script:Notifications = 0
    $script:MetadataReads = 0
    $script:Invocations = New-Object 'Collections.Generic.List[string]'
    $script:DownloadFailure = $false
    $script:SetupFailure = $false
    $script:SetupResult = 'Configured shims at fixture'
    $script:Native = $false
    $script:Version = '1.2.3'
    $script:ReleaseName = "verslot-v$script:Version-x86_64-pc-windows-msvc.zip"
    $script:ReleaseUrl = "https://github.com/verslot/verslot/releases/download/v$script:Version/$script:ReleaseName"
    $script:Metadata = [PSCustomObject]@{
        tag_name = "v$script:Version"; draft = $false; prerelease = $false
        assets = @(
            [PSCustomObject]@{ name = $script:ReleaseName; state = 'uploaded'; browser_download_url = $script:ReleaseUrl },
            [PSCustomObject]@{ name = "$script:ReleaseName.sha256"; state = 'uploaded'; browser_download_url = "$script:ReleaseUrl.sha256" }
        )
    }
    $env:LOCALAPPDATA = Join-Path $script:Scratch ([Guid]::NewGuid().ToString('N') + ' user ' + [char]0x8def + [char]0x5f84)
    $env:Path = $script:OriginalPath
    $env:PROCESSOR_ARCHITECTURE = 'AMD64'
    $env:PROCESSOR_ARCHITEW6432 = ''
    New-Archive
}
function Assert-PreparationFails([string]$Pattern) {
    Assert-Throws { Install-Verslot 6>$null } $Pattern
    Assert-Equal $script:Invocations.Count 0
    Assert-Equal $script:Environment.Writes 0
    Assert-Equal $env:Path $script:OriginalPath
}
function Test-Case([string]$Name, [ScriptBlock]$Action) {
    Reset-Fixture
    & $Action
    $script:Passed++
    Write-Host "PASS $Name"
}

$script:OriginalPath = $env:Path
$savedEnvironment = @{}
foreach ($name in @('LOCALAPPDATA', 'TEMP', 'TMP', 'PROCESSOR_ARCHITECTURE', 'PROCESSOR_ARCHITEW6432', 'VERSLOT_TEST_VERSION', 'NO_COLOR', 'TERM')) {
    $savedEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
$target = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../target'))
$script:Scratch = Join-Path $target ('installer-tests-' + [Guid]::NewGuid().ToString('N'))
$null = [IO.Directory]::CreateDirectory($script:Scratch)
$env:TEMP = $script:Scratch
$env:TMP = $script:Scratch
$script:Archive = Join-Path $script:Scratch 'fixture.zip'
$script:Passed = 0
Add-Type -AssemblyName System.IO.Compression.FileSystem
try {
    Test-Case 'status symbols follow CLI colors and terminal settings' {
        $env:NO_COLOR = $null
        $env:TERM = 'xterm'
        $esc = [char]27
        Assert-Equal (Format-VerslotStatus 'ok' $true) "$esc[32m$([char]0x2714) $esc[0m ok"
        Assert-Equal (Format-VerslotStatus 'failed' $true -Failure) "$esc[31m$([char]0x2718) $esc[0m failed"
        Assert-Equal (Format-VerslotStatus 'ok' $false) "$([char]0x2714)  ok"
        $env:TERM = 'dumb'
        Assert-Equal (Format-VerslotStatus 'ok' $true) "$([char]0x2714)  ok"
        $env:TERM = 'xterm'
        $env:NO_COLOR = '1'
        Assert-Equal (Format-VerslotStatus 'failed' $true -Failure) "$([char]0x2718)  failed"
    }
    $env:NO_COLOR = '1'
    Test-Case 'installer suppresses web progress only inside its script block' {
        $ProgressPreference = 'Continue'
        function Invoke-RestMethod {
            Assert-Equal $ProgressPreference 'SilentlyContinue'
            throw 'fixture request failed'
        }
        $failed = $false
        try { . $installer } catch {
            if ($_.Exception.Message -notmatch 'fixture request failed') { throw }
            $failed = $true
        }
        Assert-Equal $failed $true
        Assert-Equal $ProgressPreference 'Continue'
    }
    Test-Case 'modern setup handles user PATH and the installer only refreshes this session' {
        function Open-VerslotUserEnvironment { throw 'duplicate user PATH access' }
        $sessionPath = $env:Path
        $shims = Join-Path $env:LOCALAPPDATA 'verslot\shims'
        foreach ($result in @('path=updated', 'path=unchanged')) {
            $script:SetupResult = $result
            $env:Path = $sessionPath
            $messages = Install-Verslot 6>&1
            Assert-Equal (($messages -join "`n").Contains('Added Verslot to PATH.')) ($result -eq 'path=updated')
            Assert-Equal $env:Path "$shims;$sessionPath"
        }
        Assert-Equal ($script:Invocations -join ',') '--version,setup --no-downgrade,--version,--help,--version,setup --no-downgrade,--version,--help'
    }
    Test-Case 'legacy setup falls back to the installer for user PATH' {
        $script:Environment.Value = '%USERPROFILE%\bin;C:\other'
        $sessionPath = 'C:\session-only;' + $env:Path
        $env:Path = $sessionPath
        $messages = Install-Verslot 6>&1
        $shims = Join-Path $env:LOCALAPPDATA 'verslot\shims'
        $expected = @(
            '   Installing Verslot...'
            '   Added Verslot to PATH.'
            "$([char]0x2714)  Verslot 1.2.3 is ready"
        )
        Assert-Equal ($messages -join "`n") ($expected -join "`n")
        Assert-Equal $script:Environment.Value "$shims;%USERPROFILE%\bin;C:\other"
        Assert-Equal $script:Environment.ReadOptions ([Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        Assert-Equal $env:Path "$shims;$sessionPath"
        Assert-Equal ($script:Invocations -join ',') '--version,setup --no-downgrade,--version,--help'
        Assert-Equal $script:MetadataReads 1
        Assert-Equal $script:Notifications 1
        Assert-Equal @(Get-ChildItem $script:Scratch -Directory -Filter 'verslot-install-*').Count 0
        $messages = Install-Verslot 6>&1
        $repeatExpected = $expected -cne '   Added Verslot to PATH.'
        Assert-Equal ($messages -join "`n") ($repeatExpected -join "`n")
        Assert-Equal $script:Environment.Writes 1
    }
    Test-Case 'PATH deduplicates equivalent entries and preserves raw references and value kind' {
        $shims = Join-Path $env:LOCALAPPDATA 'verslot\shims'
        $equivalent = $shims.ToUpperInvariant().Replace('\', '/') + '/'
        $script:Environment.Value = "C:\before;$equivalent;%LOCALAPPDATA%\verslot\shims;C:\after"
        $script:Environment.Kind = [Microsoft.Win32.RegistryValueKind]::String
        Assert-Equal (Set-VerslotUserPath $shims) $true
        Assert-Equal $script:Environment.Value "$shims;C:\before;C:\after"
        Assert-Equal $script:Environment.Kind ([Microsoft.Win32.RegistryValueKind]::String)
        Assert-Equal (Set-VerslotUserPath $shims) $false
        Assert-Equal $script:Environment.Writes 1
        Assert-Equal $script:Notifications 1
        foreach ($value in @($null, '')) {
            $script:Environment.Value = $value
            Assert-Equal (Set-VerslotUserPath $shims) $true
            Assert-Equal $script:Environment.Value $shims
        }
    }
    Test-Case 'unsupported hosts fail before requesting or executing a payload' {
        $env:PROCESSOR_ARCHITECTURE = 'ARM64'
        Assert-PreparationFails 'Windows x64 only'
        Assert-Equal $script:MetadataReads 0
    }
    Test-Case 'invalid release metadata and asset identities are rejected' {
        foreach ($property in @('draft', 'prerelease')) {
            $script:Metadata.$property = $true
            Assert-PreparationFails 'stable release'
            $script:Metadata.$property = $false
        }
        foreach ($tag in @('v01.2.3', 'v1.2.3-beta', 'v1.2', 'not-a-version')) {
            $script:Metadata.tag_name = $tag
            Assert-PreparationFails 'stable release'
        }
        $script:Metadata.tag_name = 'v1.2.3'
        $assets = $script:Metadata.assets
        $script:Metadata.assets = @($assets[0])
        Assert-PreparationFails 'release asset'
        $script:Metadata.assets = @($assets[0], $assets[0], $assets[1])
        Assert-PreparationFails 'release asset'
        $script:Metadata.assets = $assets
        $assets[0].browser_download_url = 'https://untrusted.invalid/release.zip'
        Assert-PreparationFails 'release asset'
    }
    Test-Case 'missing or mismatched checksums never execute the payload' {
        foreach ($checksum in @('', ('a' * 64 + '  different.zip'), ('a' * 64 + '  ' + $script:ReleaseName))) {
            $script:Checksum = $checksum
            Assert-PreparationFails 'checksum'
        }
    }
    Test-Case 'download and extraction failures preserve PATH and clean temporary files' {
        $script:DownloadFailure = $true
        Assert-PreparationFails "^$([char]0x2718)  Installation failed: fixture download failure$"
        $script:DownloadFailure = $false
        [IO.File]::WriteAllText($script:Archive, 'not a ZIP')
        $script:Checksum = (Get-FileHash $script:Archive -Algorithm SHA256).Hash + '  ' + $script:ReleaseName
        Assert-PreparationFails 'installation failed'
        Assert-Equal @(Get-ChildItem $script:Scratch -Directory -Filter 'verslot-install-*').Count 0
    }
    Test-Case 'unexpected paths, duplicate entries, symlinks and reparse entries are rejected' {
        foreach ($names in @(
            @('../verslot.exe', 'LICENSE'), @('nested/verslot.exe', 'LICENSE'),
            @('verslot.exe', 'verslot.exe'), @('verslot.exe', 'LICENSE', 'extra'),
            @('VERSLOT.EXE', 'LICENSE')
        )) {
            New-Archive $names
            Assert-PreparationFails 'ZIP contents'
        }
        foreach ($attributes in @(0xA0000000, 0x400)) {
            New-Archive -Attributes ([int]$attributes)
            Assert-PreparationFails 'ZIP entry'
        }
    }
    Test-Case 'setup and PATH write failures do not report success or change the session PATH' {
        $script:SetupFailure = $true
        Assert-Throws { Install-Verslot 6>$null } 'setup failure'
        Assert-Equal $script:Environment.Writes 0
        $script:SetupFailure = $false
        $script:Environment.FailWrites = $true
        Assert-Throws { Install-Verslot 6>$null } 'PATH write denied'
        Assert-Equal $env:Path $script:OriginalPath
        $script:Environment.FailWrites = $false
        Install-Verslot 6>$null
        Assert-Equal $script:Environment.Writes 1
    }

    if ($Executable) {
        $Executable = (Resolve-Path -LiteralPath $Executable).Path
        $fakeSource = Join-Path $script:Scratch 'version.cs'
        $fake = Join-Path $script:Scratch 'version.exe'
        [IO.File]::WriteAllText($fakeSource, @'
using System;
public static class VersionFixture {
    public static void Main(string[] args) {
        Console.WriteLine(args.Length == 1 && args[0] == "--version"
            ? "verslot " + Environment.GetEnvironmentVariable("VERSLOT_TEST_VERSION")
            : "fixture help");
    }
}
'@)
        $env:VERSLOT_FIXTURE_SOURCE = $fakeSource
        $env:VERSLOT_FIXTURE_EXE = $fake
        & "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command 'Add-Type -Path $env:VERSLOT_FIXTURE_SOURCE -OutputAssembly $env:VERSLOT_FIXTURE_EXE -OutputType ConsoleApplication'
        if ($LASTEXITCODE) { throw 'Could not compile the native version fixture.' }

        Test-Case 'real setup installs and repeated installation retains the published executable' {
            $script:Native = $true
            $script:Version = (& $script:NativeInvoke $Executable '--version').Substring(8)
            $script:ReleaseName = "verslot-v$script:Version-x86_64-pc-windows-msvc.zip"
            $script:ReleaseUrl = "https://github.com/verslot/verslot/releases/download/v$script:Version/$script:ReleaseName"
            $script:Metadata.tag_name = "v$script:Version"
            $script:Metadata.assets[0].name = $script:ReleaseName
            $script:Metadata.assets[0].browser_download_url = $script:ReleaseUrl
            $script:Metadata.assets[1].name = "$script:ReleaseName.sha256"
            $script:Metadata.assets[1].browser_download_url = "$script:ReleaseUrl.sha256"
            New-Archive
            Install-Verslot 6>$null
            $installed = Join-Path $env:LOCALAPPDATA 'verslot\shims\verslot.exe'
            $stamp = [IO.File]::GetLastWriteTimeUtc($installed)
            Install-Verslot 6>$null
            Assert-Equal ([IO.File]::GetLastWriteTimeUtc($installed)) $stamp
            Assert-Equal (Get-Command verslot).Source $installed
            Assert-Equal $script:Environment.Writes 1

            $settings = Join-Path $env:LOCALAPPDATA 'verslot\config.toml'
            [IO.File]::WriteAllText($settings, 'preserve settings')
            foreach ($version in @('0.0.1', '999.0.0')) {
                $env:VERSLOT_TEST_VERSION = $version
                # Seed an owned older/newer executable without requiring historical release downloads.
                $shims = Split-Path $installed
                [IO.File]::Copy($fake, $installed, $true)
                $digest = (Get-FileHash $installed -Algorithm SHA256).Hash.ToLowerInvariant()
                [IO.File]::WriteAllText((Join-Path $shims '.verslot-shims'), "verslot-shims-v2" + [char]10 + $digest + [char]10 + 'verslot.exe' + [char]10)
                Install-Verslot 6>$null
                $expected = $script:Version
                if ($version -eq '999.0.0') { $expected = $version }
                Assert-Equal (& $script:NativeInvoke $installed '--version') "verslot $expected"
                Assert-Equal ([IO.File]::ReadAllText($settings)) 'preserve settings'
            }
            $lock = [IO.File]::Open((Join-Path $env:LOCALAPPDATA 'verslot\.mutation.lock'), 'Open', 'ReadWrite', 'ReadWrite')
            try {
                $lock.Lock(0, 1)
                Assert-Throws { Install-Verslot 6>$null } 'busy'
            } finally { $lock.Unlock(0, 1); $lock.Dispose() }
            $locked = [IO.File]::Open($installed, 'Open', 'Read', 'None')
            try { Assert-Throws { Install-Verslot 6>$null } 'setup.*failed' } finally { $locked.Dispose() }
            [IO.File]::WriteAllText((Join-Path (Split-Path $installed) 'unknown'), 'preserve me')
            Assert-Throws { Install-Verslot 6>$null } 'unknown entry'
        }
    }
    Write-Host "$script:Passed installer scenarios passed on PowerShell $($PSVersionTable.PSVersion)."
} finally {
    $env:Path = $script:OriginalPath
    foreach ($name in $savedEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($name, $savedEnvironment[$name], 'Process')
    }
    Remove-Item Env:VERSLOT_FIXTURE_SOURCE, Env:VERSLOT_FIXTURE_EXE -ErrorAction SilentlyContinue
    if ([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($script:Scratch)) -cne $target) {
        throw 'Refusing to clean an installer fixture outside target.'
    }
    [IO.Directory]::Delete($script:Scratch, $true)
}
