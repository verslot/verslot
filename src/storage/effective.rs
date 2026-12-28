use super::*;
use crate::inventory::read_matching_installations;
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

impl Storage {
    pub(crate) fn effective_selections(
        &self,
        cwd: &Path,
        tools: &[Tool],
    ) -> io::Result<BTreeMap<Tool, Selection>> {
        let state = self.open_selection_read()?;
        let discovery = Discovery::find(cwd, tools, Lookup::Nearest);
        let mut selections = BTreeMap::new();
        for &tool in tools {
            let selection = match discovery.nearest.get(&tool).cloned() {
                Some((path, Err(error))) => Selection::Invalid { path, error },
                Some((path, Ok(request))) => Selection::Project {
                    path,
                    request,
                    version: match &state {
                        None => Ok(None),
                        Some((root, lock)) => resolve_local(root, lock.as_ref(), request),
                    },
                },
                None => Selection::Global(match &state {
                    None => Ok(None),
                    Some((root, lock)) => self.read_locked_selection(root, lock.as_ref(), tool),
                }),
            };
            selections.insert(tool, selection);
        }
        Ok(selections)
    }
}

fn resolve_local(
    root: &Path,
    lock: Option<&StorageLock>,
    request: VersionRequest,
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
    let mut matches =
        read_matching_installations(root, &[request.tool()], |target| request.matches(target))?;
    Ok(matches.pop().map(|target| target.version))
}
