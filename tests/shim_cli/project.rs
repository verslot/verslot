use super::*;

#[test]
fn nested_launches_resolve_independently_and_release_the_lock() {
    let fixture = Fixture::new();
    fixture.seed("22.0.0");
    fixture.seed("24.0.0");
    fixture.setup();
    let outer = fixture.directory.join("src");
    let inner = outer.join("app/src");
    fs::create_dir_all(&inner).unwrap();
    fs::write(fixture.directory.join("verslot.toml"), "tools.node='22'").unwrap();
    fs::write(
        outer.join("app/verslot.toml"),
        "tools.node='24'\ntools.yarn=false",
    )
    .unwrap();
    let ready = fixture.directory.join("ready");
    let mut child = fixture
        .shim("node")
        .current_dir(&outer)
        .arg("block")
        .arg(&ready)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_file(&ready);
    fixture.select("22.0.0");
    let check = |version: &str| {
        fixture
            .shim("node")
            .current_dir(&inner)
            .arg("--version")
            .assert()
            .success()
            .stdout(format!("v{version}\n"));
    };
    check("24.0.0");
    fixture.seed("24.1.0");
    check("24.1.0");
    child.stdin.take().unwrap().write_all(b"done").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"v22.0.0:done\n");
    fixture.finish();
}

#[test]
fn project_commands_use_local_bundles_and_ignore_a_damaged_global() {
    let fixture = Fixture::new();
    let global = fixture.seed("22.0.0");
    let local = fixture.seed("24.0.0");
    fixture.seed_yarn("4.9.2");
    fixture.seed_pnpm("12.26.0");
    fixture.setup();
    fixture.select("22.0.0");
    let file = fixture.directory.join("verslot.toml");
    fs::write(&file, "tools.yarn=false").unwrap();
    fixture
        .shim("node")
        .arg("--version")
        .assert()
        .success()
        .stdout("v22.0.0\n");
    fs::write(global.join(".verslot-install"), "broken").unwrap();
    let config = "[tools]\nnode='24'\nyarn='4'\npnpm='latest'\n";
    fs::write(&file, config).unwrap();
    let bin = local.join(if cfg!(windows) {
        "node_modules/npm/bin"
    } else {
        "lib/node_modules/npm/bin"
    });
    fs::create_dir_all(&bin).unwrap();
    for name in ["npm", "npx"] {
        fixture
            .shim(name)
            .assert()
            .code(1)
            .stderr(predicates::str::contains(format!(
                "node@24.0.0 has no usable bundled {name}"
            )));
        fs::write(bin.join(format!("{name}-cli.js")), name).unwrap();
        fixture
            .shim(name)
            .arg("--version")
            .assert()
            .success()
            .stdout(format!("bundled={name};node=24.0.0\nv24.0.0\n"));
    }
    for name in ["yarn", "yarnpkg"] {
        fixture
            .shim(name)
            .env("PATH", fixture.root.join("shims"))
            .arg("yarn-env")
            .env("YARN_IGNORE_PATH", "0")
            .env("SKIP_YARN_COREPACK_CHECK", "native-value")
            .assert()
            .success()
            .stdout("bundled=yarn@4.9.2;node=24.0.0\nignore_path=0;corepack_check=native-value\n");
    }
    fixture
        .shim("pnpm")
        .arg("--version")
        .env("PATH", "")
        .assert()
        .success()
        .stdout("v12.26.0\n");
    assert_eq!(fs::read_to_string(file).unwrap(), config);
    fixture.finish();
}

#[test]
fn unusable_project_requests_never_fall_back_or_install() {
    let fixture = Fixture::new();
    let file = fixture.directory.join("verslot.toml");
    fs::write(&file, "tools.node='24'").unwrap();
    let standalone = fixture.directory.join(executable_name("node"));
    fs::copy(assert_cmd::cargo::cargo_bin!("verslot"), &standalone).unwrap();
    fixture
        .command(standalone)
        .assert()
        .code(1)
        .stderr(predicates::str::contains("node@24"));
    assert!(!fixture.root.exists());

    fixture.seed("22.0.0");
    fixture.setup();
    fixture.select("22.0.0");
    for config in ["tools.node='24'", "tools.node=false", "[tools"] {
        fs::write(&file, config).unwrap();
        fixture
            .shim("node")
            .arg("--version")
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicates::str::contains("verslot.toml"));
        assert_eq!(fs::read_to_string(&file).unwrap(), config);
    }
    assert_eq!(
        fs::read_dir(fixture.root.join("installs/node"))
            .unwrap()
            .count(),
        1
    );
    fixture.finish();
}

#[test]
fn project_package_manager_selections_are_independent() {
    let fixture = Fixture::new();
    fixture.seed_yarn("4.9.2");
    fixture.seed_pnpm("12.26.0");
    fs::write(fixture.directory.join("verslot.toml"), "").unwrap();
    fixture
        .manager()
        .args(["use", "pnpm@12"])
        .assert()
        .success();
    fixture
        .manager()
        .args(["use", "--pin", "yarn"])
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(fixture.directory.join("verslot.toml")).unwrap(),
        "[tools]\npnpm = \"12\"\nyarn = \"4.9.2\"\n"
    );
    for tool in ["yarn", "pnpm"] {
        fixture
            .manager()
            .args(["unuse", tool])
            .assert()
            .success()
            .stdout(predicates::str::contains(format!(
                "No version selected for {tool}"
            )));
    }
    fixture.finish();
}
