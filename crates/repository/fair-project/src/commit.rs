//! A commit of the project of one kind: its id, its text and its saved
//! form. Only this crate gives a commit its kind: the layout as it reads
//! git, the converters between the kinds, and a saved id read back.

use std::fmt;
use std::marker::PhantomData;

use crate::{CommitKind, Line, LineOf, Lined, NamedLine, OnLine, ProjectCommit, Whole, kind};
use fair_base::{CommitId, ObjectId};

/// Seals the kinds of commit and what names a commit of a line, so only this crate gives either.
#[expect(unnameable_types, reason = "the seal of the kinds of commit")]
pub trait Sealed {}

impl Sealed for kind::Read {}
impl Sealed for kind::View {}
impl Sealed for kind::CodeLine {}
impl Sealed for kind::DesignLine {}

impl CommitKind for kind::Read {}
impl CommitKind for kind::View {}
impl CommitKind for kind::CodeLine {}
impl CommitKind for kind::DesignLine {}

impl Whole for kind::Read {}
impl Whole for kind::View {}

impl Line for kind::CodeLine {}
impl Line for kind::DesignLine {}

impl<K> ProjectCommit<K> {
    /// The commit git holds as `id`, as the layout gives it the kind `K`.
    pub(crate) fn of(id: CommitId) -> ProjectCommit<K> {
        ProjectCommit {
            id,
            kind: PhantomData,
        }
    }

    /// The commit, as git holds it, which names it in a key or a message.
    #[must_use]
    pub fn id(&self) -> &CommitId {
        &self.id
    }
}

/// Its commit's whole id.
impl<K> fair_base::Word for ProjectCommit<K> {
    fn word(&self) -> impl fmt::Display + '_ {
        self.id.word()
    }
}

/// A commit read back from the id it shows as, unchecked, as saved state reads it.
impl<K> std::str::FromStr for ProjectCommit<K> {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<ProjectCommit<K>, fair_base::Unparsed> {
        text.parse().map(ProjectCommit::of)
    }
}

/// A commit is an object a value names, which the walk of what a host holds from gc gives.
impl<K> fair_base::Parts<ObjectId> for ProjectCommit<K> {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        each(self.id.object());
    }
}

impl<K: Line> Sealed for ProjectCommit<K> {}
impl Sealed for OnLine {}

impl<K: Line> Lined for ProjectCommit<K> {
    fn id(&self) -> &CommitId {
        &self.id
    }
}

impl Lined for OnLine {
    fn id(&self) -> &CommitId {
        match &self.0 {
            LineOf::Code(commit) => commit.id(),
            LineOf::Design(commit) => commit.id(),
        }
    }
}

/// A commit of a line a worker names back, read from the form it shows in; its line is checked by [`crate::Repository::read_line`] alone.
impl std::str::FromStr for NamedLine {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<NamedLine, fair_base::Unparsed> {
        text.parse().map(NamedLine)
    }
}

/// A named commit's word is the commit of a line it names.
impl fair_base::Word for NamedLine {
    fn word(&self) -> impl fmt::Display + '_ {
        self.0.word()
    }
}

impl NamedLine {
    /// The commit of a line it names, unchecked.
    pub(crate) fn as_named(&self) -> &OnLine {
        &self.0
    }
}

/// A view is a read commit, by the same id.
impl From<ProjectCommit<kind::View>> for ProjectCommit<kind::Read> {
    fn from(view: ProjectCommit<kind::View>) -> ProjectCommit<kind::Read> {
        ProjectCommit::of(view.id)
    }
}

impl From<ProjectCommit<kind::CodeLine>> for OnLine {
    fn from(commit: ProjectCommit<kind::CodeLine>) -> OnLine {
        OnLine(LineOf::Code(commit))
    }
}

impl From<ProjectCommit<kind::DesignLine>> for OnLine {
    fn from(commit: ProjectCommit<kind::DesignLine>) -> OnLine {
        OnLine(LineOf::Design(commit))
    }
}
