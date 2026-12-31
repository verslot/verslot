mod dispatch;

pub use dispatch::run;

use std::ffi::OsStr;

use clap::{CommandFactory, Parser, Subcommand};

use crate::remote::RemoteQuery;
use crate::target::{Target, Tool, VersionRequest};
use crate::terminal::logger::{self, Symbol};

fn parse() -> Cli {
    match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            let stderr = error.use_stderr();
            let color = if stderr {
                logger::stderr_color_enabled()
            } else {
                logger::stdout_color_enabled()
            };
            let message = format_cli_message(&error, color, std::env::args_os().nth(1).as_deref());
            let symbol = match error.kind() {
                clap::error::ErrorKind::DisplayHelp
                | clap::error::ErrorKind::DisplayVersion
                | clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => Symbol::None,
                _ => Symbol::Error,
            };
            // Match clap's exit path, which ignores diagnostic write failures.
            if stderr {
                let _ = logger::write_message(&mut std::io::stderr(), symbol, &message, color);
            } else {
                let _ = logger::write_message(&mut std::io::stdout(), symbol, &message, color);
            }
            std::process::exit(error.exit_code());
        }
    }
}

fn format_cli_message(error: &clap::Error, color: bool, subcommand_name: Option<&OsStr>) -> String {
    let rendered = error.render();
    let mut message = if color {
        rendered.ansi().to_string()
    } else {
        rendered.to_string()
    };
    let help_hint = "\n\nFor more information, try '";
    if let Some(index) = message.rfind(help_hint) {
        let cli = Cli::command();
        let command = match subcommand_name.and_then(|name| cli.find_subcommand(name)) {
            Some(subcommand) => format!("verslot {}", subcommand.get_name()),
            None => "verslot".to_owned(),
        };
        message.insert_str(index + help_hint.len(), &format!("{command} "));
    }
    message
}

#[derive(Debug, Parser)]
#[command(
    name = "verslot",
    bin_name = "verslot",
    version,
    about = "A minimal, extensible tool version manager written in Rust."
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Create or refresh the unified command entry points.
    ///
    /// Configure the Windows user PATH or Bash and Zsh startup files.
    /// Other shells receive manual PATH instructions.
    Setup {
        /// Leave PATH and shell startup files unchanged.
        #[arg(long)]
        no_path: bool,
        /// Preserve an equal or newer owned installation during bootstrap.
        #[arg(long, hide = true)]
        no_downgrade: bool,
    },
    /// Manage the Verslot installation.
    #[command(name = "self")]
    SelfManage {
        #[command(subcommand)]
        command: SelfCommand,
    },
    #[command(name = "__self-update", hide = true)]
    SelfUpdateComplete { operation: std::path::PathBuf },
    #[cfg(windows)]
    #[command(name = "__self-update-cleanup", hide = true)]
    SelfUpdateCleanup {
        operation: std::path::PathBuf,
        receipt: String,
    },
    /// Diagnose project and global selections, shims and PATH.
    Doctor {
        /// Show the project lookup chain, starting versions and sources, global selections, storage, shims and PATH matches.
        #[arg(long)]
        verbose: bool,
    },
    /// Install missing tools from verslot.toml or a specified tool version.
    Install {
        /// Use node, pnpm or yarn with no version or @latest for the latest official release.
        /// A major or major.minor installs the newest remote match. Exact versions are also accepted.
        #[arg(value_name = "TOOL[@VERSION]", value_parser = VersionRequest::parse_optional_version)]
        target: Option<VersionRequest>,
    },
    /// Uninstall an exact version unless globally selected. Keep project files unchanged.
    Uninstall {
        #[arg(value_name = "TOOL@VERSION")]
        target: Target,
    },
    /// Select an installed version in the nearest verslot.toml.
    ///
    /// Searches the working directory and its parents. Creates verslot.toml
    /// in the working directory if none is found. Never downloads versions.
    #[command(name = "use")]
    Use {
        /// Tool with an exact version, major or major.minor. Omit the version
        /// or use @latest to follow the newest installed version.
        #[arg(value_name = "TOOL[@VERSION]", value_parser = VersionRequest::parse_optional_version)]
        target: VersionRequest,
        /// Write the exact resolved version instead of the request.
        #[arg(long, conflicts_with = "global")]
        pin: bool,
        /// Set a fixed global version, ignoring project files.
        #[arg(short = 'g', long)]
        global: bool,
    },
    /// Remove a tool declaration only from the nearest verslot.toml.
    Unuse {
        /// Tool name without a version.
        #[arg(value_name = "TOOL")]
        tool: Tool,
        /// Clear the global selection, ignoring project files.
        #[arg(short = 'g', long)]
        global: bool,
    },
    /// List installed versions and show effective requests and their sources in a terminal.
    ///
    /// Missing project requests are shown only in a terminal. Redirected output
    /// contains installed tool@version records only.
    #[command(visible_alias = "ls")]
    List,
    /// List remote tool versions.
    #[command(visible_alias = "ls-remote")]
    ListRemote {
        /// Tool, numeric prefix, node@lts, or pnpm@latest.
        #[arg(value_name = "QUERY")]
        query: RemoteQuery,
    },
    /// Show effective tool versions from verslot.toml or global selections.
    ///
    /// Each tool uses its nearest declaration and the highest matching local
    /// version. Successful selections are shown even if another tool fails.
    Current {
        /// Show only global selections, ignoring all project files.
        #[arg(short = 'g', long)]
        global: bool,
    },
}

#[derive(Debug, Subcommand)]
pub(crate) enum SelfCommand {
    /// Update an owned installation to the latest official stable release.
    Update,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_help_commands_preserve_colored_diagnostics() {
        for arguments in [
            vec!["verslot.exe", "-v"],
            vec!["verslot.exe", "use"],
            vec!["verslot.exe", "use", "node@22."],
        ] {
            let error = Cli::try_parse_from(arguments.iter().copied()).unwrap_err();
            let subcommand_name = arguments.get(1).map(OsStr::new);
            let plain = format_cli_message(&error, false, subcommand_name);
            let colored = format_cli_message(&error, true, subcommand_name);
            assert!(colored.contains('\x1b'));
            assert_eq!(clap::builder::StyledStr::from(colored).to_string(), plain);
        }
    }
}
