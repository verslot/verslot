use super::*;
use crate::project::tests::TestDirectory;
use crate::storage::mutation::acquire_lock;

fn edit_nearest(
    root: &Path,
    cwd: &Path,
    tool: Tool,
    value: Option<&str>,
) -> io::Result<EditResult> {
    fs::create_dir_all(root)?;
    let lock = acquire_lock(&fs::canonicalize(root)?)?;
    super::edit_nearest(&lock, cwd, tool, value)
}

#[test]
fn removing_last_dotted_key_keeps_following_fields_at_root() {
    let dir = TestDirectory::new();
    fs::write(dir.file(), "tools.node=1\nname='demo'\n").unwrap();
    edit_nearest(&dir.0.join("storage"), &dir.0, Tool::Node, None).unwrap();
    assert_eq!(
        fs::read_to_string(dir.file()).unwrap(),
        "name='demo'\n[tools]\n"
    );
}

#[test]
fn appends_to_existing_table_forms_without_reordering() {
    let dir = TestDirectory::new();
    for (input, expected) in [
        ("tools = {}", "tools = {node = \"0\"}"),
        ("tools={yarn='4'}", "tools={yarn='4', node = \"0\"}"),
        ("tools.yarn='4'", "tools.yarn='4'\ntools.node = \"0\"\n"),
        (
            "[tools] # here\n[extra]",
            "[tools] # here\nnode = \"0\"\n[extra]",
        ),
        (
            "[tools.custom]\nx=1",
            "[tools.custom]\nx=1\n[tools]\nnode = \"0\"\n",
        ),
    ] {
        fs::write(dir.file(), input).unwrap();
        edit_nearest(&dir.0.join("storage"), &dir.0, Tool::Node, Some("0")).unwrap();
        assert_eq!(fs::read_to_string(dir.file()).unwrap(), expected);
    }
}

#[test]
fn missing_file_is_created_only_on_write() {
    let cwd = TestDirectory::new();
    // Bound lookup to the fixture so a developer's home file cannot be edited.
    let run = |value| edit_in(&cwd.0, cwd.0.ancestors().take(1), Tool::Pnpm, value).unwrap();
    assert_eq!(
        run(None),
        EditResult {
            path: None,
            changed: false
        }
    );
    assert!(!cwd.file().exists());
    assert_eq!(
        run(Some("11.2")),
        EditResult {
            path: Some(cwd.file()),
            changed: true
        }
    );
    assert_eq!(fs::read(cwd.file()).unwrap(), b"[tools]\npnpm = \"11.2\"\n");
}

#[test]
fn nearest_file_shadows_only_for_writes_and_removal_never_walks_past_it() {
    let home = TestDirectory::new();
    let root = home.0.join("storage");
    let project = home.0.join("project");
    let cwd = project.join("src");
    fs::create_dir_all(&cwd).unwrap();
    fs::write(home.file(), "[tools]\nnode = '20'\n").unwrap();
    let run = |value| edit_nearest(&root, &cwd, Tool::Node, value).unwrap();
    assert_eq!(run(Some("22")).path, Some(home.file()));
    let nearest = project.join("verslot.toml");
    fs::write(&nearest, "# local\n").unwrap();
    assert_eq!(
        run(None),
        EditResult {
            path: Some(nearest.clone()),
            changed: false
        }
    );
    assert!(run(Some("latest")).changed);
    assert_eq!(
        fs::read_to_string(&nearest).unwrap(),
        "# local\n[tools]\nnode = \"latest\"\n"
    );
    assert!(run(None).changed);
    assert_eq!(fs::read_to_string(nearest).unwrap(), "# local\n[tools]\n");
    assert_eq!(
        fs::read_to_string(home.file()).unwrap(),
        "[tools]\nnode = \"22\"\n"
    );
    assert_eq!(fs::read_dir(cwd).unwrap().count(), 0);
}

#[test]
fn preserves_formatting_order_comments_and_unknown_fields() {
    let dir = TestDirectory::new();
    let root = dir.0.join("storage");
    let input = "# é\r\n[tools] # keep\r\nyarn='4'\r\n# note\r\n 'node'  = [1,\r\n2] # old\r\nother = false\r\n[extra]\r\nx=1";
    fs::write(dir.file(), input).unwrap();
    edit_nearest(&root, &dir.0, Tool::Node, Some("24.1.0")).unwrap();
    let fixed = input.replace("[1,\r\n2]", "\"24.1.0\"");
    assert_eq!(fs::read_to_string(dir.file()).unwrap(), fixed);
    edit_nearest(&root, &dir.0, Tool::Pnpm, Some("11")).unwrap();
    let appended = fixed.replace("[extra]", "pnpm = \"11\"\n[extra]");
    assert_eq!(fs::read_to_string(dir.file()).unwrap(), appended);
    edit_nearest(&root, &dir.0, Tool::Node, None).unwrap();
    assert_eq!(
        fs::read_to_string(dir.file()).unwrap(),
        appended.replace(" 'node'  = \"24.1.0\" ", "")
    );
}

#[test]
fn repairs_and_removes_invalid_declarations_in_valid_table_forms() {
    let dir = TestDirectory::new();
    let root = dir.0.join("storage");
    for input in [
        "tools = { yarn='4', node=1 }",
        "tools = { node=false, yarn='4' }",
        "tools = { node=false, # keep\n yarn='4', }",
        "tools = { node.x=1, node.y=2, yarn='4' }",
        "tools.node='lts'\ntools.yarn='4'",
        "[tools]\nnode.x=1\nyarn='4'\nnode.y=2",
        "[tools.node]\nx=1\n[tools]\nyarn='4'\n[tools.node.more]\nx=2",
        "[[tools.node]]\nx=1\n[[tools.node]]\ny=2\n[tools]\nyarn='4'",
    ] {
        for value in [None, Some("latest")] {
            fs::write(dir.file(), input).unwrap();
            edit_nearest(&root, &dir.0, Tool::Node, value)
                .unwrap_or_else(|e| panic!("{input}: {e}"));
            let result = Project::read(&dir.0).unwrap().unwrap();
            let tools = &result.document.as_table()["tools"];
            assert_eq!(
                tools.get("node").map(|item| item.as_str().unwrap()),
                value,
                "{input}"
            );
            assert_eq!(tools["yarn"].as_str(), Some("4"));
        }
    }
    for input in ["tools.node=1", "[tools.node]\nx=1", "tools = { node=1 }"] {
        fs::write(dir.file(), input).unwrap();
        edit_nearest(&root, &dir.0, Tool::Node, None).unwrap();
        let result = Project::read(&dir.0).unwrap().unwrap();
        assert!(
            result.document.as_table()["tools"]
                .as_table_like()
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn validation_failure_preserves_original_and_leaves_no_temporary_file() {
    let dir = TestDirectory::new();
    let storage = TestDirectory::new();
    for input in [
        "[broken".into(),
        "tools = 3".into(),
        format!("#{}", "a".repeat(65535)),
    ] {
        fs::write(dir.file(), &input).unwrap();
        assert!(edit_nearest(&storage.0, &dir.0, Tool::Node, Some("24")).is_err());
        assert_eq!(fs::read_to_string(dir.file()).unwrap(), input);
    }
    fs::write(dir.file(), "[tools]").unwrap();
    assert!(edit_nearest(&storage.0, &dir.0, Tool::Node, Some("2\"\nx=\"1")).is_err());
    assert_eq!(fs::read_to_string(dir.file()).unwrap(), "[tools]");
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    fs::remove_file(dir.file()).unwrap();
    fs::create_dir(dir.file()).unwrap();
    assert!(edit_nearest(&storage.0, &dir.0, Tool::Node, None).is_err());
    assert!(dir.file().is_dir());
}

#[test]
fn lock_contention_precedes_read_and_retry_uses_fresh_contents() {
    let dir = TestDirectory::new();
    let storage = TestDirectory::new();
    let lock = acquire_lock(&fs::canonicalize(&storage.0).unwrap()).unwrap();
    fs::write(dir.file(), "[").unwrap();
    let run = || edit_nearest(&storage.0, &dir.0, Tool::Node, Some("24"));
    assert!(run().unwrap_err().to_string().contains("storage is busy"));
    fs::write(dir.file(), "[tools]\nyarn='4'\n").unwrap();
    drop(lock);
    run().unwrap();
    assert_eq!(
        fs::read_to_string(dir.file()).unwrap(),
        "[tools]\nyarn='4'\nnode = \"24\"\n"
    );
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn failed_writes_publication_and_collisions_preserve_foreign_entries() {
    let dir = TestDirectory::new();
    let temp = dir.0.join("temp");
    fs::write(dir.file(), "old").unwrap();
    fs::write(&temp, "foreign").unwrap();
    assert_eq!(
        publish(&dir.file(), &temp, |_| panic!())
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_to_string(&temp).unwrap(), "foreign");
    let own = dir.0.join("own");
    assert!(
        publish(&dir.file(), &own, |file| {
            file.write_all(b"partial")?;
            Err(io::Error::other("write failure"))
        })
        .is_err()
    );
    assert!(!own.exists());
    assert_eq!(fs::read_to_string(dir.file()).unwrap(), "old");
    let occupied = dir.0.join("occupied");
    fs::create_dir(&occupied).unwrap();
    assert!(publish(&occupied, &own, |file| file.write_all(b"new")).is_err());
    assert!(!own.exists());
    assert!(occupied.is_dir());
    assert_eq!(fs::read_to_string(temp).unwrap(), "foreign");
}

#[cfg(windows)]
#[test]
fn sharing_violation_blocks_publication_but_not_no_ops() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = TestDirectory::new();
    let storage = TestDirectory::new();
    fs::write(dir.file(), "[tools]\nnode='24'").unwrap();
    let _handle = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(dir.file())
        .unwrap();
    let run = |tool, value| edit_nearest(&storage.0, &dir.0, tool, value);
    assert!(!run(Tool::Node, Some("24")).unwrap().changed);
    assert!(!run(Tool::Yarn, None).unwrap().changed);
    assert!(run(Tool::Node, Some("25")).is_err());
    assert_eq!(
        fs::read_to_string(dir.file()).unwrap(),
        "[tools]\nnode='24'"
    );
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}
