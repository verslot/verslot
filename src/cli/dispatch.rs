use std::io::{self, IsTerminal};

use crate::cli::{self, Command};
use crate::commands::{CommandOutcome, doctor, install, self_update, setup, uninstall};
use crate::terminal::{logger, output};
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
        #[cfg(windows)]
        Command::SelfUpdateCleanup { operation, receipt } => {
            self_update::finish_cleanup(&operation, &receipt);
            Ok(())
        }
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
            let install_one = |request| {
                let (result, warnings) = install::install(&request)?;
                output::print_result(result);
                output::print_warnings(&warnings);
                Ok(())
            };
            if let Some(request) = target {
                return install_one(request);
            }
            let cwd = std::env::current_dir().map_err(|error| format!("install: {error}"))?;
            let storage =
                storage::Storage::from_env().map_err(|error| format!("install: {error}"))?;
            if let Some(message) = install::project(&cwd, &storage, install_one)? {
                logger::print_stdout(logger::Symbol::Info, message);
            }
            Ok(())
        }
        Command::Uninstall { target } => {
            output::print_result(uninstall::uninstall(&target)?);
            Ok(())
        }
        Command::Use {
            target,
            global,
            pin,
        } => {
            let storage =
                storage::Storage::from_env().map_err(|error| format!("use {target}: {error}"))?;
            if !global {
                let (edit, value) = std::env::current_dir()
                    .and_then(|cwd| storage.select_project(&cwd, target, pin))
                    .map_err(|error| format!("use {target}: {error}"))?;
                output::print_project_edit(target.tool(), edit, Some(&value), None);
                return Ok(());
            }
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
        Command::Unuse { tool, global } => {
            let storage =
                storage::Storage::from_env().map_err(|error| format!("unuse {tool}: {error}"))?;
            if !global {
                let (edit, inherited) = std::env::current_dir()
                    .and_then(|cwd| storage.unselect_project(&cwd, tool))
                    .map_err(|error| format!("unuse {tool}: {error}"))?;
                output::print_project_edit(tool, edit, None, inherited);
                return Ok(());
            }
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
        Command::List => inventory::query(inventory::Query::List),
        Command::Current { global } => inventory::query(inventory::Query::Current { global }),
        Command::ListRemote { query } => {
            remote::list(&query).map_err(|error| format!("list-remote {query}: {error}"))
        }
    }
}
