pub(crate) mod doctor;
pub(crate) mod install;
pub(crate) mod self_update;
pub(crate) mod setup;
pub(crate) mod uninstall;

use crate::target::{Target, Tool};
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CommandOutcome {
    Installed(Target),
    AlreadyInstalled(Target),
    Uninstalled(Target),
    Selected(Target),
    AlreadySelected(Target),
    Unselected(Tool),
    AlreadyUnselected(Tool),
    Configured(PathBuf),
    NoUpdate { current: String, latest: String },
    Updated { from: String, to: String },
}
