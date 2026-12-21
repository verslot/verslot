use std::path::Path;

use crate::target::Target;
use crate::terminal::logger::{self, Symbol};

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

pub(crate) fn print_result(message: &str) {
    print!("{}", result_lines(message, logger::stdout_color_enabled()));
}

fn result_lines(message: &str, color: bool) -> String {
    let symbol = if message.starts_with("already ") {
        Symbol::None
    } else {
        Symbol::Success
    };
    logger::format_lines(symbol, &format!("{}\n", format_result(message)), color)
}

fn format_result(message: &str) -> String {
    let mut message = message.to_owned();
    if let Some(first) = message.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    message
}

pub(crate) fn print_list(installations: &[Target], selected: &[Target], terminal: bool) {
    logger::print_stdout(
        Symbol::None,
        &format_list(
            installations,
            selected,
            terminal,
            logger::stdout_color_enabled(),
        ),
    );
}

fn format_list(
    installations: &[Target],
    selected: &[Target],
    terminal: bool,
    color: bool,
) -> String {
    if !terminal {
        return installations
            .iter()
            .map(|target| format!("{target}\n"))
            .collect();
    }
    if installations.is_empty() {
        return "No tools installed yet.\nRun `verslot install <tool>@<version>` to get started.\n"
            .to_owned();
    }
    inventory_table(installations, Some(selected), color)
}

pub(crate) fn format_current(selected: &[Target], terminal: bool, color: bool) -> String {
    if !terminal {
        return selected
            .iter()
            .map(|target| format!("{target}\n"))
            .collect();
    }
    if selected.is_empty() {
        return "No tools selected.\n".to_owned();
    }
    inventory_table(selected, None, color)
}

// Only list needs a status column. In current, every row is selected.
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
    let mut output = if color {
        format!("\x1b[3;35m{header}\x1b[0m\n")
    } else {
        format!("{header}\n")
    };
    for target in rows {
        let tool = target.tool.to_string();
        let selected = selections.is_none_or(|items| items.contains(target));
        let mut version = target.version.to_string();
        if selected && selections.is_some() {
            version = format!("{version:<version_width$}    current");
        }
        if color {
            output.push_str(&format!("\x1b[36m{tool:<tool_width$}\x1b[0m    "));
        } else {
            output.push_str(&format!("{tool:<tool_width$}    "));
        }
        if color && selected {
            output.push_str(&format!("\x1b[32m{version}\x1b[0m\n"));
        } else {
            output.push_str(&version);
            output.push('\n');
        }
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
    let label = if color {
        "\x1b[31merror:\x1b[0m"
    } else {
        "error:"
    };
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
    fn results_capitalize_without_color() {
        for (message, expected) in [
            ("installed node@22.0.0", "Installed node@22.0.0"),
            ("selected node@22.0.0", "Selected node@22.0.0"),
            ("uninstalled node@22.0.0", "Uninstalled node@22.0.0"),
            (
                "already installed node@22.0.0",
                "Already installed node@22.0.0",
            ),
            (
                "already selected node@22.0.0",
                "Already selected node@22.0.0",
            ),
        ] {
            assert_eq!(format_result(message), expected);
        }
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
            format_list(&installations, &installations[1..], true, false),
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
            format_list(&installations, &installations[1..], true, true),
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
            format_list(&[target], &[], true, true),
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
            format_list(&installations, &installations[1..], false, true),
            "node@18.18.0\nnode@24.20.0\n"
        );
    }

    #[test]
    fn empty_terminal_list_offers_installation_guidance() {
        for color in [false, true] {
            assert_eq!(
                format_list(&[], &[], true, color),
                "No tools installed yet.\nRun `verslot install <tool>@<version>` to get started.\n"
            );
            assert_eq!(format_list(&[], &[], false, color), "");
        }
    }

    #[test]
    fn current_omits_status_and_colors_selected_versions() {
        let target: Target = "node@22.0.0".parse().unwrap();
        assert_eq!(format_current(&[], true, false), "No tools selected.\n");
        assert_eq!(format_current(&[], false, false), "");
        assert_eq!(
            format_current(&[target], true, false),
            "Tool    Version\nnode    22.0.0\n"
        );
        assert_eq!(
            format_current(&[target], true, true),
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
        let output = format_list(&[node, yarn], &[yarn], true, true);
        assert!(output.contains("\x1b[36mnode\x1b[0m    4.9.2\n"));
        assert!(output.contains("\x1b[36myarn\x1b[0m    \x1b[32m4.9.2      current"));
        assert_eq!(
            format_current(&[node, yarn], false, true),
            "node@4.9.2\nyarn@4.9.2\n"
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
