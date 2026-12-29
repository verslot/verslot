mod cli;
mod commands;
pub mod distribution;
pub mod download;
pub mod installation;
mod inventory;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "project editing and inspection await CLI integration"
    )
)]
mod project;
mod remote;
mod shim;
pub mod storage;
pub mod target;
mod terminal;
mod tools;

pub use cli::run;

/// Prints an operational diagnostic to stderr using the CLI output style.
pub fn print_error(error: &str) {
    terminal::output::print_error(error);
}
