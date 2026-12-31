use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::installation::regular_file;
use crate::project::{Discovery, Lookup};
use crate::shim;
use crate::storage::Storage;
use crate::target::{Target, Tool, Version};
use crate::terminal::doctor::{Doctor, Selection};
use crate::terminal::logger::{self, Symbol};
use crate::terminal::output::format_path_for_display as display_path;

mod paths;
mod project;

struct Report<'a> {
    output: &'a mut dyn Write,
    verbose: bool,
    terminal: Option<Doctor>,
    has_findings: bool,
    failed: bool,
}

impl Report<'_> {
    fn line(&mut self, message: fmt::Arguments<'_>) -> io::Result<()> {
        logger::write_plain_line(self.output, &message.to_string())
    }

    fn detail(&mut self, message: fmt::Arguments<'_>) -> io::Result<()> {
        if self.verbose && self.terminal.is_none() {
            self.line(message)?;
        }
        Ok(())
    }

    fn inspection(&mut self, message: fmt::Arguments<'_>) -> io::Result<()> {
        if self.verbose
            && let Some(tty) = &mut self.terminal
        {
            tty.details.push(message.to_string());
            return Ok(());
        }
        self.detail(message)
    }

    fn warning(&mut self, message: fmt::Arguments<'_>) -> io::Result<()> {
        if let Some(tty) = &mut self.terminal {
            tty.finding(Symbol::Warning, &message.to_string(), &[], &[]);
            return Ok(());
        }
        self.finding(format_args!("Warning: {message}"))
    }

    fn finding(&mut self, message: fmt::Arguments<'_>) -> io::Result<()> {
        self.has_findings = true;
        if let Some(terminal) = &mut self.terminal {
            let message = message.to_string();
            terminal.finding(
                Symbol::Info,
                message.strip_prefix("Info: ").unwrap_or(&message),
                &[],
                &[],
            );
            return Ok(());
        }
        self.line(message)
    }

    fn error(&mut self, message: fmt::Arguments<'_>) -> io::Result<()> {
        self.failed = true;
        if let Some(terminal) = &mut self.terminal {
            terminal.finding(Symbol::Error, &message.to_string(), &[], &[]);
            return Ok(());
        }
        self.finding(format_args!("Error: {message}"))
    }
}

enum ShimFinding {
    Missing,
    NotOnPath,
    Shadowed,
}

#[derive(PartialEq, Eq)]
enum ShimDirectory {
    Missing,
    OnPath,
    Unavailable,
}

/// Writes the report and returns whether any check failed.
pub(crate) fn write_report(
    output: &mut impl Write,
    verbose: bool,
    terminal: bool,
) -> io::Result<bool> {
    let mut report = Report {
        output,
        verbose,
        terminal: terminal.then(|| Doctor::new(logger::stdout_color_enabled())),
        has_findings: false,
        failed: false,
    };
    let path = std::env::var_os("PATH");
    let path = path.as_deref();
    let cwd = std::env::current_dir();
    let discovery = match &cwd {
        Ok(cwd) => {
            report.inspection(format_args!("Working directory: {}", display_path(cwd)))?;
            let discovery = Discovery::find(cwd, &Tool::ALL, Lookup::Inspect);
            project::report_chain(&mut report, &discovery)?;
            discovery
        }
        Err(error) => {
            report.error(format_args!(
                "Cannot determine working directory ({error})."
            ))?;
            Discovery::default()
        }
    };
    let storage = Storage::from_env();
    let (shims, shim_directory, [node, pnpm, yarn]) = match &storage {
        Ok(storage) => {
            let shims = storage.root().join("shims");
            report.detail(format_args!("Storage: {}", display_path(storage.root())))?;
            report.detail(format_args!("Shims: {}", display_path(&shims)))?;
            if let Some(tty) = &mut report.terminal {
                tty.directories = Some((display_path(storage.root()), display_path(&shims)));
            }
            report_previous_shim_cleanup(&mut report, storage.root())?;
            let directory = report_shim_directory(&mut report, &shims, path)?;
            let selections = report_selections(&mut report, storage, &discovery, cwd.is_ok())?;
            (Some(shims), directory, selections)
        }
        Err(error) => {
            report.detail(format_args!("Storage: unavailable\nShims: unavailable"))?;
            report.error(format_args!(
                "Cannot locate storage ({error}). Set the storage environment variable to an absolute directory."
            ))?;
            report_unavailable_selections(&mut report)?;
            report_effective(
                &mut report,
                &discovery,
                [Selection::Unavailable; 3],
                cwd.is_ok(),
            )?;
            (None, ShimDirectory::Unavailable, [None, None, None])
        }
    };

    report.detail(format_args!(
        "\nPATH matches (static lookup, excluding shell aliases, functions and caches):"
    ))?;
    let mut missing_shims = Vec::new();
    let mut off_path_shims = Vec::new();
    let mut shadowed = false;
    for (name, tool) in shim::COMMANDS {
        let found = paths::first_match(path, name);
        match &found {
            Ok(Some(found)) => report.detail(format_args!("{name}: {}", display_path(found)))?,
            Ok(None) => report.detail(format_args!("{name}: not found"))?,
            Err(error) => report.error(format_args!(
                "{name}: cannot check PATH ({error}). Check access to the reported directory."
            ))?,
        }
        if let Some(tty) = &mut report.terminal {
            let location = match &found {
                Ok(Some(path)) => display_path(path),
                Ok(None) => "not found".into(),
                Err(_) => "unavailable".into(),
            };
            tty.matches.push((name, location));
        }
        let required = match tool {
            Some(Tool::Node) => node.is_some(),
            Some(Tool::Yarn) => yarn.is_some(),
            Some(Tool::Pnpm) => pnpm.is_some(),
            None => false,
        };
        if required && let Some(shims) = &shims {
            match report_required_shim(
                &mut report,
                shims,
                name,
                &found,
                shim_directory == ShimDirectory::OnPath,
            )? {
                Some(ShimFinding::Missing) => missing_shims.push(name),
                Some(ShimFinding::NotOnPath) => off_path_shims.push(name),
                Some(ShimFinding::Shadowed) => shadowed = true,
                None => {}
            }
        }
    }
    if !missing_shims.is_empty()
        && let Some(shims) = &shims
    {
        if let Some(tty) = &mut report.terminal {
            report.failed = true;
            let paths = missing_shims
                .iter()
                .map(|name| display_path(&shims.join(shim::executable_name(name))))
                .collect::<Vec<_>>();
            tty.missing(
                &missing_shims,
                &paths,
                shim_directory == ShimDirectory::Missing,
            );
        } else {
            report.error(format_args!(
                "Missing or unusable shims: {}.",
                missing_shims.join(", ")
            ))?;
            if shim_directory != ShimDirectory::Missing {
                report.line(format_args!(
                    "Run `verslot setup` from the installed Verslot executable.\nIf setup rejects the existing shim directory, move it aside and retry."
                ))?;
            }
        }
    }
    if !off_path_shims.is_empty() {
        report.error(format_args!(
            "Shims not found on PATH: {}.",
            off_path_shims.join(", ")
        ))?;
    }
    if (shadowed || !off_path_shims.is_empty())
        && let Some(shims) = &shims
    {
        if let Some(tty) = &mut report.terminal {
            tty.path_hint(&display_path(shims), cfg!(windows));
        } else {
            report.line(format_args!(
                "Put {} first on PATH{}.",
                display_path(shims),
                if cfg!(windows) {
                    " and check the extension order in PATHEXT"
                } else {
                    ""
                }
            ))?;
        }
    }
    if let (Ok(storage), Some(version)) = (&storage, node) {
        report_bundled_scripts(&mut report, storage, version)?;
    }
    if yarn.is_some()
        && let Some(shims) = &shims
    {
        report_yarn_node(&mut report, path, shims, node.is_some())?;
    }
    if let Some(tty) = report.terminal {
        report.output.write_all(tty.render(verbose).as_bytes())?;
    } else if !verbose && !report.has_findings {
        report.line(format_args!("No issues found."))?;
    }
    report.output.flush()?;
    Ok(report.failed)
}

fn report_previous_shim_cleanup(report: &mut Report<'_>, root: &Path) -> io::Result<()> {
    match fs::symlink_metadata(root.join(".shims-previous")) {
        Ok(_) => report.warning(format_args!(
            "Previous shim cleanup is pending\nClose related processes and run verslot setup --no-path."
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => report.error(format_args!(
            "Cannot check previous shim cleanup ({error}). Check storage access and retry."
        )),
    }
}

fn report_shim_directory(
    report: &mut Report<'_>,
    shims: &Path,
    path: Option<&OsStr>,
) -> io::Result<ShimDirectory> {
    match fs::metadata(shims) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            report.error(format_args!(
                "Expected a shim directory at {}. Inspect the existing entry before running `verslot setup`.",
                display_path(shims)
            ))?;
            return Ok(ShimDirectory::Unavailable);
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Some(tty) = &mut report.terminal {
                tty.incomplete();
            } else {
                report.finding(format_args!(
                    "Verslot setup is incomplete.\nRun `verslot setup` and follow its PATH instructions."
                ))?;
            }
            return Ok(ShimDirectory::Missing);
        }
        Err(error) => {
            report.error(format_args!(
                "Cannot check the shim directory ({error}). Check access to {}.",
                display_path(shims)
            ))?;
            return Ok(ShimDirectory::Unavailable);
        }
    }
    match paths::contains_directory(path, shims) {
        Ok(true) => {
            report.detail(format_args!("Shim directory is on PATH."))?;
            return Ok(ShimDirectory::OnPath);
        }
        Ok(false) => {
            let instructions = if cfg!(windows) {
                "Add the folder below to your user Path, then open a new terminal."
            } else {
                "Add the folder below to PATH in your shell's startup file, then open a new terminal."
            };
            report.error(format_args!(
                "Verslot's shims are missing from this terminal's PATH.\n{instructions}\n{}",
                display_path(shims)
            ))?;
        }
        Err(error) => report.error(format_args!(
            "Cannot check the shim directory on PATH ({error}). Check access to {} and the directories on PATH.",
            display_path(shims)
        ))?,
    }
    Ok(ShimDirectory::Unavailable)
}

fn report_selections(
    report: &mut Report<'_>,
    storage: &Storage,
    discovery: &Discovery,
    cwd_available: bool,
) -> io::Result<[Option<Version>; 3]> {
    let selections = match storage.inspect_for_doctor(discovery) {
        Ok(selections) => selections,
        Err(error) => {
            report.error(format_args!(
                "Cannot check selections ({error}). Inspect storage and retry `verslot doctor`."
            ))?;
            report_unavailable_selections(report)?;
            report_effective(
                report,
                discovery,
                [Selection::Unavailable; 3],
                cwd_available,
            )?;
            return Ok([None, None, None]);
        }
    };
    report.detail(format_args!("Global selections:"))?;
    let mut versions = [Selection::Unavailable; 3];
    for (index, ((tool, inspection), version)) in Tool::ALL
        .into_iter()
        .zip(selections)
        .zip(&mut versions)
        .enumerate()
    {
        let state = inspection.global;
        let global = match &state {
            Ok(Some(version)) => Selection::Selected(*version),
            Ok(None) => Selection::Unselected,
            Err(_) => Selection::Unavailable,
        };
        if let Some(tty) = &mut report.terminal {
            tty.selections[index] = global;
        }
        match state {
            Ok(Some(selected)) => {
                report.detail(format_args!("{tool}: selected {tool}@{selected}"))?;
            }
            Ok(None) => report.detail(format_args!("{tool}: unselected"))?,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::InvalidInput
                        | io::ErrorKind::InvalidData
                        | io::ErrorKind::NotFound
                        | io::ErrorKind::NotADirectory
                        | io::ErrorKind::Other
                ) =>
            {
                report.error(format_args!(
                    "{tool}: invalid selection (global: {error}). Try `verslot unuse -g {tool}`, then select a complete installation with `verslot use -g {tool}@<version>`."
                ))?;
            }
            Err(error) => report.error(format_args!(
                "{tool}: cannot check selection ({error}). Check read access to storage."
            ))?,
        }
        if !cwd_available {
            continue;
        }
        let Some((path, request)) = discovery.nearest.get(&tool) else {
            *version = global;
            continue;
        };
        // File and declaration errors were already reported during discovery.
        if let (Ok(request), Some(result)) = (request, inspection.project) {
            let source = display_path(path);
            match result {
                Ok(Some(selected)) => *version = Selection::Selected(selected),
                Ok(None) => report.error(format_args!(
                    "{source}: no installed version matches {request}."
                ))?,
                Err(error) => report.error(format_args!(
                    "{source}: cannot resolve {request} ({error})."
                ))?,
            }
        }
    }
    report_effective(report, discovery, versions, cwd_available)?;
    Ok(versions.map(|state| match state {
        Selection::Selected(version) => Some(version),
        _ => None,
    }))
}

fn report_effective(
    report: &mut Report<'_>,
    discovery: &Discovery,
    versions: [Selection; 3],
    cwd_available: bool,
) -> io::Result<()> {
    report.inspection(format_args!("Effective starting versions:"))?;
    for (tool, version) in Tool::ALL.into_iter().zip(versions) {
        let source = match discovery.nearest.get(&tool) {
            Some((path, _)) => display_path(path),
            None if cwd_available => "global".into(),
            None => "unknown source".into(),
        };
        match version {
            Selection::Selected(version) => {
                report.inspection(format_args!("{tool}@{version} ({source})"))?
            }
            Selection::Unselected => report.inspection(format_args!("{tool}: unselected"))?,
            Selection::Unavailable => {
                report.inspection(format_args!("{tool}: unavailable ({source})"))?
            }
        }
    }
    Ok(())
}

fn report_unavailable_selections(report: &mut Report<'_>) -> io::Result<()> {
    if let Some(tty) = &mut report.terminal {
        tty.selections.fill(Selection::Unavailable);
    }
    report.detail(format_args!("Global selections:"))?;
    for tool in Tool::ALL {
        report.detail(format_args!("{tool}: cannot check selection"))?;
    }
    Ok(())
}

fn report_bundled_scripts(
    report: &mut Report<'_>,
    storage: &Storage,
    version: Version,
) -> io::Result<()> {
    let target = Target {
        tool: Tool::Node,
        version,
    };
    let (root, installation) = match fs::canonicalize(storage.root()).and_then(|root| {
        let installation = storage.installation_path(&target)?.canonicalize()?;
        Ok((root, installation))
    }) {
        Ok(paths) => paths,
        Err(error) => {
            return report.error(format_args!(
                "Cannot check bundled commands for {target} ({error}). Inspect the installation and retry."
            ));
        }
    };
    for name in ["npm", "npx"] {
        let script = shim::bundled_node_script(&installation, name);
        match regular_file(&root, &script) {
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound
                        | io::ErrorKind::NotADirectory
                        | io::ErrorKind::InvalidData
                ) =>
            {
                report.finding(format_args!(
                    "Info: bundled {name} unavailable for {target}."
                ))?;
                report.detail(format_args!("{} ({error})", display_path(&script)))?;
            }
            Err(error) => report.error(format_args!(
                "Cannot check bundled {name} for {target} ({error}). Check access to {}.",
                display_path(&script)
            ))?,
        }
    }
    Ok(())
}

fn report_required_shim(
    report: &mut Report<'_>,
    shims: &Path,
    name: &'static str,
    found: &io::Result<Option<PathBuf>>,
    shims_on_path: bool,
) -> io::Result<Option<ShimFinding>> {
    let expected = shims.join(shim::executable_name(name));
    let location = display_path(&expected);
    match paths::is_executable_file(&expected) {
        Ok(true) => {}
        Ok(false) => {
            report.detail(format_args!(
                "{name}: missing or unusable shim at {location}."
            ))?;
            return Ok(Some(ShimFinding::Missing));
        }
        Err(error) => {
            report.error(format_args!(
                "{name}: cannot check shim ({error}). Check access to {location}."
            ))?;
            return Ok(None);
        }
    }
    if !shims_on_path {
        return Ok(None);
    }
    let found = match found {
        Ok(Some(found)) => found,
        Ok(None) => return Ok(Some(ShimFinding::NotOnPath)),
        Err(_) => return Ok(None),
    };
    match paths::matches_shim(found, shims, name) {
        Ok(true) => Ok(None),
        Ok(false) => {
            if let Some(tty) = &mut report.terminal {
                report.failed = true;
                tty.shadow(name, &display_path(found), &location);
            } else {
                report.error(format_args!("{name}: shadowed by {}.", display_path(found)))?;
            }
            report.detail(format_args!("Expected {location}."))?;
            Ok(Some(ShimFinding::Shadowed))
        }
        Err(error) => {
            report.error(format_args!(
                "{name}: cannot compare the PATH match with {location} ({error}). Check directory access."
            ))?;
            Ok(None)
        }
    }
}

fn report_yarn_node(
    report: &mut Report<'_>,
    path: Option<&OsStr>,
    shims: &Path,
    node_selected: bool,
) -> io::Result<()> {
    let node = match paths::yarn_node(path) {
        Ok(Some(node)) => node,
        Ok(None) => {
            return report.error(format_args!(
                "Yarn Node.js: no Node.js found on PATH. Add a Node.js directory to PATH, or select Node.js and run `verslot setup`."
            ));
        }
        Err(error) => {
            return report.error(format_args!(
                "Yarn Node.js: cannot check PATH ({error}). Check PATH and directory access."
            ));
        }
    };
    let location = display_path(&node);
    match paths::matches_shim(&node, shims, "node") {
        Ok(true) if !node_selected => {
            report.inspection(format_args!("Yarn Node.js: {location} (Verslot shim)"))?;
            report.error(format_args!(
                "Yarn found a Node.js shim without a valid selection.\nRun `verslot use node@<version>` or put a system Node.js directory first on PATH."
            ))
        }
        Ok(true) => report.inspection(format_args!("Yarn Node.js: {location} (Verslot shim)")),
        Ok(false) => report.inspection(format_args!("Yarn Node.js: {location} (external Node.js)")),
        Err(error) => report.error(format_args!(
            "Yarn Node.js: cannot identify {location} ({error}). Check directory access."
        )),
    }
}
