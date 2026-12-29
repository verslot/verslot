//! Project request discovery and nearest-file editing, independent of installations.

pub(crate) mod edit;

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use toml_edit::Document;

use crate::storage::mutation::is_link;
use crate::target::{Tool, VersionRequest};

const MAX_BYTES: u64 = 64 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Lookup {
    Nearest,
    Inspect,
}

#[derive(Debug, Default)]
pub(crate) struct Discovery {
    pub(crate) nearest: BTreeMap<Tool, (PathBuf, Result<VersionRequest, String>)>,
    pub(crate) chain: Vec<(PathBuf, io::Result<Option<Project>>)>,
}

impl Discovery {
    pub(crate) fn find(cwd: &Path, tools: &[Tool], lookup: Lookup) -> Self {
        let mut nearest = BTreeMap::new();
        let mut chain = Vec::new();
        for directory in cwd.ancestors() {
            if lookup == Lookup::Nearest && tools.iter().all(|tool| nearest.contains_key(tool)) {
                break;
            }
            let path = directory.join("verslot.toml");
            let file = Project::read(directory);
            for &tool in tools {
                if nearest.contains_key(&tool) {
                    continue;
                }
                let request = match &file {
                    Ok(None) => continue,
                    Err(error) => Err(error.to_string()),
                    Ok(Some(project)) => {
                        let Some(request) = project.declaration(tool).transpose() else {
                            continue;
                        };
                        request
                    }
                };
                // A failed lookup at this level shadows ancestors just like a valid request.
                nearest.insert(tool, (path.clone(), request));
            }
            if lookup == Lookup::Inspect {
                chain.push((path, file));
            }
        }
        Self { nearest, chain }
    }
}

#[derive(Debug)]
pub(crate) struct Project {
    // Keep unknown entries, comments and original bytes for diagnostics and edits.
    pub(crate) document: Document<String>,
}

impl Project {
    pub(crate) fn read(directory: &Path) -> io::Result<Option<Self>> {
        let path = directory.join("verslot.toml");
        let entry = match fs::symlink_metadata(&path) {
            Ok(entry) => entry,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        check_file(&entry)?;

        // The entry can change between inspection and open. Do not follow a
        // replacement link or block on a FIFO, and check the opened handle too.
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
        }
        let file = options.open(path)?;
        check_file(&file.metadata()?)?;
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        let text = String::from_utf8(bytes).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "verslot.toml must be UTF-8")
        })?;
        Self::parse(text).map(Some)
    }

    fn parse(text: String) -> io::Result<Self> {
        if text.len() as u64 > MAX_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "verslot.toml exceeds 64 KiB",
            ));
        }
        let document = Document::parse(text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if document
            .as_table()
            .get("tools")
            .is_some_and(|item| !item.is_table_like())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "tools must be a table",
            ));
        }
        Ok(Self { document })
    }

    pub(crate) fn declaration(&self, tool: Tool) -> Result<Option<VersionRequest>, String> {
        let Some(item) = self
            .document
            .as_table()
            .get("tools")
            .and_then(|tools| tools.get(tool.to_string()))
        else {
            return Ok(None);
        };
        let value = item
            .as_str()
            .ok_or_else(|| format!("tools.{tool} must be a string"))?;
        parse_declaration(tool, value).map(Some)
    }
}

fn parse_declaration(tool: Tool, value: &str) -> Result<VersionRequest, String> {
    if value == "latest" {
        return Ok(VersionRequest::latest(tool));
    }
    format!("{tool}@{value}").parse()
}

fn check_file(metadata: &fs::Metadata) -> io::Result<()> {
    if is_link(metadata) || !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "verslot.toml must be a regular file, not a link or reparse point",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
