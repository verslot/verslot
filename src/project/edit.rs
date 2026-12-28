use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use toml_edit::{InlineTable, Item, Table};

use super::{Project, parse_declaration};
use crate::storage::mutation::acquire_lock;
use crate::target::Tool;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct EditResult {
    pub(crate) path: Option<PathBuf>,
    pub(crate) changed: bool,
}

/// The caller supplies the working directory and the desired declaration.
/// Removal stops at the nearest file even when the tool is inherited.
pub(crate) fn edit_nearest(
    storage_root: &Path,
    cwd: &Path,
    tool: Tool,
    value: Option<&str>,
) -> io::Result<EditResult> {
    fs::create_dir_all(storage_root)?;
    let _lock = acquire_lock(&fs::canonicalize(storage_root)?)?;
    edit_in(cwd, cwd.ancestors(), tool, value)
}

fn edit_in<'a>(
    cwd: &Path,
    directories: impl Iterator<Item = &'a Path>,
    tool: Tool,
    value: Option<&str>,
) -> io::Result<EditResult> {
    for directory in directories {
        if let Some(project) = Project::read(directory)? {
            return edit(directory, project, tool, value);
        }
    }
    if value.is_none() {
        return Ok(EditResult {
            path: None,
            changed: false,
        });
    }
    edit(cwd, Project::parse(String::new())?, tool, value)
}

fn edit(
    directory: &Path,
    project: Project,
    tool: Tool,
    value: Option<&str>,
) -> io::Result<EditResult> {
    let path = directory.join("verslot.toml");
    let key = tool.to_string();
    if let Some(value) = value {
        parse_declaration(tool, value)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    }
    let tools = project.document.as_table().get("tools");
    let old = tools.and_then(|table| table.get(&key));
    let changed = match value {
        Some(value) => old.and_then(Item::as_str) != Some(value),
        None => old.is_some(),
    };
    if changed {
        let mut text = project.document.raw().to_owned();
        // Work on source spans so unrelated bytes, including CRLF and comments,
        // never pass through a whole-document formatter.
        match (old.and_then(Item::as_value), value) {
            (Some(old), Some(new))
                if !old.as_inline_table().is_some_and(InlineTable::is_dotted) =>
            {
                text.replace_range(old.span().unwrap(), &format!("\"{new}\""));
            }
            _ => {
                if let Some(inline) = tools.and_then(Item::as_inline_table) {
                    edit_inline(&mut text, inline, &key, value);
                } else {
                    edit_table(&mut text, tools.and_then(Item::as_table), &key, value);
                }
            }
        }
        let updated = Project::parse(text)?;
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let temp = directory.join(format!(".verslot.toml.{}-{nonce}.tmp", std::process::id()));
        publish(&path, &temp, |file| {
            file.write_all(updated.document.raw().as_bytes())
        })?;
    }
    Ok(EditResult {
        path: Some(path),
        changed,
    })
}

fn publish(
    path: &Path,
    temp: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // A collision must fail before cleanup takes ownership of the name.
    let mut file = options.open(temp)?;
    let result = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    result
        .and_then(|()| fs::rename(temp, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(temp);
        })
}

fn line_end(text: &str, end: usize) -> usize {
    text[end..].find('\n').map_or(text.len(), |n| end + n + 1)
}

fn edit_table(text: &mut String, tools: Option<&Table>, key: &str, value: Option<&str>) {
    let mut remove = Vec::new();
    let mut at = text.len();
    let mut header = true;
    let mut prefix = "";
    if let Some(table) = tools {
        if let Some(old) = table.get(key) {
            collect_lines(
                old,
                table.key(key).unwrap().span().unwrap().start,
                &mut remove,
            );
        }
        if value.is_none() && table.len() > 1 {
            header = false;
        }
        if table.is_dotted() || !table.is_implicit() {
            header = table.is_dotted() && table.len() == 1 && value.is_none();
            if table.is_dotted() {
                prefix = "tools.";
            }
            let last = table
                .get_values()
                .iter()
                .map(|(_, v)| v.span().unwrap().end)
                .max()
                .unwrap_or_else(|| table.span().unwrap().end);
            // A new header must follow all root fields, including those after a dotted key.
            if !header {
                at = line_end(text, last);
            }
        }
    }
    // Nested invalid declarations may occupy several non-contiguous sections.
    remove.sort_by_key(|range| range.start);
    for range in remove.into_iter().rev() {
        let start = text[..range.start].rfind('\n').map_or(0, |n| n + 1);
        let end = line_end(text, range.end);
        let suffix = &text[range.end..end];
        let end = suffix.find('#').map_or(end, |n| range.end + n);
        if start < at {
            at -= end - start;
        }
        text.replace_range(start..end, "");
    }
    if value.is_none() && !header {
        return;
    }
    let mut addition = String::new();
    if at > 0 && !text[..at].ends_with('\n') {
        addition.push('\n');
    }
    if header {
        addition.push_str("[tools]\n");
    }
    if let Some(value) = value {
        addition.push_str(&format!("{prefix}{key} = \"{value}\"\n"));
    }
    text.insert_str(at, &addition);
}

fn collect_lines(item: &Item, start: usize, lines: &mut Vec<Range<usize>>) {
    if let Some(array) = item.as_array_of_tables() {
        for table in array.iter() {
            collect_table(table, lines);
        }
    } else if let Some(table) = item.as_table() {
        collect_table(table, lines);
    } else {
        lines.push(start..item.span().unwrap().end);
    }
}

fn collect_table(table: &Table, lines: &mut Vec<Range<usize>>) {
    if !table.is_implicit() {
        lines.push(table.span().unwrap());
    }
    for (key, item) in table {
        collect_lines(item, table.key(key).unwrap().span().unwrap().start, lines);
    }
}

fn edit_inline(text: &mut String, table: &InlineTable, key: &str, value: Option<&str>) {
    let mut fields = table.get_values();
    fields.sort_by_key(|(_, v)| v.span().unwrap().start);
    let mut at = table.span().unwrap().start + 1;
    let mut remove = Vec::new();
    let mut retained = false;
    for (path, field) in fields {
        // Dotted keys can share their first key span. Locate the actual key
        // after the previous value, preserving comments around separators.
        let mut start = skip_trivia(text, at);
        let deleting = path[0].get() == key;
        if text.as_bytes()[start] == b',' {
            if deleting || !retained {
                remove.push(start..start + 1);
            }
            start = skip_trivia(text, start + 1);
        }
        at = field.span().unwrap().end;
        if deleting {
            remove.push(start..at);
        } else {
            retained = true;
        }
    }
    if let Some(value) = value {
        let separator = if retained { ", " } else { "" };
        text.insert_str(at, &format!("{separator}{key} = \"{value}\""));
    } else if !retained {
        let trailing = skip_trivia(text, at);
        if text.as_bytes()[trailing] == b',' {
            remove.push(trailing..trailing + 1);
        }
    }
    for range in remove.into_iter().rev() {
        text.replace_range(range, "");
    }
}

fn skip_trivia(text: &str, mut at: usize) -> usize {
    loop {
        match text.as_bytes()[at] {
            b' ' | b'\t' | b'\r' | b'\n' => at += 1,
            b'#' => at = line_end(text, at),
            _ => return at,
        }
    }
}

#[cfg(test)]
mod tests;
