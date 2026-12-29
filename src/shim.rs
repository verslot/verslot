use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

use crate::installation::{real_directory, regular_file};
use crate::storage::Storage;
use crate::storage::effective::Selection;
use crate::target::{Target, Tool, Version};

pub(crate) const COMMANDS: [(&str, Option<Tool>); 7] = [
    ("verslot", None),
    ("node", Some(Tool::Node)),
    ("npm", Some(Tool::Node)),
    ("npx", Some(Tool::Node)),
    ("yarn", Some(Tool::Yarn)),
    ("yarnpkg", Some(Tool::Yarn)),
    ("pnpm", Some(Tool::Pnpm)),
];

pub(crate) fn executable_name(command: &str) -> String {
    if cfg!(windows) {
        format!("{command}.exe")
    } else {
        command.to_owned()
    }
}

pub(crate) fn invoked_command() -> Option<&'static str> {
    // cmd.exe may pass argv[0] without .exe; use the actual copied entry on Windows.
    #[cfg(windows)]
    let argument = std::env::current_exe().ok()?.into_os_string();
    #[cfg(not(windows))]
    let argument = std::env::args_os().next()?;
    let name = Path::new(&argument).file_name()?.to_str()?;
    COMMANDS[1..]
        .iter()
        .map(|&(command, _)| command)
        .find(|command| {
            let expected = executable_name(command);
            if cfg!(windows) {
                name.eq_ignore_ascii_case(&expected)
            } else {
                name == expected
            }
        })
}

pub(crate) fn execute(name: &str) -> io::Result<()> {
    let mut command = selected_command(name)?;
    command.args(std::env::args_os().skip(1));
    execute_process(&mut command)
}

fn selected_version(storage: &Storage, tool: Tool) -> io::Result<Option<Version>> {
    let cwd = std::env::current_dir()?;
    let mut selections = storage.effective_selections(&cwd, &[tool])?;
    match selections
        .remove(&tool)
        .expect("one selection per requested tool")
    {
        Selection::Global(version) => version,
        Selection::Invalid { path, error } => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {error}", path.display()),
        )),
        Selection::Project {
            path,
            request,
            version,
        } => match version {
            Ok(Some(version)) => Ok(Some(version)),
            Ok(None) => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{}: no installed version matches {request}", path.display()),
            )),
            Err(error) => Err(io::Error::new(
                error.kind(),
                format!("{}: {request}: {error}", path.display()),
            )),
        },
    }
}

fn selected_command(name: &str) -> io::Result<Command> {
    let storage = Storage::from_env()?;
    if matches!(name, "yarn" | "yarnpkg") {
        return selected_yarn_command(&storage);
    }
    if name == "pnpm" {
        return selected_pnpm_command(&storage);
    }

    let version = selected_version(&storage, Tool::Node)?.ok_or_else(|| {
        io::Error::other(
            "No Node.js version selected.\nRun `verslot use node@<version>` to select an installed version.",
        )
    })?;
    let root = fs::canonicalize(storage.root())?;
    let installation = storage.installation_path(&Target {
        tool: Tool::Node,
        version,
    })?;
    let installation = fs::canonicalize(installation)?;
    real_directory(&root, &installation)?;
    let executable = installation.join(if cfg!(windows) {
        "node.exe"
    } else {
        "bin/node"
    });
    regular_file(&root, &executable)?;
    let mut command = Command::new(executable);
    if name != "node" {
        let script = bundled_node_script(&installation, name);
        regular_file(&root, &script).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("selected node@{version} has no usable bundled {name}: {error}"),
            )
        })?;
        command.arg(script);
    }
    Ok(command)
}

pub(crate) fn bundled_node_script(installation: &Path, name: &str) -> std::path::PathBuf {
    installation
        .join(if cfg!(windows) {
            "node_modules/npm/bin"
        } else {
            "lib/node_modules/npm/bin"
        })
        .join(format!("{name}-cli.js"))
}

fn selected_pnpm_command(storage: &Storage) -> io::Result<Command> {
    let version = selected_version(storage, Tool::Pnpm)?.ok_or_else(|| {
        io::Error::other(
            "No pnpm version selected.\nRun `verslot use pnpm@<version>` to select an installed version.",
        )
    })?;
    let root = fs::canonicalize(storage.root())?;
    let installation = fs::canonicalize(storage.installation_path(&Target {
        tool: Tool::Pnpm,
        version,
    })?)?;
    real_directory(&root, &installation)?;
    let executable = installation.join(executable_name("pnpm"));
    regular_file(&root, &executable)?;
    Ok(Command::new(executable))
}

fn selected_yarn_command(storage: &Storage) -> io::Result<Command> {
    let version = selected_version(storage, Tool::Yarn)?.ok_or_else(|| {
        io::Error::other(
            "No Yarn version selected.\nRun `verslot use yarn@<version>` to select an installed version.",
        )
    })?;
    let root = fs::canonicalize(storage.root())?;
    let installation = storage.installation_path(&Target {
        tool: Tool::Yarn,
        version,
    })?;
    let installation = fs::canonicalize(installation)?;
    real_directory(&root, &installation)?;
    let script = installation.join("bin/yarn.js");
    regular_file(&root, &script)?;

    #[cfg(windows)]
    let mut command = Command::new(windows_node_on_path(
        std::env::var_os("PATH").as_deref().unwrap_or_default(),
    )?);
    #[cfg(not(windows))]
    let mut command = Command::new("node");
    command.arg(script);
    Ok(command)
}

#[cfg(windows)]
pub(crate) fn windows_node_on_path(path: &OsStr) -> io::Result<std::path::PathBuf> {
    // A bare program name would search the Yarn shim's own directory before PATH.
    let executable = std::env::split_paths(path)
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| directory.join("node.exe"))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "node.exe not found on PATH"))?;
    std::path::absolute(executable)
}

#[cfg(unix)]
fn execute_process(command: &mut Command) -> io::Result<()> {
    use std::os::unix::process::CommandExt;

    // No locks or cleanup guards survive the successful process replacement.
    Err(command.exec())
}

#[cfg(windows)]
fn execute_process(command: &mut Command) -> io::Result<()> {
    // Console events also reach the child. Handle them here without exiting early
    // or setting the inheritable "ignore Ctrl+C" flag on the child.
    ctrlc::set_handler(|| {}).map_err(io::Error::other)?;
    let status = command.status()?;
    std::process::exit(status.code().unwrap_or(1));
}

pub(crate) fn is_command_file(name: &OsStr) -> bool {
    COMMANDS
        .iter()
        .any(|(command, _)| name == OsStr::new(&executable_name(command)))
}
