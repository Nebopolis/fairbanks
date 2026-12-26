//! The project's own findings of a revision: the ties table against the
//! design and the code, and a file a layer reads that does not read. The
//! whole design check joins them with the language's and the layers' in
//! `fair-run`.

use std::fmt;

use fair_base::{DeclaredCode, NodeKey, RowKey, StatedAt, StatedFinding, StatedSubject, Word};
use fair_lang::{Declarations, EachBelow, FindingCites, FindingWords, Kinds, LayerName, Std};

use crate::{GitCaller, Opening, ProjectAt, ProjectCode, ProjectError};

/// The kinds of finding the project states beside the language's, each as its crate declares it: its own, then the ties'. The language loads over these, so it reads each code the project states and refuses a word another kind declares.
fn codes() -> Vec<&'static [&'static DeclaredCode]> {
    todo!()
}

impl Opening {
    /// The opening of a caller whose targets declare `kinds` and whose git access `caller` gives: the language loaded over those kinds and the project's own codes.
    ///
    /// # Errors
    /// A kind or code does not declare, or std does not load over them.
    pub fn over(kinds: Kinds, caller: GitCaller) -> Result<Opening, ProjectError> {
        todo!()
    }

    /// It with the goals of each design decided by `each`, in place of one on each core.
    #[must_use]
    pub fn deciding_by(self, each: EachBelow) -> Opening {
        todo!()
    }

    /// The language a design is read over, the project's codes declared in it.
    #[must_use]
    pub fn std(&self) -> &Std {
        todo!()
    }

    /// What git access is given for the caller.
    pub(crate) fn caller(&self) -> &GitCaller {
        todo!()
    }
}

impl ProjectAt<'_> {
    /// The project's own findings of this revision for the design check: the ties table's findings over the code, and what the design rests on in an import that does not stand there.
    ///
    /// # Errors
    /// A file a row of the ties table names does not read, or an imported project does not read over its own imports.
    pub fn findings(&self) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        todo!()
    }

    /// A `project.unread` error on the line that declares `deliverable`: what the layer `reader` reads of it does not read, as `why` says.
    #[must_use]
    pub fn unread(
        &self,
        deliverable: NodeKey,
        reader: &LayerName,
        why: &(impl fair_base::TypedText<Ref: Into<FindingCites>> + ?Sized),
    ) -> StatedFinding<FindingCites> {
        todo!()
    }
}

/// Stable per-file row subject for `project.unread`: names both the deliverable and the layer.
struct UnreadKey<'a>(NodeKey, &'a LayerName);

impl Word for UnreadKey<'_> {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use fair_form::Whole;
    use fair_lang::{CodeFolder, Covering, KindDecl, KindName, Kinds};
    use fair_os::{Disk, Scratch, WholeFile as _};

    use super::*;
    use crate::{Folder, Identity};

    static TEST_CODE: KindDecl<CodeFolder, Covering> = KindDecl {
        name: fair_base::fixed!(KindName, "code"),
        about: "test crate",
        fields: &[],
        scope: Covering,
        form: CodeFolder,
        codes: &[],
    };

    #[test]
    fn unread_on_two_deliverables_in_one_file_gives_distinct_finding_keys() {
        todo!()
    }
}
