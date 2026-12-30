use super::*;
use crate::inventory::{read_installations, read_matching_installations};
use crate::project::edit::{EditResult, edit_nearest};
use crate::project::{Discovery, Lookup};
use std::collections::BTreeMap;

#[derive(Debug)]
pub(crate) enum Selection {
    Invalid {
        path: PathBuf,
        error: String,
    },
    Project {
        path: PathBuf,
        request: VersionRequest,
        // None means no match. A damaged match is always an error.
        version: io::Result<Option<Version>>,
    },
    // The global link always requests its exact version. None means unselected.
    Global(io::Result<Option<Version>>),
}

pub(crate) type Selections = BTreeMap<Tool, Selection>;

impl Selection {
    pub(crate) fn resolved(self) -> io::Result<Option<(Version, Option<PathBuf>)>> {
        match self {
            Selection::Global(version) => version.map(|version| version.map(|v| (v, None))),
            Selection::Invalid { path, error } => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {error}", path.display()),
            )),
            Selection::Project {
                path,
                request,
                version,
            } => match version {
                Ok(Some(version)) => Ok(Some((version, Some(path)))),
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
}

pub(crate) struct Inspection {
    pub(crate) global: io::Result<Option<Version>>,
    pub(crate) project: Option<io::Result<Option<Version>>>,
}

impl Storage {
    // Release the read lock before any installer acquires the mutation lock.
    pub(crate) fn missing_project_requests(
        &self,
        requests: &[VersionRequest],
    ) -> io::Result<Vec<VersionRequest>> {
        let state = self.open_selection_read()?;
        let mut missing = Vec::new();
        for &request in requests {
            if resolve_project(&state, request, None)?.is_none() {
                missing.push(request);
            }
        }
        Ok(missing)
    }

    /// Check shadowed global links and project matches under one read lock.
    pub(crate) fn inspect_for_doctor(&self, discovery: &Discovery) -> io::Result<[Inspection; 3]> {
        let state = self.open_selection_read()?;
        Ok(Tool::ALL.map(|tool| {
            let global = match &state {
                None => Ok(None),
                Some((root, lock)) => self.read_locked_selection(root, lock.as_ref(), tool),
            };
            let project = discovery
                .nearest
                .get(&tool)
                .and_then(|(_, request)| request.as_ref().ok())
                .map(|request| resolve_project(&state, *request, None));
            Inspection { global, project }
        }))
    }

    pub(crate) fn select_project(
        &self,
        cwd: &Path,
        request: VersionRequest,
        pin: bool,
    ) -> io::Result<(Target, bool)> {
        match fs::symlink_metadata(self.root()) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(selection_not_installed(&request));
            }
            Err(error) => return Err(error),
            Ok(_) => {}
        }
        let root = fs::canonicalize(self.root())?;
        let lock = acquire_lock(&root)?;
        let version = resolve_local(&root, Some(&lock), request, None)?
            .ok_or_else(|| selection_not_installed(&request))?;
        let value = if pin {
            version.to_string()
        } else {
            request.requested_version()
        };
        let edit = edit_nearest(&lock, cwd, request.tool(), Some(&value))?;
        Ok((
            Target {
                tool: request.tool(),
                version,
            },
            edit.changed,
        ))
    }

    pub(crate) fn unselect_project(
        &self,
        cwd: &Path,
        tool: Tool,
    ) -> io::Result<(EditResult, Option<Selection>)> {
        fs::create_dir_all(self.root())?;
        let root = fs::canonicalize(self.root())?;
        let lock = acquire_lock(&root)?;
        let edit = edit_nearest(&lock, cwd, tool, None)?;
        // Resolve the newly exposed request before releasing the mutation lock.
        let inherited = if edit.changed {
            self.resolve_effective(cwd, &[tool], Some((root, Some(lock))), None)
                .remove(&tool)
        } else {
            None
        };
        Ok((edit, inherited))
    }

    pub(crate) fn effective_inventory(
        &self,
        cwd: &Path,
    ) -> io::Result<(Vec<Target>, io::Result<Selections>)> {
        // Keep the inventory and its annotations under the same read lock.
        // A selection error still permits listing independently validated rows.
        let state = self.open_selection_read();
        let rows = read_installations(self.root())?;
        let selections =
            state.map(|state| self.resolve_effective(cwd, &Tool::ALL, state, Some(&rows)));
        Ok((rows, selections))
    }

    pub(crate) fn effective_selections(
        &self,
        cwd: &Path,
        tools: &[Tool],
    ) -> io::Result<Selections> {
        Ok(self.resolve_effective(cwd, tools, self.open_selection_read()?, None))
    }

    fn resolve_effective(
        &self,
        cwd: &Path,
        tools: &[Tool],
        state: Option<(PathBuf, Option<StorageLock>)>,
        inventory: Option<&[Target]>,
    ) -> Selections {
        let discovery = Discovery::find(cwd, tools, Lookup::Nearest);
        let mut selections = BTreeMap::new();
        for &tool in tools {
            let selection = match discovery.nearest.get(&tool).cloned() {
                Some((path, Err(error))) => Selection::Invalid { path, error },
                Some((path, Ok(request))) => Selection::Project {
                    path,
                    request,
                    version: resolve_project(&state, request, inventory),
                },
                None => Selection::Global(match &state {
                    None => Ok(None),
                    Some((root, lock)) => self.read_locked_selection(root, lock.as_ref(), tool),
                }),
            };
            selections.insert(tool, selection);
        }
        selections
    }
}

fn resolve_project(
    state: &Option<(PathBuf, Option<StorageLock>)>,
    request: VersionRequest,
    inventory: Option<&[Target]>,
) -> io::Result<Option<Version>> {
    match state {
        None => Ok(None),
        Some((root, lock)) => resolve_local(root, lock.as_ref(), request, inventory),
    }
}

fn resolve_local(
    root: &Path,
    lock: Option<&StorageLock>,
    request: VersionRequest,
    inventory: Option<&[Target]>,
) -> io::Result<Option<Version>> {
    // Never inspect installations unlocked, even when the global link is shadowed.
    if lock.is_none() {
        return match fs::symlink_metadata(root.join("installs")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
            Ok(_) => Err(io::Error::other(
                "installations exist without mutation lock",
            )),
        };
    }
    if let Some(rows) = inventory {
        return Ok(rows
            .iter()
            .rfind(|row| request.matches(row))
            .map(|row| row.version));
    }
    let mut matches =
        read_matching_installations(root, &[request.tool()], |target| request.matches(target))?;
    Ok(matches.pop().map(|target| target.version))
}
