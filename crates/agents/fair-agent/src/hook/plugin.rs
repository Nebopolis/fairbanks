//! A hook the caller's plugin registers with the runtime, sealed: what it
//! reports is its one fact.

use fair_base::{Is, Unparsed, Variants};

use super::Hook;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Is, Variants)]
#[is(on = PluginHook, forward(Display, FromStr(err = Unparsed)))]
#[variants(spelled(what = "hook"))]
pub(crate) enum Registered {
    /// A turn ends.
    #[is(built)]
    Stop,
    /// A session starts.
    #[is(built)]
    #[variants(name = "session-start")]
    SessionStart,
    /// A session starts again after a park.
    #[is(built)]
    Resume,
    /// A session ends.
    #[is(built)]
    #[variants(name = "session-end")]
    SessionEnd,
}

/// A hook the caller's plugin registers with the runtime, as the program's argument names it, read at the program's argument edge.
#[derive(Clone, Copy, Debug)]
pub struct PluginHook(pub(crate) Registered);

impl PluginHook {
    /// What the hook reports: a turn's end, a start, a resume, or an end, `replaced` where the runtime says another session takes its place under the same runtime process.
    #[must_use]
    pub fn reports(self, replaced: bool) -> Hook {
        match self.0 {
            Registered::Stop => Hook::TurnEnds,
            Registered::SessionStart => Hook::Started,
            Registered::Resume => Hook::Resumed,
            Registered::SessionEnd => Hook::Ended { replaced },
        }
    }
}
