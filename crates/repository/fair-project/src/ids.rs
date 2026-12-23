//! The ids of the project with one parse each: a land's key, saved as the
//! text it parses from.

use crate::LandKey;

use fair_base::Numbered;

impl LandKey {
    /// The key of the land of the change `id` numbers, spelled as `id` shows.
    #[must_use]
    pub fn of(id: &impl Numbered) -> LandKey {
        LandKey(fair_git::RefStep::numbered(id))
    }

    /// The id of the change it keys, read back as [`LandKey::of`] spelled it; none for a key another writer spelled.
    #[must_use]
    pub fn id<T: Numbered>(&self) -> Option<T> {
        self.0.to_string().parse().ok()
    }

    /// A step of a ref's name is a key, as the journal reads its refs back.
    pub(crate) fn of_step(step: fair_git::RefStep) -> LandKey {
        LandKey(step)
    }
}
