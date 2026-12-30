use std::io::{self, IsTerminal};
use std::path::Path;

use console::{Alignment, measure_text_width, pad_str, truncate_str};

use crate::commands::{CleanupWarning, CommandOutcome};
use crate::inventory::Request;
use crate::project::edit::EditResult;
use crate::storage::effective::Selection;
use crate::target::{Target, Tool};
use crate::terminal::logger::{self, Style, Symbol};

#[cfg(test)]
mod snapshots;

pub(crate) fn format_path_for_display(path: &Path) -> String {
    let display = path.display().to_string();
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};

        if let Some(Component::Prefix(prefix)) = path.components().next() {
            match prefix.kind() {
                Prefix::VerbatimDisk(_) => return display[4..].to_owned(),
                Prefix::VerbatimUNC(_, _) => return format!("\\\\{}", &display[8..]),
                _ => {}
            }
        }
    }
    display
}

pub(crate) fn print_project_edit(
    tool: Tool,
    edit: EditResult,
    value: Option<&str>,
    inherited: Option<Selection>,
) {
    print!(
        "{}",
        project_edit_lines(tool, edit, value, logger::stdout_color_enabled())
    );
    if let Some(selection) = inherited {
        match selection.resolved() {
            Ok(Some((version, path))) => {
                let source = path
                    .as_deref()
                    .map(format_path_for_display)
                    .unwrap_or_else(|| "global".into());
                logger::print_stdout(
                    Symbol::Info,
                    &format!("Now using {tool}@{version} ({source})\n"),
                );
            }
            Ok(None) => {
                logger::print_stdout(Symbol::Info, &format!("No version selected for {tool}\n"))
            }
            Err(error) => eprint!(
                "{}",
                logger::format_lines(
                    Symbol::Warning,
                    &format!("warning: cannot resolve {tool}: {error}\n"),
                    logger::stderr_color_enabled()
                )
            ),
        }
    }
}

fn project_edit_lines(tool: Tool, edit: EditResult, value: Option<&str>, color: bool) -> String {
    let symbol = if edit.changed {
        Symbol::Success
    } else {
        Symbol::Info
    };
    let message = match edit.path.as_deref().map(format_path_for_display) {
        None => "No verslot.toml found".to_owned(),
        Some(path) => match (value, edit.changed) {
            (Some(value), true) => format!("Set {tool}@{value} in {path}"),
            (Some(value), false) => format!("{tool}@{value} is already set in {path}"),
            (None, true) => format!("Removed {tool} from {path}"),
            (None, false) => format!("No {tool} declaration in {path}"),
        },
    };
    logger::message_lines(symbol, &message, &[], &[], color)
}

pub(crate) fn print_result(outcome: CommandOutcome) {
    print!(
        "{}",
        result_lines(
            outcome,
            io::stdout().is_terminal(),
            logger::stdout_color_enabled()
        )
    );
}

fn result_lines(outcome: CommandOutcome, terminal: bool, color: bool) -> String {
    use CommandOutcome::*;

    let (symbol, summary) = match outcome {
        Installed(target) => (Symbol::Success, format!("Installed {target}")),
        Uninstalled(target) => (Symbol::Success, format!("Uninstalled {target}")),
        Selected(target) => (Symbol::Success, format!("Selected {target}")),
        Unselected(tool) => (Symbol::Success, format!("Unselected {tool}")),
        AlreadyInstalled(target) if terminal => {
            (Symbol::Info, format!("{target} is already installed"))
        }
        AlreadySelected(target) if terminal => {
            (Symbol::Info, format!("{target} is already selected"))
        }
        AlreadyUnselected(tool) if terminal => {
            (Symbol::Info, format!("No version selected for {tool}"))
        }
        AlreadyInstalled(target) => (Symbol::None, format!("Already installed {target}")),
        AlreadySelected(target) => (Symbol::None, format!("Already selected {target}")),
        AlreadyUnselected(tool) => (Symbol::None, format!("Already unselected {tool}")),
        Configured(directory) => {
            let summary = format!(
                "Configured shims at {}",
                format_path_for_display(&directory)
            );
            let hint = "Put this directory first on PATH, then open a new terminal.";
            if terminal {
                return logger::message_lines(Symbol::Success, &summary, &[], &[hint], color);
            }
            (Symbol::Success, format!("{summary}\n{hint}"))
        }
        NoUpdate { current, latest } if !terminal => (
            Symbol::Success,
            format!(
                "Current v{current}; latest stable v{latest}; no update needed (no automatic downgrade)"
            ),
        ),
        NoUpdate { current, latest } => {
            let version = Style::Cyan.paint(&format!("v{current}"), color);
            let state = if current == latest {
                "up to date"
            } else {
                "newer than the latest stable release"
            };
            (Symbol::Info, format!("Verslot {version} is {state}"))
        }
        Updated { to, .. } if terminal => {
            let version = Style::Cyan.paint(&format!("v{to}"), color);
            (Symbol::Success, format!("Updated Verslot to {version}"))
        }
        Updated { from, to } => (Symbol::Success, format!("Updated Verslot v{from} -> v{to}")),
    };
    logger::message_lines(symbol, &summary, &[], &[], color)
}

pub(crate) fn print_warnings(warnings: &[CleanupWarning]) {
    if warnings.is_empty() {
        return;
    }
    let terminal = io::stderr().is_terminal();
    if terminal && io::stdout().is_terminal() {
        eprintln!();
    }
    eprint!(
        "{}",
        warning_lines(warnings, terminal, logger::stderr_color_enabled())
    );
}

fn warning_lines(warnings: &[CleanupWarning], terminal: bool, color: bool) -> String {
    if !terminal {
        let message = warnings
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        return logger::format_lines(Symbol::None, &format!("warning: {message}\n"), false);
    }
    let command = Style::Cyan.paint("verslot setup", color);
    let mut blocks = Vec::new();
    let mut updates = Vec::new();
    for warning in warnings {
        match warning {
            CleanupWarning::PreviousShim { path, error, code } => {
                // These codes come from the Windows-only blocked-file check.
                let reason = match code {
                    Some(5) => "Access denied (os error 5)",
                    Some(32) => "Sharing violation (os error 32)",
                    Some(33) => "Lock violation (os error 33)",
                    _ => error,
                };
                blocks.push(logger::message_lines(
                    Symbol::Warning,
                    "Could not remove an old shim",
                    &[reason, path],
                    &[
                        "Close related processes and check file permissions.",
                        &format!("Run {command} from the installed executable."),
                    ],
                    color,
                ));
            }
            CleanupWarning::Update { path, error, .. } => {
                updates.push(error.as_str());
                updates.push(path.as_str());
            }
        }
    }
    if !updates.is_empty() {
        blocks.push(logger::message_lines(
            Symbol::Warning,
            "Could not clean up update files",
            &updates,
            &[&format!("Close related processes and run {command}.")],
            color,
        ));
    }
    blocks.join("\n")
}

pub(crate) fn print_inventory(rows: &[Target], selections: Option<&[Request]>) {
    let columns = io::stdout().is_terminal().then(|| {
        console::Term::stdout()
            .size_checked()
            .map_or(usize::MAX, |(_, width)| usize::from(width))
    });
    print!(
        "{}",
        inventory_lines(rows, selections, columns, logger::stdout_color_enabled())
    );
}

pub(crate) fn inventory_lines(
    rows: &[Target],
    selections: Option<&[Request]>,
    columns: Option<usize>,
    color: bool,
) -> String {
    let Some(columns) = columns else {
        let records: String = rows.iter().map(|target| format!("{target}\n")).collect();
        return logger::format_lines(Symbol::None, &records, false);
    };
    if rows.is_empty() && selections.is_none_or(<[Request]>::is_empty) {
        if selections.is_none() {
            return logger::message_lines(Symbol::Info, "No tools selected.", &[], &[], color);
        }
        let command = Style::Cyan.paint("verslot install <tool>@<version>", color);
        return logger::message_lines(
            Symbol::Info,
            "No tools installed yet.",
            &[],
            &[&format!("Run {command} to get started.")],
            color,
        );
    }
    logger::format_lines(
        Symbol::None,
        &inventory_table(
            rows,
            selections,
            color,
            columns.saturating_sub(logger::SYMBOL_WIDTH + 1),
        ),
        color,
    )
}

fn inventory_table(
    rows: &[Target],
    selections: Option<&[Request]>,
    color: bool,
    width: usize,
) -> String {
    let requests = selections.unwrap_or_default();
    let mut lines: Vec<_> = rows
        .iter()
        .map(|row| {
            let request = requests
                .iter()
                .find(|r| r.tool == row.tool && r.version == Some(row.version));
            (row.tool, row.version.to_string(), request)
        })
        .collect();
    for request in requests.iter().filter(|r| r.version.is_none()) {
        lines.push((
            request.tool,
            format!("{} (missing)", request.requested),
            Some(request),
        ));
    }
    lines.sort_by_key(|line| line.0);
    let mut version_width = lines
        .iter()
        .map(|line| line.1.len())
        .max()
        .unwrap_or_default()
        .max("Version".len());
    let mut source_width = requests
        .iter()
        .map(|r| measure_text_width(&r.source))
        .max()
        .unwrap_or_default()
        .max("Source".len());
    let mut requested_width = requests
        .iter()
        .map(|r| r.requested.len())
        .max()
        .unwrap_or_default()
        .max("Requested".len());
    let mut gap = "    ";
    let header = if selections.is_some() {
        // Prefer shortening paths over losing version information.
        if width < "Tool".len() + version_width + "Source".len() + requested_width + 3 * gap.len() {
            gap = " ";
        }
        let available = width.saturating_sub("Tool".len() + 3 * gap.len());
        source_width = source_width
            .min(available.saturating_sub(version_width + requested_width))
            .max(1);
        let remaining = available.saturating_sub(source_width).max(2);
        while version_width + requested_width > remaining {
            if version_width > requested_width {
                version_width -= 1;
            } else {
                requested_width -= 1;
            }
        }
        format!(
            "Tool{gap}{:<version_width$}{gap}{:<source_width$}{gap}{}",
            truncate_str("Version", version_width, "…"),
            truncate_str("Source", source_width, "…"),
            truncate_str("Requested", requested_width, "…")
        )
    } else {
        "Tool    Version".to_owned()
    };
    let mut output = Style::TableHeader.paint(&header, color);
    output.push('\n');
    for (tool, version, request) in lines {
        output.push_str(&Style::Cyan.paint(&tool.to_string(), color));
        output.push_str(gap);
        let version = truncate_str(&version, version_width, "…");
        if let Some(request) = request {
            output.push_str(&Style::Green.paint(
                &format!("{version:<version_width$}"),
                color && request.version.is_some(),
            ));
            let source = truncate_str(&request.source, source_width, "…");
            output.push_str(gap);
            output.push_str(&pad_str(&source, source_width, Alignment::Left, None));
            output.push_str(gap);
            output.push_str(&truncate_str(&request.requested, requested_width, "…"));
        } else {
            output.push_str(&Style::Green.paint(&version, color && selections.is_none()));
        }
        output.push('\n');
    }
    output
}

pub(crate) fn print_error(error: &str) {
    eprint!(
        "{}",
        error_lines(
            error,
            io::stderr().is_terminal(),
            logger::stderr_color_enabled()
        )
    );
}

enum Diagnostic<'a> {
    Message(&'a str),
    Failure(String, &'a str),
    Recovery(String, String),
}

fn error_lines(error: &str, terminal: bool, color: bool) -> String {
    if !terminal {
        return logger::format_lines(
            Symbol::Error,
            &format!("error: {}\n", format_error(error)),
            false,
        );
    }
    match diagnose(error, true) {
        Diagnostic::Message(text) => logger::message_lines(Symbol::Error, text, &[], &[], color),
        Diagnostic::Failure(mut title, reason) => {
            if let Some(first) = title.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            logger::message_lines(Symbol::Error, &title, &[reason], &[], color)
        }
        Diagnostic::Recovery(title, hint) => {
            // Only highlight commands in known recovery text, never in arbitrary OS errors.
            let hint = match hint.split_once('`').and_then(|(before, rest)| {
                rest.split_once('`')
                    .map(|(command, after)| (before, command, after))
            }) {
                Some((before, command, after)) => {
                    format!("{before}{}{after}", Style::Cyan.paint(command, color))
                }
                None => hint,
            };
            logger::message_lines(Symbol::Error, &title, &[], &[&hint], color)
        }
    }
}

fn format_error(error: &str) -> String {
    match diagnose(error, false) {
        Diagnostic::Message(text) => text.to_owned(),
        Diagnostic::Failure(title, reason) => format!("{title}\n  {reason}"),
        Diagnostic::Recovery(title, hint) => format!("{title}\n{hint}"),
    }
}

fn diagnose(error: &str, terminal: bool) -> Diagnostic<'_> {
    let Some((operation, reason)) = error.split_once(": ") else {
        return Diagnostic::Message(error);
    };
    let is_shim = crate::shim::COMMANDS[1..]
        .iter()
        .any(|(command, _)| *command == operation);
    if is_shim
        && matches!(
            reason.lines().next(),
            Some(
                "No Node.js version selected."
                    | "No Yarn version selected."
                    | "No pnpm version selected."
            )
        )
    {
        return match reason.split_once('\n') {
            Some((title, hint)) => Diagnostic::Recovery(title.to_owned(), hint.to_owned()),
            None => Diagnostic::Message(reason),
        };
    }
    if let Some(target) = operation.strip_prefix("use ")
        && reason == format!("not installed: {target}")
    {
        return Diagnostic::Recovery(
            format!("{target} is not installed"),
            format!("Run `verslot install {target}` first."),
        );
    }
    if let Some(target) = operation.strip_prefix("use ")
        && reason == format!("no installed version matches {target}")
    {
        return Diagnostic::Recovery(
            reason.to_owned(),
            format!("Run `verslot install {target}` first."),
        );
    }
    if let Some(target) = operation.strip_prefix("uninstall ")
        && reason == format!("cannot uninstall current version: {target}")
    {
        let tool = target.split_once('@').map_or(target, |(tool, _)| tool);
        return Diagnostic::Recovery(
            format!("{target} is currently selected"),
            format!(
                "Select another global version or run `verslot unuse -g {tool}` before uninstalling."
            ),
        );
    }
    // Keep committed-operation and cleanup diagnostics intact: they describe actual state.
    if terminal {
        if let Some(target) = operation.strip_prefix("install ")
            && let Some(detail) =
                reason.strip_prefix("installation succeeded but cleanup failed at ")
        {
            return Diagnostic::Failure(
                format!("Installation succeeded for {target}, but cleanup failed"),
                detail,
            );
        }
        if let Some(target) = operation.strip_prefix("uninstall ")
            && let Some(detail) =
                reason.strip_prefix("installation detached but cleanup incomplete at ")
        {
            return Diagnostic::Failure(
                format!("Removed {target}, but cleanup is incomplete"),
                detail,
            );
        }
    }
    if reason.contains("cleanup") || reason.contains(" is installed but command shim setup failed:")
    {
        return Diagnostic::Failure(format!("{operation}:"), reason);
    }
    let action = if is_shim {
        format!("run {operation}")
    } else if let Some(target) = operation.strip_prefix("use ") {
        format!("select {target}")
    } else if let Some(tool) = operation.strip_prefix("unuse ") {
        format!("unselect {tool}")
    } else if let Some(query) = operation.strip_prefix("list-remote ") {
        format!("list remote versions for {query}")
    } else {
        match operation {
            "setup" => "set up Verslot",
            "list" => "list installed versions",
            "current" => "read current selections",
            "doctor" => "generate the diagnostic report",
            "self update" => "update Verslot",
            _ => operation,
        }
        .to_owned()
    };
    Diagnostic::Failure(format!("failed to {action}"), reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_results_and_warnings_keep_redirected_text() {
        let result = || CommandOutcome::AlreadySelected("node@16.20.2".parse().unwrap());
        assert_eq!(
            result_lines(result(), true, false),
            "○  node@16.20.2 is already selected\n"
        );
        assert_eq!(
            result_lines(result(), false, false),
            "   Already selected node@16.20.2\n"
        );
        let warning = [CleanupWarning::PreviousShim {
            path: r"C:\.shims-previous\verslot.exe".into(),
            error: "拒绝访问。 (os error 5)".into(),
            code: Some(5),
        }];
        assert_eq!(
            warning_lines(&warning, true, false),
            concat!(
                "⚠  Could not remove an old shim\n   Access denied (os error 5)\n",
                "   C:\\.shims-previous\\verslot.exe\n\n",
                "   Close related processes and check file permissions.\n",
                "   Run verslot setup from the installed executable.\n"
            )
        );
        assert_eq!(
            warning_lines(&warning, false, false),
            concat!(
                "   warning: previous shim cleanup is pending at C:\\.shims-previous\\verslot.exe (拒绝访问。 (os error 5)).\n",
                "   Check permissions, close related processes and rerun `verslot setup` from the installed executable.\n"
            )
        );
    }

    #[test]
    fn update_warnings_share_one_hint_and_keep_each_path() {
        let warnings = ["first", "second"].map(|path| CleanupWarning::Update {
            path: path.into(),
            error: "busy".into(),
            after_child: false,
        });
        assert_eq!(
            warning_lines(&warnings, true, false),
            "⚠  Could not clean up update files\n   busy\n   first\n   busy\n   second\n\n   Close related processes and run verslot setup.\n"
        );
    }

    #[cfg(windows)]
    #[test]
    fn display_paths_use_standard_drive_and_unc_notation() {
        for (path, expected) in [
            (
                r"\\?\C:\Users\用户\verslot\shims",
                r"C:\Users\用户\verslot\shims",
            ),
            (
                r"\\?\UNC\server\share\verslot\shims",
                r"\\server\share\verslot\shims",
            ),
            (
                r"C:\Users\用户\verslot\shims",
                r"C:\Users\用户\verslot\shims",
            ),
            (
                r"\\server\share\verslot\shims",
                r"\\server\share\verslot\shims",
            ),
            (
                r"\\?\Volume{test}\verslot\shims",
                r"\\?\Volume{test}\verslot\shims",
            ),
        ] {
            assert_eq!(format_path_for_display(Path::new(path)), expected);
        }
    }

    #[test]
    fn repeated_operations_are_informational_only_on_terminals() {
        let node: Target = "node@22.0.0".parse().unwrap();
        assert_eq!(
            result_lines(CommandOutcome::AlreadyInstalled(node), true, true),
            "\x1b[36m○ \x1b[0m node@22.0.0 is already installed\n"
        );
        assert_eq!(
            result_lines(CommandOutcome::AlreadyInstalled(node), false, false),
            "   Already installed node@22.0.0\n"
        );
        assert_eq!(
            result_lines(CommandOutcome::AlreadyUnselected(node.tool), true, false),
            "○  No version selected for node\n"
        );
    }

    #[test]
    fn setup_separates_the_path_hint_only_on_terminals() {
        let setup = || CommandOutcome::Configured("shims".into());
        let hint = "   Put this directory first on PATH, then open a new terminal.\n";
        assert_eq!(
            result_lines(setup(), true, false),
            format!("✔  Configured shims at shims\n\n{hint}")
        );
        assert_eq!(
            result_lines(setup(), false, false),
            format!("✔  Configured shims at shims\n{hint}")
        );
    }

    #[test]
    fn update_highlights_only_the_destination_on_terminals() {
        let updated = || CommandOutcome::Updated {
            from: "1.0.0".into(),
            to: "1.1.0".into(),
        };
        assert_eq!(
            result_lines(updated(), true, true),
            "\x1b[32m✔ \x1b[0m Updated Verslot to \x1b[36mv1.1.0\x1b[0m\n"
        );
        assert_eq!(
            result_lines(updated(), false, false),
            "✔  Updated Verslot v1.0.0 -> v1.1.0\n"
        );
    }

    #[test]
    fn self_update_distinguishes_a_newer_local_version_from_equality() {
        let outcome = |latest: &str| CommandOutcome::NoUpdate {
            current: "1.1.0".into(),
            latest: latest.into(),
        };
        assert_eq!(
            result_lines(outcome("1.1.0"), true, false),
            "○  Verslot v1.1.0 is up to date\n"
        );
        assert_eq!(
            result_lines(outcome("1.0.0"), true, false),
            "○  Verslot v1.1.0 is newer than the latest stable release\n"
        );
        assert_eq!(
            result_lines(outcome("1.0.0"), false, false),
            "✔  Current v1.1.0; latest stable v1.0.0; no update needed (no automatic downgrade)\n"
        );
    }

    #[test]
    fn terminal_errors_distinguish_details_from_recovery_commands() {
        let error = "install node@22.0.0: permission denied";
        assert_eq!(
            error_lines(error, false, false),
            "✘  error: failed to install node@22.0.0\n     permission denied\n"
        );
        assert_eq!(
            error_lines(error, true, true),
            "\x1b[31m✘ \x1b[0m Failed to install node@22.0.0\n   \x1b[90mpermission denied\x1b[0m\n"
        );
        assert_eq!(
            error_lines("use node@22.0.0: not installed: node@22.0.0", true, true),
            "\x1b[31m✘ \x1b[0m node@22.0.0 is not installed\n\n   Run \x1b[36mverslot install node@22.0.0\x1b[0m first.\n"
        );
        assert_eq!(
            error_lines(
                "install node@22.0.0: installation succeeded but cleanup failed at C:\\tmp: busy",
                true,
                false
            ),
            "✘  Installation succeeded for node@22.0.0, but cleanup failed\n   C:\\tmp: busy\n"
        );
        assert_eq!(
            error_lines(
                "uninstall node@22.0.0: installation detached but cleanup incomplete at C:\\tmp: busy",
                true,
                false
            ),
            "✘  Removed node@22.0.0, but cleanup is incomplete\n   C:\\tmp: busy\n"
        );
    }

    #[test]
    fn command_errors_describe_the_action_that_failed() {
        for (operation, action) in [
            ("node", "run node"),
            ("npm", "run npm"),
            ("npx", "run npx"),
            ("yarn", "run yarn"),
            ("yarnpkg", "run yarnpkg"),
            ("pnpm", "run pnpm"),
            ("setup", "set up Verslot"),
            ("list", "list installed versions"),
            ("current", "read current selections"),
            ("doctor", "generate the diagnostic report"),
            ("self update", "update Verslot"),
            ("use yarn@4.9.2", "select yarn@4.9.2"),
            ("unuse yarn", "unselect yarn"),
            ("list-remote yarn", "list remote versions for yarn"),
        ] {
            assert_eq!(
                format_error(&format!("{operation}: permission denied")),
                format!("failed to {action}\n  permission denied")
            );
        }
    }

    #[test]
    fn list_aligns_sources_and_omits_missing_requests_from_records() {
        let node: Target = "node@24.20.10".parse().unwrap();
        let rows = ["node@18.18.0".parse().unwrap(), node];
        let requests = [
            Request {
                tool: node.tool,
                version: Some(node.version),
                source: "global".into(),
                requested: "24.20.10".into(),
            },
            Request {
                tool: crate::target::Tool::Pnpm,
                version: None,
                source: "/verslot.toml".into(),
                requested: "11".into(),
            },
        ];
        assert_eq!(
            inventory_table(&rows, Some(&requests), false, 160),
            concat!(
                "Tool    Version         Source           Requested\n",
                "node    18.18.0\n",
                "node    24.20.10        global           24.20.10\n",
                "pnpm    11 (missing)    /verslot.toml    11\n",
            )
        );
        assert_eq!(
            inventory_lines(&rows, Some(&requests), None, true),
            "   node@18.18.0\n   node@24.20.10\n"
        );
        assert!(
            inventory_lines(&[], Some(&requests[1..]), Some(160), false).contains("11 (missing)")
        );
        assert_eq!(inventory_lines(&[], Some(&requests[1..]), None, false), "");
    }

    #[test]
    fn list_aligns_requested_after_wide_and_truncated_paths() {
        let node: Target = "node@18.18.0".parse().unwrap();
        let requests = [Request {
            tool: node.tool,
            version: Some(node.version),
            source: r"D:\repo\原始派点提醒\ant-design-pro-react-v4\verslot.toml".into(),
            requested: "18".into(),
        }];
        for columns in [120, 55, 36, 25] {
            let output = inventory_lines(&[node], Some(&requests), Some(columns), false);
            let (header, row) = output.trim_end().split_once('\n').unwrap();
            assert_eq!(
                measure_text_width(&header[..header.rfind(' ').unwrap() + 1]),
                measure_text_width(row.strip_suffix("18").unwrap())
            );
            assert!(measure_text_width(header) <= columns);
            assert_eq!(row.contains('…'), columns < 120);
            if columns == 120 {
                assert!(row.contains(&requests[0].source));
            }
        }
    }

    #[test]
    fn empty_terminal_list_offers_installation_guidance() {
        assert_eq!(
            inventory_lines(&[], Some(&[]), Some(160), false),
            "○  No tools installed yet.\n\n   Run verslot install <tool>@<version> to get started.\n"
        );
        assert_eq!(
            inventory_lines(&[], Some(&[]), Some(160), true),
            "\x1b[36m○ \x1b[0m No tools installed yet.\n\n   Run \x1b[36mverslot install <tool>@<version>\x1b[0m to get started.\n"
        );
        assert_eq!(inventory_lines(&[], Some(&[]), None, true), "");
    }

    #[test]
    fn current_omits_status_and_colors_selected_versions() {
        let target: Target = "node@22.0.0".parse().unwrap();
        assert_eq!(
            inventory_lines(&[], None, Some(160), false),
            "○  No tools selected.\n"
        );
        assert_eq!(inventory_lines(&[], None, None, false), "");
        assert_eq!(
            inventory_table(&[target], None, false, 160),
            "Tool    Version\nnode    22.0.0\n"
        );
        assert_eq!(
            inventory_table(&[target], None, true, 160),
            concat!(
                "\x1b[3;35mTool    Version\x1b[0m\n",
                "\x1b[36mnode\x1b[0m    \x1b[32m22.0.0\x1b[0m\n",
            )
        );
    }

    #[test]
    fn same_numbered_tools_have_independent_selection_colors_and_current_rows() {
        let node: Target = "node@4.9.2".parse().unwrap();
        let yarn: Target = "yarn@4.9.2".parse().unwrap();
        let output = inventory_table(
            &[node, yarn],
            Some(&[Request {
                tool: yarn.tool,
                version: Some(yarn.version),
                source: "global".into(),
                requested: "4.9.2".into(),
            }]),
            true,
            160,
        );
        assert!(output.contains("\x1b[36mnode\x1b[0m    4.9.2\n"));
        assert!(
            output.contains("\x1b[36myarn\x1b[0m    \x1b[32m4.9.2  \x1b[0m    global    4.9.2")
        );
        assert_eq!(
            inventory_lines(&[node, yarn], None, None, true),
            "   node@4.9.2\n   yarn@4.9.2\n"
        );
    }

    #[test]
    fn errors_preserve_paths_and_offer_only_specific_recovery() {
        assert_eq!(
            format_error("use node@22.0.0: not installed: node@22.0.0"),
            "node@22.0.0 is not installed\nRun `verslot install node@22.0.0` first."
        );
        assert_eq!(
            format_error("uninstall node@22.0.0: cannot uninstall current version: node@22.0.0"),
            "node@22.0.0 is currently selected\nSelect another global version or run `verslot unuse -g node` before uninstalling."
        );
        assert_eq!(
            format_error("install node@22.0.0: open C:\\data: permission denied"),
            "failed to install node@22.0.0\n  open C:\\data: permission denied"
        );
        assert_eq!(
            format_error("install node@22.0.0: installed, but cleanup failed: C:\\tmp"),
            "install node@22.0.0:\n  installed, but cleanup failed: C:\\tmp"
        );
        assert_eq!(
            format_error(
                "install node@22.0.0: node@22.0.0 is installed but command shim setup failed: permission denied"
            ),
            "install node@22.0.0:\n  node@22.0.0 is installed but command shim setup failed: permission denied"
        );
    }
}
