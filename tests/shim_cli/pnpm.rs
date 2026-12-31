use std::ffi::OsString;
use std::fs;
use std::io::Write;
#[cfg(windows)]
use std::path::Path;
use std::process::Stdio;

use assert_cmd::assert::OutputAssertExt;
use predicates::prelude::*;

use super::{Fixture, executable_name, wait_for_file, write_node_fixture};

fn select_pnpm(fixture: &Fixture, version: &str) {
    fixture
        .manager()
        .args(["use", "-g", &format!("pnpm@{version}")])
        .assert()
        .success();
}

#[test]
fn pnpm_install_reports_the_minimum_version() {
    let fixture = Fixture::new();
    for version in ["9", "10.11", "10.11.1", "10.12.0"] {
        fixture
            .manager()
            .args(["install", &format!("pnpm@{version}")])
            .assert()
            .code(1)
            .stderr(predicate::str::contains(
                "Verslot supports pnpm 10.12.1 or later.",
            ));
    }
    fixture.finish();
}

#[test]
fn standalone_pnpm_runs_without_node_and_inherits_project_version_configuration() {
    let fixture = Fixture::new();
    fixture.seed_pnpm("12.26.0");
    select_pnpm(&fixture, "12");
    fixture.setup();
    fixture.assert_shim_commands(&["verslot", "pnpm"]);
    let project = r#"{"packageManager":"pnpm@10.26.1","devEngines":{"packageManager":{"name":"pnpm","version":"10.26.1"}}}"#;
    fs::write(fixture.directory.join("package.json"), project).unwrap();
    fixture
        .shim("pnpm")
        .arg("pnpm-env")
        .env("PATH", fixture.root.join("shims"))
        .env("npm_config_manage_package_manager_versions", "true")
        .env("pnpm_config_pm_on_fail", "download")
        .assert()
        .success()
        .stderr("")
        .stdout(format!(
            "manage_versions=true;pm_on_fail=download;project={project}\n"
        ));
    fixture
        .manager()
        .arg("current")
        .assert()
        .success()
        .stdout("   pnpm@12.26.0\n");
    assert!(!fixture.root.join("installs/node").exists());
    fixture.finish();
}

#[test]
fn pnpm_versions_select_list_clear_and_uninstall_independently() {
    let fixture = Fixture::new();
    fixture.seed("12.26.0");
    fixture.select("12.26.0");
    fixture.seed_yarn("12.26.0");
    fixture
        .manager()
        .args(["use", "-g", "yarn@12.26.0"])
        .assert()
        .success();
    for version in ["12.2.9", "12.26.0", "12.27.0"] {
        fixture.seed_pnpm(version);
    }
    select_pnpm(&fixture, "12.26");
    fixture.manager().arg("list").assert().success().stdout(
        "   node@12.26.0\n   pnpm@12.2.9\n   pnpm@12.26.0\n   pnpm@12.27.0\n   yarn@12.26.0\n",
    );
    fixture
        .manager()
        .args(["uninstall", "pnpm@12.26.0"])
        .assert()
        .code(1);
    select_pnpm(&fixture, "12");
    fixture
        .manager()
        .args(["uninstall", "pnpm@12.26.0"])
        .assert()
        .success();
    fixture
        .manager()
        .arg("current")
        .assert()
        .success()
        .stdout("   node@12.26.0\n   pnpm@12.27.0\n   yarn@12.26.0\n");
    fixture
        .manager()
        .args(["unuse", "-g", "pnpm"])
        .assert()
        .success();
    fixture
        .manager()
        .args(["uninstall", "pnpm@12.27.0"])
        .assert()
        .success();
    fixture
        .manager()
        .arg("current")
        .assert()
        .success()
        .stdout("   node@12.26.0\n   yarn@12.26.0\n");
    assert!(fixture.root.join("installs/node/12.26.0").exists());
    assert!(fixture.root.join("installs/yarn/12.26.0").exists());
    fixture.finish();
}

#[test]
fn setup_synchronizes_pnpm_only_after_explicit_setup_and_preserves_ownership() {
    let fixture = Fixture::new();
    fixture.setup();
    fixture.assert_shim_commands(&["verslot"]);
    fixture.seed_pnpm("10.26.1");
    fixture.assert_shim_commands(&["verslot"]);
    fixture.setup();
    fixture.assert_shim_commands(&["verslot", "pnpm"]);
    let receipt = fixture.root.join("shims/.verslot-shims");
    let published = fs::read(&receipt).unwrap();
    fixture.setup();
    assert_eq!(fs::read(&receipt).unwrap(), published);
    fixture
        .manager()
        .args(["uninstall", "pnpm@10.26.1"])
        .assert()
        .success();
    fixture.assert_shim_commands(&["verslot", "pnpm"]);
    fixture.setup();
    fixture.assert_shim_commands(&["verslot"]);
    fs::write(fixture.shim_path("pnpm"), b"owned by the user").unwrap();
    let previous = fs::read(&receipt).unwrap();
    fixture.seed_pnpm("12.26.0");
    fixture
        .manager()
        .args(["setup", "--no-path"])
        .assert()
        .code(1)
        .stdout("");
    assert_eq!(
        fs::read(fixture.shim_path("pnpm")).unwrap(),
        b"owned by the user"
    );
    assert_eq!(fs::read(receipt).unwrap(), previous);
    fixture.finish();
}

#[test]
fn missing_or_invalid_pnpm_selections_do_not_fall_back_or_disable_node() {
    let fixture = Fixture::new();
    fixture.seed("22.0.0");
    fixture.select("22.0.0");
    let installation = fixture.seed_pnpm("12.26.0");
    fixture.setup();
    let external = fixture.directory.join("external");
    fs::create_dir(&external).unwrap();
    write_node_fixture(&external.join(executable_name("pnpm")));
    let marker = fixture.directory.join("launched");
    fixture
        .shim("pnpm")
        .arg("--version")
        .env("PATH", &external)
        .env("VERSLOT_FIXTURE_LAUNCH_MARKER", &marker)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("No pnpm version selected."));
    select_pnpm(&fixture, "12");
    fs::remove_file(installation.join(executable_name("pnpm"))).unwrap();
    fixture
        .shim("pnpm")
        .arg("--version")
        .env("PATH", &external)
        .env("VERSLOT_FIXTURE_LAUNCH_MARKER", &marker)
        .assert()
        .code(1)
        .stdout("");
    fixture
        .shim("node")
        .arg("--version")
        .assert()
        .success()
        .stdout("v22.0.0\n");
    assert!(!marker.exists());
    fixture.finish();
}

#[test]
fn pnpm_selection_ignores_other_tools_damaged_inventory_directories() {
    let fixture = Fixture::new();
    fixture.seed_pnpm("12.26.0");
    fs::write(
        fixture.root.join("installs/node"),
        b"damaged node inventory",
    )
    .unwrap();
    fs::write(
        fixture.root.join("installs/yarn"),
        b"damaged yarn inventory",
    )
    .unwrap();
    select_pnpm(&fixture, "12");
    fixture
        .manager()
        .arg("current")
        .assert()
        .success()
        .stdout("   pnpm@12.26.0\n");
    fixture.finish();
}

#[test]
fn pnpm_preserves_native_arguments_directory_environment_streams_and_exit_status() {
    let fixture = Fixture::new();
    fixture.seed_pnpm("12.26.0");
    select_pnpm(&fixture, "12");
    fixture.setup();
    let arguments: Vec<OsString> = [
        "",
        "a b",
        "a\"b",
        "中文",
        "$()&;|<>%!*",
        "--help",
        "--",
        "trailing\\",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    let mut child = fixture
        .shim("pnpm")
        .arg("inspect")
        .args(&arguments)
        .env("PATH", fixture.root.join("shims"))
        .env("VERSLOT_FIXTURE_VALUE", "inherited value")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"stdin bytes\0\xff")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(37));
    let mut expected = format!(
        "version=12.26.0\ncwd={:?}\nenv=inherited value\nargs={arguments:?}\n",
        fixture.directory
    )
    .into_bytes();
    expected.extend_from_slice(b"stdin bytes\0\xff");
    assert_eq!(output.stdout, expected);
    assert_eq!(output.stderr, b"tool stderr\n");
    #[cfg(windows)]
    fixture
        .shim("pnpm")
        .args(["exit", "-1073741510"])
        .assert()
        .code(-1073741510);
    fixture.finish();
}

#[test]
fn running_pnpm_releases_the_selection_lock_before_execution() {
    let fixture = Fixture::new();
    fixture.seed_pnpm("12.26.0");
    fixture.seed_pnpm("12.27.0");
    select_pnpm(&fixture, "12.26.0");
    fixture.setup();
    let ready = fixture.directory.join("ready");
    let mut child = fixture
        .shim("pnpm")
        .arg("block")
        .arg(&ready)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_file(&ready);
    select_pnpm(&fixture, "12.27.0");
    fixture
        .shim("pnpm")
        .arg("--version")
        .assert()
        .success()
        .stdout("v12.27.0\n");
    child.stdin.take().unwrap().write_all(b"finished").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"v12.26.0:finished\n");
    fixture.finish();
}

#[test]
fn pnpm_doctor_checks_selected_shims_without_requiring_node_or_executing_pnpm() {
    let fixture = Fixture::new();
    fixture.seed_pnpm("12.26.0");
    select_pnpm(&fixture, "12");
    fixture.setup();
    let marker = fixture.directory.join("launched");
    fixture
        .manager()
        .arg("doctor")
        .env("PATH", fixture.root.join("shims"))
        .env("VERSLOT_FIXTURE_LAUNCH_MARKER", &marker)
        .assert()
        .success()
        .stderr("")
        .stdout("   No issues found.\n");
    fs::remove_file(fixture.shim_path("pnpm")).unwrap();
    fixture
        .manager()
        .args(["doctor", "--verbose"])
        .env("PATH", fixture.root.join("shims"))
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("pnpm: selected pnpm@12.26.0"))
        .stdout(predicate::str::contains("Missing or unusable shims: pnpm."));
    assert!(!marker.exists());
    fixture.finish();
}

#[cfg(unix)]
#[test]
fn pnpm_exec_preserves_non_utf8_arguments_and_interrupt_cleanup() {
    use std::os::unix::ffi::OsStringExt;
    use std::process::Command;
    let fixture = Fixture::new();
    fixture.seed_pnpm("12.26.0");
    select_pnpm(&fixture, "12");
    fixture.setup();
    let argument = OsString::from_vec(vec![0xff, b'a']);
    let output = fixture
        .shim("pnpm")
        .arg("inspect")
        .arg(&argument)
        .env("VERSLOT_FIXTURE_VALUE", "test")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(37));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains(&format!("args={:?}", [argument]))
    );
    let ready = fixture.directory.join("ready");
    let interrupted = fixture.directory.join("interrupted");
    let release = fixture.directory.join("release");
    let mut child = fixture
        .shim("pnpm")
        .arg("interrupt")
        .args([&ready, &interrupted, &release])
        .spawn()
        .unwrap();
    wait_for_file(&ready);
    assert!(
        Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    wait_for_file(&interrupted);
    assert!(child.try_wait().unwrap().is_none());
    fs::write(release, b"finish").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(37));
    fixture.finish();
}

#[cfg(windows)]
#[test]
fn pnpm_windows_ctrl_c_waits_for_native_tool_cleanup() {
    let fixture = Fixture::new();
    let installation = fixture.seed_pnpm("12.26.0");
    select_pnpm(&fixture, "12");
    fixture.setup();
    let executable = installation.join("pnpm.exe");
    fs::remove_file(&executable).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut controller = fixture
        .command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(fixtures.join("windows_interrupt.ps1"))
        .arg("-Source")
        .arg(fixtures.join("interrupt_tool.cs"))
        .arg("-Executable")
        .arg(executable)
        .arg("-Shim")
        .arg(fixture.shim_path("pnpm"))
        .arg("-Directory")
        .arg(&fixture.directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    super::wait_for_controller(&fixture.directory.join("ready"), &mut controller);
    fs::write(fixture.directory.join("send"), b"interrupt").unwrap();
    super::wait_for_controller(&fixture.directory.join("wrapper-alive"), &mut controller);
    fs::write(fixture.directory.join("release"), b"finish").unwrap();
    let output = controller.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fixture.directory.join("cleaned").exists());
    fixture.finish();
}
