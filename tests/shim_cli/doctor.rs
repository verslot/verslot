use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::assert::OutputAssertExt;
use predicates::prelude::*;

use super::{Fixture, executable_name, write_node_fixture};

fn doctor(fixture: &Fixture, directories: &[&Path]) -> Command {
    let mut command = fixture.manager();
    command
        .arg("doctor")
        .env("PATH", std::env::join_paths(directories).unwrap())
        .env("PATHEXT", ".exe;.cmd");
    command
}

fn select_node_with_bundles(fixture: &Fixture) -> PathBuf {
    let installation = fixture.seed("22.0.0");
    let scripts = installation.join(if cfg!(windows) {
        "node_modules/npm/bin"
    } else {
        "lib/node_modules/npm/bin"
    });
    fs::create_dir_all(&scripts).unwrap();
    for name in ["npm", "npx"] {
        fs::write(scripts.join(format!("{name}-cli.js")), name).unwrap();
    }
    fixture.select("22.0.0");
    scripts
}

fn select_yarn(fixture: &Fixture) {
    fixture.seed_yarn("4.9.2");
    fixture
        .manager()
        .args(["use", "-g", "yarn@4.9.2"])
        .assert()
        .success();
}

fn external_node(fixture: &Fixture) -> PathBuf {
    let directory = fixture.directory.join("external bin");
    fs::create_dir(&directory).unwrap();
    write_node_fixture(&directory.join(executable_name("node")));
    directory
}

fn display_path(path: &Path) -> &str {
    let path = path.to_str().unwrap();
    if cfg!(windows) {
        path.strip_prefix(r"\\?\").unwrap_or(path)
    } else {
        path
    }
}

#[test]
fn unconfigured_and_installed_but_unselected_environments_are_read_only() {
    let fixture = Fixture::new();
    for installed in [false, true] {
        if installed {
            fixture.seed("22.0.0");
        }
        doctor(&fixture, &[&fixture.directory])
            .assert()
            .success()
            .stderr("")
            .stdout(concat!(
                "   Verslot setup is incomplete.\n",
                "   Run `verslot setup` and follow its PATH instructions.\n"
            ));
        assert_eq!(fixture.root.exists(), installed);
        for entry in ["shims", "current", ".mutation.lock"] {
            assert!(!fixture.root.join(entry).exists());
        }
    }
    fixture.finish();
}

#[test]
fn setup_without_a_selection_reports_the_missing_path_entry() {
    let fixture = Fixture::new();
    fixture.setup();
    let shims = fixture.root.join("shims");
    let instructions = if cfg!(windows) {
        "Add the folder below to your user Path, then open a new terminal."
    } else {
        "Add the folder below to PATH in your shell's startup file, then open a new terminal."
    };

    doctor(&fixture, &[&fixture.directory])
        .assert()
        .stderr("")
        .stdout(format!(
            "   Error: Verslot's shims are missing from this terminal's PATH.\n   {instructions}\n   {}\n",
            display_path(&shims)
        ))
        .code(1);
    fixture.finish();
}

#[test]
fn configured_environments_without_selected_tools_are_healthy() {
    for installed in [false, true] {
        let fixture = Fixture::new();
        if installed {
            fixture.seed("22.0.0");
        }
        fixture.setup();
        let shims = fixture.root.join("shims");
        let relative_shims = shims.strip_prefix(&fixture.directory).unwrap();

        doctor(&fixture, &[relative_shims])
            .assert()
            .success()
            .stderr("")
            .stdout("   No issues found.\n");
        doctor(&fixture, &[relative_shims])
            .arg("--verbose")
            .assert()
            .success()
            .stderr("")
            .stdout(predicate::str::contains("node: unselected"))
            .stdout(predicate::str::contains("pnpm: unselected"))
            .stdout(predicate::str::contains("yarn: unselected"))
            .stdout(predicate::str::contains("Run `verslot").not())
            .stdout(predicate::str::contains("No tools selected").not());
        fixture.finish();
    }
}

#[test]
fn pending_shim_cleanup_is_a_read_only_warning_in_the_default_report() {
    let fixture = Fixture::new();
    fixture.setup();
    let shims = fixture.root.join("shims");
    let backup = fixture.root.join(".shims-previous");
    fs::create_dir(&backup).unwrap();
    fs::write(backup.join("notes"), b"preserve unknown backup contents").unwrap();
    let receipt = fs::read(shims.join(".verslot-shims")).unwrap();
    let lock = fs::read(fixture.root.join(".mutation.lock")).unwrap();

    for verbose in [false, true] {
        let mut command = doctor(&fixture, &[&shims]);
        if verbose {
            command.arg("--verbose");
        }
        command
            .assert()
            .success()
            .stderr("")
            .stdout(predicate::str::contains(concat!(
                "   Warning: Previous shim cleanup is pending\n",
                "   Close related processes and run verslot setup --no-path.\n"
            )))
            .stdout(predicate::str::contains("No issues found").not());
        assert_eq!(fs::read_dir(&backup).unwrap().count(), 1);
        assert_eq!(
            fs::read(backup.join("notes")).unwrap(),
            b"preserve unknown backup contents"
        );
        assert_eq!(fs::read(shims.join(".verslot-shims")).unwrap(), receipt);
        assert_eq!(fs::read(fixture.root.join(".mutation.lock")).unwrap(), lock);
    }
    fixture.finish();
}

#[test]
fn unselecting_the_last_tool_keeps_doctor_healthy() {
    let fixture = Fixture::new();
    select_node_with_bundles(&fixture);
    fixture.setup();
    fixture
        .manager()
        .args(["unuse", "-g", "node"])
        .assert()
        .success();
    let shims = fixture.root.join("shims");

    doctor(&fixture, &[&shims])
        .assert()
        .success()
        .stderr("")
        .stdout("   No issues found.\n");
    fixture.finish();
}

#[test]
fn healthy_shims_accept_a_cargo_cli_and_are_inspected_without_launching_tools() {
    let fixture = Fixture::new();
    select_node_with_bundles(&fixture);
    select_yarn(&fixture);
    fixture.setup();
    let shims = fixture.root.join("shims");
    let receipt = shims.join(".verslot-shims");
    fs::remove_file(&receipt).unwrap();
    let lock = fixture.root.join(".mutation.lock");
    fs::write(&lock, b"original lock contents").unwrap();
    let cargo = fixture.directory.join("cargo bin");
    fs::create_dir(&cargo).unwrap();
    let cargo_cli = cargo.join(executable_name("verslot"));
    fs::copy(fixture.shim_path("verslot"), &cargo_cli).unwrap();
    let marker = fixture.directory.join("launched");

    doctor(&fixture, &[&cargo, &shims])
        .env_remove("PATHEXT")
        .env("VERSLOT_FIXTURE_LAUNCH_MARKER", &marker)
        .assert()
        .success()
        .stderr("")
        .stdout("   No issues found.\n");
    let details = doctor(&fixture, &[&cargo, &shims])
        .arg("--verbose")
        .env_remove("PATHEXT")
        .env("VERSLOT_FIXTURE_LAUNCH_MARKER", &marker)
        .assert()
        .success()
        .stderr("")
        .stdout(predicate::str::contains(format!(
            "Storage: {}",
            display_path(&fixture.root)
        )))
        .stdout(predicate::str::contains(format!(
            "Shims: {}",
            display_path(&shims)
        )))
        .stdout(predicate::str::contains("node: selected node@22.0.0"))
        .stdout(predicate::str::contains("yarn: selected yarn@4.9.2"))
        .stdout(predicate::str::contains(format!(
            "verslot: {}",
            display_path(&cargo_cli)
        )))
        .stdout(predicate::str::contains(format!(
            "Yarn Node.js: {} (Verslot shim)",
            display_path(&fixture.shim_path("node"))
        )))
        .stdout(predicate::str::contains('\x1b').not());
    let stdout = std::str::from_utf8(&details.get_output().stdout).unwrap();
    assert!(stdout.lines().all(|line| {
        line.strip_prefix("   ")
            .is_some_and(|message| !message.starts_with(' '))
    }));

    assert!(!marker.exists());
    assert!(!receipt.exists());
    assert_eq!(fs::read(&lock).unwrap(), b"original lock contents");
    fixture
        .manager()
        .arg("current")
        .assert()
        .success()
        .stdout("   node@22.0.0\n   yarn@4.9.2\n");
    fixture.finish();
}

#[test]
fn missing_required_shims_and_off_path_shims_report_recovery_on_stdout() {
    let fixture = Fixture::new();
    select_node_with_bundles(&fixture);
    fixture.setup();

    fs::remove_file(fixture.shim_path("npm")).unwrap();
    fs::remove_file(fixture.shim_path("npx")).unwrap();
    fs::create_dir(fixture.shim_path("npx")).unwrap();
    let shims = fixture.root.join("shims");

    doctor(&fixture, &[&fixture.directory])
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::starts_with(
            "   Error: Verslot's shims are missing from this terminal's PATH.\n",
        ))
        .stdout(predicate::str::contains(
            "Missing or unusable shims: npm, npx.",
        ))
        .stdout(predicate::str::contains("Add the folder below").count(1))
        .stdout(predicate::str::contains("PATH matches").not());

    doctor(&fixture, &[&shims])
        .assert()
        .code(1)
        .stderr("")
        .stdout(concat!(
            "   Error: Missing or unusable shims: npm, npx.\n",
            "   Run `verslot setup` from the installed Verslot executable.\n",
            "   If setup rejects the existing shim directory, move it aside and retry.\n"
        ));
    fixture.finish();
}

#[test]
fn missing_bundled_scripts_are_informational() {
    let fixture = Fixture::new();
    fixture.seed("22.0.0");
    fixture.select("22.0.0");
    fixture.setup();

    doctor(&fixture, &[&fixture.root.join("shims")])
        .assert()
        .success()
        .stderr("")
        .stdout(concat!(
            "   Info: bundled npm unavailable for node@22.0.0.\n",
            "   Info: bundled npx unavailable for node@22.0.0.\n"
        ));
    fixture.finish();
}

#[test]
fn selected_yarn_can_use_external_node_with_unselected_shims_missing() {
    let fixture = Fixture::new();
    select_yarn(&fixture);
    fixture.setup();
    let shims = fixture.root.join("shims");
    let external = external_node(&fixture);

    doctor(&fixture, &[&shims, &external])
        .arg("--verbose")
        .assert()
        .success()
        .stderr("")
        .stdout(predicate::str::contains("node: unselected"))
        .stdout(predicate::str::contains("npm: not found"))
        .stdout(predicate::str::contains(format!(
            "Yarn Node.js: {} (external Node.js)",
            display_path(&external.join(executable_name("node")))
        )));
    doctor(&fixture, &[&shims])
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains(
            "Yarn Node.js: no Node.js found on PATH",
        ));
    #[cfg(unix)]
    doctor(&fixture, &[&shims])
        .env_remove("PATH")
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "Yarn Node.js: cannot check PATH (PATH is unset)",
        ));
    fixture.finish();
}

#[test]
fn node_shadowing_does_not_hide_a_usable_yarn_dependency() {
    let fixture = Fixture::new();
    select_node_with_bundles(&fixture);
    select_yarn(&fixture);
    fixture.setup();
    let external = external_node(&fixture);

    doctor(&fixture, &[&external, &fixture.root.join("shims")])
        .arg("--verbose")
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("node: shadowed by"))
        .stdout(predicate::str::contains(format!(
            "Yarn Node.js: {} (external Node.js)",
            display_path(&external.join(executable_name("node")))
        )));
    fixture.finish();
}

#[test]
fn yarn_does_not_skip_a_node_shim_with_no_valid_selection() {
    let fixture = Fixture::new();
    let installation = fixture.seed("22.0.0");
    select_yarn(&fixture);
    fixture.setup();
    let external = external_node(&fixture);
    let shims = fixture.root.join("shims");
    doctor(&fixture, &[&shims, &external])
        .assert()
        .code(1)
        .stderr("")
        .stdout(concat!(
            "   Error: Yarn found a Node.js shim without a valid selection.\n",
            "   Run `verslot use node@<version>` or put a system Node.js directory first on PATH.\n"
        ));

    fixture.select("22.0.0");
    let receipt = installation.join(".verslot-install");
    fs::write(&receipt, b"broken receipt").unwrap();
    doctor(&fixture, &[&shims, &external])
        .arg("--verbose")
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("node: invalid selection"))
        .stdout(predicate::str::contains(
            "current installation is not complete",
        ))
        .stdout(predicate::str::contains("yarn: selected yarn@4.9.2"))
        .stdout(predicate::str::contains(
            "Yarn found a Node.js shim without a valid selection",
        ));
    assert_eq!(fs::read(receipt).unwrap(), b"broken receipt");
    fixture.finish();
}

#[test]
fn invalid_selection_entry_leaves_other_findings_available() {
    let fixture = Fixture::new();
    select_yarn(&fixture);
    fixture.setup();
    let current = fixture.root.join("current/node");
    fs::write(&current, b"invalid selection entry").unwrap();
    let external = external_node(&fixture);

    doctor(&fixture, &[&external, &fixture.root.join("shims")])
        .arg("--verbose")
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("node: invalid selection"))
        .stdout(predicate::str::contains("node: unselected").not())
        .stdout(predicate::str::contains("node: unavailable (global)"))
        .stdout(predicate::str::contains("yarn: selected yarn@4.9.2"))
        .stdout(predicate::str::contains("(external Node.js)"));
    assert_eq!(fs::read(&current).unwrap(), b"invalid selection entry");
    fs::remove_file(current).unwrap();
    fixture.finish();
}

#[test]
fn a_busy_storage_still_reports_path_matches() {
    let fixture = Fixture::new();
    fixture.seed_yarn("4.9.2");
    fixture.setup();
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(fixture.root.join(".mutation.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    fs::write(
        fixture.directory.join("verslot.toml"),
        "[tools]\nnode=false\nyarn='4'",
    )
    .unwrap();

    doctor(&fixture, &[&fixture.root.join("shims")])
        .arg("--verbose")
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("storage is busy"))
        .stdout(predicate::str::contains(
            "invalid nearest declaration tools.node",
        ))
        .stdout(predicate::str::contains("yarn@4 (nearest)"))
        .stdout(predicate::str::contains("yarn: unavailable"))
        .stdout(predicate::str::contains("node: cannot check selection"))
        .stdout(predicate::str::contains("yarn: cannot check selection"))
        .stdout(predicate::str::contains(format!(
            "yarnpkg: {}",
            display_path(&fixture.shim_path("yarnpkg"))
        )));
    drop(lock);
    fixture.finish();
}

#[cfg(windows)]
#[test]
fn pathext_applies_in_each_directory_but_yarn_searches_for_node_exe() {
    let fixture = Fixture::new();
    select_node_with_bundles(&fixture);
    select_yarn(&fixture);
    fixture.setup();
    let earlier = fixture.directory.join("earlier");
    fs::create_dir(&earlier).unwrap();
    for name in ["node.cmd", "npm.cmd", "npm.exe", "npx.ps1"] {
        fs::write(earlier.join(name), b"fixture").unwrap();
    }
    let shims = fixture.root.join("shims");

    doctor(&fixture, &[&earlier, &shims])
        .arg("--verbose")
        .env("PATHEXT", ".cmd;.exe")
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains(format!(
            "node: {}",
            display_path(&earlier.join("node.cmd"))
        )))
        .stdout(predicate::str::contains(format!(
            "npm: {}",
            display_path(&earlier.join("npm.cmd"))
        )))
        .stdout(predicate::str::contains(format!(
            "npx: {}",
            display_path(&fixture.shim_path("npx"))
        )))
        .stdout(predicate::str::contains(format!(
            "Yarn Node.js: {} (Verslot shim)",
            display_path(&fixture.shim_path("node"))
        )));
    doctor(&fixture, &[&earlier, &shims])
        .arg("--verbose")
        .assert()
        .code(1)
        .stdout(predicate::str::contains(format!(
            "node: {}",
            display_path(&earlier.join("node.cmd"))
        )))
        .stdout(predicate::str::contains(format!(
            "npm: {}",
            display_path(&earlier.join("npm.exe"))
        )));
    fixture.finish();
}

#[cfg(unix)]
#[test]
fn unix_path_resolves_empty_and_relative_entries_and_checks_execute_bits() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new();
    let local_node = fixture.directory.join("node");
    fs::write(&local_node, b"fixture").unwrap();
    let external = external_node(&fixture);
    let relative = Path::new(external.file_name().unwrap());

    doctor(&fixture, &[Path::new(""), relative])
        .arg("--verbose")
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "node: {}",
            display_path(&external.join("node"))
        )));
    fs::set_permissions(&local_node, fs::Permissions::from_mode(0o755)).unwrap();
    doctor(&fixture, &[Path::new(""), relative])
        .arg("--verbose")
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "node: {}",
            display_path(&local_node)
        )));
    fixture.finish();
}

#[cfg(unix)]
#[test]
fn a_path_symlink_to_the_node_shim_still_requires_a_selection() {
    let fixture = Fixture::new();
    fixture.seed("22.0.0");
    select_yarn(&fixture);
    fixture.setup();
    let linked = fixture.directory.join("linked bin");
    fs::create_dir(&linked).unwrap();
    std::os::unix::fs::symlink(fixture.shim_path("node"), linked.join("node")).unwrap();
    let shims = fixture.root.join("shims");
    let path = [linked.as_path(), shims.as_path()];

    doctor(&fixture, &path)
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "Yarn found a Node.js shim without a valid selection",
        ));
    select_node_with_bundles(&fixture);
    doctor(&fixture, &path).assert().success().stderr("");
    fixture.finish();
}

#[test]
fn project_versions_drive_shims_bundles_and_yarn_even_with_broken_globals() {
    let fixture = Fixture::new();
    select_node_with_bundles(&fixture);
    fixture.seed("24.1.0");
    fixture.seed_yarn("4.9.2");
    fixture.seed_pnpm("12.26.0");
    fixture.setup();
    let shims = fixture.root.join("shims");
    let project = fixture.directory.join("verslot.toml");
    fs::write(&project, "[tools]\nnode='24'\nyarn='4'\npnpm='latest'").unwrap();
    fs::write(
        fixture.directory.join("package.json"),
        r#"{"packageManager":"yarn@3.0.0"}"#,
    )
    .unwrap();
    doctor(&fixture, &[&shims])
        .arg("--verbose")
        .assert()
        .success()
        .stderr("")
        .stdout(predicate::str::contains("node: selected node@22.0.0"))
        .stdout(predicate::str::contains(format!(
            "node@24.1.0 ({})",
            display_path(&project)
        )))
        .stdout(predicate::str::contains("pnpm@12.26.0"))
        .stdout(predicate::str::contains("yarn@4.9.2"))
        .stdout(predicate::str::contains(
            "bundled npm unavailable for node@24.1.0",
        ))
        .stdout(predicate::str::contains("(Verslot shim)"));

    let earlier = external_node(&fixture);
    write_node_fixture(&earlier.join(executable_name("yarn")));
    doctor(&fixture, &[&earlier, &shims])
        .arg("--verbose")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("yarn: shadowed by"))
        .stdout(predicate::str::contains("(external Node.js)"));

    fs::write(
        fixture.root.join("installs/node/22.0.0/.verslot-install"),
        "broken",
    )
    .unwrap();
    fs::remove_file(fixture.shim_path("pnpm")).unwrap();
    doctor(&fixture, &[&shims])
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("node: invalid selection (global:"))
        .stdout(predicate::str::contains("Missing or unusable shims: pnpm"))
        .stdout(predicate::str::contains("without a valid selection").not());

    fs::write(
        fixture.root.join("installs/node/24.1.0/.verslot-install"),
        "broken",
    )
    .unwrap();
    doctor(&fixture, &[&shims])
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("cannot resolve node@24"))
        .stdout(predicate::str::contains("without a valid selection"));
    fixture.finish();
}

#[test]
fn complete_lookup_distinguishes_shadowed_problems_from_blocking_errors() {
    let fixture = Fixture::new();
    select_node_with_bundles(&fixture);
    fixture.seed_pnpm("12.26.0");
    fixture.seed_yarn("4.9.2");
    fixture.setup();
    let shims = fixture.root.join("shims");
    let parent = fixture.directory.join("parent");
    let cwd = parent.join("child");
    fs::create_dir_all(&cwd).unwrap();
    fs::write(
        fixture.directory.join("verslot.toml"),
        "[broken # unrelated content",
    )
    .unwrap();
    fs::write(
        parent.join("verslot.toml"),
        "extra=1\n[other]\n[tools]\nnode=false\nyarn='3'\nbun='1'",
    )
    .unwrap();
    let file = cwd.join("verslot.toml");
    fs::write(&file, "[tools]\nnode='22'\npnpm='12'\nyarn='4'").unwrap();
    let run = || {
        let mut command = doctor(&fixture, &[&shims]);
        command.current_dir(&cwd);
        command
    };
    run()
        .assert()
        .success()
        .stderr("")
        .stdout(predicate::str::contains("Warning:").count(5))
        .stdout(predicate::str::contains("unknown key"))
        .stdout(predicate::str::contains("unknown section"))
        .stdout(predicate::str::contains("unknown tool"))
        .stdout(predicate::str::contains("invalid shadowed declaration"))
        .stdout(predicate::str::contains("shadowed file error"))
        .stdout(predicate::str::contains("unrelated content").not())
        .stdout(predicate::str::contains("Working directory").not());
    run()
        .arg("--verbose")
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "Working directory: {}",
            display_path(&cwd)
        )))
        .stdout(predicate::str::contains("yarn@3 (shadowed)"))
        .stdout(predicate::str::contains("node@22 (nearest)"))
        .stdout(predicate::str::contains("verslot.toml: not found"))
        .stdout(predicate::str::contains("Global selections:"));
    let bad = "[tools]\nnode='bad'\nyarn='99'";
    fs::write(&file, bad).unwrap();
    run()
        .assert()
        .code(1)
        .stderr("")
        .stdout(predicate::str::contains("Warning:"))
        .stdout(predicate::str::contains("Error:").count(3))
        .stdout(predicate::str::contains(
            "invalid nearest declaration tools.node",
        ))
        .stdout(predicate::str::contains("blocks pnpm"))
        .stdout(predicate::str::contains(
            "no installed version matches yarn@99",
        ));
    assert_eq!(fs::read_to_string(file).unwrap(), bad);
    fixture.finish();
}

#[test]
fn empty_project_is_informational_and_invalid_syntax_exits_two() {
    let fixture = Fixture::new();
    fs::write(fixture.directory.join("verslot.toml"), "# empty\n[tools]").unwrap();
    doctor(&fixture, &[])
        .arg("--verbose")
        .assert()
        .success()
        .stderr("")
        .stdout(predicate::str::contains("No supported tool declarations"))
        .stdout(predicate::str::contains("Warning:").not());
    doctor(&fixture, &[])
        .arg("--global")
        .assert()
        .code(2)
        .stdout("");
    assert!(!fixture.root.exists());
    fixture.finish();
}
