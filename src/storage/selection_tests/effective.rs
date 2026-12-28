use super::*;
use crate::storage::effective::Selection;

impl Fixture {
    fn node_request(&self, request: &str) -> io::Result<Option<Version>> {
        let path = self.base.join("verslot.toml");
        fs::write(&path, format!("tools.node='{request}'")).unwrap();
        let mut selections = self
            .storage
            .effective_selections(&self.base, &[Tool::Node])?;
        assert_eq!(selections.len(), 1);
        let Selection::Project {
            path: source,
            request: original,
            version,
        } = selections.remove(&Tool::Node).unwrap()
        else {
            panic!("expected project selection")
        };
        assert_eq!(path, source);
        assert_eq!(original.to_string(), format!("node@{request}"));
        version
    }
}

#[test]
fn dynamic_requests_recheck_every_matching_installation() {
    let fixture = Fixture::new();
    fixture.install_node("24.1.2");
    drop(acquire_lock(fixture.storage.root()).unwrap());
    let selected = |request| fixture.node_request(request).unwrap().unwrap().to_string();
    assert_eq!(selected("latest"), "24.1.2");
    assert_eq!(selected("24.1"), "24.1.2");
    let newer = fixture.install_node("24.1.10");
    let newest = fixture.install_node("24.10.0");
    assert_eq!(selected("24.1"), "24.1.10");
    assert_eq!(selected("24"), "24.10.0");
    assert_eq!(selected("latest"), "24.10.0");
    assert_eq!(selected("24.1.2"), "24.1.2");
    fs::remove_dir_all(newest).unwrap();
    fs::remove_dir_all(newer).unwrap();
    assert_eq!(selected("latest"), "24.1.2");
    assert_eq!(selected("24.1"), "24.1.2");
    assert_eq!(fixture.node_request("24.1.10").unwrap(), None);

    let broken = fixture.install_node("24.1.0");
    fs::remove_file(broken.join(".verslot-install")).unwrap();
    for request in ["24.1.0", "24.1", "24", "latest"] {
        assert!(
            fixture
                .node_request(request)
                .unwrap_err()
                .to_string()
                .contains("node@24.1.0")
        );
    }
    assert_eq!(selected("24.1.2"), "24.1.2");
}

#[test]
fn only_undeclared_tools_consult_their_global_link() {
    let fixture = Fixture::new();
    let directory = fixture.installation();
    fixture.select(&directory);
    drop(acquire_lock(fixture.storage.root()).unwrap());
    let path = fixture.base.join("verslot.toml");
    fs::write(&path, "[tools]\npnpm=false\nyarn='4'").unwrap();
    let result = fixture
        .storage
        .effective_selections(&fixture.base, &Tool::ALL)
        .unwrap();
    assert!(
        matches!(result[&Tool::Node], Selection::Global(Ok(Some(v))) if v.to_string()=="22.0.0")
    );
    assert!(
        matches!(&result[&Tool::Pnpm], Selection::Invalid {path: source, error} if *source == path && error.contains("string"))
    );
    assert!(matches!(
        result[&Tool::Yarn],
        Selection::Project {
            version: Ok(None),
            ..
        }
    ));
    assert_eq!(fixture.node_request("24").unwrap(), None);
    fs::write(&path, "tools.node=24").unwrap();
    let result = fixture
        .storage
        .effective_selections(&fixture.base, &[Tool::Node])
        .unwrap();
    assert!(matches!(result[&Tool::Node], Selection::Invalid { .. }));

    fixture.install_node("24.0.0");
    fs::remove_dir_all(directory).unwrap();
    assert!(fixture.storage.read_selected(Tool::Node).is_err());
    assert_eq!(fixture.node_request("24").unwrap().unwrap().major, 24);
}

#[test]
fn project_queries_preserve_storage_guards_and_create_nothing() {
    let fixture = Fixture::new();
    assert_eq!(fixture.node_request("latest").unwrap(), None);
    let root = fixture.storage.root();
    assert!(!root.exists());
    fixture.installation();
    assert!(fixture.node_request("22").is_err());
    assert!(!root.join(".mutation.lock").exists());
    let writer = acquire_lock(root).unwrap();
    assert!(
        fixture
            .node_request("22")
            .unwrap_err()
            .to_string()
            .contains("busy")
    );
    drop(writer);
    let reader = acquire_read_lock(root).unwrap().unwrap();
    assert!(fixture.node_request("22").unwrap().is_some());
    drop(reader);
    fs::create_dir(root.join("current")).unwrap();
    let residue = root.join("current/.yarn-next");
    fs::write(&residue, "keep").unwrap();
    assert!(
        fixture
            .node_request("22")
            .unwrap_err()
            .to_string()
            .contains("unfinished switch")
    );
    assert_eq!(fs::read_to_string(residue).unwrap(), "keep");
}

#[test]
fn linked_installation_directory_cannot_escape_storage() {
    let fixture = Fixture::new();
    let root = fixture.storage.root();
    fs::create_dir_all(root.join("installs")).unwrap();
    drop(acquire_lock(root).unwrap());
    create_link(&fixture.base, &root.join("installs/node"));
    assert!(fixture.node_request("latest").is_err());
}

#[test]
fn corrupt_match_and_ancestor_failure_do_not_hide_nearer_results() {
    let fixture = Fixture::new();
    let root = fixture.storage.root();
    fixture.installation();
    fs::create_dir_all(root.join("installs/pnpm/11.0.0")).unwrap();
    drop(acquire_lock(root).unwrap());
    let child = fixture.base.join("child");
    fs::create_dir(&child).unwrap();
    fs::write(child.join("verslot.toml"), "[tools]\nnode='22'\npnpm='11'").unwrap();
    let parent = fixture.base.join("verslot.toml");
    fs::write(&parent, "[tools").unwrap();
    let result = fixture
        .storage
        .effective_selections(&child, &Tool::ALL)
        .unwrap();
    assert!(matches!(
        result[&Tool::Node],
        Selection::Project {
            version: Ok(Some(_)),
            ..
        }
    ));
    assert!(
        matches!(&result[&Tool::Pnpm], Selection::Project {version: Err(error), ..} if error.to_string().contains("pnpm@11.0.0"))
    );
    assert!(matches!(&result[&Tool::Yarn], Selection::Invalid {path, ..} if path == &parent));
}
