use super::{CleanupWarning, CommandOutcome};
use std::fs;
use std::io;
use std::path::Path;

#[cfg(test)]
use crate::distribution::NodeDistribution;
use crate::download::download_verified_archive_with_progress;
use crate::installation::{
    extract_verified_archive, real_directory, validate_installation, validate_staging,
};
use crate::project::{Discovery, Lookup};
use crate::storage::Storage;
use crate::storage::mutation::{
    acquire_lock, allocate_operation, create_directory, remove_operation,
};
use crate::target::{Target, Tool, Version, VersionRequest};
use crate::terminal::progress::Progress;
use crate::tools::node::NodePlatform;
use crate::tools::pnpm;

type InstallOutcome = (CommandOutcome, Vec<CleanupWarning>);

pub(crate) fn project(
    cwd: &Path,
    storage: &Storage,
    mut install_one: impl FnMut(VersionRequest) -> Result<(), String>,
) -> Result<Option<&'static str>, String> {
    let discovery = Discovery::find(cwd, &Tool::ALL, Lookup::Inspect);
    if discovery.nearest.is_empty() {
        let found = discovery
            .chain
            .iter()
            .any(|(_, file)| matches!(file, Ok(Some(_))));
        return Ok(Some(if found {
            "No tools configured.\n"
        } else {
            "No verslot.toml found.\n"
        }));
    }
    let mut requests = Vec::new();
    for (tool, (path, declaration)) in discovery.nearest {
        requests.push(
            declaration.map_err(|error| format!("install: {}: {tool}: {error}", path.display()))?,
        );
    }
    let missing = storage
        .missing_project_requests(&requests)
        .map_err(|error| format!("install: {error}"))?;
    if missing.is_empty() {
        return Ok(Some("All tools are installed.\n"));
    }
    for request in missing {
        install_one(request)?;
    }
    Ok(None)
}

pub(crate) fn install(request: &VersionRequest) -> Result<InstallOutcome, String> {
    let tool = request.tool();
    if tool == Tool::Node {
        NodePlatform::current().map_err(|error| format!("install {request}: {error}"))?;
    }
    let storage = Storage::from_env().map_err(|error| format!("install {request}: {error}"))?;
    install_requested_with_progress(
        storage.root(),
        request,
        &mut Progress::stderr(),
        || {
            if tool == Tool::Pnpm && request.is_latest() {
                pnpm::latest_version().map(|version| vec![version])
            } else {
                crate::remote::available_versions_for(tool)
            }
        },
        |version, archive, progress| match tool {
            Tool::Node => download_verified_archive_with_progress(version, archive, progress),
            Tool::Yarn => crate::tools::yarn::download_archive(version, archive, progress),
            Tool::Pnpm => crate::tools::pnpm::download_archive(version, archive, progress),
        },
        remove_operation,
    )
    .map_err(|error| format!("install {request}: {error}"))
}

fn install_requested_with_progress(
    root: &Path,
    request: &VersionRequest,
    progress: &mut Progress<'_>,
    fetch_versions: impl FnOnce() -> Result<Vec<Version>, String>,
    download: impl FnOnce(Version, &Path, &mut Progress<'_>) -> Result<String, String>,
    cleanup: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<InstallOutcome, String> {
    let target = if let Some(target) = request.exact() {
        target
    } else {
        if request.tool() == Tool::Pnpm && request.is_below(pnpm::MIN_VERSION) {
            return Err(pnpm::unsupported_version_message());
        }
        let resolved = progress
            .delayed_stage(&format!("Preparing {request}"), fetch_versions)
            .and_then(|versions| {
                versions
                    .into_iter()
                    .map(|version| Target {
                        tool: request.tool(),
                        version,
                    })
                    .filter(|target| request.matches(target))
                    .max_by_key(|target| {
                        let version = target.version;
                        (version.major, version.minor, version.patch)
                    })
                    .ok_or_else(|| format!("no remotely available version matches {request}"))
            });
        match resolved {
            Ok(target) => target,
            Err(error) => {
                progress.finish();
                return Err(error);
            }
        }
    };
    install_with_progress(root, &target, progress, download, cleanup)
}

// Keeps real extraction and mutation in the offline download/cleanup test seam.
fn install_with_progress(
    root: &Path,
    target: &Target,
    progress: &mut Progress<'_>,
    download: impl FnOnce(Version, &Path, &mut Progress<'_>) -> Result<String, String>,
    cleanup: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<InstallOutcome, String> {
    let result = install_at(
        root,
        target,
        |root, operation, staging| {
            real_directory(root, operation).map_err(|error| error.to_string())?;
            let archive = operation.join("archive");
            progress.set_target(target);
            let digest = download(target.version, &archive, progress)?;
            progress.complete_download();
            progress.stage("Installing");
            match target.tool {
                Tool::Node => {
                    extract_verified_archive(root, &archive, staging, target.version, &digest)
                }
                Tool::Yarn => crate::tools::yarn::extract_archive(
                    root,
                    &archive,
                    staging,
                    target.version,
                    &digest,
                ),
                Tool::Pnpm => crate::tools::pnpm::extract_archive(
                    root,
                    &archive,
                    staging,
                    target.version,
                    &digest,
                ),
            }
            .map_err(|error| error.to_string())
        },
        cleanup,
    );
    progress.finish();
    result
}

// Private closures provide offline failure fixtures without exposing production URL overrides.
fn install_at(
    root: &Path,
    target: &Target,
    prepare: impl FnOnce(&Path, &Path, &Path) -> Result<(), String>,
    cleanup: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<InstallOutcome, String> {
    match target.tool {
        Tool::Node => {
            NodePlatform::current()?;
        }
        Tool::Yarn => crate::tools::yarn::validate_version(target.version)?,
        Tool::Pnpm => {
            crate::tools::pnpm::Distribution::current(target.version)?;
        }
    }
    fs::create_dir_all(root).map_err(|error| format!("create storage: {error}"))?;
    let root = fs::canonicalize(root).map_err(|error| format!("resolve storage: {error}"))?;
    let _lock = acquire_lock(&root).map_err(|error| error.to_string())?;
    let destination = root
        .join("installs")
        .join(target.tool.to_string())
        .join(target.version.to_string());
    // Create and inspect each mutation ancestor separately; never follow internal links.
    create_directory(&root, &root.join("installs")).map_err(|error| error.to_string())?;
    create_directory(&root, destination.parent().unwrap()).map_err(|error| error.to_string())?;
    match fs::symlink_metadata(&destination) {
        Ok(_) => {
            validate_installation(&root, target).map_err(|error| {
                format!("existing destination is not a complete installation: {error}")
            })?;
            let warnings = create_installed_tool_shims(&root, target)?;
            return Ok((CommandOutcome::AlreadyInstalled(*target), warnings));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("inspect destination: {error}")),
    }
    let operation =
        allocate_operation(&root).map_err(|error| format!("allocate operation: {error}"))?;
    let staging = operation.join("staging");
    let result = (|| {
        prepare(&root, &operation, &staging)?;
        validate_staging(&root, &staging, target)
            .map_err(|error| format!("validate staging: {error}"))?;
        real_directory(&root, &staging).map_err(|error| error.to_string())?;
        real_directory(&root, destination.parent().unwrap()).map_err(|error| error.to_string())?;
        match fs::symlink_metadata(&destination) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(
                    "destination appeared before commit; preserved existing entry".to_owned(),
                );
            }
            Err(error) => return Err(format!("inspect destination before commit: {error}")),
        }
        fs::rename(&staging, &destination).map_err(|error| format!("commit installation: {error}"))
    })();
    let cleanup_result = cleanup(&root, &operation);
    match (result, cleanup_result) {
        (Ok(()), Ok(())) => {
            let warnings = create_installed_tool_shims(&root, target)?;
            Ok((CommandOutcome::Installed(*target), warnings))
        }
        (Ok(()), Err(error)) => Err(format!(
            "installation succeeded but cleanup failed at {}: {error}",
            operation.display()
        )),
        (Err(error), Ok(())) => Err(error),
        (Err(error), Err(cleanup_error)) => Err(format!(
            "{error}; cleanup failed at {}: {cleanup_error}",
            operation.display()
        )),
    }
}

fn create_installed_tool_shims(
    root: &Path,
    target: &Target,
) -> Result<Vec<CleanupWarning>, String> {
    let outcome = std::env::current_exe()
        .and_then(fs::canonicalize)
        .and_then(|source| crate::commands::setup::setup_tool_locked(root, &source, target.tool))
        .map_err(|error| {
            format!(
                "{target} is installed but command shim setup failed: {error}; resolve the conflict and retry `verslot install {target}`"
            )
        })?;
    Ok(outcome.warnings)
}

#[cfg(test)]
mod tests;
