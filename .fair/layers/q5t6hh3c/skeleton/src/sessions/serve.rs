//! Where the sessions a runtime launches work: in worktrees the runtime
//! makes, or in checkouts the caller makes.

use std::sync::Arc;

use super::{RuntimeWorktree, Workplace, Worktrees};
use crate::{Access, SessionName};

/// Where the sessions a runtime launches work: in worktrees the runtime makes, or in checkouts the caller makes.
#[derive(Clone, Debug, Default)]
pub struct Sessions(Option<Arc<dyn Worktrees>>);

impl Sessions {
    /// Sessions whose worktrees the caller makes.
    pub(crate) const CALLER_MADE: Sessions = Sessions(None);

    /// Sessions of a runtime that makes its own worktrees as `worktrees` says, or lets the caller make them when `None`.
    #[must_use]
    pub fn own(worktrees: Option<Arc<dyn Worktrees>>) -> Sessions {
        todo!()
    }

    /// Where the session `name` of `access` works, and who makes its checkout.
    #[must_use]
    pub fn place(&self, name: &SessionName, access: Access) -> Workplace {
        todo!()
    }

    /// The repository-relative top folder that holds the runtime's worktrees inside the checkout, if any, so git leaves it out.
    #[must_use]
    pub fn ignore(&self) -> Option<fair_base::RepoDir> {
        todo!()
    }
}
