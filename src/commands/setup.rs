use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::commands::CleanupWarning;
use crate::installation::{real_directory, regular_file};
use crate::inventory::read_installations;
use crate::shim::{COMMANDS, executable_name, is_command_file};
use crate::storage::Storage;
use crate::storage::mutation::{
    acquire_exclusive_lock, allocate_operation, create_directory, remove_operation,
};
use crate::target::Tool;
use crate::terminal::output::format_path_for_display as display_path;

const RECEIPT: &str = ".verslot-shims";
const LEGACY_RECEIPT_VERSION: &str = "verslot-shims-v1";
const RECEIPT_VERSION: &str = "verslot-shims-v2";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PathStatus {
    #[cfg(any(unix, test))]
    Manual,
    Updated,
    Unchanged,
}

#[cfg(windows)]
mod windows_path;

#[cfg(any(unix, test))]
mod shell_path;

pub(crate) fn configure_path(_directory: &Path, skip: bool) -> io::Result<PathStatus> {
    if skip {
        return Ok(PathStatus::Unchanged);
    }
    #[cfg(windows)]
    {
        Ok(if windows_path::prepend(_directory)? {
            PathStatus::Updated
        } else {
            PathStatus::Unchanged
        })
    }

    #[cfg(unix)]
    shell_path::configure(
        &PathBuf::from(std::env::var_os("HOME").ok_or_else(|| io::Error::other("missing HOME"))?),
        std::env::var_os("SHELL").as_deref().map(Path::new),
        std::env::var_os("ZDOTDIR").as_deref().map(Path::new),
    )
}

#[derive(Debug)]
pub(crate) struct SetupOutcome {
    pub(crate) directory: PathBuf,
    pub(crate) warnings: Vec<CleanupWarning>,
}

pub(crate) fn setup(no_downgrade: bool) -> io::Result<SetupOutcome> {
    let storage = Storage::from_env()?;
    let source = fs::canonicalize(std::env::current_exe()?)?;
    setup_at(storage.root(), &source, no_downgrade, |source, shim| {
        fs::hard_link(source, shim)
    })
    .map_err(|error| {
        if windows_file_access_blocked(&error) {
            io::Error::new(
                error.kind(),
                format!("{error}; check permissions, close related processes and retry"),
            )
        } else {
            error
        }
    })
}

fn setup_at(
    root: &Path,
    source: &Path,
    no_downgrade: bool,
    create_hard_link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<SetupOutcome> {
    fs::create_dir_all(root)?;
    let root = fs::canonicalize(root)?;
    let _lock = acquire_exclusive_lock(&root)?;
    // Check under the same lock as publication so bootstrap cannot undo a self-update.
    if no_downgrade && retain_installed_version(&root)? {
        return Ok(SetupOutcome {
            directory: root.join("shims"),
            warnings: Vec::new(),
        });
    }
    refresh_shims(&root, source, create_hard_link)
}

fn retain_installed_version(root: &Path) -> io::Result<bool> {
    let directory = root.join("shims");
    match fs::symlink_metadata(&directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    validate_owned_directory(root, &directory, false)?;
    let mut command = Command::new(directory.join(executable_name("verslot")));
    command.arg("--version").env("NO_COLOR", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The PowerShell bootstrap has no console of its own.
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let output = command.output()?;
    let version = std::str::from_utf8(&output.stdout)
        .ok()
        .and_then(|text| text.trim().strip_prefix("verslot "))
        .filter(|_| output.status.success())
        .ok_or_else(|| {
            io::Error::other("cannot read the owned Verslot version; preserved installation")
        })?;
    let installed =
        crate::commands::self_update::release::version_parts(version).map_err(io::Error::other)?;
    let candidate = crate::commands::self_update::release::version_parts(env!("CARGO_PKG_VERSION"))
        .map_err(io::Error::other)?;
    Ok(installed >= candidate)
}

// The self updater keeps the mutation lock across ownership validation and publication.
pub(crate) fn setup_locked(root: &Path, source: &Path) -> io::Result<SetupOutcome> {
    refresh_shims(root, source, |source, shim| fs::hard_link(source, shim))
}

pub(crate) fn setup_tool_locked(
    root: &Path,
    source: &Path,
    tool: Tool,
) -> io::Result<SetupOutcome> {
    let directory = root.join("shims");
    let previous = match fs::symlink_metadata(&directory) {
        Ok(_) => Some(validate_owned_directory(root, &directory, false)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let names: Vec<_> = COMMANDS
        .into_iter()
        .map(|(name, owner)| (executable_name(name), owner))
        .filter(|(name, owner)| {
            owner.is_none_or(|owner| owner == tool)
                || previous
                    .as_deref()
                    .is_some_and(|receipt| receipt.lines().skip(2).any(|entry| entry == name))
        })
        .map(|(name, _)| name)
        .collect();
    if previous.as_deref().is_some_and(|receipt| {
        names
            .iter()
            .all(|name| receipt.lines().skip(2).any(|entry| entry == name))
    }) {
        return Ok(SetupOutcome {
            directory,
            warnings: Vec::new(),
        });
    }
    refresh_named_shims(root, source, &names, |source, shim| {
        fs::hard_link(source, shim)
    })
}

fn refresh_shims(
    root: &Path,
    source: &Path,
    create_hard_link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<SetupOutcome> {
    let installed = read_installations(root).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "read installations at {}: {error}",
                root.join("installs").display()
            ),
        )
    })?;
    let names: Vec<_> = COMMANDS
        .into_iter()
        .filter(|&(_, tool)| {
            tool.is_none_or(|tool| installed.iter().any(|target| target.tool == tool))
        })
        .map(|(name, _)| executable_name(name))
        .collect();
    refresh_named_shims(root, source, &names, create_hard_link)
}

fn refresh_named_shims(
    root: &Path,
    source: &Path,
    names: &[String],
    create_hard_link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<SetupOutcome> {
    let update_cleanup = crate::commands::self_update::cleanup_pending(root)?;
    let directory = root.join("shims");
    let backup = root.join(".shims-previous");
    let backup_exists = match fs::symlink_metadata(&backup) {
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    let previous = match fs::symlink_metadata(&directory) {
        Ok(_) => validate_owned_directory(root, &directory, false).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !backup_exists => Ok(None),
        Err(error) => Err(error),
    }
    .map_err(|error| {
        if backup_exists {
            io::Error::other(format!(
                "unfinished setup. Previous shims preserved at {} ({error})",
                display_path(&backup)
            ))
        } else {
            error
        }
    })?;
    let digest = file_digest(source)?;
    let receipt = format!("{RECEIPT_VERSION}\n{digest}\n{}\n", names.join("\n"));
    // A committed update may retain a Windows executable until its process exits.
    let cleanup_warning = if backup_exists {
        cleanup_previous_shims(root, &backup)
            .map_err(|error| setup_path_error("cannot clean previous shims", &backup, error))?
    } else {
        None
    };
    if previous.as_deref() == Some(receipt.as_str()) {
        return Ok(SetupOutcome {
            directory,
            warnings: cleanup_warning.into_iter().chain(update_cleanup).collect(),
        });
    }
    if let Some(warning) = cleanup_warning {
        return Err(io::Error::other(format!(
            "refresh blocked by pending cleanup. Current shims remain at {}.\n{warning}",
            display_path(&directory)
        )));
    }
    let operation = allocate_operation(root)?;
    let candidate = operation.join("shims");
    let result = (|| {
        create_directory(root, &candidate)?;
        let executable = candidate.join(&names[0]);
        let link_or_copy = |from: &Path, to: &Path| match create_hard_link(from, to) {
            Err(error) if hard_link_unavailable(&error) => copy_shim(from, to),
            result => result,
        };
        // Windows cannot delete the last link to a running executable. Keep
        // one in the new generation only when refreshing our installed shim.
        if cfg!(windows) && previous.is_some() && source == directory.join(&names[0]) {
            link_or_copy(source, &executable)?;
        } else {
            copy_shim(source, &executable)?;
        }
        for name in &names[1..] {
            link_or_copy(&executable, &candidate.join(name))?;
        }
        let mut marker = File::create_new(candidate.join(RECEIPT))?;
        marker.write_all(receipt.as_bytes())?;
        marker.sync_all()?;
        drop(marker);
        validate_owned_directory(root, &candidate, false)?;
        let cleanup_warning =
            publish_shims(root, &candidate, &directory, &backup, previous.is_some())?;
        Ok(SetupOutcome {
            directory,
            warnings: cleanup_warning.into_iter().chain(update_cleanup).collect(),
        })
    })();
    let cleanup = remove_operation(root, &operation);
    match (result, cleanup) {
        (Ok(outcome), Ok(())) => Ok(outcome),
        (Err(error), Ok(())) => Err(error),
        (result, Err(error)) => Err(io::Error::other(format!(
            "{}; setup cleanup failed at {}: {error}",
            result
                .err()
                .map_or_else(|| "shims updated".to_owned(), |error| error.to_string()),
            operation.display()
        ))),
    }
}

fn copy_shim(source: &Path, destination: &Path) -> io::Result<()> {
    let mut input = File::open(source)?;
    let mut output = File::create_new(destination)?;
    io::copy(&mut input, &mut output)?;
    output.set_permissions(input.metadata()?.permissions())?;
    output.sync_all()
}

fn hard_link_unavailable(error: &io::Error) -> bool {
    // Windows can report ERROR_INVALID_FUNCTION or ERROR_NOT_SUPPORTED.
    // Linux uses EPERM for both unsupported filesystems and link policy restrictions.
    error.kind() == io::ErrorKind::Unsupported
        || (cfg!(windows) && matches!(error.raw_os_error(), Some(1 | 50)))
        || (cfg!(target_os = "linux") && error.raw_os_error() == Some(1))
}

fn windows_file_access_blocked(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

fn setup_path_error(operation: &str, path: &Path, error: io::Error) -> io::Error {
    let retry = if windows_file_access_blocked(&error) {
        ". Check permissions, close related processes and retry."
    } else {
        ""
    };
    io::Error::new(
        error.kind(),
        format!("{operation} at {} ({error}){retry}", display_path(path)),
    )
}

fn publish_shims(
    root: &Path,
    candidate: &Path,
    directory: &Path,
    backup: &Path,
    previous: bool,
) -> io::Result<Option<CleanupWarning>> {
    real_directory(root, root)?;
    if previous {
        validate_owned_directory(root, directory, false)?;
        require_missing(backup)?;
        fs::rename(directory, backup)
            .map_err(|error| setup_path_error("cannot replace shims", directory, error))?;
    }
    let publication = require_missing(directory).and_then(|()| fs::rename(candidate, directory));
    if let Err(error) = publication {
        if previous
            && let Err(rollback) =
                require_missing(directory).and_then(|()| fs::rename(backup, directory))
        {
            return Err(io::Error::other(format!(
                "publish shims failed: {error}; restore failed: {rollback}; previous shims retained at {}",
                backup.display()
            )));
        }
        return Err(setup_path_error("cannot publish shims", directory, error));
    }
    if previous {
        return cleanup_previous_shims(root, backup)
            .map_err(|error| setup_path_error("shims updated but cleanup failed", backup, error));
    }
    Ok(None)
}

fn require_missing(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err(io::Error::other(format!(
            "unexpected entry at {}; preserved entry",
            path.display()
        ))),
    }
}

// Receipts prove which flat files setup may replace or remove. Unknown entries,
// modified executables, symlinks and reparse points are preserved.
pub(crate) fn validate_owned_directory(
    root: &Path,
    directory: &Path,
    allow_missing: bool,
) -> io::Result<String> {
    real_directory(root, directory)?;
    let marker = directory.join(RECEIPT);
    regular_file(root, &marker)?;
    let mut receipt = String::new();
    File::open(marker)?
        .take(4097)
        .read_to_string(&mut receipt)?;
    let lines: Vec<_> = receipt.lines().collect();
    if receipt.len() > 4096
        || lines.len() < 3
        || !matches!(lines[0], LEGACY_RECEIPT_VERSION | RECEIPT_VERSION)
        || lines[1].len() != 64
        || !lines[1].bytes().all(|byte| byte.is_ascii_hexdigit())
        || !lines[2..].contains(&executable_name("verslot").as_str())
        || lines[2..].iter().enumerate().any(|(index, name)| {
            !is_command_file(std::ffi::OsStr::new(name)) || lines[2..2 + index].contains(name)
        })
    {
        return Err(io::Error::other(format!(
            "invalid shim ownership receipt at {}; preserved directory",
            directory.display()
        )));
    }
    for entry in fs::read_dir(directory)? {
        let name = entry?.file_name();
        if name != RECEIPT && !lines[2..].iter().any(|expected| name == *expected) {
            return Err(io::Error::other(format!(
                "unknown entry in {}; preserved directory",
                directory.display()
            )));
        }
    }
    for name in &lines[2..] {
        let path = directory.join(name);
        match regular_file(root, &path) {
            Err(error) if allow_missing && error.kind() == io::ErrorKind::NotFound => continue,
            result => result?,
        };
        if file_digest(&path)? != lines[1] {
            return Err(io::Error::other(format!(
                "modified shim at {}; preserved file",
                path.display()
            )));
        }
    }
    Ok(receipt)
}

pub(super) fn cleanup_previous_shims(
    root: &Path,
    directory: &Path,
) -> io::Result<Option<CleanupWarning>> {
    match fs::symlink_metadata(directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let receipt = validate_owned_directory(root, directory, true)?;
    remove_previous_shims(directory, &receipt)
}

fn remove_previous_shims(directory: &Path, receipt: &str) -> io::Result<Option<CleanupWarning>> {
    // Keep the receipt until every shim is removed so a later setup can retry.
    for name in receipt.lines().skip(2).chain([RECEIPT]) {
        let path = directory.join(name);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound && name != RECEIPT => {}
            Err(error) if windows_file_access_blocked(&error) => {
                return Ok(Some(CleanupWarning::PreviousShim {
                    path: display_path(&path),
                    error: error.to_string(),
                    code: error.raw_os_error(),
                }));
            }
            Err(error) => return Err(error),
        }
    }
    fs::remove_dir(directory)?;
    Ok(None)
}

#[cfg(windows)]
pub(super) fn retry_update_cleanup(
    root: &Path,
    expected: &str,
) -> io::Result<Option<CleanupWarning>> {
    let _lock = acquire_exclusive_lock(root)?;
    let backup = root.join(".shims-previous");
    match fs::symlink_metadata(&backup) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    // Never discard the recovery copy if publication was interrupted or another
    // update replaced this generation while the helper waited.
    crate::commands::self_update::owned_receipt(
        root,
        &fs::canonicalize(std::env::current_exe()?)?,
    )?;
    let receipt = validate_owned_directory(root, &backup, true)?;
    if receipt != expected {
        return Ok(None);
    }
    remove_previous_shims(&backup, &receipt)
}

pub(crate) fn file_digest(path: &Path) -> io::Result<String> {
    let mut input = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            return Ok(digest
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect());
        }
        digest.update(&buffer[..count]);
    }
}

#[cfg(test)]
mod tests;
