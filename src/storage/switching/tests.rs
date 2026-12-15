use super::*;
use crate::distribution::NodeDistribution;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;

struct Fixture {
    base: PathBuf,
    storage: Storage,
}

#[test]
fn yarn_readback_failure_restores_only_yarn_selection() {
    let fixture = Fixture::new();
    fixture.install("22.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    let root = fixture.storage.root();
    let first: Target = "yarn@1.22.22".parse().unwrap();
    let second: Target = "yarn@4.9.2".parse().unwrap();
    fs::create_dir_all(root.join("installs/yarn")).unwrap();
    for target in [first, second] {
        let archive = root.join(format!("fixture-{}.tgz", target.version));
        fs::write(
            &archive,
            crate::tools::yarn::tests::archive_fixture(target.version),
        )
        .unwrap();
        crate::tools::yarn::extract_archive(
            root,
            &archive,
            &root.join("installs/yarn").join(target.version.to_string()),
            target.version,
            &"a".repeat(128),
        )
        .unwrap();
    }
    fixture.storage.select(&first).unwrap();
    let mut inherited_lock = None;
    let error = fixture
        .storage
        .select_requested_unix(&VersionRequest::from(second), |step, lock| {
            if step == SwitchStep::ReadBack {
                // Model a child that still holds the descriptor when rollback returns.
                inherited_lock = Some(lock.try_clone()?);
                Err(io::Error::other("injected Yarn read-back failure"))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
    assert!(error.to_string().contains("previous selection restored"));
    assert_eq!(
        fixture.storage.read_selected(Tool::Yarn).unwrap(),
        Some(first.version)
    );
    fixture.selected(Some("22.0.0"));
    drop(inherited_lock.expect("read-back checkpoint must duplicate the lock"));
    for name in [".yarn-next", ".yarn-previous"] {
        assert!(fs::symlink_metadata(root.join("current").join(name)).is_err());
    }
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir().join(format!(
            "verslot Unix 切换 {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&base).unwrap();
        let base = fs::canonicalize(base).unwrap();
        let storage = Storage::from_source(Some(base.as_os_str())).unwrap();
        Self { base, storage }
    }

    fn target(version: &str) -> Target {
        format!("node@{version}").parse().unwrap()
    }

    fn install(&self, version: &str) -> PathBuf {
        let target = Self::target(version);
        let directory = self.storage.root().join("installs/node").join(version);
        fs::create_dir_all(directory.join("bin")).unwrap();
        fs::write(directory.join("bin/node"), version).unwrap();
        fs::set_permissions(
            directory.join("bin/node"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        let distribution = NodeDistribution::for_current_build(target.version).unwrap();
        fs::write(
            directory.join(".verslot-install"),
            format!(
                "verslot-install-v1\n{target}\n{}\n{}\n",
                distribution.archive_filename,
                "a".repeat(64)
            ),
        )
        .unwrap();
        directory
    }

    fn current(&self) -> PathBuf {
        self.storage.root().join("current/node")
    }

    fn sibling(&self, name: &str) -> PathBuf {
        self.storage.root().join("current").join(name)
    }

    fn selected(&self, expected: Option<&str>) {
        assert_eq!(
            self.storage.read_selected(Tool::Node).unwrap(),
            expected.map(|version| Self::target(version).version)
        );
    }

    fn no_residue(&self) {
        for name in [".node-next", ".node-previous"] {
            assert_eq!(
                fs::symlink_metadata(self.sibling(name)).unwrap_err().kind(),
                io::ErrorKind::NotFound
            );
        }
    }

    fn unchanged_installations(&self) {
        for version in ["22.0.0", "24.0.0"] {
            let target = Self::target(version);
            validate_installation(self.storage.root(), &target).unwrap();
            assert_eq!(
                fs::read(
                    self.storage
                        .root()
                        .join("installs/node")
                        .join(version)
                        .join("bin/node")
                )
                .unwrap(),
                version.as_bytes()
            );
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let temporary = fs::canonicalize(std::env::temp_dir()).unwrap();
        if self.base.parent() == Some(temporary.as_path())
            && fs::canonicalize(&self.base).ok().as_ref() == Some(&self.base)
        {
            let _ = fs::remove_dir_all(&self.base);
        }
    }
}

#[test]
fn first_selection_switch_and_same_version_preserve_installations() {
    let fixture = Fixture::new();
    let first = fixture.install("22.0.0");
    let second = fixture.install("24.0.0");
    assert!(fixture.storage.select(&Fixture::target("22.0.0")).unwrap());
    assert_eq!(fs::read_link(fixture.current()).unwrap(), first);
    fixture.selected(Some("22.0.0"));
    assert!(fixture.storage.select(&Fixture::target("24.0.0")).unwrap());
    assert_eq!(fs::read_link(fixture.current()).unwrap(), second);
    let inode = fs::symlink_metadata(fixture.current()).unwrap().ino();
    assert!(!fixture.storage.select(&Fixture::target("24.0.0")).unwrap());
    assert_eq!(
        fs::symlink_metadata(fixture.current()).unwrap().ino(),
        inode
    );
    fixture.selected(Some("24.0.0"));
    fixture.no_residue();
    fixture.unchanged_installations();
}

#[test]
fn relative_selection_is_untouched_on_noop_and_supported_on_switch() {
    let fixture = Fixture::new();
    fixture.install("22.0.0");
    fixture.install("24.0.0");
    fs::create_dir(fixture.storage.root().join("current")).unwrap();
    std::os::unix::fs::symlink("../installs/node/22.0.0", fixture.current()).unwrap();
    let inode = fs::symlink_metadata(fixture.current()).unwrap().ino();
    assert!(!fixture.storage.select(&Fixture::target("22.0.0")).unwrap());
    assert_eq!(
        fs::symlink_metadata(fixture.current()).unwrap().ino(),
        inode
    );
    assert_eq!(
        fs::read_link(fixture.current()).unwrap(),
        Path::new("../installs/node/22.0.0")
    );
    assert!(fixture.storage.select(&Fixture::target("24.0.0")).unwrap());
    fixture.selected(Some("24.0.0"));
    fixture.no_residue();
}

#[test]
fn missing_or_incomplete_targets_and_invalid_old_state_fail_before_preparation() {
    let fixture = Fixture::new();
    assert_eq!(
        fixture
            .storage
            .select(&Fixture::target("22.0.0"))
            .unwrap_err()
            .to_string(),
        "not installed: node@22.0.0"
    );
    assert!(!fixture.storage.root().exists());
    let first = fixture.install("22.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    assert_eq!(
        fixture
            .storage
            .select(&Fixture::target("24.0.0"))
            .unwrap_err()
            .to_string(),
        "not installed: node@24.0.0"
    );
    fixture.selected(Some("22.0.0"));
    let second = fixture.install("24.0.0");
    fs::remove_file(second.join(".verslot-install")).unwrap();
    assert!(fixture.storage.select(&Fixture::target("24.0.0")).is_err());
    fixture.selected(Some("22.0.0"));
    fs::remove_file(first.join(".verslot-install")).unwrap();
    assert!(
        fixture
            .storage
            .select(&Fixture::target("26.0.0"))
            .unwrap_err()
            .to_string()
            .contains("current installation is not complete")
    );
    assert_eq!(fs::read_link(fixture.current()).unwrap(), first);
    fixture.no_residue();
}

#[test]
fn preparation_and_publish_failures_keep_the_old_link_and_clean_owned_links() {
    for failed_step in [
        SwitchStep::Candidate,
        SwitchStep::Backup,
        SwitchStep::Publish,
    ] {
        let fixture = Fixture::new();
        fixture.install("22.0.0");
        fixture.install("24.0.0");
        fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
        let inode = fs::symlink_metadata(fixture.current()).unwrap().ino();
        let error = fixture
            .storage
            .select_unix(&Fixture::target("24.0.0"), |step| {
                assert!(acquire_lock(fixture.storage.root()).is_err());
                if step == SwitchStep::Publish && failed_step == SwitchStep::Publish {
                    crate::storage::selection_tests::assert_other_processes_are_busy(&fixture.base);
                }
                if step == failed_step {
                    Err(io::Error::other(format!("injected {step:?}")))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("injected {failed_step:?}"))
        );
        assert_eq!(
            fs::symlink_metadata(fixture.current()).unwrap().ino(),
            inode
        );
        fixture.selected(Some("22.0.0"));
        fixture.no_residue();
        fixture.unchanged_installations();
    }
}

#[test]
fn native_exclusive_link_creation_preserves_conflicting_entries() {
    for (step, name) in [
        (SwitchStep::Candidate, ".node-next"),
        (SwitchStep::Backup, ".node-previous"),
    ] {
        let fixture = Fixture::new();
        fixture.install("22.0.0");
        fixture.install("24.0.0");
        fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
        let error = fixture
            .storage
            .select_unix(&Fixture::target("24.0.0"), |observed| {
                if observed == step {
                    fs::write(fixture.sibling(name), b"unexpected").unwrap();
                }
                Ok(())
            })
            .unwrap_err()
            .to_string();
        assert!(error.contains("create symbolic link"));
        assert_eq!(fs::read(fixture.sibling(name)).unwrap(), b"unexpected");
        assert_eq!(
            fixture.storage.read_current(Tool::Node).unwrap(),
            Some(Fixture::target("22.0.0").version)
        );
        fixture.unchanged_installations();
    }
}

#[test]
fn readback_failure_restores_previous_selection_or_absence() {
    for old in [None, Some("22.0.0")] {
        let fixture = Fixture::new();
        fixture.install("22.0.0");
        fixture.install("24.0.0");
        if let Some(version) = old {
            fixture.storage.select(&Fixture::target(version)).unwrap();
        }
        let error = fixture
            .storage
            .select_unix(&Fixture::target("24.0.0"), |step| {
                if step == SwitchStep::ReadBack {
                    Err(io::Error::other("injected read-back failure"))
                } else {
                    Ok(())
                }
            })
            .unwrap_err()
            .to_string();
        assert!(error.contains("injected read-back failure"));
        assert!(error.contains("previous selection restored"));
        fixture.selected(old);
        fixture.no_residue();
        fixture.unchanged_installations();
    }
}

#[test]
fn actual_readback_validation_failure_rolls_back_without_repairing_installation() {
    let fixture = Fixture::new();
    fixture.install("22.0.0");
    let second = fixture.install("24.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    let error = fixture
        .storage
        .select_unix(&Fixture::target("24.0.0"), |step| {
            if step == SwitchStep::ReadBack {
                fs::remove_file(second.join(".verslot-install")).unwrap();
            }
            Ok(())
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("previous selection restored"));
    fixture.selected(Some("22.0.0"));
    fixture.no_residue();
    assert!(!second.join(".verslot-install").exists());
    assert_eq!(fs::read(second.join("bin/node")).unwrap(), b"24.0.0");
}

#[test]
fn rollback_failure_reports_observed_state_and_keeps_backup() {
    let fixture = Fixture::new();
    fixture.install("22.0.0");
    let second = fixture.install("24.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    let error = fixture
        .storage
        .select_unix(&Fixture::target("24.0.0"), |step| match step {
            SwitchStep::ReadBack => Err(io::Error::other("injected read-back failure")),
            SwitchStep::Rollback => Err(io::Error::other("injected rollback failure")),
            _ => Ok(()),
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("injected read-back failure"));
    assert!(error.contains("injected rollback failure"));
    assert!(error.contains("current state: node@24.0.0"));
    assert!(error.contains(&fixture.sibling(".node-previous").display().to_string()));
    assert_eq!(fs::read_link(fixture.current()).unwrap(), second);
    assert!(
        fs::symlink_metadata(fixture.sibling(".node-previous"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(fixture.storage.read_selected(Tool::Node).is_err());
    fixture.unchanged_installations();
}

#[test]
fn postcommit_cleanup_failure_keeps_new_selection_and_reports_residue() {
    let fixture = Fixture::new();
    fixture.install("22.0.0");
    fixture.install("24.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    let error = fixture
        .storage
        .select_unix(&Fixture::target("24.0.0"), |step| {
            if step == SwitchStep::CleanupBackup {
                Err(io::Error::other("injected cleanup failure"))
            } else {
                Ok(())
            }
        })
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("switch completed but cleanup failed"));
    assert!(error.contains(&fixture.sibling(".node-previous").display().to_string()));
    assert_eq!(
        fixture.storage.read_current(Tool::Node).unwrap(),
        Some(Fixture::target("24.0.0").version)
    );
    assert!(fs::symlink_metadata(fixture.sibling(".node-previous")).is_ok());
    fixture.unchanged_installations();
}

#[test]
fn first_selection_rollback_failure_reports_retained_current_without_a_backup() {
    let fixture = Fixture::new();
    fixture.install("22.0.0");
    fixture.install("24.0.0");
    let error = fixture
        .storage
        .select_unix(&Fixture::target("24.0.0"), |step| match step {
            SwitchStep::ReadBack => Err(io::Error::other("injected read-back failure")),
            SwitchStep::Rollback => Err(io::Error::other("injected rollback failure")),
            _ => Ok(()),
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("injected read-back failure"));
    assert!(error.contains("injected rollback failure"));
    assert!(error.contains("current state: node@24.0.0"));
    assert!(error.contains(&fixture.current().display().to_string()));
    assert!(!error.contains(".node-previous"));
    fixture.selected(Some("24.0.0"));
    fixture.no_residue();
    fixture.unchanged_installations();
}

#[test]
fn preparation_cleanup_failure_reports_both_errors_and_retains_owned_candidate() {
    let fixture = Fixture::new();
    fixture.install("22.0.0");
    fixture.install("24.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    let error = fixture
        .storage
        .select_unix(&Fixture::target("24.0.0"), |step| match step {
            SwitchStep::Backup => Err(io::Error::other("injected backup failure")),
            SwitchStep::CleanupCandidate => Err(io::Error::other("injected cleanup failure")),
            _ => Ok(()),
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("injected backup failure"));
    assert!(error.contains("injected cleanup failure"));
    assert!(error.contains(&fixture.sibling(".node-next").display().to_string()));
    assert_eq!(
        fixture.storage.read_current(Tool::Node).unwrap(),
        Some(Fixture::target("22.0.0").version)
    );
    assert!(fs::symlink_metadata(fixture.sibling(".node-next")).is_ok());
    fixture.unchanged_installations();
}

#[test]
fn unexpected_current_replacement_is_preserved_during_publish_and_rollback() {
    for attack_step in [SwitchStep::Publish, SwitchStep::ReadBack] {
        let fixture = Fixture::new();
        fixture.install("22.0.0");
        fixture.install("24.0.0");
        fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
        let outside = fixture.base.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("sentinel"), b"preserved").unwrap();
        let error = fixture
            .storage
            .select_unix(&Fixture::target("24.0.0"), |step| {
                if step == attack_step {
                    let replacement = fixture.sibling("replacement");
                    std::os::unix::fs::symlink(&outside, &replacement).unwrap();
                    fs::rename(replacement, fixture.current()).unwrap();
                }
                Ok(())
            })
            .unwrap_err()
            .to_string();
        assert!(error.contains("link changed"));
        assert_eq!(fs::read_link(fixture.current()).unwrap(), outside);
        assert_eq!(fs::read(outside.join("sentinel")).unwrap(), b"preserved");
        if attack_step == SwitchStep::ReadBack {
            assert!(error.contains("rollback failed"));
            assert!(error.contains("current state: unavailable"));
            assert!(fs::symlink_metadata(fixture.sibling(".node-previous")).is_ok());
        } else {
            fixture.no_residue();
        }
        fixture.unchanged_installations();
    }
}

#[test]
fn cleanup_rejects_replacement_even_when_it_has_the_same_destination() {
    let fixture = Fixture::new();
    let first = fixture.install("22.0.0");
    fixture.install("24.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    let error = fixture
        .storage
        .select_unix(&Fixture::target("24.0.0"), |step| {
            if step == SwitchStep::CleanupBackup {
                let replacement = fixture.sibling("replacement");
                std::os::unix::fs::symlink(&first, &replacement).unwrap();
                fs::rename(replacement, fixture.sibling(".node-previous")).unwrap();
            }
            Ok(())
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("switch completed but cleanup failed"));
    assert!(error.contains("link changed"));
    assert_eq!(
        fs::read_link(fixture.sibling(".node-previous")).unwrap(),
        first
    );
    assert_eq!(
        fixture.storage.read_current(Tool::Node).unwrap(),
        Some(Fixture::target("24.0.0").version)
    );
    fixture.unchanged_installations();
}

#[test]
fn native_atomic_replacement_exposes_only_old_or_new_link() {
    let fixture = Fixture::new();
    let first = fixture.install("22.0.0");
    let second = fixture.install("24.0.0");
    fs::create_dir(fixture.storage.root().join("current")).unwrap();
    std::os::unix::fs::symlink(&first, fixture.current()).unwrap();
    let finished = AtomicBool::new(false);
    let (start_observing, observation_started) = mpsc::channel();
    let (old_observed, old_observation) = mpsc::channel();
    let (new_observed, new_observation) = mpsc::channel();
    std::thread::scope(|scope| {
        let current = fixture.current();
        let observed_first = first.clone();
        let observed_second = second.clone();
        let finished = &finished;
        let observer = scope.spawn(move || -> io::Result<usize> {
            if observation_started.recv().is_err() {
                return Ok(0);
            }
            let mut reads = 1;
            let destination = fs::canonicalize(&current)?;
            if destination != observed_first && destination != observed_second {
                return Err(io::Error::other("observed an unexpected selection"));
            }
            old_observed.send(destination).map_err(io::Error::other)?;
            let mut reported_new = false;
            while !finished.load(Ordering::Acquire) {
                let destination = fs::canonicalize(&current)?;
                if destination != observed_first && destination != observed_second {
                    return Err(io::Error::other("observed an unexpected selection"));
                }
                if destination == observed_second && !reported_new {
                    new_observed.send(()).map_err(io::Error::other)?;
                    reported_new = true;
                }
                reads += 1;
            }
            Ok(reads)
        });
        let result = fixture
            .storage
            .select_unix(&Fixture::target("24.0.0"), |step| {
                if step == SwitchStep::Publish {
                    start_observing.send(()).map_err(io::Error::other)?;
                    if old_observation.recv().map_err(io::Error::other)? != first {
                        return Err(io::Error::other("observer did not see the old selection"));
                    }
                } else if step == SwitchStep::ReadBack {
                    new_observation.recv().map_err(io::Error::other)?;
                }
                Ok(())
            });
        finished.store(true, Ordering::Release);
        drop(start_observing);
        let observer_result = observer.join();
        result.unwrap();
        assert!(observer_result.unwrap().unwrap() > 1);
    });
    fixture.no_residue();
    fixture.unchanged_installations();
}

#[test]
fn native_permission_failure_preserves_old_selection_when_enforced() {
    let fixture = Fixture::new();
    let first = fixture.install("22.0.0");
    fixture.install("24.0.0");
    fixture.storage.select(&Fixture::target("22.0.0")).unwrap();
    let directory = fixture.storage.root().join("current");
    let result = fixture
        .storage
        .select_unix(&Fixture::target("24.0.0"), |step| {
            if step == SwitchStep::Publish {
                fs::set_permissions(&directory, fs::Permissions::from_mode(0o555)).unwrap();
            }
            Ok(())
        });
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
    // Privileged runners may rename despite directory permission bits.
    if let Err(error) = result {
        assert!(error.to_string().contains("publish selection"));
        assert_eq!(fs::read_link(fixture.current()).unwrap(), first);
    }
    fixture.unchanged_installations();
}
