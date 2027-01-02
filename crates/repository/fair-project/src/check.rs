//! The project's own findings of a revision: the ties table against the
//! design and the code, and a file a layer reads that does not read. The
//! whole design check joins them with the language's and the layers' in
//! `fair-run`.

use std::fmt;
use std::sync::Arc;

use fair_base::{DeclaredCode, NodeKey, RowKey, StatedAt, StatedFinding, StatedSubject, Word};
use fair_lang::{
    Declarations, EachBelow, FindingCites, FindingWords, KeepsChecks, Kinds, LayerName, Std,
};

use crate::{GitCaller, Opening, ProjectAt, ProjectCode, ProjectError};

/// The kinds of finding the project states beside the language's, each as its crate declares it: its own, then the ties'. The language loads over these, so it reads each code the project states and refuses a word another kind declares.
fn codes() -> Vec<&'static [&'static DeclaredCode]> {
    vec![ProjectCode::DECLARED, fair_ties::codes::TiesCode::DECLARED]
}

impl Opening {
    /// The opening of a caller whose targets declare `kinds` and whose git access `caller` gives: the language loaded over those kinds and the project's own codes.
    ///
    /// # Errors
    /// A kind or code does not declare, or std does not load over them.
    pub fn over(kinds: Kinds, caller: GitCaller) -> Result<Opening, ProjectError> {
        let declared = Declarations::new(kinds, codes()).map_err(ProjectError::from)?;
        let std = Std::load(&declared).map_err(ProjectError::from)?;
        let each: EachBelow = fair_os::on_each_core;
        Ok(Opening { std, each, caller }.deciding_by(each))
    }

    /// It with the goals of each design decided by `each`, in place of one on each core.
    #[must_use]
    pub fn deciding_by(self, each: EachBelow) -> Opening {
        Opening {
            std: self.std.deciding_by(each),
            each,
            ..self
        }
    }

    /// What decides the goals of each design.
    pub(crate) fn each(&self) -> EachBelow {
        self.each
    }

    /// It with the check of each design made from the nearest that `kept` holds, and kept there.
    #[must_use]
    pub fn keeping_checks(self, kept: Arc<dyn KeepsChecks>) -> Opening {
        Opening {
            std: self.std.keeping_checks(kept),
            ..self
        }
    }

    /// The language a design is read over, the project's codes declared in it.
    #[must_use]
    pub fn std(&self) -> &Std {
        &self.std
    }

    /// What git access is given for the caller.
    pub(crate) fn caller(&self) -> &GitCaller {
        &self.caller
    }
}

impl ProjectAt<'_> {
    /// The project's own findings of this revision for the design check: the ties table's findings over the code, and what the design rests on in an import that does not stand there.
    ///
    /// # Errors
    /// A file a row of the ties table names does not read, or an imported project does not read over its own imports.
    pub fn findings(&self) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        if self.design.has_version_mismatch() {
            return Ok(Vec::new());
        }
        let ties = self.ties_at()?.findings();
        let mut found: Vec<_> = ties.into_iter().map(StatedFinding::widen).collect();
        found.extend(self.confirmation_findings()?);
        found.extend(self.reason_findings());
        found.extend(self.language.import_findings(self.design)?);
        Ok(found)
    }

    /// A `project.unread` error on the line that declares `deliverable`: what the layer `reader` reads of it does not read, as `why` says.
    #[must_use]
    pub fn unread(
        &self,
        deliverable: NodeKey,
        reader: &LayerName,
        why: &(impl fair_base::TypedText<Ref: Into<FindingCites>> + ?Sized),
    ) -> StatedFinding<FindingCites> {
        let at = match self.design.deliverables().get(&deliverable) {
            Some(found) => StatedAt::At(found.at.clone()),
            None => StatedAt::Node(deliverable),
        };
        let subject = StatedSubject::row(RowKey::of(&UnreadKey(deliverable, reader)));
        let text: FindingWords = fair_base::said!(
            fair_base::CitedText::new()
                .cite(reader.clone())
                .text(" states nothing of this deliverable: ")
                .then(why)
        );
        let code = ProjectCode::Unread.declared();
        StatedFinding::new(code, at, subject, text)
    }
}

/// Stable per-file row subject for `project.unread`: names both the deliverable and the layer.
struct UnreadKey<'a>(NodeKey, &'a LayerName);

impl Word for UnreadKey<'_> {
    fn word(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| write!(f, "{}:{}", self.0, self.1))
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
        let kinds = Kinds::new(vec![(&TEST_CODE, Vec::new())]).unwrap();
        let caller = GitCaller {
            mark: fair_base::fixed!(crate::EnvMark, "FAIR_PROJECT_CHECK_TEST"),
            identity: fair_base::fixed!(Identity, "Ann <ann@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_secs(30),
        };
        let opening = Opening::over(kinds, caller).unwrap();
        let scratch = Scratch::new().unwrap();
        let design_dir = scratch.path().join("design");
        Disk::make_dir(&design_dir).unwrap();
        design_dir
            .join("project.fair")
            .write_whole(&Whole(
                "# fair 1.0\n\
                 deliver.code alpha { path = \"../alpha\", covers = { a } }\n\
                 deliver.code beta { path = \"../beta\", covers = { b } }\n\
                 enum a = x | y\n\
                 enum b = p | q\n"
                    .to_owned(),
            ))
            .unwrap();
        let folder = Folder::read(&design_dir, &opening).unwrap();
        let writes = folder.fmt().unwrap().unwrap();
        let folder = folder.write(&writes).unwrap();
        let at = folder.at().unwrap();
        let mut keys: Vec<NodeKey> = at.design().deliverables().iter().map(|d| d.key).collect();
        keys.sort();
        assert_eq!(keys.len(), 2);

        let reader = fair_base::fixed!(LayerName, "bodies");
        let why: fair_base::CitedText<FindingCites> = fair_base::CitedText::from("bad file");
        let placed = at.design().placed(vec![
            at.unread(keys[0], &reader, &why),
            at.unread(keys[1], &reader, &why),
        ]);
        assert_ne!(placed[0].key(), placed[1].key());
        assert_ne!(
            placed[0].key().without_line(),
            placed[1].key().without_line()
        );
    }
}
