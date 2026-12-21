use std::io::{self, IsTerminal};
use std::path::Path;

use crate::commands::CommandOutcome;
use crate::target::Target;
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
        NoUpdate { current, latest } if current == latest => {
            (Symbol::Info, format!("Verslot v{current} is up to date"))
        }
        NoUpdate { current, latest } => (
            Symbol::Info,
            format!("Verslot v{current} is newer than the latest stable release v{latest}"),
        ),
        Updated { from, to } => (Symbol::Success, format!("Updated Verslot v{from} -> v{to}")),
    };
    logger::message_lines(symbol, &summary, &[], &[], color)
}

pub(crate) fn print_warning(message: &str) {
    eprint!(
        "{}",
        warning_lines(
            message,
            io::stderr().is_terminal(),
            logger::stderr_color_enabled()
        )
    );
}

fn warning_lines(message: &str, terminal: bool, color: bool) -> String {
    if terminal {
        logger::message_lines(Symbol::Warning, message, &[], &[], color)
    } else {
        logger::format_lines(Symbol::None, &format!("warning: {message}\n"), false)
    }
}

// Only list needs a status column. In current, every row is selected.
pub(crate) fn print_inventory(rows: &[Target], selections: Option<&[Target]>, terminal: bool) {
    print!(
        "{}",
        inventory_lines(rows, selections, terminal, logger::stdout_color_enabled())
    );
}

fn inventory_lines(
    rows: &[Target],
    selections: Option<&[Target]>,
    terminal: bool,
    color: bool,
) -> String {
    if !terminal {
        let records: String = rows.iter().map(|target| format!("{target}\n")).collect();
        return logger::format_lines(Symbol::None, &records, false);
    }
    if rows.is_empty() {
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
        &inventory_table(rows, selections, color),
        color,
    )
}

fn inventory_table(rows: &[Target], selections: Option<&[Target]>, color: bool) -> String {
    let tool_width = rows
        .iter()
        .map(|row| row.tool.to_string().len())
        .max()
        .unwrap_or(0)
        .max("Tool".len());
    let version_width = rows
        .iter()
        .map(|row| row.version.to_string().len())
        .max()
        .unwrap_or(0)
        .max("Version".len());
    let header = if selections.is_some() {
        format!(
            "{:<tool_width$}    {:<version_width$}    Status",
            "Tool", "Version"
        )
    } else {
        format!("{:<tool_width$}    Version", "Tool")
    };
    let mut output = Style::TableHeader.paint(&header, color);
    output.push('\n');
    for target in rows {
        let tool = target.tool.to_string();
        let selected = selections.is_none_or(|items| items.contains(target));
        let mut version = target.version.to_string();
        if selected && selections.is_some() {
            version = format!("{version:<version_width$}    current");
        }
        output.push_str(&Style::Cyan.paint(&format!("{tool:<tool_width$}"), color));
        output.push_str("    ");
        output.push_str(&Style::Green.paint(&version, color && selected));
        output.push('\n');
    }
    output
}

pub(crate) fn print_error(error: &str) {
    eprint!("{}", error_lines(error, logger::stderr_color_enabled()));
}

fn error_lines(error: &str, color: bool) -> String {
    logger::format_lines(
        Symbol::Error,
        &format!("{}\n", format_diagnostic(error, color)),
        color,
    )
}

fn format_diagnostic(error: &str, color: bool) -> String {
    let label = Style::Red.paint("error:", color);
    format!("{label} {}", format_error(error))
}

fn format_error(error: &str) -> String {
    let Some((operation, reason)) = error.split_once(": ") else {
        return error.to_owned();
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
        return reason.to_owned();
    }
    if let Some(target) = operation.strip_prefix("use ")
        && reason == format!("not installed: {target}")
    {
        return format!("{target} is not installed\nRun `verslot install {target}` first.");
    }
    if let Some(target) = operation.strip_prefix("uninstall ")
        && reason == format!("cannot uninstall current version: {target}")
    {
        let tool = target.split_once('@').map_or(target, |(tool, _)| tool);
        return format!(
            "{target} is currently selected\nSelect another version or run `verslot unuse {tool}` before uninstalling."
        );
    }
    // Keep committed-operation and cleanup diagnostics intact: they describe actual state.
    if reason.contains("cleanup") || reason.contains(" is installed but command shim setup failed:")
    {
        return format!("{operation}:\n  {reason}");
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
    format!("failed to {action}\n  {reason}")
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
        let warning = "cleanup pending\nTry again.";
        assert_eq!(
            warning_lines(warning, true, false),
            "⚠  cleanup pending\n   Try again.\n"
        );
        assert_eq!(
            warning_lines(warning, false, false),
            "   warning: cleanup pending\n   Try again.\n"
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
            "○  Verslot v1.1.0 is newer than the latest stable release v1.0.0\n"
        );
        assert_eq!(
            result_lines(outcome("1.0.0"), false, false),
            "✔  Current v1.1.0; latest stable v1.0.0; no update needed (no automatic downgrade)\n"
        );
    }

    #[test]
    fn diagnostics_color_only_the_error_label() {
        let error = "install node@22.0.0: permission denied";
        assert_eq!(
            format_diagnostic(error, false),
            "error: failed to install node@22.0.0\n  permission denied"
        );
        assert_eq!(
            format_diagnostic(error, true),
            "\x1b[31merror:\x1b[0m failed to install node@22.0.0\n  permission denied"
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
    fn list_aligns_status_even_without_color() {
        let installations = [
            "node@18.18.0".parse::<Target>().unwrap(),
            "node@24.20.10".parse().unwrap(),
            "yarn@4.9.2".parse().unwrap(),
        ];
        assert_eq!(
            inventory_table(&installations, Some(&installations[1..]), false),
            concat!(
                "Tool    Version     Status\n",
                "node    18.18.0\n",
                "node    24.20.10    current\n",
                "yarn    4.9.2       current\n",
            )
        );
    }

    #[test]
    fn list_colors_headers_tools_and_selected_version() {
        let installations = [
            "node@18.18.0".parse::<Target>().unwrap(),
            "node@24.20.0".parse::<Target>().unwrap(),
        ];
        assert_eq!(
            inventory_table(&installations, Some(&installations[1..]), true),
            concat!(
                "\x1b[3;35mTool    Version    Status\x1b[0m\n",
                "\x1b[36mnode\x1b[0m    18.18.0\n",
                "\x1b[36mnode\x1b[0m    \x1b[32m24.20.0    current\x1b[0m\n",
            )
        );
    }

    #[test]
    fn list_without_selection_keeps_status_blank() {
        let target: Target = "node@22.0.0".parse().unwrap();
        assert_eq!(
            inventory_table(&[target], Some(&[]), true),
            concat!(
                "\x1b[3;35mTool    Version    Status\x1b[0m\n",
                "\x1b[36mnode\x1b[0m    22.0.0\n",
            )
        );
    }

    #[test]
    fn redirected_list_keeps_plain_targets_without_headers_or_colors() {
        let installations = [
            "node@18.18.0".parse::<Target>().unwrap(),
            "node@24.20.0".parse::<Target>().unwrap(),
        ];
        assert_eq!(
            inventory_lines(&installations, Some(&installations[1..]), false, true),
            "   node@18.18.0\n   node@24.20.0\n"
        );
    }

    #[test]
    fn empty_terminal_list_offers_installation_guidance() {
        assert_eq!(
            inventory_lines(&[], Some(&[]), true, false),
            "○  No tools installed yet.\n\n   Run verslot install <tool>@<version> to get started.\n"
        );
        assert_eq!(
            inventory_lines(&[], Some(&[]), true, true),
            "\x1b[36m○ \x1b[0m No tools installed yet.\n\n   Run \x1b[36mverslot install <tool>@<version>\x1b[0m to get started.\n"
        );
        assert_eq!(inventory_lines(&[], Some(&[]), false, true), "");
    }

    #[test]
    fn current_omits_status_and_colors_selected_versions() {
        let target: Target = "node@22.0.0".parse().unwrap();
        assert_eq!(
            inventory_lines(&[], None, true, false),
            "○  No tools selected.\n"
        );
        assert_eq!(inventory_lines(&[], None, false, false), "");
        assert_eq!(
            inventory_table(&[target], None, false),
            "Tool    Version\nnode    22.0.0\n"
        );
        assert_eq!(
            inventory_table(&[target], None, true),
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
        let output = inventory_table(&[node, yarn], Some(&[yarn]), true);
        assert!(output.contains("\x1b[36mnode\x1b[0m    4.9.2\n"));
        assert!(output.contains("\x1b[36myarn\x1b[0m    \x1b[32m4.9.2      current"));
        assert_eq!(
            inventory_lines(&[node, yarn], None, false, true),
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
            "node@22.0.0 is currently selected\nSelect another version or run `verslot unuse node` before uninstalling."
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
