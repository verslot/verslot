use std::fs;
use std::io;
use std::path::Path;

use crate::installation::{real_directory, validate_installation};
use crate::storage::Storage;
use crate::storage::effective::{Selection, Selections};
use crate::target::{Target, Tool, Version};
use crate::terminal::output;

pub(crate) enum Query {
    List,
    Current { global: bool },
}

pub(crate) struct Request {
    pub tool: Tool,
    pub version: Option<Version>,
    pub source: String,
    pub requested: String,
}

pub(crate) fn query(query: Query) -> Result<(), String> {
    let list = matches!(query, Query::List);
    let command = if list { "list" } else { "current" };
    let failure = |error| format!("{command}: {error}");
    let storage = Storage::from_env().map_err(failure)?;
    let (rows, selections) = match query {
        Query::List => storage
            .effective_inventory(&std::env::current_dir().map_err(failure)?)
            .map_err(failure)?,
        Query::Current { global: true } => (
            Vec::new(),
            storage.inspect_selections().map(|versions| {
                Tool::ALL
                    .into_iter()
                    .zip(versions.map(Selection::Global))
                    .collect()
            }),
        ),
        Query::Current { global: false } => (
            Vec::new(),
            std::env::current_dir().and_then(|cwd| storage.effective_selections(&cwd, &Tool::ALL)),
        ),
    };
    report(list, rows, selections, output::print_inventory)
        .map_err(|error| format!("{command}: {error}"))
}

fn report(
    list: bool,
    mut rows: Vec<Target>,
    selections: io::Result<Selections>,
    print: impl FnOnce(&[Target], Option<&[Request]>),
) -> Result<(), String> {
    let mut errors = Vec::new();
    let mut requests = Vec::new();
    let selections = selections.unwrap_or_else(|error| {
        errors.push(error.to_string());
        Default::default()
    });
    for (tool, selection) in selections {
        let (version, source, requested) = match selection {
            Selection::Invalid { path, error } => {
                errors.push(format!(
                    "{tool}: {}: {error}",
                    output::format_path_for_display(&path)
                ));
                continue;
            }
            Selection::Global(Ok(None)) => continue,
            Selection::Global(Ok(Some(version))) => {
                (Some(version), "global".to_owned(), version.to_string())
            }
            Selection::Global(Err(error)) => {
                errors.push(format!("{tool}: {error}"));
                continue;
            }
            Selection::Project {
                path,
                request,
                version,
            } => {
                let source = output::format_path_for_display(&path);
                match version {
                    Err(error) => {
                        errors.push(format!("{request} ({source}): {error}"));
                        continue;
                    }
                    Ok(None) if !list => {
                        errors.push(format!("{request} ({source}): no matching installation"));
                        continue;
                    }
                    Ok(version) => (version, source, request.requested_version()),
                }
            }
        };
        if list {
            requests.push(Request {
                tool,
                version,
                source: list_source(&source, std::env::home_dir().as_deref()),
                requested,
            });
        } else if let Some(version) = version {
            rows.push(Target { tool, version });
        }
    }
    if errors.is_empty() || !rows.is_empty() || !requests.is_empty() {
        print(&rows, list.then_some(&requests));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn list_source(source: &str, home: Option<&Path>) -> String {
    if let Some(home) = home.filter(|path| path.parent().is_some())
        && let Ok(relative) = Path::new(source).strip_prefix(home)
    {
        return Path::new("~").join(relative).display().to_string();
    }
    source.to_owned()
}

#[cfg(test)]
pub(crate) fn list_installed() -> Result<Vec<Target>, String> {
    let storage = Storage::from_env().map_err(|error| format!("list: {error}"))?;
    read_installations(storage.root()).map_err(|error| format!("list: {error}"))
}

pub(crate) fn read_installations(root: &Path) -> io::Result<Vec<Target>> {
    read_matching_installations(root, &Tool::ALL, |_| true)
}

pub(crate) fn read_matching_installations(
    root: &Path,
    tools: &[Tool],
    matches: impl Fn(&Target) -> bool,
) -> io::Result<Vec<Target>> {
    match fs::symlink_metadata(root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    // Resolve a linked storage root, but reject links beneath that boundary.
    let root = fs::canonicalize(root)?;
    real_directory(&root, &root)?;
    let installs = root.join("installs");
    match fs::symlink_metadata(&installs) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
        Ok(_) => real_directory(&root, &installs)?,
    }

    let mut installations = Vec::new();
    for tool in tools {
        let directory = installs.join(tool.to_string());
        match fs::symlink_metadata(&directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
            Ok(_) => real_directory(&root, &directory)?,
        }
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Ok(target) = format!("{tool}@{name}").parse::<Target>() else {
                continue;
            };
            if !matches(&target) {
                continue;
            }
            validate_installation(&root, &target).map_err(|error| {
                io::Error::new(error.kind(), format!("inspect {target}: {error}"))
            })?;
            installations.push(target);
        }
    }
    installations.sort_by_key(|target| {
        let version = target.version;
        (target.tool, version.major, version.minor, version.patch)
    });
    Ok(installations)
}

#[cfg(test)]
mod tests;
