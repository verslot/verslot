use super::*;
use std::os::windows::process::CommandExt;

// The downloadable installer must remain self-contained. Embed only its PATH
// helpers, never the installer entry point or a script from the user's PATH.
fn path_functions() -> &'static str {
    include_str!("../../../scripts/install.ps1")
        .split_once("# BEGIN shared PATH functions for verslot setup")
        .and_then(|(_, rest)| rest.split_once("# END shared PATH functions for verslot setup"))
        .expect("missing installer PATH functions")
        .0
}

pub(super) fn prepend(directory: &Path) -> io::Result<bool> {
    run(&display_path(directory), path_functions())
}

fn run(directory: &str, functions: &str) -> io::Result<bool> {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .ok_or_else(|| io::Error::other("missing Windows system directory"))?;
    let script = format!(
        "$ErrorActionPreference = 'Stop'\n[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)\n\
         {functions}\nSet-VerslotUserPath $env:VERSLOT_SHIMS_DIRECTORY"
    );
    let output = Command::new(root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .env("VERSLOT_SHIMS_DIRECTORY", directory)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    match String::from_utf8_lossy(&output.stdout).lines().last() {
        Some("True") => Ok(true),
        Some("False") => Ok(false),
        _ => Err(io::Error::other(
            "unexpected response from Windows PowerShell",
        )),
    }
}

#[test]
fn setup_prepends_user_path_once_without_evaluating_the_directory() {
    // Exercise the embedded script without opening the real registry.
    let functions = path_functions()
        .replace(
            "return [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')",
            r#"
    $key = New-Object PSObject
    $key | Add-Member ScriptMethod GetValue { return 'C:\other;%TEMP%' }
    $key | Add-Member ScriptMethod GetValueNames { return @() }
    $key | Add-Member ScriptMethod SetValue {
        if ($args[1] -cne ($env:VERSLOT_SHIMS_DIRECTORY + ';C:\other;%TEMP%')) { throw 'bad PATH' }
    }
    $key | Add-Member ScriptMethod Dispose {}
    return $key
"#,
        )
        .replace("if ($changed) { Send-VerslotEnvironmentChange }", "");
    assert!(functions.contains("New-Object PSObject"));
    assert!(!functions.contains("CurrentUser"));
    let path = r"C:\工具 & $(throw 'unexpected')\shims";
    assert!(run(path, &functions).unwrap());
    let unchanged = functions.replace(
        "return 'C:\\other;%TEMP%'",
        "return $env:VERSLOT_SHIMS_DIRECTORY",
    );
    assert!(!run(path, &unchanged).unwrap());
    assert!(run("C:\\bad;path", &functions).is_err());
}
