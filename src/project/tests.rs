use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct TestDirectory(pub(super) PathBuf);

impl TestDirectory {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("verslot-project-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }

    pub(super) fn file(&self) -> PathBuf {
        self.0.join("verslot.toml")
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn absent_and_empty_are_distinct_and_third_party_files_are_ignored() {
    let dir = TestDirectory::new();
    fs::write(dir.0.join(".nvmrc"), "22").unwrap();
    assert!(Project::read(&dir.0).unwrap().is_none());
    assert!(!dir.file().exists());
    for text in ["", "# comment", "[other]", "[tools]", "tools = {}"] {
        fs::write(dir.file(), text).unwrap();
        let project = Project::read(&dir.0).unwrap().unwrap();
        for tool in Tool::ALL {
            assert_eq!(project.declaration(tool), Ok(None));
        }
    }
}

#[test]
fn invalid_documents_fail_before_tool_lookup() {
    for text in [
        "[tools",
        "tools = 42",
        "tools = []",
        "[[tools]]",
        "[tools]\nnode='1'\nnode='2'",
    ] {
        assert_eq!(
            Project::parse(text.into()).unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "{text}"
        );
    }
}

#[test]
fn unknown_entries_and_original_formatting_survive_parsing() {
    let text =
        "# comment\r\ncustom = 1\r\n[tools]\r\nother = false\r\nnode = '22'\r\n[extra]\r\nx = 2";
    let project = Project::parse(text.into()).unwrap();
    assert_eq!(project.document.raw(), text);
    let root = project.document.as_table();
    assert_eq!(root["custom"].as_integer(), Some(1));
    assert_eq!(root["tools"]["other"].as_bool(), Some(false));
    assert_eq!(root["extra"]["x"].as_integer(), Some(2));
    assert_eq!(
        project.declaration(Tool::Node),
        Ok(Some("node@22".parse().unwrap()))
    );
    assert_eq!(project.declaration(Tool::Yarn), Ok(None));
}

#[test]
fn all_tools_accept_numeric_requests_and_latest() {
    for tool in Tool::ALL {
        for value in ["0", "24", "11.2", "4.9.2", "4294967295"] {
            let project = Project::parse(format!("tools.{tool} = '{value}'")).unwrap();
            let request = format!("{tool}@{value}").parse().unwrap();
            assert_eq!(project.declaration(tool), Ok(Some(request)));
        }
        let project = Project::parse(format!("tools = {{ {tool} = 'latest' }}")).unwrap();
        assert_eq!(
            project.declaration(tool),
            Ok(Some(VersionRequest::latest(tool)))
        );
    }
}

#[test]
fn invalid_tool_values_do_not_poison_siblings() {
    for value in [
        "24",
        "11.2",
        "true",
        "[]",
        "{}",
        "''",
        "'lts'",
        "'stable'",
        "'nightly'",
        "'LATEST'",
        "'^24'",
        "'24.x'",
        "' 24'",
        "'1.02'",
        "'1.2.3.4'",
        "'4294967296'",
        "'１２'",
        "'node@24'",
    ] {
        let project = Project::parse(format!(
            "[tools]\nnode = {value}\npnpm = 'latest'\nyarn = '4'"
        ))
        .unwrap();
        assert!(project.declaration(Tool::Node).is_err(), "{value}");
        assert_eq!(
            project.declaration(Tool::Pnpm),
            Ok(Some(VersionRequest::latest(Tool::Pnpm)))
        );
        assert_eq!(
            project.declaration(Tool::Yarn),
            Ok(Some("yarn@4".parse().unwrap()))
        );
    }
}

#[test]
fn size_limit_counts_bytes_and_encoding_is_strict() {
    let dir = TestDirectory::new();
    let text = format!("#a{}", "é".repeat(32767));
    fs::write(dir.file(), &text).unwrap();
    assert!(Project::read(&dir.0).unwrap().is_some());
    fs::write(dir.file(), text + "a").unwrap();
    assert_eq!(
        Project::read(&dir.0).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    fs::write(dir.file(), [b'#', 0xff]).unwrap();
    assert_eq!(
        Project::read(&dir.0).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn rejects_directory_and_link_entry_but_allows_linked_ancestors() {
    let dir = TestDirectory::new();
    fs::create_dir(dir.file()).unwrap();
    assert!(Project::read(&dir.0).is_err());
    fs::remove_dir(dir.file()).unwrap();
    let target = dir.0.join("project");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("verslot.toml"), "tools.node = '22'").unwrap();
    #[cfg(windows)]
    junction::create(&target, dir.file()).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, dir.file()).unwrap();
    assert!(Project::read(&dir.0).is_err());
    assert!(Project::read(&dir.file()).unwrap().is_some());
    fs::remove_file(target.join("verslot.toml")).unwrap();
    fs::remove_dir(target).unwrap();
    assert!(Project::read(&dir.0).is_err());
}

#[test]
fn rejects_file_links_even_when_dangling() {
    let dir = TestDirectory::new();
    let target = dir.0.join("other");
    fs::write(&target, "").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, dir.file()).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_file(&target, dir.file()) {
        if error.raw_os_error() == Some(1314) {
            eprintln!("Windows symlink privilege unavailable");
            return;
        }
        panic!("{error}");
    }
    assert!(Project::read(&dir.0).is_err());
    fs::remove_file(target).unwrap();
    assert!(Project::read(&dir.0).is_err());
}

#[cfg(unix)]
#[test]
fn rejects_special_files() {
    let dir = TestDirectory::new();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(dir.file())
            .status()
            .unwrap()
            .success()
    );
    assert!(Project::read(&dir.0).is_err());
}

#[cfg(unix)]
#[test]
fn unreadable_file_is_not_absent() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDirectory::new();
    fs::write(dir.file(), "").unwrap();
    fs::set_permissions(dir.file(), fs::Permissions::from_mode(0o000)).unwrap();
    // Privileged test runners can still read files with mode 000.
    if fs::File::open(dir.file()).is_err() {
        assert_eq!(
            Project::read(&dir.0).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}

#[cfg(windows)]
#[test]
fn sharing_violation_is_not_absence() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = TestDirectory::new();
    fs::write(dir.file(), "").unwrap();
    let _locked = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dir.file())
        .unwrap();
    assert!(Project::read(&dir.0).is_err());
}

#[test]
fn nested_requests_cross_home_and_git_and_inspection_reaches_root() {
    let workspace = TestDirectory::new();
    let home = workspace.0.join("home");
    let project = home.join("project");
    let web = project.join("packages/web");
    let cwd = web.join("src");
    fs::create_dir_all(&cwd).unwrap();
    fs::create_dir(project.join(".git")).unwrap();
    fs::write(workspace.file(), "[tools]\nnode='24'\npnpm='11'").unwrap();
    fs::write(project.join("verslot.toml"), "tools.node='22'").unwrap();
    fs::write(web.join("verslot.toml"), "tools.yarn='4'").unwrap();

    let single = Discovery::find(&cwd, &[Tool::Node], Lookup::Nearest);
    assert_eq!(single.nearest.len(), 1);
    let all = Discovery::find(&cwd, &Tool::ALL, Lookup::Inspect);
    for (tool, directory, value) in [
        (Tool::Node, &project, "22"),
        (Tool::Pnpm, &workspace.0, "11"),
        (Tool::Yarn, &web, "4"),
    ] {
        let (path, request) = &all.nearest[&tool];
        assert_eq!(path, &directory.join("verslot.toml"));
        assert_eq!(
            request.as_ref().unwrap().to_string(),
            format!("{tool}@{value}")
        );
    }
    assert_eq!(
        all.chain
            .iter()
            .map(|(path, _)| path.clone())
            .collect::<Vec<_>>(),
        cwd.ancestors()
            .map(|p| p.join("verslot.toml"))
            .collect::<Vec<_>>()
    );
    let (_, shadowed) = all
        .chain
        .iter()
        .find(|(path, _)| *path == workspace.file())
        .unwrap();
    assert_eq!(
        shadowed
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .declaration(Tool::Node),
        Ok(Some("node@24".parse().unwrap()))
    );
}

#[test]
fn inspection_retains_shadowed_errors_and_blocks_only_unresolved_tools() {
    let dir = TestDirectory::new();
    let cwd = dir.0.join("child");
    fs::create_dir(&cwd).unwrap();
    fs::write(cwd.join("verslot.toml"), "tools.node='22'").unwrap();
    fs::write(dir.file(), "tools = false").unwrap();
    let found = Discovery::find(&cwd, &Tool::ALL, Lookup::Inspect);
    assert!(found.chain[1].1.is_err());
    assert!(found.nearest[&Tool::Node].1.is_ok());
    for tool in [Tool::Pnpm, Tool::Yarn] {
        let (path, result) = &found.nearest[&tool];
        assert_eq!(path, &dir.file());
        assert!(result.as_ref().unwrap_err().contains("table"));
    }
    fs::write(dir.file(), "tools.node=false").unwrap();
    let found = Discovery::find(&cwd, &[Tool::Node], Lookup::Inspect);
    assert!(found.nearest[&Tool::Node].1.is_ok());
    let parent = found.chain[1].1.as_ref().unwrap().as_ref().unwrap();
    assert!(parent.declaration(Tool::Node).is_err());
}
