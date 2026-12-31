pub(crate) mod doctor;
pub(crate) mod install;
pub(crate) mod self_update;
pub(crate) mod setup;
pub(crate) mod uninstall;

use crate::target::{Target, Tool};
use std::fmt;
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CommandOutcome {
    Installed(Target),
    AlreadyInstalled(Target),
    Uninstalled(Target),
    Selected {
        target: Target,
        global: bool,
        changed: bool,
    },
    Unselected(Tool),
    AlreadyUnselected(Tool),
    Configured(PathBuf, setup::PathStatus),
    NoUpdate {
        current: String,
        latest: String,
    },
    Updated {
        from: String,
        to: String,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CleanupWarning {
    PreviousShim {
        path: String,
        error: String,
        code: Option<i32>,
    },
    Update {
        path: String,
        error: String,
        after_child: bool,
    },
}

// Preserve the original diagnostic for redirected stderr and blocked setup errors.
impl fmt::Display for CleanupWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PreviousShim { path, error, .. } => write!(
                f,
                "previous shim cleanup is pending at {path} ({error}).\nCheck permissions, close related processes and rerun `verslot setup` from the installed executable."
            ),
            Self::Update {
                path,
                error,
                after_child,
            } => {
                let advice = if *after_child {
                    ""
                } else {
                    "close related processes and "
                };
                write!(
                    f,
                    "update cleanup pending at {path}: {error}; {advice}rerun `verslot setup`"
                )
            }
        }
    }
}
