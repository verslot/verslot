use assert_cmd::Command;
use predicates::prelude::*;

fn verslot_command() -> Command {
    Command::new(assert_cmd::cargo::cargo_bin!("verslot"))
}

#[test]
fn self_update_help_exposes_only_the_public_update_command() {
    verslot_command()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("self"))
        .stdout(predicate::str::contains("__self-update").not());
    verslot_command()
        .args(["self", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("update"));
    verslot_command()
        .args(["self", "update", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("latest official stable release"));
}

#[test]
fn self_update_rejects_version_arguments_and_missing_subcommands() {
    for arguments in [
        vec!["self"],
        vec!["self", "update", "1.0.0"],
        vec!["self", "update", "--version", "1.0.0"],
    ] {
        verslot_command().args(arguments).assert().code(2);
    }
}

#[test]
fn remote_list_help_exposes_required_query_and_alias() {
    verslot_command()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("list-remote"))
        .stdout(predicate::str::contains("[alias: ls-remote]"));
    let primary = verslot_command()
        .args(["list-remote", "--help"])
        .output()
        .unwrap();
    let alias = verslot_command()
        .args(["ls-remote", "--help"])
        .output()
        .unwrap();
    assert!(primary.status.success());
    assert_eq!(primary.stdout, alias.stdout);
    assert_eq!(primary.stderr, alias.stderr);
    let help = String::from_utf8(primary.stdout).unwrap();
    assert!(help.contains("<QUERY>"));
    assert!(help.contains("pnpm@latest"));
}

#[test]
fn remote_list_rejects_invalid_queries_before_execution() {
    for command in ["list-remote", "ls-remote"] {
        for query in [
            "",
            "python",
            "Node",
            "node@",
            "node@@18",
            "node@v18",
            "node@018",
            "node@18.01",
            "node@18.1.01",
            "node@4294967296",
            "node@18.1.2.3",
            "node@１８",
            "node@18.",
            "node@lts.18",
            "pnpm@latest-12",
            "pnpm@Latest",
            "node@../18",
            "node@18 ",
        ] {
            verslot_command()
                .args([command, query])
                .env("NO_COLOR", "1")
                .timeout(std::time::Duration::from_secs(3))
                .assert()
                .code(2)
                .stdout("")
                .stderr(predicate::str::contains("✘  error:"))
                .stderr(predicate::str::contains(
                    "expected a tool name or numeric version prefix, such as yarn or yarn@4",
                ));
        }
    }
}

#[test]
fn invalid_versions_use_concise_reasons_without_numeric_storage_details() {
    for command in ["install", "use", "uninstall"] {
        for (target, reason) in [
            ("node@２２.0.0", "use digits 0-9"),
            ("node@4294967296.0.0", "number is too large"),
            ("python@22.0.0", "choose node, yarn, or pnpm"),
        ] {
            verslot_command()
                .args([command, target])
                .env("NO_COLOR", "1")
                .assert()
                .code(2)
                .stdout("")
                .stderr(predicate::str::contains(reason))
                .stderr(predicate::str::contains("ASCII").not())
                .stderr(predicate::str::contains("0..=4294967295").not());
        }
    }
}

#[test]
fn remote_list_explains_unsupported_tags_and_suggests_a_valid_query() {
    for command in ["list-remote", "ls-remote"] {
        for (query, reason, tool) in [
            ("yarn@lts", "`lts` is only supported for Node.js.", "yarn"),
            ("pnpm@lts", "`lts` is only supported for Node.js.", "pnpm"),
            (
                "node@latest",
                "`latest` is only supported for pnpm.",
                "node",
            ),
            (
                "yarn@latest",
                "`latest` is only supported for pnpm.",
                "yarn",
            ),
        ] {
            verslot_command()
                .args([command, query])
                .env("NO_COLOR", "1")
                .timeout(std::time::Duration::from_secs(3))
                .assert()
                .code(2)
                .stdout("")
                .stderr(predicate::str::contains(format!(
                    "{reason}\n   Run `verslot list-remote {tool}` to list available versions."
                )))
                .stderr(predicate::str::contains(
                    "For more information, try 'verslot list-remote --help'.",
                ))
                .stderr(predicate::str::contains("ASCII").not())
                .stderr(predicate::str::contains("4294967295").not());
        }
    }
}

#[test]
fn remote_list_requires_exactly_one_query() {
    for command in ["list-remote", "ls-remote"] {
        verslot_command()
            .arg(command)
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains("<QUERY>"));
        verslot_command()
            .args([command, "node", "node@18"])
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains("unexpected argument"));
    }
}

#[test]
fn help_describes_the_cli() {
    verslot_command()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "A minimal, extensible tool version manager written in Rust.",
        ))
        .stdout(predicate::str::contains("install"))
        .stdout(predicate::str::contains("uninstall"))
        .stdout(predicate::str::contains("use"))
        .stdout(predicate::str::contains("unuse"))
        .stdout(predicate::str::contains("list"))
        .stdout(predicate::str::contains("[alias: ls]"))
        .stdout(predicate::str::contains("not implemented yet").not())
        .stdout(predicate::str::contains("current"));
}

#[test]
fn version_reports_the_package_version() {
    verslot_command()
        .arg("--version")
        .assert()
        .success()
        .stdout(format!("   verslot {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn help_version_and_argument_errors_share_the_symbol_column() {
    for (arguments, code, stderr, first_prefix) in [
        (vec!["--help"], 0, false, "   "),
        (vec!["install", "--help"], 0, false, "   "),
        (vec!["--version"], 0, false, "   "),
        (vec![], 2, true, "   "),
        (vec!["invalid-command"], 2, true, "✘  "),
        (vec!["install"], 2, true, "✘  "),
        (vec!["use", "node@22."], 2, true, "✘  "),
    ] {
        let output = verslot_command()
            .args(&arguments)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{arguments:?}");
        let (message, other) = if stderr {
            (&output.stderr, &output.stdout)
        } else {
            (&output.stdout, &output.stderr)
        };
        assert!(other.is_empty(), "{arguments:?}");
        let message = std::str::from_utf8(message).unwrap();
        assert!(!message.is_empty(), "{arguments:?}");
        assert!(!message.contains('\x1b'), "{message}");
        for (index, line) in message.lines().enumerate() {
            let prefix = if index == 0 { first_prefix } else { "   " };
            assert!(line.starts_with(prefix), "{arguments:?}: {line:?}");
        }
    }
}

#[test]
fn invalid_command_fails() {
    verslot_command()
        .arg("invalid-command")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("unrecognized subcommand"));
}

#[test]
fn top_level_argument_errors_show_the_complete_help_command() {
    for argument in ["-v", "--invalid", "invalid-command"] {
        verslot_command()
            .arg(argument)
            .env("NO_COLOR", "1")
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains("Usage: verslot <COMMAND>"))
            .stderr(predicate::str::contains(
                "For more information, try 'verslot --help'.",
            ))
            .stderr(predicate::str::contains("verslot.exe").not());
    }
}

#[test]
fn subcommand_argument_errors_show_the_complete_help_command() {
    for (arguments, command) in [
        (vec!["setup", "--invalid"], "setup"),
        (vec!["install"], "install"),
        (vec!["uninstall"], "uninstall"),
        (vec!["use"], "use"),
        (vec!["use", "node@22."], "use"),
        (vec!["unuse"], "unuse"),
        (vec!["list", "--invalid"], "list"),
        (vec!["ls", "--invalid"], "list"),
        (vec!["list-remote"], "list-remote"),
        (vec!["ls-remote"], "list-remote"),
        (vec!["current", "--invalid"], "current"),
    ] {
        verslot_command()
            .args(arguments)
            .env("NO_COLOR", "1")
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains(format!(
                "For more information, try 'verslot {command} --help'.",
            )))
            .stderr(predicate::str::contains("verslot.exe").not());
    }
}

#[test]
fn install_reports_storage_errors_without_network_access() {
    verslot_command()
        .args(["install", "node@22.0.0"])
        .env_remove("HOME")
        .env_remove("LOCALAPPDATA")
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("install node@22.0.0"))
        .stderr(predicate::str::contains("is missing"));
}

#[test]
fn uninstall_reports_storage_errors() {
    verslot_command()
        .args(["uninstall", "node@22.0.0"])
        .env_remove("HOME")
        .env_remove("LOCALAPPDATA")
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("uninstall node@22.0.0"))
        .stderr(predicate::str::contains("is missing"));
}

#[test]
fn use_reports_storage_errors() {
    verslot_command()
        .args(["use", "node@22.0.0"])
        .env_remove("HOME")
        .env_remove("LOCALAPPDATA")
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("select node@22.0.0"))
        .stderr(predicate::str::contains("is missing"));
}

#[test]
fn unuse_accepts_bare_tools_and_reports_storage_errors() {
    for tool in ["node", "pnpm", "yarn"] {
        verslot_command()
            .args(["unuse", tool])
            .env_remove("HOME")
            .env_remove("LOCALAPPDATA")
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicate::str::contains(format!("unselect {tool}")))
            .stderr(predicate::str::contains("is missing"));
    }
}

#[test]
fn unuse_explains_that_version_suffixes_are_not_accepted() {
    for input in ["node@16", "yarn@4.9.2", "future@1"] {
        verslot_command()
            .args(["unuse", input])
            .env_remove("HOME")
            .env_remove("LOCALAPPDATA")
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains(
                "expected a tool name without a version",
            ));
    }
}

#[test]
fn unsupported_tool_diagnostics_list_supported_tools() {
    for (command, input) in [
        ("unuse", "python"),
        ("use", "python@16"),
        ("install", "python@16"),
        ("uninstall", "python@16.0.0"),
    ] {
        verslot_command()
            .args([command, input])
            .env_remove("HOME")
            .env_remove("LOCALAPPDATA")
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains(
                ": unsupported tool; choose node, yarn, or pnpm\n",
            ));
    }
}

#[test]
fn unuse_requires_exactly_one_bare_supported_tool_before_execution() {
    for arguments in [
        vec!["unuse"],
        vec!["unuse", "node", "yarn"],
        vec!["unuse", "--all"],
        vec!["unuse", "node@22.0.0"],
        vec!["unuse", "yarn@4"],
        vec!["unuse", "python"],
        vec!["unuse", "Node"],
        vec!["unuse", " node"],
        vec!["unuse", "../node"],
    ] {
        verslot_command()
            .args(arguments)
            .env_remove("HOME")
            .env_remove("LOCALAPPDATA")
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains(
                "For more information, try 'verslot unuse --help'.",
            ));
    }
}

#[test]
fn list_and_alias_report_storage_errors() {
    for command in ["list", "ls"] {
        verslot_command()
            .arg(command)
            .env_remove("HOME")
            .env_remove("LOCALAPPDATA")
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicate::str::contains("list"))
            .stderr(predicate::str::contains("is missing"));
    }
}

#[test]
fn current_reports_storage_errors() {
    verslot_command()
        .arg("current")
        .env_remove("HOME")
        .env_remove("LOCALAPPDATA")
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("current"))
        .stderr(predicate::str::contains("is missing"));
}

#[test]
fn missing_command_reports_usage() {
    verslot_command()
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Usage:"));
}

#[test]
fn target_commands_require_a_target() {
    for (command, target) in [
        ("install", "<TOOL[@VERSION]>"),
        ("uninstall", "<TOOL@VERSION>"),
        ("use", "<TOOL[@VERSION]>"),
    ] {
        verslot_command()
            .arg(command)
            .assert()
            .code(2)
            .stderr(predicate::str::contains(target));
    }
}

#[test]
fn invalid_latest_installs_fail_before_creating_storage() {
    let root = std::env::temp_dir().join(format!("verslot-invalid-latest-{}", std::process::id()));
    for args in [
        vec!["unknown"],
        vec!["unknown@latest"],
        vec!["node@"],
        vec!["node@lts"],
        vec!["pnpm@next"],
        vec!["yarn@latest", "node"],
        vec!["node", "pnpm"],
    ] {
        verslot_command()
            .arg("install")
            .args(args)
            .env("HOME", &root)
            .env("LOCALAPPDATA", &root)
            .assert()
            .code(2)
            .stdout("");
        assert!(!root.exists());
    }
}

#[test]
fn target_commands_reject_extra_targets() {
    for command in ["install", "uninstall", "use"] {
        verslot_command()
            .args([command, "node@22.0.0", "node@24.0.0"])
            .assert()
            .code(2)
            .stderr(predicate::str::contains("unexpected argument"));
    }
}

#[test]
fn valid_install_and_use_requests_reach_storage_resolution() {
    for command in ["install", "use"] {
        for target in [
            "node@22",
            "node@22.1",
            "node@22.0.0",
            "node@0",
            "node@0.0",
            "node@0.0.0",
            "node@4294967295",
            "node@4294967295.4294967295",
            "node@4294967295.4294967295.4294967295",
        ] {
            let operation = if command == "use" {
                "select"
            } else {
                "install"
            };
            verslot_command()
                .args([command, target])
                .env_remove("HOME")
                .env_remove("LOCALAPPDATA")
                .assert()
                .code(1)
                .stdout("")
                .stderr(predicate::str::contains(format!("{operation} {target}")))
                .stderr(predicate::str::contains("is missing"));
        }
    }
}

#[test]
fn invalid_targets_report_shared_diagnostics_before_execution() {
    use verslot::target::ParseTargetError::*;

    let cases = [
        ("", InvalidStructure),
        ("node", InvalidStructure),
        ("node@", InvalidStructure),
        ("@22.0.0", InvalidStructure),
        ("node@@22.0.0", InvalidStructure),
        ("Node@", InvalidStructure),
        ("unknown@22.0.0", UnsupportedTool),
        ("Node@22", UnsupportedTool),
        ("nodejs@22.0.0", UnsupportedTool),
        (" node@22.0.0", UnsupportedTool),
        ("../node@22.0.0", UnsupportedTool),
        ("node@22", ComponentCount),
        ("node@22.1", ComponentCount),
        ("node@1.2.3.4", ComponentCount),
        ("node@latest", ComponentCount),
        ("node@lts", ComponentCount),
        ("node@../22.0.0", ComponentCount),
        ("node@1..0", NonAsciiDigits),
        ("node@v22.0.0", NonAsciiDigits),
        ("node@22.0.0-beta", NonAsciiDigits),
        ("node@22.0.0+build", NonAsciiDigits),
        ("node@22.0.*", NonAsciiDigits),
        ("node@^22.0.0", NonAsciiDigits),
        ("node@１.0.0", NonAsciiDigits),
        ("node@22.0.0 ", NonAsciiDigits),
        ("node@22.\t0.0", NonAsciiDigits),
        ("node@1/2.0.0", NonAsciiDigits),
        ("node@1\\2.0.0", NonAsciiDigits),
        ("node@01.x.0", NonAsciiDigits),
        ("node@01.0.0", LeadingZeros),
        ("node@4294967296.01.0", LeadingZeros),
        ("node@4294967296.0.0", OutOfRange),
    ];

    for command in ["install", "uninstall", "use"] {
        for (target, error) in cases {
            let diagnostic = if command != "uninstall" {
                match target {
                    "node" | "node@latest" => continue,
                    "node@22" | "node@22.1" => continue,
                    "node@lts" => NonAsciiDigits.to_string(),
                    _ if error == ComponentCount => {
                        "invalid version: expected major, major.minor, or major.minor.patch"
                            .to_owned()
                    }
                    _ => error.to_string(),
                }
            } else {
                error.to_string()
            };
            verslot_command()
                .args([command, target])
                .assert()
                .code(2)
                .stdout("")
                .stderr(predicate::str::contains(diagnostic))
                .stderr(predicate::str::contains("not implemented").not());
        }
    }
}

#[test]
fn failed_commands_preserve_existing_contents_and_list_does_not_create_storage() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("verslot-cli-{}-{nonce}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let sentinel = directory.join("sentinel");
    fs::write(&sentinel, b"unchanged").unwrap();

    let cases = [
        vec!["uninstall", "node@22.0.0"],
        vec!["use", "node@22.0.0"],
        vec!["list"],
        vec!["ls"],
        vec!["current"],
        vec!["install", "node@22."],
        vec!["uninstall", "node@22"],
        vec!["use", "node@22"],
    ];
    for arguments in &cases {
        let invalid = arguments.last() == Some(&"node@22.")
            || arguments[0] == "uninstall" && arguments.last() == Some(&"node@22");
        verslot_command()
            .current_dir(&directory)
            .env("HOME", &directory)
            .env("LOCALAPPDATA", &directory)
            .args(arguments)
            .assert()
            .code(if invalid {
                2
            } else if matches!(arguments[0], "list" | "ls" | "current") {
                0
            } else {
                1
            })
            .stdout("");
        assert_eq!(fs::read(&sentinel).unwrap(), b"unchanged");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    }

    let root = directory.join(if cfg!(windows) { "verslot" } else { ".verslot" });
    let installation = root.join("installs/node/22.0.0");
    let current = root.join("current/node");
    fs::create_dir_all(&installation).unwrap();
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    let installed_file = installation.join("existing-content");
    fs::write(&installed_file, b"installed").unwrap();
    // Queries and selection commands must preserve invalid entries.
    fs::write(&current, b"not a link").unwrap();
    for arguments in &cases {
        let invalid = arguments.last() == Some(&"node@22.")
            || arguments[0] == "uninstall" && arguments.last() == Some(&"node@22");
        verslot_command()
            .current_dir(&directory)
            .env("HOME", &directory)
            .env("LOCALAPPDATA", &directory)
            .args(arguments)
            .assert()
            .code(if invalid { 2 } else { 1 })
            .stdout("");
        assert_eq!(fs::read(&installed_file).unwrap(), b"installed");
        assert_eq!(fs::read(&current).unwrap(), b"not a link");
        assert_eq!(fs::read(&sentinel).unwrap(), b"unchanged");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
        // Uninstall keeps its persistent mutation lock after rejecting invalid state.
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        assert_eq!(fs::read_dir(&installation).unwrap().count(), 1);
    }

    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn query_commands_reject_targets() {
    for command in ["list", "ls", "current", "doctor"] {
        verslot_command()
            .args([command, "node@22.0.0"])
            .assert()
            .code(2)
            .stderr(predicate::str::contains("unexpected argument"));
    }
}

#[test]
fn uninstall_cli_protects_current_state_and_removes_only_complete_inactive_versions() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    let directory = std::env::temp_dir().join(format!(
        "verslot-uninstall-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&directory).unwrap();
    let root = directory.join(if cfg!(windows) { "verslot" } else { ".verslot" });
    let mut command = verslot_command();
    command
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory);
    command
        .args(["uninstall", "node@22.0.0"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("not installed: node@22.0.0"));
    assert!(!root.exists());

    for version in ["22.0.0", "24.0.0"] {
        let target = format!("node@{version}")
            .parse::<verslot::target::Target>()
            .unwrap();
        let installation = root.join("installs/node").join(version);
        let executable = installation.join(if cfg!(windows) {
            "node.exe"
        } else {
            "bin/node"
        });
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, b"offline fixture").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let distribution =
            verslot::distribution::NodeDistribution::for_current_build(target.version).unwrap();
        fs::write(
            installation.join(".verslot-install"),
            format!(
                "verslot-install-v1\n{target}\n{}\n{}\n",
                distribution.archive_filename,
                "a".repeat(64)
            ),
        )
        .unwrap();
    }
    let receipt = root.join("installs/node/22.0.0/.verslot-install");
    let original_receipt = fs::read(&receipt).unwrap();
    fs::write(&receipt, b"incomplete installation").unwrap();
    verslot_command()
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .args(["uninstall", "node@22.0.0"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("installation is not complete"));
    assert_eq!(fs::read(&receipt).unwrap(), b"incomplete installation");
    fs::write(&receipt, original_receipt).unwrap();
    let current = root.join("current/node");
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    fs::write(&current, b"invalid current").unwrap();
    verslot_command()
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .args(["uninstall", "node@22.0.0"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("read current state"));
    assert!(root.join("installs/node/22.0.0/.verslot-install").exists());
    assert_eq!(fs::read(&current).unwrap(), b"invalid current");
    fs::remove_file(&current).unwrap();
    let selected = root.join("installs/node/24.0.0");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&selected, &current).unwrap();
    #[cfg(windows)]
    junction::create(&selected, &current).unwrap();
    verslot_command()
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .args(["uninstall", "node@24.0.0"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains(
            "node@24.0.0 is currently selected",
        ));
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(root.join(".mutation.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    // Keep a duplicate alive across the release boundary, as a child spawn can.
    let inherited_lock = lock.try_clone().unwrap();
    verslot_command()
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .args(["uninstall", "node@22.0.0"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("mutation lock"));
    lock.unlock().unwrap();
    drop(lock);
    verslot_command()
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .args(["uninstall", "node@22.0.0"])
        .assert()
        .success()
        .stdout("✔  Uninstalled node@22.0.0\n")
        .stderr("   Uninstalling\n");
    drop(inherited_lock);
    verslot_command()
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .arg("list")
        .assert()
        .success()
        .stdout("   node@24.0.0\n")
        .stderr("");
    assert!(fs::symlink_metadata(&current).is_ok());
    assert!(selected.join(".verslot-install").exists());
    #[cfg(unix)]
    fs::remove_file(&current).unwrap();
    #[cfg(windows)]
    junction::delete(&current).unwrap();
    let temporary = fs::canonicalize(std::env::temp_dir()).unwrap();
    let resolved = fs::canonicalize(&directory).unwrap();
    assert_eq!(resolved.parent(), Some(temporary.as_path()));
    fs::remove_dir_all(resolved).unwrap();
}

#[test]
fn each_command_provides_help() {
    for command in [
        "install",
        "uninstall",
        "use",
        "unuse",
        "list",
        "current",
        "doctor",
    ] {
        let expected_usage = if command == "install" {
            "Usage: verslot install <TOOL[@VERSION]>".to_owned()
        } else if command == "use" {
            "Usage: verslot use [OPTIONS] <TOOL[@VERSION]>".to_owned()
        } else if command == "uninstall" {
            format!("Usage: verslot {command} <TOOL@VERSION>")
        } else if command == "unuse" {
            "Usage: verslot unuse [OPTIONS] <TOOL>".to_owned()
        } else {
            format!("Usage: verslot {command}")
        };

        verslot_command()
            .args([command, "--help"])
            .assert()
            .success()
            .stdout(predicate::str::contains(expected_usage))
            .stderr("")
            .stdout(predicate::str::contains("not implemented yet").not());
    }
}

#[test]
fn ls_help_matches_list_help() {
    let list = verslot_command()
        .args(["list", "--help"])
        .assert()
        .success();
    let ls = verslot_command().args(["ls", "--help"]).assert().success();
    assert_eq!(ls.get_output().stdout, list.get_output().stdout);
    assert_eq!(ls.get_output().stderr, list.get_output().stderr);
}

#[test]
fn install_and_list_preserve_invalid_entries_and_current_state() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    let directory = std::env::temp_dir().join(format!(
        "verslot-install-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let root = directory.join(if cfg!(windows) { "verslot" } else { ".verslot" });
    let installation = root.join("installs/node/22.0.0");
    fs::create_dir_all(&installation).unwrap();
    fs::write(installation.join("sentinel"), b"preserved").unwrap();
    let current = root.join("current/node");
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    fs::write(&current, b"invalid current state").unwrap();
    verslot_command()
        .args(["install", "node@22.0.0"])
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains(
            "existing destination is not a complete installation",
        ));
    assert_eq!(
        fs::read(installation.join("sentinel")).unwrap(),
        b"preserved"
    );
    assert!(!root.join("tmp").exists());
    verslot_command()
        .arg("list")
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("inspect node@22.0.0"));
    let executable = installation.join(if cfg!(windows) {
        "node.exe"
    } else {
        "bin/node"
    });
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    fs::write(&executable, b"offline fixture").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let target = "node@22.0.0".parse::<verslot::target::Target>().unwrap();
    let distribution =
        verslot::distribution::NodeDistribution::for_current_build(target.version).unwrap();
    fs::write(
        installation.join(".verslot-install"),
        format!(
            "verslot-install-v1\n{target}\n{}\n{}\n",
            distribution.archive_filename,
            "a".repeat(64)
        ),
    )
    .unwrap();
    verslot_command()
        .args(["install", "node@22.0.0"])
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .assert()
        .success()
        .stdout("   Already installed node@22.0.0\n")
        .stderr("");
    assert_eq!(fs::read(&current).unwrap(), b"invalid current state");
    assert_eq!(fs::read_dir(root.join("tmp")).unwrap().count(), 0);
    for name in ["verslot", "node", "npm", "npx"] {
        let name = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_owned()
        };
        assert!(root.join("shims").join(name).is_file());
    }
    Command::new(root.join("shims").join(if cfg!(windows) {
        "verslot.exe"
    } else {
        "verslot"
    }))
    .arg("--version")
    .assert()
    .success()
    .stdout(format!("   verslot {}\n", env!("CARGO_PKG_VERSION")));
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(root.join(".mutation.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    for version in ["10.0.0", "2.10.0", "2.2.10", "2.2.2"] {
        let target = format!("node@{version}")
            .parse::<verslot::target::Target>()
            .unwrap();
        let distribution =
            verslot::distribution::NodeDistribution::for_current_build(target.version).unwrap();
        let destination = root.join("installs/node").join(version);
        let executable = destination.join(if cfg!(windows) {
            "node.exe"
        } else {
            "bin/node"
        });
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, b"offline fixture").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(
            destination.join(".verslot-install"),
            format!(
                "verslot-install-v1\n{target}\n{}\n{}\n",
                distribution.archive_filename,
                "a".repeat(64)
            ),
        )
        .unwrap();
    }
    fs::write(root.join("installs/node/02.0.0"), b"ignored").unwrap();
    for command in ["list", "ls"] {
        verslot_command()
            .arg(command)
            .env("HOME", &directory)
            .env("LOCALAPPDATA", &directory)
            .assert()
            .code(1)
            .stdout(
                "   node@2.2.2\n   node@2.2.10\n   node@2.10.0\n   node@10.0.0\n   node@22.0.0\n",
            )
            .stderr(predicate::str::contains("mutation lock"));
    }
    assert_eq!(fs::read(&current).unwrap(), b"invalid current state");
    fs::create_dir(root.join("installs/node/24.0.0")).unwrap();
    verslot_command()
        .arg("list")
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("inspect node@24.0.0"));
    verslot_command()
        .args(["install", "node@22.0.0"])
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("mutation lock"));
    drop(lock);
    let temporary = fs::canonicalize(std::env::temp_dir()).unwrap();
    let resolved = fs::canonicalize(&directory).unwrap();
    assert_eq!(resolved.parent(), Some(temporary.as_path()));
    fs::remove_dir_all(resolved).unwrap();
}

#[test]
fn offline_cli_duplicate_list_uninstall_workflow_returns_empty_inventory() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    let directory = std::env::temp_dir().join(format!(
        "verslot-workflow-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&directory).unwrap();
    let root = directory.join(if cfg!(windows) { "verslot" } else { ".verslot" });
    verslot_command()
        .env("HOME", &directory)
        .env("LOCALAPPDATA", &directory)
        .arg("list")
        .assert()
        .success()
        .stdout("")
        .stderr("");
    assert!(!root.exists());
    // Seed a complete offline fixture; a fresh production CLI install requires HTTPS.
    let installation = root.join("installs/node/22.0.0");
    let executable = installation.join(if cfg!(windows) {
        "node.exe"
    } else {
        "bin/node"
    });
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    fs::write(&executable, b"offline fixture").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let target = "node@22.0.0".parse::<verslot::target::Target>().unwrap();
    let distribution =
        verslot::distribution::NodeDistribution::for_current_build(target.version).unwrap();
    let receipt = format!(
        "verslot-install-v1\n{target}\n{}\n{}\n",
        distribution.archive_filename,
        "a".repeat(64)
    );
    fs::write(installation.join(".verslot-install"), &receipt).unwrap();
    for (arguments, stdout) in [
        (vec!["list"], "   node@22.0.0\n"),
        (
            vec!["install", "node@22.0.0"],
            "   Already installed node@22.0.0\n",
        ),
        (vec!["list"], "   node@22.0.0\n"),
        (
            vec!["uninstall", "node@22.0.0"],
            "✔  Uninstalled node@22.0.0\n",
        ),
        (vec!["list"], ""),
    ] {
        verslot_command()
            .env("HOME", &directory)
            .env("LOCALAPPDATA", &directory)
            .args(&arguments)
            .assert()
            .success()
            .stdout(stdout)
            .stderr(if arguments[0] == "uninstall" {
                "   Uninstalling\n"
            } else {
                ""
            });
        if arguments[0] == "install" {
            assert_eq!(
                fs::read_to_string(installation.join(".verslot-install")).unwrap(),
                receipt
            );
            assert_eq!(fs::read(&executable).unwrap(), b"offline fixture");
        }
    }
    assert!(!installation.exists());
    assert!(!root.join("current").exists());
    assert_eq!(fs::read_dir(root.join("tmp")).unwrap().count(), 0);
    let temporary = fs::canonicalize(std::env::temp_dir()).unwrap();
    let resolved = fs::canonicalize(&directory).unwrap();
    assert_eq!(resolved.parent(), Some(temporary.as_path()));
    fs::remove_dir_all(resolved).unwrap();
}
