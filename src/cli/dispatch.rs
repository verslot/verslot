use std::io::{self, IsTerminal};

use crate::cli::{self, Command};
use crate::commands::{CommandOutcome, doctor, install, self_update, setup, uninstall};
use crate::target::{Target, Tool};
use crate::terminal::output;
use crate::{inventory, remote, shim, storage};

pub fn run() -> Result<(), String> {
    if let Some(command) = shim::invoked_command() {
        return shim::execute(command).map_err(|error| format!("{command}: {error}"));
    }
    let cli = cli::parse();

    match cli.command {
        Command::SelfManage {
            command: cli::SelfCommand::Update,
        } => self_update::update(),
        Command::SelfUpdateComplete { operation } => self_update::complete(&operation),
        Command::Setup { no_downgrade } => {
            let outcome = setup::setup(no_downgrade).map_err(|error| format!("setup: {error}"))?;
            output::print_result(CommandOutcome::Configured(outcome.directory));
            output::print_warnings(&outcome.warnings);
            Ok(())
        }
        Command::Doctor { verbose } => {
            let failed = doctor::write_report(
                &mut io::stdout().lock(),
                verbose,
                io::stdout().is_terminal(),
            )
            .map_err(|error| format!("doctor: cannot write report: {error}"))?;
            if failed {
                std::process::exit(1);
            }
            Ok(())
        }
        Command::Install { target } => {
            let (result, warnings) = install::install(&target)?;
            output::print_result(result);
            output::print_warnings(&warnings);
            Ok(())
        }
        Command::Uninstall { target } => {
            output::print_result(uninstall::uninstall(&target)?);
            Ok(())
        }
        Command::Use { target } => {
            let storage =
                storage::Storage::from_env().map_err(|error| format!("use {target}: {error}"))?;
            let (resolved, changed) = storage
                .select_requested(&target)
                .map_err(|error| format!("use {target}: {error}"))?;
            output::print_result(if changed {
                CommandOutcome::Selected(resolved)
            } else {
                CommandOutcome::AlreadySelected(resolved)
            });
            Ok(())
        }
        Command::Unuse { tool } => {
            let storage =
                storage::Storage::from_env().map_err(|error| format!("unuse {tool}: {error}"))?;
            let changed = storage
                .clear_selection(tool)
                .map_err(|error| format!("unuse {tool}: {error}"))?;
            output::print_result(if changed {
                CommandOutcome::Unselected(tool)
            } else {
                CommandOutcome::AlreadyUnselected(tool)
            });
            Ok(())
        }
        Command::List => {
            let installations = inventory::list_installed()?;
            let terminal = io::stdout().is_terminal();
            // Listing remains available when selection state cannot be read.
            let mut selected = Vec::new();
            if terminal && let Ok(storage) = storage::Storage::from_env() {
                for tool in Tool::ALL {
                    if let Ok(Some(version)) = storage.read_selected(tool) {
                        selected.push(Target { tool, version });
                    }
                }
            }
            output::print_inventory(&installations, Some(&selected), terminal);
            Ok(())
        }
        Command::Current => {
            let storage =
                storage::Storage::from_env().map_err(|error| format!("current: {error}"))?;
            let selected = storage
                .read_selections()
                .map_err(|error| format!("current: {error}"))?;
            output::print_inventory(&selected, None, io::stdout().is_terminal());
            Ok(())
        }
        Command::ListRemote { query } => {
            remote::list(&query).map_err(|error| format!("list-remote {query}: {error}"))
        }
    }
}
