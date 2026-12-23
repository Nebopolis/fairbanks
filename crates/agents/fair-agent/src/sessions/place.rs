//! Where a launched session works and who makes its checkout, sealed: a
//! caller asks its facts.

use super::RuntimeWorktree;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// The runtime makes the session's worktree as it launches, from the checkout the caller gives.
    Made(RuntimeWorktree),
    /// The session works in a worktree of its own, which the caller makes and gives.
    Unmade,
    /// The session works in a checkout the caller has and gives.
    Checkout,
}

/// Where a launched session works and who makes its checkout, as [`crate::Sessions::place`] answers for the session's name and access. Each case asks the caller for one directory, which the launch starts in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workplace(pub(crate) Place);

impl Workplace {
    pub(crate) const UNMADE: Workplace = Workplace(Place::Unmade);
    pub(crate) const CHECKOUT: Workplace = Workplace(Place::Checkout);

    pub(crate) fn made(worktree: RuntimeWorktree) -> Workplace {
        Workplace(Place::Made(worktree))
    }

    /// Whether the runtime makes the session's worktree as it launches.
    pub(crate) fn is_runtime_made(&self) -> bool {
        matches!(self.0, Place::Made(_))
    }

    /// Resolves the session's worktree: calls `runtime` with the worktree the runtime makes,
    /// `caller` when the caller must make one (always for a worktree access, or when
    /// `own_checkout` is true for a checkout access), or returns `None` when the session
    /// works in the caller's checkout.
    #[must_use]
    pub fn resolve_worktree<T>(
        &self,
        own_checkout: bool,
        runtime: impl FnOnce(&RuntimeWorktree) -> T,
        caller: impl FnOnce() -> T,
    ) -> Option<T> {
        match &self.0 {
            Place::Made(made) => Some(runtime(made)),
            Place::Unmade => Some(caller()),
            Place::Checkout if own_checkout => Some(caller()),
            Place::Checkout => None,
        }
    }
}
